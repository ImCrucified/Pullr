//! Installed mods: scanning XXMI Mods folders, enable/disable, metadata, import.
//!
//! SHARED HELPERS (used by install.rs / conflicts.rs / profiles.rs) — keep signatures stable:
//!   strip_disabled, is_disabled_name, read_meta, write_meta, scan_mods, count_mods,
//!   find_mod_path, set_enabled_on_disk, emit_mods_changed, start_watcher

use crate::models::{
    err, CmdResult, GameId, GbCharacter, GbModSummary, ImportCandidate, InstalledMod, ModMeta,
};
use crate::state::AppState;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, State};

pub const META_FILE: &str = ".gachamods.json";

/// Prefix of the folder an install unpacks into inside Mods (same disk, so moving the mod in is a
/// rename); `DISABLED_` keeps 3DMigoto away from it. The rest is 6 random letters or digits.
pub const STAGING_PREFIX: &str = "DISABLED_Pullr-";

/// An install's working folder, not a mod: hidden from the library. One holding a `previous-*`
/// backup is a failed update's recovery copy (its path is in that error) and stays visible.
pub(crate) fn is_staging(path: &Path) -> bool {
    let named = path.file_name().is_some_and(|name| {
        name.to_string_lossy()
            .strip_prefix(STAGING_PREFIX)
            .is_some_and(|rest| rest.len() == 6 && rest.bytes().all(|b| b.is_ascii_alphanumeric()))
    });
    named
        && !std::fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with("previous"))
}

/// XXMI ignores any file/folder whose name starts with "DISABLED" (case-insensitive).
pub fn is_disabled_name(name: &str) -> bool {
    name.to_ascii_uppercase().starts_with("DISABLED")
}

/// "DISABLED_Foo" / "DISABLED Foo" / "DISABLEDFoo" -> "Foo"
pub fn strip_disabled(name: &str) -> String {
    if !is_disabled_name(name) {
        return name.to_string();
    }
    // Only the separator we (or XXMI tools) add: "DISABLED__Foo" is the folder "_Foo".
    let rest = &name[8..];
    rest.strip_prefix(['_', ' ', '-']).unwrap_or(rest).to_string()
}

pub fn read_meta(mod_path: &Path) -> ModMeta {
    std::fs::read_to_string(mod_path.join(META_FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn write_meta(mod_path: &Path, meta: &ModMeta) -> std::io::Result<()> {
    let s = serde_json::to_string_pretty(meta).unwrap();
    std::fs::write(mod_path.join(META_FILE), s)
}

/// (total mods, enabled mods) — top-level folders; files of one GameBanana mod count once,
/// as in the app's library (on if any of its files is on).
pub fn count_mods(dir: &Path) -> (usize, usize) {
    let mut total = std::collections::HashSet::new();
    let mut enabled = std::collections::HashSet::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let key = match read_meta(&path).gb_id {
                Some(gb_id) => format!("gb:{gb_id}"),
                None => format!("id:{}", strip_disabled(&name)),
            };
            if !is_disabled_name(&name) {
                enabled.insert(key.clone());
            }
            total.insert(key);
        }
    }
    (total.len(), enabled.len())
}

/// Locate a mod folder by stable id (enabled or disabled variant).
pub fn find_mod_path(mods_dir: &Path, mod_id: &str) -> Option<PathBuf> {
    let rd = std::fs::read_dir(mods_dir).ok()?;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if e.path().is_dir() && strip_disabled(&name) == mod_id {
            return Some(e.path());
        }
    }
    None
}

/// Rename folder to add/remove the `DISABLED_` prefix. Returns new path.
pub fn set_enabled_on_disk(mods_dir: &Path, mod_id: &str, enabled: bool) -> CmdResult<PathBuf> {
    let cur = find_mod_path(mods_dir, mod_id).ok_or_else(|| format!("Мод '{mod_id}' не найден"))?;
    let target_name = if enabled { mod_id.to_string() } else { format!("DISABLED_{mod_id}") };
    let target = mods_dir.join(&target_name);
    if cur == target {
        return Ok(cur);
    }
    if target.exists() {
        return Err(format!("Папка '{target_name}' уже существует"));
    }
    std::fs::rename(&cur, &target).map_err(|e| format!("Не удалось переименовать (игра запущена?): {e}"))?;
    Ok(target)
}

pub fn emit_mods_changed(app: &AppHandle, game: GameId) {
    let _ = app.emit("mods-changed", game);
}

// ---------------------------------------------------------------------------
// TODO(codex-library): implement everything below.
// ---------------------------------------------------------------------------

use crate::{db, gamebanana, games, install, profiles};
use notify::{EventKind, RecursiveMode, Watcher};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::sync::{
    mpsc::{self, RecvTimeoutError},
    Mutex,
};
use std::time::{Duration, Instant};
use tauri::Manager;
use walkdir::WalkDir;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExternalMeta {
    name: Option<String>,
    character: Option<String>,
    url: Option<String>,
    image_path: Option<PathBuf>,
}

fn read_external_meta(mod_path: &Path, file: &str) -> ExternalMeta {
    fs::read(mod_path.join(file))
        .ok()
        .and_then(|bytes| {
            let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
            serde_json::from_str(&String::from_utf8_lossy(bytes)).ok()
        })
        .unwrap_or_default()
}

/// Writes `.gachamods.json`, keeping a custom `imagePath` set by other tools.
pub fn write_updated_meta(mod_path: &Path, meta: &ModMeta) -> CmdResult<()> {
    let Some(image_path) = read_external_meta(mod_path, META_FILE).image_path else {
        return write_meta(mod_path, meta).map_err(err);
    };

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct MetadataWithPreview<'a> {
        #[serde(flatten)]
        meta: &'a ModMeta,
        image_path: PathBuf,
    }

    let json = serde_json::to_vec_pretty(&MetadataWithPreview { meta, image_path }).map_err(err)?;
    fs::write(mod_path.join(META_FILE), json).map_err(err)
}

fn gamebanana_id(url: &str) -> Option<u64> {
    let url = reqwest::Url::parse(url).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !matches!(
            url.host_str(),
            Some("gamebanana.com" | "www.gamebanana.com")
        )
    {
        return None;
    }
    let mut segments = url.path_segments()?;
    if segments.next()? != "mods" {
        return None;
    }
    segments.next()?.parse().ok()
}

fn extension_is(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            extensions
                .iter()
                .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
}

fn preview_priority(path: &Path) -> Option<u8> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if name.starts_with(".jasm_cover.")
        || (name.starts_with("preview")
            && extension_is(path, &["png", "jpg", "jpeg", "webp", "gif"]))
    {
        Some(0)
    } else if extension_is(path, &["png", "jpg", "jpeg"]) && !looks_like_texture(&name) {
        Some(1)
    } else {
        None
    }
}

/// Mod textures (normal / diffuse / light maps...) are often plain .png/.jpg next to the ini;
/// they are not previews.
fn looks_like_texture(name: &str) -> bool {
    const PARTS: &[&str] = &[
        "normal", "diffuse", "lightmap", "light_map", "materialmap", "material_map", "mask",
        "albedo", "specular", "metallic", "roughness", "emission", "emissive", "texture", "tex_",
        "_d.", "_n.", "_lm.", "_mm.", "ramp", "shadow",
    ];
    PARTS.iter().any(|part| name.contains(part))
}

fn scan_mod(mod_path: &Path) -> Option<InstalledMod> {
    let folder = mod_path.file_name()?.to_string_lossy().into_owned();
    let id = strip_disabled(&folder);
    let meta = read_meta(mod_path);
    let external = read_external_meta(mod_path, "mod.json");
    let explicit_preview = [
        read_external_meta(mod_path, META_FILE).image_path,
        external.image_path,
        read_external_meta(mod_path, ".JASM_ModConfig.json").image_path,
    ]
    .into_iter()
    .flatten()
    .map(|path| mod_path.join(path))
    .find(|path| path.is_file());

    let mut ini_count = 0;
    let mut size_bytes = 0;
    let mut fallback_preview = None;
    for entry in WalkDir::new(mod_path)
        .min_depth(1)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if let Ok(metadata) = entry.metadata() {
            size_bytes += metadata.len();
        }
        if extension_is(path, &["ini"]) && !is_disabled_name(&entry.file_name().to_string_lossy()) {
            ini_count += 1;
        }
        if explicit_preview.is_none() && entry.depth() == 1 {
            if let Some(priority) = preview_priority(path) {
                let candidate = (priority, path.to_path_buf());
                if fallback_preview
                    .as_ref()
                    .is_none_or(|current| &candidate < current)
                {
                    fallback_preview = Some(candidate);
                }
            }
        }
    }

    // A random image from the folder is only a guess: the GameBanana thumbnail is better.
    let fallback_preview = fallback_preview.filter(|(priority, _)| *priority == 0 || meta.thumbnail_url.is_none());
    let preview = explicit_preview
        .or_else(|| fallback_preview.map(|(_, path)| path))
        .and_then(|path| std::path::absolute(path).ok())
        .map(|path| path.to_string_lossy().into_owned());

    Some(InstalledMod {
        name: meta.name.unwrap_or_else(|| id.clone()),
        id,
        enabled: !is_disabled_name(&folder),
        folder,
        path: mod_path.to_string_lossy().into_owned(),
        character: normalize_character(meta.character.or(external.character)),
        gb_id: meta
            .gb_id
            .or_else(|| external.url.as_deref().and_then(gamebanana_id)),
        gb_file_id: meta.gb_file_id,
        gb_file_name: meta.gb_file_name,
        author: meta.author,
        author_id: meta.author_id,
        installed_at: meta.installed_at,
        gb_date_modified: meta.gb_date_modified,
        preview,
        thumbnail_url: meta.thumbnail_url,
        has_update: false,
        ini_count,
        key_count: if ini_count > 0 { crate::conflicts::mod_key_count(mod_path) } else { 0 },
        size_bytes,
    })
}

pub(crate) fn mod_paths(
    mods_dir: &Path,
) -> std::io::Result<impl Iterator<Item = std::io::Result<PathBuf>>> {
    Ok(fs::read_dir(mods_dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .filter(|entry| entry.as_ref().map_or(true, |path| path.is_dir() && !is_staging(path))))
}

/// Scan top-level folders of `mods_dir` into InstalledMod records.
pub fn scan_mods(mods_dir: &Path) -> Vec<InstalledMod> {
    let mut mods: Vec<_> = mod_paths(mods_dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|path| scan_mod(&path))
        .collect();
    mods.sort_by_cached_key(|m| (!m.enabled, m.name.to_lowercase(), m.folder.clone()));
    mods
}

/// Watch all known Mods folders and emit `mods-changed` (debounced).
/// Bumped on every `start_watcher` call; older watcher threads notice and exit.
static WATCH_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn start_watcher(app: AppHandle) {
    use std::sync::atomic::Ordering;
    let generation = WATCH_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let mut dirs: HashMap<PathBuf, Vec<GameId>> = HashMap::new();
        for game in GameId::ALL {
            if let Some(dir) = games::mods_dir(&state, game)
                .filter(|path| path.is_dir())
                .and_then(|path| std::path::absolute(path).ok())
            {
                dirs.entry(dir).or_default().push(game);
            }
        }
        if dirs.is_empty() {
            return;
        }

        let (sender, receiver) = mpsc::channel::<notify::Result<notify::Event>>();
        let mut watcher = match notify::recommended_watcher(sender) {
            Ok(watcher) => watcher,
            Err(error) => {
                log::warn!("Не удалось запустить наблюдение за папками модов: {error}");
                return;
            }
        };
        dirs.retain(
            |dir, _| match watcher.watch(dir, RecursiveMode::NonRecursive) {
                Ok(()) => true,
                Err(error) => {
                    log::warn!("Не удалось наблюдать за папкой {}: {error}", dir.display());
                    false
                }
            },
        );

        let debounce = Duration::from_millis(700);
        let mut pending = HashMap::<GameId, Instant>::new();
        while !dirs.is_empty() {
            if WATCH_GENERATION.load(Ordering::SeqCst) != generation {
                return; // superseded by a newer watcher (folders changed)
            }
            let now = Instant::now();
            pending.retain(|&game, deadline| {
                if *deadline > now {
                    return true;
                }
                emit_mods_changed(&app, game);
                false
            });

            let event = match pending.values().min() {
                Some(deadline) => receiver.recv_timeout(deadline.saturating_duration_since(now)),
                None => receiver.recv_timeout(Duration::from_secs(1)),
            };
            match event {
                Ok(Ok(event)) if !matches!(event.kind, EventKind::Access(_)) => {
                    let deadline = Instant::now() + debounce;
                    for path in event.paths {
                        for (dir, games) in &dirs {
                            if path == *dir || path.parent() == Some(dir.as_path()) {
                                pending.extend(games.iter().map(|&game| (game, deadline)));
                            }
                        }
                    }
                }
                Ok(Err(error)) => log::warn!("Ошибка наблюдения за папкой модов: {error}"),
                Ok(Ok(_)) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
}

#[tauri::command(async)]
pub fn list_mods(state: State<'_, AppState>, game: GameId) -> CmdResult<Vec<InstalledMod>> {
    let Some(mods_dir) = games::mods_dir(&state, game) else {
        return Ok(Vec::new());
    };
    let mut mods = scan_mods(&mods_dir);
    let db = state.db();
    let mut query = db
        .prepare("SELECT mod_id, remote_date FROM update_state WHERE game = ?1")
        .map_err(err)?;
    let rows = query
        .query_map([game.as_str()], |row| {
            Ok((row.get(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(err)?;
    let remote_dates: HashMap<String, i64> = rows.collect::<Result<_, _>>().map_err(err)?;
    for m in &mut mods {
        m.has_update = remote_dates.get(&m.id).is_some_and(|&remote| {
            install::is_newer(remote, m.gb_date_modified.or(m.installed_at))
        });
    }
    Ok(mods)
}

#[tauri::command]
pub fn set_mod_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    game: GameId,
    mod_id: String,
    enabled: bool,
) -> CmdResult<InstalledMod> {
    let mods_dir = games::require_mods_dir(&state, game)?;
    let db = state.db();
    let path = set_enabled_on_disk(&mods_dir, &mod_id, enabled)?;
    let updated = profiles::save_active_enabled_mods(&db, game, &mods_dir).and_then(|()| {
        scan_mod(&path).ok_or_else(|| format!("Не удалось прочитать папку мода «{mod_id}»"))
    });
    drop(db);
    emit_mods_changed(&app, game);
    updated
}

fn require_mod_path(mods_dir: &Path, mod_id: &str) -> CmdResult<PathBuf> {
    find_mod_path(mods_dir, mod_id).ok_or_else(|| format!("Мод «{mod_id}» не найден"))
}

#[tauri::command(async)]
pub fn delete_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    game: GameId,
    mod_id: String,
) -> CmdResult<()> {
    let mods_dir = games::require_mods_dir(&state, game)?;
    let path = require_mod_path(&mods_dir, &mod_id)?;
    trash::delete(path)
        .map_err(|error| format!("Не удалось переместить мод в корзину: {error}"))?;
    {
        let db = state.db();
        if let Err(error) = db.execute(
            "DELETE FROM update_state WHERE game = ?1 AND mod_id = ?2",
            rusqlite::params![game.as_str(), mod_id],
        ) {
            log::warn!("Не удалось очистить состояние обновлений мода {mod_id}: {error}");
        }
        if let Err(error) = profiles::save_active_enabled_mods(&db, game, &mods_dir) {
            log::warn!("Не удалось обновить активный профиль: {error}");
        }
    }
    emit_mods_changed(&app, game);
    Ok(())
}

#[tauri::command]
pub fn set_mod_character(
    state: State<'_, AppState>,
    game: GameId,
    mod_id: String,
    character: Option<String>,
) -> CmdResult<()> {
    let mods_dir = games::require_mods_dir(&state, game)?;
    let path = require_mod_path(&mods_dir, &mod_id)?;
    let mut meta = read_meta(&path);
    meta.character = normalize_character(character);
    write_updated_meta(&path, &meta)
}

/// Marker stored for mods that belong to no character group ("Другое / UI").
pub const OTHER_CHARACTER: &str = "Другое / UI";

/// Legacy UI sentinels are never real character names: `__none` clears the character,
/// `__other` becomes the readable "other" marker. Blank values are cleared too.
pub fn normalize_character(character: Option<String>) -> Option<String> {
    let value = character?;
    match value.trim() {
        "" | "__none" => None,
        "__other" => Some(OTHER_CHARACTER.to_string()),
        trimmed => Some(trimmed.to_string()),
    }
}

/// True for values that must not be treated as a real character name.
pub fn is_sentinel_character(name: &str) -> bool {
    matches!(name.trim(), "__none" | "__other") || name.trim() == OTHER_CHARACTER
}

#[tauri::command]
pub fn open_mod_folder(
    state: State<'_, AppState>,
    game: GameId,
    mod_id: Option<String>,
) -> CmdResult<()> {
    let mods_dir = games::require_mods_dir(&state, game)?;
    let path = match mod_id {
        Some(id) => require_mod_path(&mods_dir, &id)?,
        None => mods_dir,
    };
    let path = std::path::absolute(path).map_err(err)?;
    std::process::Command::new("explorer")
        .arg(path)
        .spawn()
        .map_err(|error| format!("Не удалось открыть папку в Проводнике: {error}"))?;
    Ok(())
}

fn clean_import_name(name: &str) -> String {
    static BRACKETS: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"\[[^\]]*\]|\([^)]*\)|\{[^}]*\}|【[^】]*】|（[^）]*）")
            .expect("valid bracket regex")
    });
    static CREDIT: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\s+by\s+.+$").expect("valid credit regex"));
    static VERSION: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)(?:^|[\s-])(?:v\s*\d+(?:[.\s]\d+)*|\d+(?:\.\d+)+)[a-z]?\s*$")
            .expect("valid version regex")
    });

    let name = strip_disabled(name).replace('_', " ");
    let name = BRACKETS.replace_all(&name, " ");
    let name = CREDIT.replace(&name, "");
    let name = VERSION.replace(&name, "");
    name.trim_matches(|c: char| c.is_whitespace() || c == '-')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[tauri::command]
pub async fn import_scan(
    state: State<'_, AppState>,
    game: GameId,
) -> CmdResult<Vec<ImportCandidate>> {
    let Some(mods_dir) = games::mods_dir(&state, game) else {
        return Ok(Vec::new());
    };
    let mut candidates = Vec::new();
    let mut searched = false;
    for path in mod_paths(&mods_dir).map_err(err)? {
        let path = path.map_err(err)?;
        let Some(folder) = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
        else {
            continue;
        };
        let meta = read_meta(&path);
        if meta.gb_id.is_some() {
            continue;
        }
        let mod_id = strip_disabled(&folder);
        let external = read_external_meta(&path, "mod.json");
        let linked_gb_id = external.url.as_deref().and_then(gamebanana_id);
        let mut suggestions = Vec::new();
        if linked_gb_id.is_none() {
            let clean_name = clean_import_name(meta.name.as_deref().unwrap_or(&mod_id));
            if !clean_name.is_empty() {
                if searched {
                    tokio::time::sleep(Duration::from_millis(350)).await;
                }
                suggestions = gamebanana::search(&state, game, &clean_name)
                    .await
                    .unwrap_or_default();
                suggestions.truncate(5);
                searched = true;
            }
        }
        candidates.push(ImportCandidate {
            mod_id,
            folder,
            linked_gb_id,
            suggestions,
        });
    }
    Ok(candidates)
}

#[tauri::command]
pub async fn link_mod(
    state: State<'_, AppState>,
    game: GameId,
    mod_id: String,
    gb_id: u64,
) -> CmdResult<()> {
    let mods_dir = games::require_mods_dir(&state, game)?;
    require_mod_path(&mods_dir, &mod_id)?;
    let summary = gamebanana::fetch_detail(&state, gb_id).await?.summary;
    let path = require_mod_path(&mods_dir, &mod_id)?;
    let characters = if summary.category_id.is_some()
        && normalize_character(read_meta(&path).character).is_none()
        && normalize_character(read_external_meta(&path, "mod.json").character).is_none()
    {
        match gamebanana::characters(&state, game).await {
            Ok(characters) => characters,
            Err(error) => {
                log::warn!("Не удалось проверить категорию GameBanana: {error}");
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };

    let path = require_mod_path(&mods_dir, &mod_id)?;
    write_gamebanana_link(&path, &summary, &characters, false).map(|_| ())
}

fn write_gamebanana_link(
    path: &Path,
    summary: &GbModSummary,
    characters: &[GbCharacter],
    only_unlinked: bool,
) -> CmdResult<bool> {
    static LINK_WRITE: Mutex<()> = Mutex::new(());
    let _guard = LINK_WRITE.lock().unwrap_or_else(|error| error.into_inner());
    let mut meta = read_meta(path);
    let external = read_external_meta(path, "mod.json");
    if only_unlinked
        && (meta.gb_id.is_some() || external.url.as_deref().and_then(gamebanana_id).is_some())
    {
        return Ok(false);
    }
    let character = characters
        .iter()
        .find(|character| Some(character.category_id) == summary.category_id);
    if meta.gb_id != Some(summary.id) {
        meta.gb_file_id = None;
    }
    meta.gb_id = Some(summary.id);
    meta.name.get_or_insert_with(|| summary.name.clone());
    meta.author.clone_from(&summary.author);
    meta.author_id = summary.author_id;
    meta.thumbnail_url.clone_from(&summary.thumbnail);
    meta.gb_date_modified = Some(summary.date_modified);
    meta.character = normalize_character(meta.character)
        .or(normalize_character(external.character))
        .or_else(|| character.map(|character| character.name.clone()));
    write_updated_meta(path, &meta)?;
    Ok(true)
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLinkReport {
    linked: Vec<AutoLinkedMod>,
    suggestions: Vec<AutoLinkSuggestion>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AutoLinkedMod {
    mod_id: String,
    gb_id: u64,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AutoLinkSuggestion {
    mod_id: String,
    candidates: Vec<AutoLinkCandidate>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AutoLinkCandidate {
    gb_id: u64,
    name: String,
    author: Option<String>,
    thumbnail_url: Option<String>,
    category_name: Option<String>,
    score: f64,
}

const AUTO_LINK_THRESHOLD: f64 = 0.85;
const SUGGESTION_THRESHOLD: f64 = 0.45;

fn link_tokens(name: &str) -> Vec<String> {
    static CAMEL_CASE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(\p{Ll}|\p{N})(\p{Lu})").expect("valid case boundary regex"));
    static ACRONYM: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(\p{Lu})(\p{Lu}\p{Ll})").expect("valid acronym boundary regex"));
    let name = ACRONYM.replace_all(name, "${1} ${2}");
    let name = CAMEL_CASE.replace_all(&name, "${1} ${2}");
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn normalize_link_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn name_similarity(left: &str, right: &str) -> f64 {
    let right: Vec<_> = right.chars().collect();
    let mut distances: Vec<_> = (0..=right.len()).collect();
    let mut left_len = 0;
    for (i, left_char) in left.chars().enumerate() {
        left_len = i + 1;
        let mut diagonal = distances[0];
        distances[0] = left_len;
        for (j, &right_char) in right.iter().enumerate() {
            let above = distances[j + 1];
            distances[j + 1] = (diagonal + usize::from(left_char != right_char))
                .min(above + 1)
                .min(distances[j] + 1);
            diagonal = above;
        }
    }
    let longest = left_len.max(right.len());
    if longest == 0 {
        return 0.0;
    }
    (longest - distances[right.len()]) as f64 / longest as f64
}

fn link_name_score(left: &[String], right: &[String]) -> f64 {
    let left_joined = left.concat();
    let right_joined = right.concat();
    let similarity = name_similarity(&left_joined, &right_joined);
    if similarity == 1.0 {
        return 1.0;
    }
    let left: std::collections::HashSet<_> = left.iter().collect();
    let right: std::collections::HashSet<_> = right.iter().collect();
    let total = left.union(&right).count();
    if total == 0 {
        return 0.0;
    }
    let overlap = left.intersection(&right).count() as f64 / total as f64;
    let score = overlap * 0.8 + similarity * 0.2;
    if similarity >= 0.8 {
        score.max(similarity * 0.92)
    } else {
        score
    }
}

fn named_character(name: &[String], characters: &[(u64, Vec<String>)]) -> Option<u64> {
    let contains = |tokens: &[String]| {
        !tokens.is_empty() && name.windows(tokens.len()).any(|window| window == tokens)
    };
    let mut best = None;
    let mut best_length = 0;
    for (id, tokens) in characters {
        let length = if contains(tokens) {
            tokens.len()
        } else if tokens.first().is_some_and(|first| {
            first.chars().count() >= 4
                && contains(std::slice::from_ref(first))
                && characters.iter().filter(|(_, other)| other.first() == Some(first)).count() == 1
        }) {
            1
        } else {
            continue;
        };
        if length > best_length {
            best = Some(*id);
            best_length = length;
        } else if length == best_length {
            best = None;
        }
    }
    best
}

fn auto_link_score(
    names: &[Vec<String>],
    character: Option<u64>,
    author: Option<&str>,
    candidate: &GbModSummary,
    characters: &[(u64, Vec<String>)],
) -> f64 {
    let title = link_tokens(&clean_import_name(&candidate.name));
    let title_words: Vec<_> = title.iter().filter(|token| *token != "mod").cloned().collect();
    let name_score = names
        .iter()
        .map(|name| link_name_score(name, &title_words))
        .fold(0.0_f64, f64::max);
    let candidate_character = candidate.category_id
        .filter(|id| characters.iter().any(|(character, _)| character == id))
        .or_else(|| candidate.category_name.as_deref().and_then(|name| {
            let tokens = link_tokens(name);
            characters.iter().find(|(_, character)| character == &tokens).map(|(id, _)| *id)
        }))
        .or_else(|| named_character(&title, characters));
    let character_score = match (character, candidate_character) {
        (Some(local), Some(remote)) if local == remote => 0.10,
        (Some(_), Some(_)) => -0.65,
        _ => 0.0,
    };
    let author_score = match (author, candidate.author.as_deref()) {
        (Some(local), Some(remote)) => {
            let local = normalize_link_name(local);
            if !local.is_empty() && local == normalize_link_name(remote) { 0.05 } else { 0.0 }
        }
        _ => 0.0,
    };
    (name_score * AUTO_LINK_THRESHOLD + character_score + author_score).clamp(0.0, 1.0)
}

#[tauri::command]
pub async fn auto_link(
    app: AppHandle,
    state: State<'_, AppState>,
    game: GameId,
    force: bool,
) -> Result<AutoLinkReport, String> {
    const CHECK_INTERVAL: i64 = 24 * 60 * 60;
    static AUTO_LINK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    let _guard = AUTO_LINK.lock().await;
    let Some(mods_dir) = games::mods_dir(&state, game) else {
        return Ok(AutoLinkReport::default());
    };
    let now = chrono::Utc::now().timestamp();
    let scan_dir = mods_dir.clone();
    let installed = tokio::task::spawn_blocking(move || scan_mods(&scan_dir))
        .await
        .map_err(err)?;
    let mut mods: Vec<_> = installed
        .into_iter()
        .filter(|m| m.gb_id.is_none())
        .map(|m| {
            let key = format!("autolink:{}:{}", game.as_str(), m.id);
            let checked = db::kv_get(&state.db(), &key).and_then(|value| value.parse::<i64>().ok());
            (m, key, checked)
        })
        .filter(|(_, _, checked)| {
            force || checked.is_none_or(|checked| now.saturating_sub(checked) >= CHECK_INTERVAL)
        })
        .collect();
    // Forced batches also start with folders that have gone longest without a check.
    mods.sort_by_key(|(_, _, checked)| *checked);
    let mut report = AutoLinkReport::default();
    if mods.is_empty() {
        return Ok(report);
    }
    let characters = gamebanana::characters(&state, game).await?;
    let character_names: Vec<_> = characters.iter()
        .map(|character| (character.category_id, link_tokens(&character.name)))
        .collect();
    let mut searched = false;
    for (m, key, _) in mods.into_iter().take(25) {
        let path = Path::new(&m.path);
        let folder_tokens = link_tokens(&strip_disabled(&m.folder));
        let character = m.character.as_deref()
            .filter(|name| !is_sentinel_character(name))
            .and_then(|name| named_character(&link_tokens(name), &character_names))
            .or_else(|| named_character(&folder_tokens, &character_names));
        let external = read_external_meta(path, "mod.json");
        let mut names = Vec::new();
        let mut matches = HashMap::new();
        for label in [external.name.as_deref(), Some(m.name.as_str()), Some(m.folder.as_str())]
            .into_iter().flatten() {
            let mut tokens = link_tokens(&clean_import_name(label));
            let query = tokens.join(" ");
            tokens.retain(|token| token != "mod");
            if tokens.is_empty() || names.contains(&tokens) {
                continue;
            }
            names.push(tokens);
            if searched {
                tokio::time::sleep(Duration::from_millis(350)).await;
            }
            for candidate in gamebanana::search(&state, game, &query).await? {
                matches.entry(candidate.id).or_insert(candidate);
            }
            searched = true;
        }
        let mut matches: Vec<_> = matches
            .into_values()
            .filter_map(|candidate| {
                let score = auto_link_score(
                    &names, character, m.author.as_deref(), &candidate, &character_names,
                );
                (score >= SUGGESTION_THRESHOLD).then_some((score, candidate))
            })
            .collect();
        matches.sort_by(|(left, a), (right, b)| {
            right.total_cmp(left).then_with(|| a.id.cmp(&b.id))
        });
        let confident = matches.first()
            .filter(|(score, _)| *score >= AUTO_LINK_THRESHOLD)
            .filter(|(score, _)| matches.get(1).is_none_or(|(next, _)| next < score))
            .map(|(_, candidate)| candidate);
        if let Some(candidate) = confident {
            let summary = gamebanana::fetch_detail(&state, candidate.id).await?.summary;
            if let Some(path) = find_mod_path(&mods_dir, &m.id) {
                if write_gamebanana_link(&path, &summary, &characters, true)? {
                    report.linked.push(AutoLinkedMod {
                        mod_id: m.id,
                        gb_id: summary.id,
                        name: summary.name,
                    });
                    emit_mods_changed(&app, game);
                }
            }
        } else {
            report.suggestions.push(AutoLinkSuggestion {
                mod_id: m.id,
                candidates: matches
                    .into_iter()
                    .take(3)
                    .map(|(score, candidate)| AutoLinkCandidate {
                        gb_id: candidate.id,
                        name: candidate.name,
                        author: candidate.author,
                        thumbnail_url: candidate.thumbnail,
                        category_name: candidate.category_name,
                        score,
                    })
                    .collect(),
            });
        }
        let checked = chrono::Utc::now().timestamp().to_string();
        db::kv_set(&state.db(), &key, &checked).map_err(err)?;
    }
    Ok(report)
}

#[tauri::command]
pub async fn install_local_archive(
    app: AppHandle,
    state: State<'_, AppState>,
    game: GameId,
    path: String,
) -> CmdResult<Vec<String>> {
    let mods_dir = games::require_mods_dir(&state, game)?;
    let temp_dir = state.temp_dir();
    let meta = ModMeta {
        installed_at: Some(chrono::Utc::now().timestamp()),
        ..Default::default()
    };
    let ids = tokio::task::spawn_blocking(move || {
        install::install_archive(Path::new(&path), &mods_dir, meta, &temp_dir)
    })
    .await
    .map_err(err)??;
    emit_mods_changed(&app, game);
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_mods_counts_files_of_one_mod_once() {
        let mods = tempfile::tempdir().unwrap();
        for (folder, gb_id) in [("Skin", Some(7)), ("DISABLED_Skin — Alt", Some(7)), ("Local", None), ("DISABLED_Other", None)] {
            let dir = mods.path().join(folder);
            std::fs::create_dir(&dir).unwrap();
            write_meta(&dir, &ModMeta { gb_id, ..Default::default() }).unwrap();
        }
        assert_eq!(count_mods(mods.path()), (3, 2));
    }

    #[test]
    fn strip_disabled_prefix() {
        for folder in ["DISABLED_Foo", "DISABLED Foo", "disabledFoo", "Foo"] {
            assert_eq!(strip_disabled(folder), "Foo");
        }
        // A folder starting with "_" keeps its id while disabled.
        assert_eq!(strip_disabled("DISABLED__Foo"), "_Foo");
    }

    #[test]
    fn scan_mods_handles_legacy_metadata_and_ignores_loose_files() {
        let dir = tempfile::tempdir().unwrap();
        let enabled = dir.path().join("Мод＆猫");
        let disabled = dir.path().join("DISABLED_Another");
        fs::create_dir_all(enabled.join("nested")).unwrap();
        fs::create_dir(&disabled).unwrap();
        fs::write(dir.path().join("RabbitFXFixer.exe"), b"loose").unwrap();
        let config = b"{\"character\":\"Ca\xFFt\",\"url\":\"https://gamebanana.com/mods/123456?ref=scan\",\"imagePath\":\"cover.webp\"}";
        fs::write(enabled.join("mod.json"), config).unwrap();
        fs::write(enabled.join("cover.webp"), b"cover").unwrap();
        fs::write(enabled.join("preview.PNG"), b"preview").unwrap();
        fs::write(enabled.join("nested/config.INI"), b"ini").unwrap();
        fs::write(enabled.join("nested/disabled_extra.ini"), b"disabled").unwrap();
        fs::write(disabled.join(".JASM_Cover.webp"), b"cover").unwrap();

        let mods = scan_mods(dir.path());
        assert_eq!(mods.len(), 2);
        assert!(mods[0].enabled);
        assert_eq!(mods[0].id, "Мод＆猫");
        assert_eq!(mods[0].character.as_deref(), Some("Ca\u{fffd}t"));
        assert_eq!(mods[0].gb_id, Some(123456));
        assert_eq!(mods[0].ini_count, 1);
        assert_eq!(mods[0].size_bytes, config.len() as u64 + 23);
        let preview = Path::new(mods[0].preview.as_deref().unwrap());
        assert!(preview.is_absolute());
        assert_eq!(preview, enabled.join("cover.webp"));
        assert!(!mods[1].enabled);
        assert_eq!(mods[1].id, "Another");
        assert_eq!(
            Path::new(mods[1].preview.as_deref().unwrap()),
            disabled.join(".JASM_Cover.webp")
        );
    }

    #[test]
    fn cleans_import_search_names() {
        assert_eq!(
            clean_import_name("Кошка_и_лиса [4K] v1.4 by X"),
            "Кошка и лиса"
        );
        assert_eq!(clean_import_name("猫_1.0"), "猫");
        assert_eq!(
            clean_import_name("disabled_Anby_Skin (Alt) 【4K】 - v2"),
            "Anby Skin"
        );
        assert_eq!(clean_import_name("Soldier_11_v1_2"), "Soldier 11");
        assert_eq!(clean_import_name("DISABLED_Soldier_11"), "Soldier 11");
    }

    #[test]
    fn compares_normalized_names_by_edit_distance() {
        assert_eq!(normalize_link_name("Кошка_и-ЛИСА"), "кошкаилиса");
        assert_eq!(name_similarity("anbyblue", "anbyblue"), 1.0);
        assert!(name_similarity("anbyblue", "anbybluu") >= 0.8);
        assert!(name_similarity("anbyblue", "anbyred") < 0.8);
        assert_eq!(
            name_similarity("кошка", "кошкаа"),
            name_similarity("кошкаа", "кошка")
        );
        assert_eq!(name_similarity("", ""), 0.0);
    }

    fn link_candidate(name: &str, category_id: Option<u64>) -> GbModSummary {
        GbModSummary {
            id: 1,
            name: name.into(),
            author: Some("Tester".into()),
            author_id: None,
            author_avatar: None,
            thumbnail: None,
            category_id,
            category_name: None,
            downloads: 0,
            likes: 0,
            views: 0,
            date_added: 0,
            date_modified: 0,
            nsfw: false,
            url: String::new(),
        }
    }

    #[test]
    fn drops_unrelated_character_and_ui_mod_suggestions() {
        let characters = [(1, link_tokens("Orphie & Magus")), (2, link_tokens("Belle"))];
        for (folder, remote, category) in [
            ("OrphiePurpleCottonCandyMod", "Belle Simple No Jacket", Some(2)),
            ("Icon Sticker (Character Menu)", "1.2 Icon Mod Fixer", None),
        ] {
            let folder_tokens = link_tokens(folder);
            let character = named_character(&folder_tokens, &characters);
            let mut title = link_tokens(&clean_import_name(folder));
            title.retain(|token| token != "mod");
            let score = auto_link_score(
                &[title], character, None, &link_candidate(remote, category), &characters,
            );
            assert!(score < SUGGESTION_THRESHOLD, "{folder} -> {remote}: {score}");
        }
    }

    #[test]
    fn ranks_matching_author_and_character_above_name_only_matches() {
        let characters = [(1, link_tokens("Orphie & Magus")), (2, link_tokens("Belle"))];
        let title = [link_tokens("OrphiePurpleCottonCandy")];
        let character = named_character(&title[0], &characters);
        assert_eq!(character, Some(1));
        let candidate = link_candidate("Orphie Purple Cotton Candy", Some(1));
        let title_only = auto_link_score(&title, None, None, &candidate, &characters);
        let with_category = auto_link_score(&title, character, None, &candidate, &characters);
        let with_author = auto_link_score(&title, character, Some("TESTER"), &candidate, &characters);
        assert!(title_only >= AUTO_LINK_THRESHOLD && with_author > with_category && with_category > title_only);
        assert!(with_author <= 1.0);
        let wrong_category = link_candidate(&candidate.name, Some(2));
        assert!(auto_link_score(&title, character, Some("Tester"), &wrong_category, &characters) < SUGGESTION_THRESHOLD);
    }

    #[test]
    fn updating_metadata_preserves_the_preferred_preview() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Foo");
        fs::create_dir(&path).unwrap();
        fs::write(
            path.join(META_FILE),
            r#"{"name":"Custom name","gbId":1,"imagePath":"preferred.webp"}"#,
        )
        .unwrap();
        fs::write(
            path.join("mod.json"),
            r#"{"url":"https://gamebanana.com/mods/2","imagePath":"legacy.webp"}"#,
        )
        .unwrap();
        fs::write(path.join("preferred.webp"), b"preview").unwrap();
        fs::write(path.join("legacy.webp"), b"preview").unwrap();

        let mut meta = read_meta(&path);
        meta.character = Some("猫".into());
        write_updated_meta(&path, &meta).unwrap();

        let installed = scan_mod(&path).unwrap();
        assert_eq!(installed.name, "Custom name");
        assert_eq!(installed.gb_id, Some(1));
        assert_eq!(installed.character.as_deref(), Some("猫"));
        assert_eq!(
            Path::new(installed.preview.as_deref().unwrap()),
            path.join("preferred.webp")
        );
    }

    #[test]
    fn syncs_only_the_active_profile_for_the_selected_game() {
        let dir = tempfile::tempdir().unwrap();
        let mods_dir = dir.path().join("Mods");
        fs::create_dir_all(mods_dir.join("DISABLED_猫")).unwrap();
        fs::create_dir(mods_dir.join("Foo")).unwrap();
        let db = crate::db::open(&dir.path().join("profiles.db")).unwrap();
        db.execute_batch(
            "INSERT INTO profiles VALUES
             ('current', 'zzz', 'Current', '[]', 1, 0),
             ('inactive', 'zzz', 'Inactive', '[]', 0, 0),
             ('other', 'hsr', 'Other game', '[]', 1, 0);",
        )
        .unwrap();

        set_enabled_on_disk(&mods_dir, "猫", true).unwrap();
        profiles::save_active_enabled_mods(&db, GameId::Zzz, &mods_dir).unwrap();

        for (id, expected) in [
            ("current", r#"["Foo","猫"]"#),
            ("inactive", "[]"),
            ("other", "[]"),
        ] {
            let enabled: String = db
                .query_row(
                    "SELECT enabled_mods FROM profiles WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(enabled, expected);
        }
    }
}

#[cfg(test)]
mod character_sentinel_tests {
    use super::*;

    #[test]
    fn sentinels_never_become_character_names() {
        assert_eq!(normalize_character(Some("__none".into())), None);
        assert_eq!(normalize_character(Some("  ".into())), None);
        assert_eq!(normalize_character(Some("__other".into())).as_deref(), Some(OTHER_CHARACTER));
        assert_eq!(normalize_character(Some(" Ellen ".into())).as_deref(), Some("Ellen"));
        assert!(is_sentinel_character("__other") && is_sentinel_character(OTHER_CHARACTER));
    }
}

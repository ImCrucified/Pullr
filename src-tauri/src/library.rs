//! Installed mods: scanning XXMI Mods folders, enable/disable, metadata, import.
//!
//! SHARED HELPERS (used by install.rs / conflicts.rs / profiles.rs) — keep signatures stable:
//!   strip_disabled, is_disabled_name, read_meta, write_meta, scan_mods, count_mods,
//!   find_mod_path, set_enabled_on_disk, emit_mods_changed, start_watcher

use crate::models::{err, CmdResult, GameId, ImportCandidate, InstalledMod, ModMeta};
use crate::state::AppState;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, State};

pub const META_FILE: &str = ".gachamods.json";

/// XXMI ignores any file/folder whose name starts with "DISABLED" (case-insensitive).
pub fn is_disabled_name(name: &str) -> bool {
    name.to_ascii_uppercase().starts_with("DISABLED")
}

/// "DISABLED_Foo" / "DISABLED Foo" / "DISABLEDFoo" -> "Foo"
pub fn strip_disabled(name: &str) -> String {
    if !is_disabled_name(name) {
        return name.to_string();
    }
    let rest = &name[8..];
    rest.trim_start_matches(|c| c == '_' || c == ' ' || c == '-').to_string()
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

/// (total mods, enabled mods) — top-level folders only.
pub fn count_mods(dir: &Path) -> (usize, usize) {
    let mut total = 0;
    let mut enabled = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                total += 1;
                if !is_disabled_name(&e.file_name().to_string_lossy()) {
                    enabled += 1;
                }
            }
        }
    }
    (total, enabled)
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

use crate::{gamebanana, games, install, profiles};
use notify::{EventKind, RecursiveMode, Watcher};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};
use tauri::Manager;
use walkdir::WalkDir;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExternalMeta {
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

fn write_updated_meta(mod_path: &Path, meta: &ModMeta) -> CmdResult<()> {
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
    } else if extension_is(path, &["png", "jpg", "jpeg"]) {
        Some(1)
    } else {
        None
    }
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
        character: meta.character.or(external.character),
        gb_id: meta
            .gb_id
            .or_else(|| external.url.as_deref().and_then(gamebanana_id)),
        gb_file_id: meta.gb_file_id,
        author: meta.author,
        installed_at: meta.installed_at,
        gb_date_modified: meta.gb_date_modified,
        preview,
        thumbnail_url: meta.thumbnail_url,
        has_update: false,
        ini_count,
        size_bytes,
    })
}

pub(crate) fn mod_paths(
    mods_dir: &Path,
) -> std::io::Result<impl Iterator<Item = std::io::Result<PathBuf>>> {
    Ok(fs::read_dir(mods_dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .filter(|entry| entry.as_ref().map_or(true, |path| path.is_dir())))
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
pub fn start_watcher(app: AppHandle) {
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
                None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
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

#[tauri::command]
pub fn list_mods(state: State<'_, AppState>, game: GameId) -> CmdResult<Vec<InstalledMod>> {
    let mods_dir = games::require_mods_dir(&state, game)?;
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
        m.has_update = remote_dates
            .get(&m.id)
            .zip(m.gb_date_modified)
            .is_some_and(|(&remote, installed)| remote > installed);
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

#[tauri::command]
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
    meta.character = character;
    write_updated_meta(&path, &meta)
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
        Regex::new(r"(?i)(?:^|[\s-])v?\d+(?:\.\d+)+(?:[a-z])?\s*$").expect("valid version regex")
    });

    let name = name.replace('_', " ");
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
    let mods_dir = games::require_mods_dir(&state, game)?;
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
    let category = match (summary.category_id, summary.category_name) {
        (Some(category_id), Some(category_name)) => Some((category_id, category_name)),
        _ => None,
    };
    let mut detected_character = None;
    if let Some((category_id, category_name)) = category {
        let path = require_mod_path(&mods_dir, &mod_id)?;
        if read_meta(&path).character.is_none()
            && read_external_meta(&path, "mod.json").character.is_none()
        {
            match gamebanana::characters(&state, game).await {
                Ok(characters) if characters.iter().any(|c| c.category_id == category_id) => {
                    detected_character = Some(category_name);
                }
                Ok(_) => {}
                Err(error) => log::warn!("Не удалось проверить категорию GameBanana: {error}"),
            }
        }
    }

    let path = require_mod_path(&mods_dir, &mod_id)?;
    let mut meta = read_meta(&path);
    if meta.gb_id != Some(gb_id) {
        meta.gb_file_id = None;
    }
    meta.gb_id = Some(gb_id);
    meta.name = meta.name.or(Some(summary.name));
    meta.author = summary.author;
    meta.thumbnail_url = summary.thumbnail;
    meta.gb_date_modified = Some(summary.date_modified);
    meta.character = meta
        .character
        .or_else(|| read_external_meta(&path, "mod.json").character)
        .or(detected_character);
    write_updated_meta(&path, &meta)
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
    fn strip_disabled_prefix() {
        for folder in ["DISABLED_Foo", "DISABLED Foo", "disabledFoo", "Foo"] {
            assert_eq!(strip_disabled(folder), "Foo");
        }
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

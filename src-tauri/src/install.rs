//! Download queue, archive extraction, installation and updates.
use crate::gamebanana;
use crate::games::require_mods_dir;
use crate::library::{
    emit_mods_changed, find_mod_path, is_disabled_name, is_staging, read_meta, scan_mods,
    strip_disabled, write_meta, write_updated_meta, META_FILE, STAGING_PREFIX,
};
use crate::models::{
    err, CmdResult, DownloadStatus, DownloadTask, GameId, GbFile, GbModDetail, ModMeta, UpdateInfo,
};
use crate::state::AppState;
use futures_util::{stream, StreamExt};
use once_cell::sync::Lazy;
use reqwest::Url;
use rusqlite::params;
use serde::Serialize;
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;
use uuid::Uuid;

static DOWNLOAD_SLOTS: Lazy<Semaphore> = Lazy::new(|| Semaphore::new(2));
static DOWNLOAD_ORDER: Lazy<Mutex<VecDeque<String>>> = Lazy::new(|| Mutex::new(VecDeque::new()));
static INSTALL_LOCK: Mutex<()> = Mutex::new(());

fn invalid_windows_char(c: char) -> bool {
    c.is_control() || "<>:\"/\\|?*".contains(c)
}

fn reserved_windows_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

fn archive_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.components().all(|component| match component {
            Component::Normal(name) => name.to_str().is_some_and(|name| {
                !name.ends_with([' ', '.'])
                    && !reserved_windows_name(name)
                    && !name.chars().any(invalid_windows_char)
            }),
            _ => false,
        })
}

fn extract_zip(file: File, output: &Path) -> CmdResult<()> {
    let mut zip = zip::ZipArchive::new(file).map_err(err)?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(err)?;
        let Some(path) = entry.enclosed_name().filter(|path| archive_path(path)) else {
            continue;
        };
        if entry.is_symlink() {
            continue;
        }
        let path = output.join(path);
        if entry.is_dir() {
            fs::create_dir_all(path).map_err(err)?;
        } else {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(err)?;
            }
            io::copy(&mut entry, &mut File::create(path).map_err(err)?).map_err(err)?;
        }
    }
    Ok(())
}

fn extract_rar(archive: &Path, output: &Path) -> CmdResult<()> {
    let mut rar = unrar::Archive::new(archive)
        .open_for_processing()
        .map_err(err)?;
    while let Some(entry) = rar.read_header().map_err(err)? {
        let header = entry.entry();
        if !archive_path(&header.filename) {
            rar = entry.skip().map_err(err)?;
            continue;
        }
        let path = output.join(&header.filename);
        if header.is_directory() {
            fs::create_dir_all(path).map_err(err)?;
            rar = entry.skip().map_err(err)?;
        } else {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(err)?;
            }
            // Read file contents so unrar cannot create filesystem links from archive entries.
            let (contents, next) = entry.read().map_err(err)?;
            File::create(path)
                .and_then(|mut file| file.write_all(&contents))
                .map_err(err)?;
            rar = next;
        }
    }
    Ok(())
}

fn extract_archive(archive: &Path, output: &Path) -> CmdResult<()> {
    let mut file = File::open(archive).map_err(err)?;
    let mut magic = Vec::new();
    (&mut file).take(6).read_to_end(&mut magic).map_err(err)?;
    if magic.starts_with(b"PK\x03\x04") || magic.starts_with(b"PK\x05\x06") {
        return extract_zip(file, output).map_err(|e| format!("Не удалось распаковать ZIP: {e}"));
    }
    if magic.starts_with(b"7z\xBC\xAF\x27\x1C") {
        return sevenz_rust::decompress_file_with_extract_fn(
            archive,
            output,
            |entry, reader, dest| {
                if entry.is_anti_item || !archive_path(Path::new(entry.name())) {
                    // In a solid archive the next file shares the same decoder.
                    io::copy(reader, &mut io::sink()).map_err(sevenz_rust::Error::io)?;
                    return Ok(true);
                }
                sevenz_rust::default_entry_extract_fn(entry, reader, dest)
            },
        )
        .map_err(|e| format!("Не удалось распаковать 7z: {e}"));
    }
    if magic.starts_with(b"Rar!") {
        return extract_rar(archive, output)
            .map_err(|e| format!("Не удалось распаковать RAR: {e}"));
    }
    Err("Неподдерживаемый формат архива. Поддерживаются ZIP, 7z и RAR".into())
}

fn mod_roots(directory: &Path, roots: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut subdirs = Vec::new();
    let mut has_ini = false;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            subdirs.push(path);
        } else if kind.is_file()
            && !is_disabled_name(&entry.file_name().to_string_lossy())
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ini"))
        {
            has_ini = true;
        }
    }
    if has_ini {
        roots.push(directory.to_owned());
    } else {
        subdirs.sort();
        for path in subdirs {
            mod_roots(&path, roots)?;
        }
    }
    Ok(())
}

fn sanitize_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if invalid_windows_char(c) { '_' } else { c })
        .collect();
    let name = name.trim().trim_end_matches(['.', ' ']);
    if name.is_empty() || strip_disabled(name).is_empty() {
        "Мод".into()
    } else if reserved_windows_name(name) {
        format!("_{name}")
    } else {
        name.into()
    }
}

fn copy_directory(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_directory(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn move_directory(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_directory(from, to)?;
    fs::remove_dir_all(from)
}

fn destination(
    mods_dir: &Path,
    name: &str,
    meta: &ModMeta,
    filename: &str,
    assigned: &[String],
) -> CmdResult<(PathBuf, bool)> {
    let file_stem = Path::new(filename)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let variant = sanitize_name(&format!(
        "{} — {file_stem}",
        meta.name.as_deref().unwrap_or(name)
    ));
    let mut different_file = false;
    let mut update = None;
    if let Some(gb_id) = meta.gb_id {
        let folded_name = strip_disabled(name).to_lowercase();
        let folded_variant = strip_disabled(&variant).to_lowercase();
        for entry in fs::read_dir(mods_dir).map_err(err)? {
            let entry = entry.map_err(err)?;
            if !entry.file_type().map_err(err)?.is_dir() {
                continue;
            }
            let installed = read_meta(&entry.path());
            if installed.gb_id != Some(gb_id) {
                continue;
            }
            let exact_file = installed.gb_file_id == meta.gb_file_id;
            if !exact_file && installed.gb_file_id.is_some() {
                different_file = true;
                continue;
            }
            let id = strip_disabled(&entry.file_name().to_string_lossy());
            if assigned.contains(&id) {
                continue;
            }
            let folded_id = id.to_lowercase();
            let index = [folded_name.as_str(), folded_variant.as_str()]
                .into_iter()
                .filter_map(|base| folder_index(&folded_id, base))
                .min();
            if let Some(index) = index {
                let rank = (!exact_file, index);
                if update
                    .as_ref()
                    .is_none_or(|(previous, _)| rank < *previous)
                {
                    update = Some((rank, entry.path()));
                }
            }
        }
    }
    if let Some((_, path)) = update {
        return Ok((path, true));
    }

    let name = if different_file { &variant } else { name };
    let stable_name = strip_disabled(name);
    let folded_name = stable_name.to_lowercase();
    let mut occupied = std::collections::HashSet::new();
    for entry in fs::read_dir(mods_dir).map_err(err)? {
        let entry = entry.map_err(err)?;
        let id = strip_disabled(&entry.file_name().to_string_lossy());
        if let Some(index) = folder_index(&id.to_lowercase(), &folded_name) {
            occupied.insert(index);
        }
    }
    let mut index = 1;
    loop {
        if !occupied.contains(&index) {
            let folder = if index == 1 {
                name.to_owned()
            } else {
                format!("{name} ({index})")
            };
            let path = mods_dir.join(folder);
            // Windows resolves case variants beyond ASCII in filesystem lookups.
            if !path.try_exists().map_err(err)?
                && !mods_dir
                    .join(format!(
                        "DISABLED_{stable_name}{}",
                        if index == 1 {
                            String::new()
                        } else {
                            format!(" ({index})")
                        }
                    ))
                    .try_exists()
                    .map_err(err)?
            {
                return Ok((path, false));
            }
        }
        index += 1;
    }
}

fn folder_index(folder: &str, name: &str) -> Option<u32> {
    if folder == name {
        return Some(1);
    }
    let (base, suffix) = folder.rsplit_once(" (")?;
    if base != name {
        return None;
    }
    suffix
        .strip_suffix(')')?
        .parse::<u32>()
        .ok()
        .filter(|&n| n >= 2)
}

/// Extract an archive, install its outermost mod roots and return their stable IDs.
pub fn install_archive(
    archive: &Path,
    mods_dir: &Path,
    meta: ModMeta,
    temp: &Path,
) -> CmdResult<Vec<String>> {
    let filename = archive.file_name().unwrap_or_default().to_string_lossy();
    install_named_archive(archive, mods_dir, meta, temp, &filename, None)
}

/// `replace`: folder of an installed mod that the (first) mod root of the archive replaces,
/// keeping its name and enabled state. Used by updates.
fn install_named_archive(
    archive: &Path,
    mods_dir: &Path,
    meta: ModMeta,
    temp: &Path,
    filename: &str,
    replace: Option<&Path>,
) -> CmdResult<Vec<String>> {
    fs::create_dir_all(temp).map_err(err)?;
    let extracted = tempfile::tempdir_in(temp).map_err(err)?;
    extract_archive(archive, extracted.path())?;
    let mut roots = Vec::new();
    mod_roots(extracted.path(), &mut roots).map_err(err)?;
    if roots.is_empty() {
        return Err("В архиве не найдены папки модов с активными файлами .ini".into());
    }

    let names: Vec<_> = roots
        .iter()
        .map(|root| {
            let name = if root == extracted.path() {
                meta.name.as_deref().unwrap_or("Мод").to_owned()
            } else {
                root.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            };
            sanitize_name(&name)
        })
        .collect();
    fs::create_dir_all(mods_dir).map_err(err)?;
    let _guard = INSTALL_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    remove_stale_staging(mods_dir);
    let staging = tempfile::Builder::new()
        .prefix(STAGING_PREFIX)
        .rand_bytes(6)
        .tempdir_in(mods_dir)
        .map_err(err)?;
    for (index, root) in roots.iter().enumerate() {
        let source = staging.path().join(index.to_string());
        move_directory(root, &source)
            .map_err(|e| format!("Не удалось подготовить папку мода: {e}"))?;
        let metadata = source.join(META_FILE);
        if metadata.is_dir() {
            fs::remove_dir_all(&metadata).map_err(err)?;
        }
        write_meta(&source, &meta)
            .map_err(|e| format!("Не удалось записать метаданные мода: {e}"))?;
    }

    let mut targets = update_targets(mods_dir, replace, &names);
    let mut ids = Vec::new();
    for (index, name) in names.into_iter().enumerate() {
        let source = staging.path().join(index.to_string());
        let (target, replacing) = match targets[index].take() {
            Some(path) if path.is_dir() => (path, true),
            Some(path) => return Err(format!("Папка обновляемого мода пропала: {}", path.display())),
            None => destination(mods_dir, &name, &meta, filename, &ids)?,
        };
        let backup = staging.path().join(format!("previous-{index}"));
        if replacing {
            fs::rename(&target, &backup)
                .map_err(|e| format!("Не удалось переместить старую версию мода: {e}"))?;
        }
        let install = fs::rename(&source, &target).map_err(err).and_then(|()| {
            if replacing {
                trash::delete(&backup).map_err(err)?;
            }
            Ok(())
        });
        if let Err(error) = install {
            if replacing {
                let restored = if source.exists() {
                    Ok(())
                } else {
                    fs::rename(&target, &source)
                }
                .and_then(|()| fs::rename(&backup, &target));
                if let Err(restore_error) = restored {
                    let recovery = staging.keep();
                    return Err(format!("Не удалось установить и восстановить мод: {error}; {restore_error}. Резервная папка: {}", recovery.display()));
                }
            }
            return Err(format!("Не удалось установить мод: {error}"));
        }
        ids.push(strip_disabled(
            &target.file_name().unwrap_or_default().to_string_lossy(),
        ));
    }
    Ok(ids)
}

/// Working folders of installs that were killed midway (the lock is held, so none is in use).
/// A recovery copy with the previous version inside is not one of them: it stays.
fn remove_stale_staging(mods_dir: &Path) {
    let Ok(entries) = fs::read_dir(mods_dir) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() && is_staging(&path) {
            if let Err(error) = trash::delete(&path) {
                log::warn!("Не удалось убрать временную папку {}: {error}", path.display());
            }
        }
    }
}

/// Folders an update replaces, one slot per mod root of the new archive (`None`: a new folder).
/// One GameBanana file can hold several mod folders; updating one of them updates the others
/// installed from the same file too, matched by folder name, instead of installing them again next
/// to the old ones. The folder the update was started from takes the first root left unmatched.
fn update_targets(mods_dir: &Path, replace: Option<&Path>, names: &[String]) -> Vec<Option<PathBuf>> {
    let mut targets = vec![None; names.len()];
    let Some(replace) = replace else {
        return targets;
    };
    let folder_name = |path: &Path| strip_disabled(&path.file_name().unwrap_or_default().to_string_lossy()).to_lowercase();
    let previous = read_meta(replace);
    let siblings: Vec<PathBuf> = match (previous.gb_id, previous.gb_file_id) {
        (Some(gb_id), Some(file_id)) if names.len() > 1 => fs::read_dir(mods_dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir() && path != replace)
            .filter(|path| {
                let meta = read_meta(path);
                meta.gb_id == Some(gb_id) && meta.gb_file_id == Some(file_id)
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut used = vec![false; siblings.len()];
    let mut replace_used = false;
    for (slot, name) in targets.iter_mut().zip(names) {
        let name = name.to_lowercase();
        if !replace_used && folder_name(replace) == name {
            replace_used = true;
            *slot = Some(replace.to_path_buf());
        } else if let Some(index) = (0..siblings.len()).find(|&i| !used[i] && folder_name(&siblings[i]) == name) {
            used[index] = true;
            *slot = Some(siblings[index].clone());
        }
    }
    if !replace_used {
        if let Some(slot) = targets.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(replace.to_path_buf());
        }
    }
    targets
}

fn update_task(app: &AppHandle, id: &str, update: impl FnOnce(&mut DownloadTask)) {
    let state = app.state::<AppState>();
    let task = {
        let mut tasks = state.downloads.lock().unwrap_or_else(|e| e.into_inner());
        tasks.get_mut(id).map(|task| {
            update(task);
            task.clone()
        })
    };
    if let Some(task) = task {
        let _ = app.emit("download-progress", task);
    }
}

fn queue_install(
    app: &AppHandle,
    state: &AppState,
    game: GameId,
    gb_id: u64,
    file_id: u64,
    replace_mod_id: Option<String>,
) -> String {
    // The same file (or the same update) already in the queue: a double click or a repeated
    // link must not install two copies side by side.
    {
        let tasks = state.downloads.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(task) = tasks.values().find(|task| {
            task.game == game
                && task.gb_id == gb_id
                && !matches!(task.status, DownloadStatus::Done | DownloadStatus::Error)
                && if replace_mod_id.is_some() {
                    task.replace_mod_id == replace_mod_id
                } else {
                    task.replace_mod_id.is_none() && file_id != 0 && task.file_id == file_id
                }
        }) {
            return task.id.clone();
        }
    }
    let id = Uuid::new_v4().to_string();
    let task = DownloadTask {
        id: id.clone(),
        game,
        gb_id,
        file_id,
        name: format!("Мод #{gb_id}"),
        thumbnail: None,
        status: DownloadStatus::Queued,
        progress: 0.0,
        bytes_done: 0,
        bytes_total: 0,
        error: None,
        installed_mod_ids: Vec::new(),
        replace_mod_id: replace_mod_id.clone(),
    };
    {
        let mut order = DOWNLOAD_ORDER.lock().unwrap_or_else(|e| e.into_inner());
        state
            .downloads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.clone(), task.clone());
        order.push_front(id.clone());
    }
    let _ = app.emit("download-progress", &task);
    let app = app.clone();
    let task_id = id.clone();
    tauri::async_runtime::spawn(async move {
        match run_install(&app, &task_id, game, gb_id, file_id, replace_mod_id).await {
            Ok(ids) => {
                update_task(&app, &task_id, |task| {
                    task.status = DownloadStatus::Done;
                    task.progress = 1.0;
                    task.installed_mod_ids = ids;
                });
                // New mods are enabled: keep the active profile in step with the folder.
                let state = app.state::<AppState>();
                if let Some(mods_dir) = crate::games::mods_dir(&state, game) {
                    if let Err(error) =
                        crate::profiles::save_active_enabled_mods(&state.db(), game, &mods_dir)
                    {
                        log::warn!("Не удалось обновить активный профиль: {error}");
                    }
                }
                emit_mods_changed(&app, game);
            }
            Err(error) => update_task(&app, &task_id, |task| {
                task.status = DownloadStatus::Error;
                task.error = Some(error);
            }),
        }
    });
    id
}

async fn run_install(
    app: &AppHandle,
    id: &str,
    game: GameId,
    gb_id: u64,
    file_id: u64,
    replace_mod_id: Option<String>,
) -> CmdResult<Vec<String>> {
    let state = app.state::<AppState>();
    let mods_dir = require_mods_dir(&state, game)?;
    let permit = DOWNLOAD_SLOTS.acquire().await.map_err(err)?;
    let detail = gamebanana::fetch_detail(&state, gb_id).await?;
    let replace = match &replace_mod_id {
        Some(mod_id) => {
            let path = find_mod_path(&mods_dir, mod_id)
                .ok_or_else(|| format!("Мод «{mod_id}» не найден"))?;
            let previous = read_meta(&path);
            Some((path, previous))
        }
        None => None,
    };
    let file = if file_id != 0 {
        detail.files.iter().find(|file| file.id == file_id)
    } else {
        let previous = replace.as_ref().map(|(_, meta)| meta);
        update_file(
            &detail,
            previous.and_then(|meta| meta.gb_file_id),
            previous.and_then(|meta| meta.gb_file_name.as_deref()),
        )
    }
    .ok_or_else(|| format!("Файл для мода #{gb_id} не найден"))?;

    let extension = Path::new(&file.filename)
        .extension()
        .and_then(|ext| ext.to_str())
        .filter(|ext| {
            !ext.is_empty()
                && ext.len() <= 10
                && ext.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .unwrap_or("archive");
    let temp = state.temp_dir();
    let archive_path = temp.join(format!("{id}.{extension}"));
    let archive = tempfile::NamedTempFile::from_parts(
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&archive_path)
            .map_err(err)?,
        tempfile::TempPath::try_from_path(archive_path).map_err(err)?,
    )
    .into_temp_path();
    let response = state
        .http
        .get(&file.download_url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Не удалось скачать архив: {e}"))?;
    let total = response.content_length().unwrap_or(file.size);
    update_task(app, id, |task| {
        task.status = DownloadStatus::Downloading;
        task.file_id = file.id;
        task.name = detail.summary.name.clone();
        task.thumbnail = detail.summary.thumbnail.clone();
        task.bytes_total = total;
    });

    let mut stream = response.bytes_stream();
    let mut output = tokio::fs::OpenOptions::new()
        .write(true)
        .open(&archive)
        .await
        .map_err(err)?;
    let mut done = 0u64;
    let mut last_update = Instant::now();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Загрузка архива прервана: {e}"))?;
        output.write_all(&chunk).await.map_err(err)?;
        done += chunk.len() as u64;
        if last_update.elapsed() >= Duration::from_millis(150) {
            update_task(app, id, |task| {
                task.bytes_done = done;
                if total > 0 {
                    task.progress = (done as f32 / total as f32).min(1.0);
                }
            });
            last_update = Instant::now();
        }
    }
    output.flush().await.map_err(err)?;
    drop(output);
    drop(permit);
    update_task(app, id, |task| {
        task.bytes_done = done;
        task.bytes_total = done;
        task.progress = 1.0;
        task.status = DownloadStatus::Extracting;
    });

    let (file_id, filename) = (file.id, file.filename.clone());
    let summary = detail.summary;
    let (replace_path, previous) = replace.unzip();
    let meta = ModMeta {
        gb_id: Some(gb_id),
        gb_file_id: Some(file_id),
        gb_file_name: Some(filename.clone()),
        name: Some(summary.name),
        author: summary.author,
        author_id: summary.author_id,
        // An update keeps the character the user picked.
        character: previous
            .and_then(|meta| meta.character)
            .or(summary.category_name),
        installed_at: Some(chrono::Utc::now().timestamp()),
        gb_date_modified: Some(summary.date_modified),
        thumbnail_url: summary.thumbnail,
    };
    tauri::async_runtime::spawn_blocking(move || {
        install_named_archive(&archive, &mods_dir, meta, &temp, &filename, replace_path.as_deref())
    })
    .await
    .map_err(err)?
}

/// File name without the extension, GameBanana's random `_1a2b3` suffix, digits and
/// separators: "Skin_v1.2_0f65f.zip" and "Skin_v1.3_9c0de.zip" are one file family.
fn file_family(filename: &str) -> Option<String> {
    let stem = Path::new(filename)
        .file_stem()?
        .to_string_lossy()
        .to_lowercase();
    let stem = match stem.rsplit_once('_') {
        Some((base, suffix))
            if !base.is_empty()
                && suffix.len() == 5
                && suffix.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
        {
            base.to_owned()
        }
        _ => stem,
    };
    let family: String = stem.chars().filter(|c| c.is_alphabetic()).collect();
    (!family.is_empty()).then_some(family)
}

/// The file an update installs: the newest file of the same family as the installed one,
/// the installed file itself when it is still there, otherwise the newest file.
fn update_file<'a>(
    detail: &'a GbModDetail,
    installed_id: Option<u64>,
    installed_name: Option<&str>,
) -> Option<&'a GbFile> {
    fn newest<'a>(files: impl Iterator<Item = &'a GbFile>) -> Option<&'a GbFile> {
        files.max_by_key(|file| (file.date_added, file.id))
    }
    let files = &detail.files;
    if files.len() <= 1 {
        return files.first();
    }
    let installed = installed_id.and_then(|id| files.iter().find(|file| file.id == id));
    let family = installed_name
        .or(installed.map(|file| file.filename.as_str()))
        .and_then(file_family);
    family
        .and_then(|family| {
            newest(
                files
                    .iter()
                    .filter(|file| file_family(&file.filename).as_deref() == Some(family.as_str())),
            )
        })
        .or(installed)
        .or_else(|| newest(files.iter()))
}

#[tauri::command]
pub async fn install_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    game: GameId,
    gb_id: u64,
    file_id: u64,
) -> CmdResult<String> {
    Ok(queue_install(&app, &state, game, gb_id, file_id, None))
}

fn parse_id(text: &str) -> Option<u64> {
    if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) {
        text.parse().ok().filter(|&id| id != 0)
    } else {
        None
    }
}

fn gamebanana_mod_id(input: &str) -> Option<u64> {
    let url = Url::parse(input.trim()).ok()?;
    if url.scheme() != "https" || url.host_str()? != "gamebanana.com" {
        return None;
    }
    match url
        .path()
        .trim_end_matches('/')
        .split('/')
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["", "mods", id] | ["", "mods", "download", id] => parse_id(id),
        _ => None,
    }
}

#[tauri::command]
pub async fn install_from_url(
    _app: AppHandle,
    _state: State<'_, AppState>,
    _game: GameId,
    url: String,
) -> CmdResult<u64> {
    gamebanana_mod_id(&url).ok_or_else(|| "Не удалось распознать ссылку на мод GameBanana".into())
}

#[tauri::command]
pub fn list_downloads(state: State<'_, AppState>) -> Vec<DownloadTask> {
    let order = DOWNLOAD_ORDER.lock().unwrap_or_else(|e| e.into_inner());
    let tasks = state.downloads.lock().unwrap_or_else(|e| e.into_inner());
    order
        .iter()
        .filter_map(|id| tasks.get(id).cloned())
        .collect()
}

#[tauri::command]
pub fn clear_downloads(state: State<'_, AppState>) {
    let mut order = DOWNLOAD_ORDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut tasks = state.downloads.lock().unwrap_or_else(|e| e.into_inner());
    tasks.retain(|_, task| !matches!(task.status, DownloadStatus::Done | DownloadStatus::Error));
    order.retain(|id| tasks.contains_key(id));
}

/// Upload date of the file an update would install (see [`update_file`]). Editing the
/// description or the gallery changes `date_modified` too, but only a new file is a new version,
/// and a new upload of *another* file of the mod (a variant, an add-on) is not this file's update.
fn latest_upload(detail: &GbModDetail, installed_id: Option<u64>, installed_name: Option<&str>) -> i64 {
    update_file(detail, installed_id, installed_name)
        .map_or(detail.summary.date_modified, |file| file.date_added)
}

/// Grace period between the stored install date and an upload, in seconds.
pub const UPDATE_GRACE_SECS: i64 = 60;

pub fn is_newer(remote: i64, installed: Option<i64>) -> bool {
    installed.is_some_and(|installed| remote > installed.saturating_add(UPDATE_GRACE_SECS))
}

#[tauri::command]
pub async fn check_updates(state: State<'_, AppState>, game: GameId) -> CmdResult<Vec<UpdateInfo>> {
    // A missing mods folder just means nothing is installed yet.
    let Some(mods_dir) = crate::games::mods_dir(&state, game) else {
        return Ok(Vec::new());
    };
    let installed = tauri::async_runtime::spawn_blocking(move || scan_mods(&mods_dir))
        .await
        .map_err(err)?;
    let linked: Vec<_> = installed
        .into_iter()
        .filter_map(|installed| installed.gb_id.map(|gb_id| (installed, gb_id)))
        .collect();
    let mut gb_ids: Vec<u64> = linked.iter().map(|(_, gb_id)| *gb_id).collect();
    gb_ids.sort_unstable();
    gb_ids.dedup();

    // Several files of one mod share a page: fetch each page once, a few at a time.
    let state_ref: &AppState = &state;
    let details: std::collections::HashMap<u64, CmdResult<GbModDetail>> = stream::iter(gb_ids)
        .map(|gb_id| async move { (gb_id, gamebanana::fetch_detail(state_ref, gb_id).await) })
        .buffer_unordered(4)
        .collect()
        .await;
    let failed: Vec<_> = details
        .iter()
        .filter_map(|(gb_id, detail)| detail.as_ref().err().map(|e| format!("#{gb_id}: {e}")))
        .collect();
    if !failed.is_empty() {
        log::warn!("Не удалось проверить обновления: {}", failed.join("; "));
        if failed.len() == details.len() {
            return Err(format!("Не удалось проверить обновления. {}", failed[0]));
        }
    }

    let mut updates = Vec::new();
    let now = chrono::Utc::now().timestamp();
    for (installed, gb_id) in linked {
        let Some(Ok(detail)) = details.get(&gb_id) else {
            continue; // deleted / hidden on GameBanana or offline: keep the previous state
        };
        let remote_date = latest_upload(detail, installed.gb_file_id, installed.gb_file_name.as_deref());
        state.db().execute(
            "INSERT INTO update_state (game, mod_id, gb_id, remote_date, checked_at)
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(game, mod_id) DO UPDATE SET
             gb_id=excluded.gb_id, remote_date=excluded.remote_date, checked_at=excluded.checked_at",
            params![game.as_str(), installed.id, gb_id, remote_date, now],
        ).map_err(err)?;
        // Older installs did not store the author's id: fill it in for the author page.
        if installed.author_id.is_none() {
            if let Some(author_id) = detail.summary.author_id {
                let path = Path::new(&installed.path);
                let mut meta = read_meta(path);
                if meta.gb_id == Some(gb_id) {
                    meta.author_id = Some(author_id);
                    if let Err(error) = write_updated_meta(path, &meta) {
                        log::debug!("Не удалось сохранить автора мода {}: {error}", installed.id);
                    }
                }
            }
        }
        let installed_date = installed.gb_date_modified.or(installed.installed_at);
        if is_newer(remote_date, installed_date) {
            updates.push(UpdateInfo {
                mod_id: installed.id,
                gb_id,
                installed_date,
                remote_date,
            });
        }
    }
    Ok(updates)
}

#[tauri::command]
pub async fn update_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    game: GameId,
    mod_id: String,
) -> CmdResult<String> {
    let dir = require_mods_dir(&state, game)?;
    let path = find_mod_path(&dir, &mod_id).ok_or_else(|| format!("Мод «{mod_id}» не найден"))?;
    let gb_id = read_meta(&path).gb_id.ok_or("Мод не связан с GameBanana")?;
    Ok(queue_install(&app, &state, game, gb_id, 0, Some(mod_id)))
}

fn deep_link_ids(input: &str) -> Option<(u64, Option<u64>)> {
    let link = input.trim().strip_prefix("pullr:")?;
    if let Some(link) = link.strip_prefix("//") {
        let path = link.split(['?', '#']).next()?.trim_end_matches('/');
        return match path.split('/').collect::<Vec<_>>().as_slice() {
            ["install", kind, gb_id, file_id] if kind.eq_ignore_ascii_case("mod") => {
                Some((parse_id(gb_id)?, Some(parse_id(file_id)?)))
            }
            ["mod", gb_id] => Some((parse_id(gb_id)?, None)),
            _ => None,
        };
    }
    let (download_and_type, gb_id) = link.rsplit_once(',')?;
    let (download, kind) = download_and_type.rsplit_once(',')?;
    if !kind.trim().eq_ignore_ascii_case("mod") {
        return None;
    }
    let download = Url::parse(download.trim()).ok()?;
    let file_id = download
        .path()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .and_then(parse_id);
    Some((parse_id(gb_id.trim())?, file_id))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepLink {
    game: GameId,
    gb_id: u64,
    file_id: Option<u64>,
}

/// Last link not yet shown: on a cold start the page may not listen for events yet.
static PENDING_LINK: Mutex<Option<DeepLink>> = Mutex::new(None);

/// The link the page has not handled yet (cleared on read).
#[tauri::command]
pub fn take_deep_link() -> Option<DeepLink> {
    PENDING_LINK.lock().unwrap_or_else(|e| e.into_inner()).take()
}

pub fn handle_deep_link(app: &AppHandle, url: &str) {
    let Some((gb_id, file_id)) = deep_link_ids(url) else {
        log::warn!("Не удалось распознать ссылку Pullr");
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        match gamebanana::game_of(&state, gb_id).await {
            Ok(game) => {
                if let Some(file_id) = file_id {
                    queue_install(&app, &state, game, gb_id, file_id, None);
                }
                let link = DeepLink {
                    game,
                    gb_id,
                    file_id,
                };
                *PENDING_LINK.lock().unwrap_or_else(|e| e.into_inner()) = Some(link.clone());
                if let Err(e) = app.emit("deep-link", link) {
                    log::warn!("Не удалось отправить событие deep-link: {e}");
                }
            }
            Err(e) => log::warn!("Не удалось открыть мод #{gb_id}: {e}"),
        }
        if let Some(window) = app.get_webview_window("main") {
            if let Err(e) = window
                .unminimize()
                .and_then(|()| window.show())
                .and_then(|()| window.set_focus())
            {
                log::warn!("Не удалось открыть главное окно: {e}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    fn zip_fixture(path: &Path, entries: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, body) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn install_nested_mod_with_meta() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("archive.dat");
        let mods = temp.path().join("mods");
        zip_fixture(
            &archive,
            &[
                ("Outer/ModA/a.ini", b"[Test]"),
                ("Outer/ModA/tex.dds", b"texture"),
                ("Outer/readme.txt", b"readme"),
            ],
        );
        let meta = ModMeta {
            gb_id: Some(123),
            ..Default::default()
        };
        let ids = install_archive(&archive, &mods, meta, temp.path()).unwrap();
        assert_eq!(ids, ["ModA"]);
        assert_eq!(read_meta(&mods.join("ModA")).gb_id, Some(123));
        assert_eq!(fs::read(mods.join("ModA/tex.dds")).unwrap(), b"texture");
        assert!(!mods.join("Outer").exists());
    }

    #[test]
    fn install_root_ini_and_skip_zip_slip() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("archive.zip");
        let mods = temp.path().join("mods");
        zip_fixture(&archive, &[("x.ini", b"[Test]"), ("../evil.ini", b"evil")]);
        let meta = ModMeta {
            name: Some("Скин: 武器＆".into()),
            ..Default::default()
        };
        let ids = install_archive(&archive, &mods, meta, temp.path()).unwrap();
        assert_eq!(ids, ["Скин_ 武器＆"]);
        let installed = mods.join(&ids[0]);
        assert!(installed.join("x.ini").is_file());
        assert!(installed.join(META_FILE).is_file());
        assert!(!installed.join("evil.ini").exists());
        assert!(!temp.path().join("evil.ini").exists());
    }

    #[test]
    fn install_independent_roots_with_the_same_name() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("variants.zip");
        let mods = temp.path().join("mods");
        zip_fixture(
            &archive,
            &[
                ("A/Mod/x.ini", b"A"),
                ("B/Mod/x.ini", b"B"),
                ("A/Mod/Inner/y.ini", b"nested"),
            ],
        );
        let meta = ModMeta {
            gb_id: Some(42),
            ..Default::default()
        };
        let ids = install_archive(&archive, &mods, meta, temp.path()).unwrap();
        assert_eq!(ids, ["Mod", "Mod (2)"]);
        assert_eq!(fs::read(mods.join("Mod/Inner/y.ini")).unwrap(), b"nested");
        assert_eq!(fs::read(mods.join("Mod (2)/x.ini")).unwrap(), b"B");
    }

    #[test]
    fn destination_keeps_different_gamebanana_files_side_by_side() {
        let mods = tempfile::tempdir().unwrap();
        let base = mods.path().join("DISABLED_Skin");
        fs::create_dir(&base).unwrap();
        let mut meta = ModMeta {
            name: Some("Skin: Blue".into()),
            gb_id: Some(20),
            gb_file_id: Some(1),
            ..Default::default()
        };
        write_meta(&base, &meta).unwrap();
        assert_eq!(
            destination(mods.path(), "Skin", &meta, "Alternate.7z", &[]).unwrap(),
            (base.clone(), true)
        );

        meta.gb_file_id = Some(2);
        let variant = mods.path().join("Skin_ Blue — Alternate");
        assert_eq!(
            destination(mods.path(), "Skin", &meta, "Alternate.7z", &[]).unwrap(),
            (variant.clone(), false)
        );
        fs::create_dir(&variant).unwrap();
        write_meta(&variant, &meta).unwrap();
        assert_eq!(
            destination(mods.path(), "Skin", &meta, "Alternate.7z", &[]).unwrap(),
            (variant, true)
        );

        write_meta(
            &base,
            &ModMeta {
                gb_id: Some(20),
                ..Default::default()
            },
        )
        .unwrap();
        meta.gb_file_id = Some(3);
        assert_eq!(
            destination(mods.path(), "Skin", &meta, "Third.zip", &[]).unwrap(),
            (base, true)
        );
    }

    fn detail_with(files: Vec<GbFile>) -> GbModDetail {
        GbModDetail {
            summary: crate::models::GbModSummary {
                id: 1,
                name: "Mod".into(),
                author: None,
                author_id: None,
                author_avatar: None,
                thumbnail: None,
                category_id: None,
                category_name: None,
                downloads: 0,
                likes: 0,
                views: 0,
                date_added: 0,
                date_modified: 500,
                nsfw: false,
                url: String::new(),
            },
            description_html: String::new(),
            images: Vec::new(),
            files,
            changelog: Vec::new(),
            tags: Vec::new(),
        }
    }

    fn gb_file(id: u64, filename: &str, date_added: i64) -> GbFile {
        GbFile {
            id,
            filename: filename.into(),
            size: 0,
            download_url: String::new(),
            description: None,
            date_added,
            download_count: 0,
        }
    }

    #[test]
    fn update_keeps_the_installed_file_family() {
        assert_eq!(file_family("Skin_v1.2_0f65f.zip"), file_family("Skin_v1.3_9c0de.7z"));
        assert_ne!(file_family("icon_sticker_0f65f.zip"), file_family("icon_sticker_rect_circle__3e2ae.zip"));
        let detail = detail_with(vec![
            gb_file(1, "skin_blue_v1_aaaaa.zip", 100),
            gb_file(2, "skin_red_v1_bbbbb.zip", 110),
            gb_file(3, "skin_blue_v2_ccccc.zip", 200),
        ]);
        // The blue file was re-uploaded as a new file: the update takes the new blue one.
        assert_eq!(update_file(&detail, Some(1), None).map(|f| f.id), Some(3));
        // The red file has no newer upload: it stays red, not the newest blue.
        assert_eq!(update_file(&detail, Some(2), None).map(|f| f.id), Some(2));
        // Installed file removed and no name known: the newest file.
        assert_eq!(update_file(&detail, Some(9), None).map(|f| f.id), Some(3));
        // The stored file name still finds the family after the old file was removed.
        assert_eq!(update_file(&detail, Some(9), Some("skin_red_v0_ddddd.zip")).map(|f| f.id), Some(2));
    }

    #[test]
    fn updates_need_a_newer_upload() {
        assert!(is_newer(1_000, Some(900)));
        assert!(!is_newer(950, Some(900)));
        assert!(!is_newer(1_000, None));
        let detail = detail_with(vec![gb_file(1, "a.zip", 100), gb_file(2, "b.zip", 300)]);
        // Not linked to a file: the newest upload.
        assert_eq!(latest_upload(&detail, None, None), 300);
        // A newer upload of the other file is not an update of file 1.
        assert_eq!(latest_upload(&detail, Some(1), None), 100);
        let versions = detail_with(vec![gb_file(1, "skin_v1_aaaaa.zip", 100), gb_file(2, "skin_v2_bbbbb.zip", 300)]);
        assert_eq!(latest_upload(&versions, Some(1), None), 300);
        assert_eq!(latest_upload(&detail_with(Vec::new()), None, None), 500);
    }

    #[test]
    fn update_replaces_the_folder_in_place() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("new.zip");
        let mods = temp.path().join("mods");
        let installed = mods.join("DISABLED_My Skin");
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join("old.ini"), b"old").unwrap();
        write_meta(&installed, &ModMeta { gb_id: Some(7), gb_file_id: Some(1), ..Default::default() }).unwrap();
        zip_fixture(&archive, &[("Skin v2/new.ini", b"new")]);
        let meta = ModMeta { gb_id: Some(7), gb_file_id: Some(2), ..Default::default() };
        let ids = install_named_archive(&archive, &mods, meta, temp.path(), "new.zip", Some(&installed)).unwrap();
        assert_eq!(ids, ["My Skin"]);
        assert!(installed.join("new.ini").is_file());
        assert!(!installed.join("old.ini").exists());
        assert_eq!(read_meta(&installed).gb_file_id, Some(2));
        assert_eq!(fs::read_dir(&mods).unwrap().count(), 1, "no second copy next to the old one");
    }

    #[test]
    fn update_of_a_multi_folder_archive_replaces_every_folder() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("new.zip");
        let mods = temp.path().join("mods");
        let old = ModMeta { gb_id: Some(7), gb_file_id: Some(1), ..Default::default() };
        for folder in ["Ellen", "DISABLED_Lycaon"] {
            let path = mods.join(folder);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("old.ini"), b"old").unwrap();
            write_meta(&path, &old).unwrap();
        }
        zip_fixture(&archive, &[("Ellen/new.ini", b"new"), ("Lycaon/new.ini", b"new")]);
        let meta = ModMeta { gb_id: Some(7), gb_file_id: Some(2), ..Default::default() };
        // The update is started from the second folder: both are replaced in place.
        let started = mods.join("DISABLED_Lycaon");
        let mut ids = install_named_archive(&archive, &mods, meta, temp.path(), "new.zip", Some(&started)).unwrap();
        ids.sort();
        assert_eq!(ids, ["Ellen", "Lycaon"]);
        assert_eq!(fs::read_dir(&mods).unwrap().count(), 2, "no copies next to the old folders");
        for folder in ["Ellen", "DISABLED_Lycaon"] {
            let path = mods.join(folder);
            assert!(path.join("new.ini").is_file() && !path.join("old.ini").exists(), "{folder}");
            assert_eq!(read_meta(&path).gb_file_id, Some(2));
        }
    }

    #[test]
    fn leftovers_of_a_killed_install_are_hidden_and_cleaned_up() {
        let temp = tempfile::tempdir().unwrap();
        let mods = temp.path().join("Mods");
        let leftover = mods.join("DISABLED_Pullr-a1B2c3");
        let recovery = mods.join("DISABLED_Pullr-d4E5f6");
        fs::create_dir_all(leftover.join("0")).unwrap();
        fs::create_dir_all(recovery.join("previous-0")).unwrap();
        fs::create_dir_all(mods.join("Skin")).unwrap();
        let folders: Vec<_> = scan_mods(&mods).into_iter().map(|m| m.folder).collect();
        assert!(folders.contains(&"Skin".to_owned()) && !folders.iter().any(|f| f.contains("a1B2c3")));
        assert!(folders.iter().any(|f| f.contains("d4E5f6")), "a recovery copy stays visible");
        remove_stale_staging(&mods);
        assert!(!leftover.exists());
        assert!(recovery.join("previous-0").is_dir());
    }

    #[test]
    fn install_links_use_only_supported_routes() {
        assert_eq!(
            gamebanana_mod_id("https://gamebanana.com/mods/123"),
            Some(123)
        );
        assert_eq!(
            gamebanana_mod_id("https://gamebanana.com/mods/download/123?x=1"),
            Some(123)
        );
        assert_eq!(
            gamebanana_mod_id("https://notgamebanana.com/mods/123"),
            None
        );
        assert_eq!(
            deep_link_ids("pullr://install/Mod/123/456"),
            Some((123, Some(456)))
        );
        assert_eq!(deep_link_ids("pullr://mod/123"), Some((123, None)));
        assert_eq!(
            deep_link_ids("pullr:https://gamebanana.com/dl/456,Mod,123"),
            Some((123, Some(456)))
        );
    }
}

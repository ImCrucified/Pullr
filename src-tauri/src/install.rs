//! Download queue, archive extraction, installation and updates.
use crate::gamebanana;
use crate::games::require_mods_dir;
use crate::library::{
    emit_mods_changed, find_mod_path, is_disabled_name, read_meta, scan_mods, strip_disabled,
    write_meta, META_FILE,
};
use crate::models::{err, CmdResult, DownloadStatus, DownloadTask, GameId, ModMeta, UpdateInfo};
use crate::state::AppState;
use futures_util::StreamExt;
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
    install_named_archive(archive, mods_dir, meta, temp, &filename)
}

fn install_named_archive(
    archive: &Path,
    mods_dir: &Path,
    meta: ModMeta,
    temp: &Path,
    filename: &str,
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
    let staging = tempfile::Builder::new()
        .prefix("DISABLED_Pullr-")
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

    let mut ids = Vec::new();
    for (index, name) in names.into_iter().enumerate() {
        let source = staging.path().join(index.to_string());
        let (target, replacing) = destination(mods_dir, &name, &meta, filename, &ids)?;
        let backup = staging.path().join("previous");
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
) -> String {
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
        match run_install(&app, &task_id, game, gb_id, file_id).await {
            Ok(ids) => {
                update_task(&app, &task_id, |task| {
                    task.status = DownloadStatus::Done;
                    task.progress = 1.0;
                    task.installed_mod_ids = ids;
                });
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
) -> CmdResult<Vec<String>> {
    let state = app.state::<AppState>();
    let mods_dir = require_mods_dir(&state, game)?;
    let permit = DOWNLOAD_SLOTS.acquire().await.map_err(err)?;
    let detail = gamebanana::fetch_detail(&state, gb_id).await?;
    let file = if file_id == 0 {
        detail
            .files
            .iter()
            .max_by_key(|file| (file.date_added, file.id))
    } else {
        detail.files.iter().find(|file| file.id == file_id)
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

    let summary = detail.summary;
    let meta = ModMeta {
        gb_id: Some(gb_id),
        gb_file_id: Some(file.id),
        name: Some(summary.name),
        author: summary.author,
        character: summary.category_name,
        installed_at: Some(chrono::Utc::now().timestamp()),
        gb_date_modified: Some(summary.date_modified),
        thumbnail_url: summary.thumbnail,
    };
    let filename = file.filename.clone();
    tauri::async_runtime::spawn_blocking(move || {
        install_named_archive(&archive, &mods_dir, meta, &temp, &filename)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn install_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    game: GameId,
    gb_id: u64,
    file_id: u64,
) -> CmdResult<String> {
    Ok(queue_install(&app, &state, game, gb_id, file_id))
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

#[tauri::command]
pub async fn check_updates(state: State<'_, AppState>, game: GameId) -> CmdResult<Vec<UpdateInfo>> {
    // A missing mods folder just means nothing is installed yet.
    let Some(mods_dir) = crate::games::mods_dir(&state, game) else {
        return Ok(Vec::new());
    };
    let installed = tauri::async_runtime::spawn_blocking(move || scan_mods(&mods_dir))
        .await
        .map_err(err)?;
    let mut updates = Vec::new();
    for (index, (installed, gb_id)) in installed
        .into_iter()
        .filter_map(|installed| installed.gb_id.map(|gb_id| (installed, gb_id)))
        .enumerate()
    {
        if index > 0 {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        let remote_date = gamebanana::fetch_detail(&state, gb_id)
            .await?
            .summary
            .date_modified;
        state.db().execute(
            "INSERT INTO update_state (game, mod_id, gb_id, remote_date, checked_at)
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(game, mod_id) DO UPDATE SET
             gb_id=excluded.gb_id, remote_date=excluded.remote_date, checked_at=excluded.checked_at",
            params![game.as_str(), installed.id, gb_id, remote_date, chrono::Utc::now().timestamp()],
        ).map_err(err)?;
        if remote_date
            > installed
                .gb_date_modified
                .unwrap_or_default()
                .saturating_add(60)
        {
            updates.push(UpdateInfo {
                mod_id: installed.id,
                gb_id,
                installed_date: installed.gb_date_modified,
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
    Ok(queue_install(&app, &state, game, gb_id, 0))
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
struct DeepLink {
    game: GameId,
    gb_id: u64,
    file_id: Option<u64>,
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
                    queue_install(&app, &state, game, gb_id, file_id);
                }
                if let Err(e) = app.emit(
                    "deep-link",
                    DeepLink {
                        game,
                        gb_id,
                        file_id,
                    },
                ) {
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

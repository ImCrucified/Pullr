//! Game registry, XXMI detection, settings, launching.

use crate::models::{err, CmdResult, GameId, GameInfo, LaunchConfig, LaunchInfo, LaunchSource, Settings, SteamGame};
use crate::state::AppState;
use crate::steam;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tauri::State;

pub struct GameDef {
    pub id: GameId,
    pub name: &'static str,
    pub short_name: &'static str,
    pub importer: &'static str,
    pub gb_game_id: u64,
}

pub fn game_def(id: GameId) -> GameDef {
    match id {
        GameId::Zzz => GameDef { id, name: "Zenless Zone Zero", short_name: "ZZZ", importer: "ZZMI", gb_game_id: 19567 },
        GameId::Hsr => GameDef { id, name: "Honkai: Star Rail", short_name: "HSR", importer: "SRMI", gb_game_id: 18366 },
        GameId::Genshin => GameDef { id, name: "Genshin Impact", short_name: "Genshin", importer: "GIMI", gb_game_id: 8552 },
        GameId::Endfield => GameDef { id, name: "Arknights: Endfield", short_name: "Endfield", importer: "EFMI", gb_game_id: 21842 },
    }
}

/// XXMI root: settings override, else %APPDATA%\XXMI Launcher.
pub fn xxmi_root(settings: &Settings) -> Option<PathBuf> {
    if let Some(p) = &settings.xxmi_path {
        let p = PathBuf::from(p);
        if p.is_dir() {
            return Some(p);
        }
    }
    let p = dirs::config_dir()?.join("XXMI Launcher");
    p.is_dir().then_some(p)
}

/// Mods folder for a game: custom override, else `<XXMI>/<IMPORTER>/Mods`.
pub fn mods_dir_from(settings: &Settings, game: GameId) -> Option<PathBuf> {
    if let Some(p) = settings.mods_dirs.get(game.as_str()) {
        let p = PathBuf::from(p);
        if p.is_dir() {
            return Some(p);
        }
    }
    let root = xxmi_root(settings)?;
    let p = root.join(game_def(game).importer).join("Mods");
    p.is_dir().then_some(p)
}

pub fn mods_dir(state: &AppState, game: GameId) -> Option<PathBuf> {
    let s = state.settings.lock().unwrap();
    mods_dir_from(&s, game)
}

/// Same as `mods_dir` but returns a command error when missing.
pub fn require_mods_dir(state: &AppState, game: GameId) -> CmdResult<PathBuf> {
    mods_dir(state, game).ok_or_else(|| {
        format!(
            "Папка модов для {} не найдена. Включите {} в XXMI Launcher или укажите папку в настройках.",
            game_def(game).name,
            game_def(game).importer
        )
    })
}

fn enabled_importers(root: &PathBuf) -> Vec<String> {
    let Some(v) = xxmi_config(root) else { return vec![] };
    v["Launcher"]["enabled_importers"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

fn xxmi_config(root: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(root.join("XXMI Launcher Config.json")).ok()?;
    serde_json::from_str(&text).ok()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStatus {
    pub mods_dir: Option<String>,
    pub mods_dir_exists: bool,
    pub importer_enabled: bool,
    pub can_install: bool,
    pub can_launch: bool,
    pub message: Option<String>,
}

#[tauri::command(async)]
pub fn game_status(state: State<'_, AppState>, game: GameId) -> CmdResult<GameStatus> {
    let settings = state.settings.lock().unwrap().clone();
    let root = xxmi_root(&settings);
    let def = game_def(game);
    let dir = mods_dir_from(&settings, game);
    let mods_dir_exists = dir.is_some();
    let mods_dir = dir
        .or_else(|| settings.mods_dirs.get(game.as_str()).map(PathBuf::from))
        .or_else(|| root.as_ref().map(|root| root.join(def.importer).join("Mods")));
    let importer_enabled = root.as_ref().is_some_and(|root| {
        enabled_importers(root).iter().any(|importer| importer == def.importer)
    });
    let message = if !mods_dir_exists {
        Some(format!("Папка модов не найдена. Включите {} в XXMI Launcher или укажите папку в настройках.", def.importer))
    } else {
        modded_launcher(root.as_deref(), game, importer_enabled)
            .and_then(|_| {
                let config = launch_config(&settings, game);
                // Missing XXMI launch options are registered on launch, so only the App ID matters.
                if config.source == LaunchSource::Steam
                    && steam_app_id(&config, detected_steam_game(&config, game).as_ref()).is_none()
                {
                    return Err("Укажите Steam App ID в настройках".to_string());
                }
                Ok(())
            })
            .err()
    };
    Ok(GameStatus {
        mods_dir: mods_dir.map(|dir| dir.to_string_lossy().into_owned()),
        mods_dir_exists,
        importer_enabled,
        can_install: mods_dir_exists,
        can_launch: message.is_none(),
        message,
    })
}

#[tauri::command(async)]
pub fn list_games(state: State<'_, AppState>) -> CmdResult<Vec<GameInfo>> {
    let settings = state.settings.lock().unwrap().clone();
    let root = xxmi_root(&settings);
    let importers = root.as_ref().map(enabled_importers).unwrap_or_default();
    Ok(GameId::ALL
        .iter()
        .map(|&id| {
            let def = game_def(id);
            let dir = mods_dir_from(&settings, id);
            let (mod_count, enabled_count) = dir
                .as_ref()
                .map(|d| crate::library::count_mods(d))
                .unwrap_or((0, 0));
            GameInfo {
                id,
                name: def.name.into(),
                short_name: def.short_name.into(),
                importer: def.importer.into(),
                gb_game_id: def.gb_game_id,
                mods_dir: dir.map(|d| d.to_string_lossy().into_owned()),
                xxmi_found: root.is_some(),
                importer_enabled: importers.iter().any(|i| i == def.importer),
                mod_count,
                enabled_count,
            }
        })
        .collect())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
pub fn save_settings(app: tauri::AppHandle, state: State<'_, AppState>, settings: Settings) -> CmdResult<()> {
    let folders_changed = {
        let mut current = state.settings.lock().unwrap();
        let changed = current.xxmi_path != settings.xxmi_path || current.mods_dirs != settings.mods_dirs;
        *current = settings;
        changed
    };
    state.save_settings().map_err(err)?;
    if folders_changed {
        // Another XXMI folder or custom Mods folder: watch it and let the UI load its previews.
        allow_mod_previews(&app);
        crate::library::start_watcher(app);
    }
    Ok(())
}

/// Lets the webview show preview images from every known Mods folder (the asset scope
/// in tauri.conf.json covers only the default XXMI location).
pub fn allow_mod_previews(app: &tauri::AppHandle) {
    use tauri::Manager;
    let state = app.state::<AppState>();
    let settings = state.settings.lock().unwrap().clone();
    let scope = app.asset_protocol_scope();
    for game in GameId::ALL {
        if let Some(dir) = mods_dir_from(&settings, game) {
            if let Err(error) = scope.allow_directory(&dir, true) {
                log::warn!("Не удалось открыть доступ к превью в {}: {error}", dir.display());
            }
        }
    }
}

#[tauri::command]
pub fn set_mods_dir(app: tauri::AppHandle, state: State<'_, AppState>, game: GameId, path: Option<String>) -> CmdResult<()> {
    {
        let mut s = state.settings.lock().unwrap();
        match path {
            Some(p) => {
                if !PathBuf::from(&p).is_dir() {
                    return Err("Папка не существует".into());
                }
                s.mods_dirs.insert(game.as_str().into(), p);
            }
            None => {
                s.mods_dirs.remove(game.as_str());
            }
        }
    }
    state.save_settings().map_err(err)?;
    allow_mod_previews(&app);
    // Re-watch so a newly chosen folder is tracked without restarting the app.
    crate::library::start_watcher(app);
    Ok(())
}

fn launch_config(settings: &Settings, game: GameId) -> LaunchConfig {
    settings.launch.get(game.as_str()).cloned().unwrap_or_default()
}

fn detected_steam_game(config: &LaunchConfig, game: GameId) -> Option<SteamGame> {
    match config.steam_app_id {
        Some(app_id) => steam::find_game(game, Some(app_id)),
        None => steam::detect_game(game),
    }
}

fn steam_app_id(config: &LaunchConfig, detected: Option<&SteamGame>) -> Option<u32> {
    config.steam_app_id.or_else(|| detected.map(|game| game.app_id))
}

fn xxmi_launcher(root: &Path) -> PathBuf {
    root.join("Resources").join("Bin").join("XXMI Launcher.exe")
}

fn modded_launcher(root: Option<&Path>, game: GameId, importer_enabled: bool) -> CmdResult<PathBuf> {
    let root = root.ok_or("XXMI Launcher не найден")?;
    let exe = xxmi_launcher(root);
    if !exe.is_file() {
        return Err(format!("Не найден {}", exe.display()));
    }
    if !importer_enabled {
        return Err(format!("Включите {} в XXMI Launcher", game_def(game).importer));
    }
    Ok(exe)
}

/// The game XXMI runs is the Steam copy: installed through Steam, and XXMI's game folder (if set)
/// points into that install.
fn steam_copy(settings: &Settings, game: GameId, detected: Option<&SteamGame>) -> bool {
    let Some(steam) = detected else { return false };
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    match xxmi_game_folder(settings, game) {
        Some(folder) => canon(&folder).starts_with(canon(Path::new(&steam.install_dir))),
        None => true,
    }
}

/// Make sure the Steam launch options wrap the game with XXMI. Steam rewrites its config on exit,
/// so it can only be edited while Steam is closed; otherwise explain what to do.
fn ensure_xxmi_launch_options(settings: &Settings, game: GameId, app_id: u32) -> CmdResult<()> {
    if steam::launch_options(app_id).as_deref().is_some_and(has_xxmi_option) {
        return Ok(());
    }
    let recommended = recommended_options(settings, game);
    if steam::is_steam_running() {
        // The frontend turns this into the one-time "restart Steam and play" dialog.
        return Err(format!("{STEAM_SETUP_REQUIRED}{recommended}"));
    }
    steam::update_launch_options(app_id, |old| update_xxmi_options(old, &recommended, game, true)).map_err(err)
}

/// Error prefix: the Steam copy needs the XXMI launch option and Steam must be closed to save it.
/// The rest of the message is the option to paste manually.
const STEAM_SETUP_REQUIRED: &str = "STEAM_SETUP_REQUIRED|";

/// One-time setup for Steam copies: close Steam, register the XXMI launch option, start the game
/// through Steam (which also starts Steam again).
#[tauri::command]
pub async fn setup_steam_and_launch(state: State<'_, AppState>, game: GameId) -> CmdResult<()> {
    let settings = state.settings.lock().unwrap().clone();
    let config = launch_config(&settings, game);
    let detected = detected_steam_game(&config, game);
    let app_id = steam_app_id(&config, detected.as_ref()).ok_or("Укажите Steam App ID в настройках")?;
    if steam::is_steam_running() {
        tauri_plugin_opener::open_url("steam://exit", None::<&str>).map_err(err)?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
        while steam::is_steam_running() {
            if tokio::time::Instant::now() >= deadline {
                return Err("Steam не закрылся за минуту. Закройте его вручную и попробуйте снова.".into());
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        // Let Steam finish writing its config files before editing them.
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    let recommended = recommended_options(&settings, game);
    steam::update_launch_options(app_id, |old| update_xxmi_options(old, &recommended, game, true)).map_err(err)?;
    tauri_plugin_opener::open_url(format!("steam://rungameid/{app_id}"), None::<&str>).map_err(err)
}

/// Game install folder configured in XXMI Launcher (`Importers.<IMPORTER>.Importer.game_folder`).
pub(crate) fn xxmi_game_folder(settings: &Settings, game: GameId) -> Option<PathBuf> {
    let root = xxmi_root(settings)?;
    let config = xxmi_config(&root)?;
    let folder = config["Importers"][game_def(game).importer]["Importer"]["game_folder"]
        .as_str()
        .filter(|value| !value.trim().is_empty())?;
    Some(root.join(folder))
}

fn xxmi_game_exe(settings: &Settings, game: GameId) -> Option<PathBuf> {
    steam::known_game_exe(&xxmi_game_folder(settings, game)?, game)
}

fn resolve_game_exe(
    settings: &Settings,
    config: &LaunchConfig,
    game: GameId,
    detected: Option<&SteamGame>,
) -> Option<PathBuf> {
    let manual = config.game_exe.as_ref().map(PathBuf::from).filter(|path| path.is_file());
    let steam_exe = || detected.and_then(|game| game.exe.as_ref()).map(PathBuf::from);
    manual.or_else(|| match config.source {
        LaunchSource::Xxmi => xxmi_game_exe(settings, game).or_else(steam_exe),
        LaunchSource::Steam => steam_exe().or_else(|| xxmi_game_exe(settings, game)),
    })
}

fn build_xxmi_options(root: &Path, game: GameId) -> String {
    format!(
        "\"{}\" --nogui --xxmi {} %COMMAND%",
        xxmi_launcher(root).display(),
        game_def(game).importer
    )
}

fn recommended_options(settings: &Settings, game: GameId) -> String {
    let root = xxmi_root(settings)
        .or_else(|| settings.xxmi_path.as_ref().map(PathBuf::from))
        .or_else(|| dirs::config_dir().map(|dir| dir.join("XXMI Launcher")))
        .unwrap_or_else(|| PathBuf::from("XXMI Launcher"));
    build_xxmi_options(&root, game)
}

fn has_xxmi_option(options: &str) -> bool {
    options.to_ascii_lowercase().contains("xxmi launcher.exe")
}

const STEAM_COMMAND: &str = "%COMMAND%";

fn update_xxmi_options(
    options: Option<&str>,
    recommended: &str,
    game: GameId,
    enabled: bool,
) -> Option<String> {
    use once_cell::sync::Lazy;
    use regex::Regex;

    static XXMI: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r#"(?i)"[^"\r\n]*XXMI Launcher\.exe" --nogui --xxmi (ZZMI|SRMI|GIMI|EFMI) ( ?)%COMMAND%"#).unwrap()
    });

    let current = options.unwrap_or_default();
    let registered = XXMI.captures(current).filter(|captures| {
        captures[1].eq_ignore_ascii_case(game_def(game).importer)
    });
    if enabled {
        let prefix = recommended.strip_suffix(STEAM_COMMAND).unwrap();
        if let Some(captures) = registered {
            let mut updated = current.to_owned();
            let wrapper = captures.get(0).unwrap();
            updated.replace_range(wrapper.range(), &format!("{prefix}{}{STEAM_COMMAND}", &captures[2]));
            return Some(updated);
        }
        if has_xxmi_option(current) {
            return options.map(String::from);
        }
        if current.is_empty() {
            return Some(recommended.to_owned());
        }
        if let Some(command) = current.find(STEAM_COMMAND) {
            let mut updated = current.to_owned();
            updated.replace_range(command..command + STEAM_COMMAND.len(), recommended);
            return Some(updated);
        }
        // The extra space records that Steam originally had no explicit %COMMAND%.
        return Some(format!("{prefix} {STEAM_COMMAND} {current}"));
    }

    let Some(captures) = registered else { return options.map(String::from) };
    let wrapper = captures.get(0).unwrap();
    if wrapper.as_str() == current {
        return None;
    }
    if wrapper.start() == 0 && !captures[2].is_empty() {
        if let Some(original) = current[wrapper.end()..].strip_prefix(' ') {
            return Some(original.to_owned());
        }
    }
    let mut updated = current.to_owned();
    updated.replace_range(wrapper.range(), STEAM_COMMAND);
    Some(updated)
}

const ERROR_ELEVATION_REQUIRED: i32 = 740;

/// Starts a program; if Windows refuses because it needs admin rights
/// (os error 740), retries through ShellExecute so the UAC prompt appears.
fn spawn_program(exe: &Path, args: &[&str], envs: &[(&str, String)]) -> CmdResult<()> {
    let dir = exe.parent().ok_or("Не найдена папка программы")?;
    let mut command = Command::new(exe);
    command.args(args).current_dir(dir);
    for (key, value) in envs {
        command.env(key, value);
    }
    match command.spawn() {
        Ok(_) => Ok(()),
        Err(error) if error.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED) => {
            // The elevated process inherits our environment block: set the variables just for
            // this call and put the previous values back, or every later launch (another game,
            // XXMI) would inherit them too, e.g. this game's SteamAppId.
            let previous: Vec<_> = envs.iter().map(|(key, _)| (*key, std::env::var_os(key))).collect();
            for (key, value) in envs {
                std::env::set_var(key, value);
            }
            let result = shell_execute(exe, &args.join(" "), dir);
            for (key, value) in previous {
                match value {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
            result
        }
        Err(error) => Err(err(error)),
    }
}

#[cfg(windows)]
fn shell_execute(exe: &Path, params: &str, dir: &Path) -> CmdResult<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }
    let verb = wide("open".as_ref());
    let file = wide(exe.as_os_str());
    let params = wide(params.as_ref());
    let dir = wide(dir.as_os_str());
    let result = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), params.as_ptr(), dir.as_ptr(), SW_SHOWNORMAL)
    } as isize;
    // ShellExecute returns a value <= 32 on failure; 5 = access denied (UAC declined).
    match result {
        r if r > 32 => Ok(()),
        5 => Err("Запуск отменён: нужно разрешить запуск от имени администратора".into()),
        r => Err(format!("Не удалось запустить {} (код {r})", exe.display()).into()),
    }
}

#[cfg(not(windows))]
fn shell_execute(_exe: &Path, _params: &str, _dir: &Path) -> CmdResult<()> {
    Err("Запрошенная операция требует повышения прав".into())
}

fn spawn_game_exe(exe: PathBuf, steam_id: Option<u32>) -> CmdResult<()> {
    let exe = std::path::absolute(exe).map_err(err)?;
    let envs: Vec<(&str, String)> = steam_id
        .map(|id| vec![("SteamAppId", id.to_string()), ("SteamGameId", id.to_string())])
        .unwrap_or_default();
    spawn_program(&exe, &[], &envs)
}

#[tauri::command]
pub async fn launch_game(state: State<'_, AppState>, game: GameId, modded: Option<bool>) -> CmdResult<()> {
    let settings = state.settings.lock().unwrap().clone();
    let config = launch_config(&settings, game);
    let modded = modded.unwrap_or(true);
    if modded {
        require_mods_dir(&state, game)?;
        let root = xxmi_root(&settings);
        let importer_enabled = root.as_ref().is_some_and(|root| {
            enabled_importers(root).iter().any(|importer| importer == game_def(game).importer)
        });
        let exe = modded_launcher(root.as_deref(), game, importer_enabled)?;
        // Steam copies refuse to start outside Steam, so they always go through Steam with the
        // standard XXMI wrapper in the game's launch options (registered here if missing).
        let detected = detected_steam_game(&config, game);
        if config.source == LaunchSource::Steam || steam_copy(&settings, game, detected.as_ref()) {
            let app_id = steam_app_id(&config, detected.as_ref()).ok_or("Укажите Steam App ID в настройках")?;
            ensure_xxmi_launch_options(&settings, game, app_id)?;
            return tauri_plugin_opener::open_url(format!("steam://rungameid/{app_id}"), None::<&str>)
                .map_err(err);
        }
        return spawn_program(&exe, &["--nogui", "--xxmi", game_def(game).importer], &[]);
    }

    let detected = detected_steam_game(&config, game);
    let app_id = if config.source == LaunchSource::Steam || steam_copy(&settings, game, detected.as_ref()) {
        Some(steam_app_id(&config, detected.as_ref()).ok_or("Укажите Steam App ID в настройках")?)
    } else {
        None
    };
    let exe = resolve_game_exe(&settings, &config, game, detected.as_ref())
        .ok_or("Укажите путь к игре в настройках")?;
    if app_id.is_some() && !steam::is_steam_running() {
        tauri_plugin_opener::open_url("steam://open/main", None::<&str>).map_err(err)?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while !steam::is_steam_running() {
            if tokio::time::Instant::now() >= deadline {
                return Err("Steam ещё запускается. Откройте Steam и повторите запуск игры.".into());
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
    // A Steam URI would apply the saved XXMI options. Launch the executable directly
    // with Steam running for DRM, since we cannot track game exit to restore options.
    spawn_game_exe(exe, app_id)
}

#[tauri::command(async)]
pub fn detect_launch(state: State<'_, AppState>, game: GameId) -> CmdResult<LaunchInfo> {
    let settings = state.settings.lock().unwrap().clone();
    let config = launch_config(&settings, game);
    let steam = detected_steam_game(&config, game)
        .or_else(|| config.steam_app_id.and_then(|_| steam::detect_game(game)));
    let (steam_account, launch_options) =
        steam::account_launch_options(steam_app_id(&config, steam.as_ref()));
    let game_exe = resolve_game_exe(&settings, &config, game, steam.as_ref())
        .map(|path| path.to_string_lossy().into_owned());
    Ok(LaunchInfo {
        steam_found: steam.is_some(),
        steam,
        steam_account,
        steam_running: steam::is_steam_running(),
        xxmi_option_registered: launch_options.as_deref().is_some_and(has_xxmi_option),
        launch_options,
        game_exe,
        recommended_launch_options: recommended_options(&settings, game),
    })
}

#[tauri::command]
pub fn set_steam_xxmi_option(state: State<'_, AppState>, game: GameId, enabled: bool) -> Result<(), String> {
    let settings = state.settings.lock().unwrap().clone();
    let config = launch_config(&settings, game);
    let app_id = config.steam_app_id.or_else(|| steam::detect_game(game).map(|steam| steam.app_id))
        .ok_or("Укажите Steam App ID в настройках")?;
    let recommended = recommended_options(&settings, game);
    steam::update_launch_options(app_id, |old| update_xxmi_options(old, &recommended, game, enabled))
        .map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_quoted_options_for_all_importers() {
        let root = Path::new("XXMI Launcher");
        for (game, importer) in GameId::ALL.into_iter().zip(["ZZMI", "SRMI", "GIMI", "EFMI"]) {
            let expected = format!("\"{}\" --nogui --xxmi {importer} %COMMAND%", xxmi_launcher(root).display());
            assert_eq!(build_xxmi_options(root, game), expected);
        }
    }

    #[test]
    fn toggling_preserves_custom_options_and_uses_each_original_command_form() {
        let game = GameId::Hsr;
        let options = build_xxmi_options(Path::new("XXMI Launcher"), game);
        for original in [None, Some("-fullscreen"), Some("wrapper %COMMAND% -fullscreen"), Some("%COMMAND%  -arg")] {
            let enabled = update_xxmi_options(original, &options, game, true).unwrap();
            assert!(has_xxmi_option(&enabled));
            assert_eq!(update_xxmi_options(Some(&enabled), &options, game, true), Some(enabled.clone()));
            let changed_root = build_xxmi_options(Path::new("New XXMI directory"), game);
            assert_eq!(update_xxmi_options(Some(&enabled), &changed_root, game, false), original.map(String::from));
            let updated = update_xxmi_options(Some(&enabled), &changed_root, game, true).unwrap();
            assert!(updated.contains("New XXMI directory"));
            assert_eq!(update_xxmi_options(Some(&updated), &changed_root, game, false), original.map(String::from));
        }
        assert_eq!(update_xxmi_options(Some("-fullscreen"), &options, game, false).as_deref(), Some("-fullscreen"));
    }

    #[test]
    fn loads_old_settings_with_launch_defaults() {
        let settings: Settings = serde_json::from_str(
            r#"{"modsDirs":{},"xxmiPath":null,"showNsfw":false,"autoCheckUpdates":true,"lastGame":null}"#,
        ).unwrap();
        assert!(settings.launch.is_empty());
        assert_eq!(settings.visible_games, GameId::ALL);
        assert_eq!(launch_config(&settings, GameId::Zzz).source, LaunchSource::Xxmi);
        let config: LaunchConfig = serde_json::from_str(r#"{"steamAppId":42}"#).unwrap();
        assert_eq!(config.source, LaunchSource::Xxmi);
        assert_eq!(config.steam_app_id, Some(42));
    }
}

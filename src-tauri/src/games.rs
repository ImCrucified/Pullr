//! Game registry, XXMI detection, settings, launching.

use crate::models::{err, CmdResult, GameId, GameInfo, Settings};
use crate::state::AppState;
use std::path::PathBuf;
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
        if p.exists() {
            return Some(p);
        }
    }
    let p = dirs::config_dir()?.join("XXMI Launcher");
    p.exists().then_some(p)
}

/// Mods folder for a game: custom override, else `<XXMI>/<IMPORTER>/Mods`.
pub fn mods_dir_from(settings: &Settings, game: GameId) -> Option<PathBuf> {
    if let Some(p) = settings.mods_dirs.get(game.as_str()) {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    let root = xxmi_root(settings)?;
    let p = root.join(game_def(game).importer).join("Mods");
    p.exists().then_some(p)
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
    let cfg = root.join("XXMI Launcher Config.json");
    let Ok(text) = std::fs::read_to_string(cfg) else { return vec![] };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return vec![] };
    v["Launcher"]["enabled_importers"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

#[tauri::command]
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
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<()> {
    *state.settings.lock().unwrap() = settings;
    state.save_settings().map_err(err)
}

#[tauri::command]
pub fn set_mods_dir(state: State<'_, AppState>, game: GameId, path: Option<String>) -> CmdResult<()> {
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
    state.save_settings().map_err(err)
}

/// Start the game through XXMI Launcher with the right importer.
#[tauri::command]
pub fn launch_game(state: State<'_, AppState>, game: GameId) -> CmdResult<()> {
    let settings = state.settings.lock().unwrap().clone();
    let root = xxmi_root(&settings).ok_or("XXMI Launcher не найден")?;
    let exe = root.join("Resources").join("Bin").join("XXMI Launcher.exe");
    if !exe.exists() {
        return Err(format!("Не найден {}", exe.display()));
    }
    std::process::Command::new(&exe)
        .args(["--nogui", "--xxmi", game_def(game).importer])
        .current_dir(exe.parent().unwrap())
        .spawn()
        .map_err(err)?;
    Ok(())
}

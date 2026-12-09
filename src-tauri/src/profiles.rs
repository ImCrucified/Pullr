//! Mod profiles = named sets of enabled mod ids per game (stored in `profiles` table).

use crate::games::require_mods_dir;
use crate::library::{
    emit_mods_changed, find_mod_path, is_disabled_name, mod_paths, set_enabled_on_disk,
    strip_disabled,
};
use crate::models::{err, CmdResult, GameId, Profile};
use crate::state::AppState;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::HashSet;
use std::path::Path;
use tauri::{AppHandle, State};

fn profile_row(row: &Row<'_>) -> rusqlite::Result<(String, String, String, bool)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
}

fn decode_profile(
    game: GameId,
    (id, name, enabled_mods, active): (String, String, String, bool),
) -> CmdResult<Profile> {
    Ok(Profile {
        id,
        game,
        name,
        enabled_mods: serde_json::from_str(&enabled_mods)
            .map_err(|error| format!("Не удалось прочитать список модов профиля: {error}"))?,
        active,
    })
}

fn enabled_mod_ids(mods_dir: &Path) -> CmdResult<Vec<String>> {
    let mut ids = Vec::new();
    for path in mod_paths(mods_dir).map_err(err)? {
        let path = path.map_err(err)?;
        if let Some(name) = path.file_name().map(|name| name.to_string_lossy()) {
            if !is_disabled_name(&name) {
                ids.push(name.into_owned());
            }
        }
    }
    ids.sort_unstable();
    Ok(ids)
}

pub(crate) fn save_active_enabled_mods(
    db: &Connection,
    game: GameId,
    mods_dir: &Path,
) -> CmdResult<()> {
    let active: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM profiles WHERE game = ?1 AND active = 1)",
            [game.as_str()],
            |row| row.get(0),
        )
        .map_err(err)?;
    if active {
        let enabled = serde_json::to_string(&enabled_mod_ids(mods_dir)?).map_err(err)?;
        db.execute(
            "UPDATE profiles SET enabled_mods = ?1 WHERE game = ?2 AND active = 1",
            params![enabled, game.as_str()],
        )
        .map_err(err)?;
    }
    Ok(())
}

/// Mods switched outside the app (Explorer, another tool) since the last save belong to the
/// profile being left: store them, or switching back would silently undo them.
fn save_leaving_profile(db: &Connection, game: GameId, mods_dir: &Path, target_id: &str) -> CmdResult<()> {
    let enabled = serde_json::to_string(&enabled_mod_ids(mods_dir)?).map_err(err)?;
    db.execute(
        "UPDATE profiles SET enabled_mods = ?1 WHERE game = ?2 AND active = 1 AND id <> ?3",
        params![enabled, game.as_str(), target_id],
    )
    .map_err(err)?;
    Ok(())
}

#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>, game: GameId) -> CmdResult<Vec<Profile>> {
    let db = state.db();
    let mut query = db
        .prepare(
            "SELECT id, name, enabled_mods, active FROM profiles
             WHERE game = ?1 ORDER BY created_at, rowid",
        )
        .map_err(err)?;
    let rows = query.query_map([game.as_str()], profile_row).map_err(err)?;
    rows.map(|row| decode_profile(game, row.map_err(err)?))
        .collect()
}

#[tauri::command]
pub fn create_profile(
    state: State<'_, AppState>,
    game: GameId,
    name: String,
    from_current: bool,
) -> CmdResult<Profile> {
    let mods_dir = from_current
        .then(|| require_mods_dir(&state, game))
        .transpose()?;
    let mut db = state.db();
    // A profile made from the current mods describes what is on disk, so it becomes active.
    // An empty one is only a new set: it becomes active when the user switches to it.
    let profile = Profile {
        id: uuid::Uuid::new_v4().to_string(),
        game,
        name,
        enabled_mods: mods_dir
            .as_deref()
            .map(enabled_mod_ids)
            .transpose()?
            .unwrap_or_default(),
        active: from_current,
    };
    let enabled = serde_json::to_string(&profile.enabled_mods).map_err(err)?;
    let tx = db.transaction().map_err(err)?;
    if from_current {
        tx.execute(
            "UPDATE profiles SET active = 0 WHERE game = ?1 AND active = 1",
            [game.as_str()],
        )
        .map_err(err)?;
    }
    tx.execute(
        "INSERT INTO profiles (id, game, name, enabled_mods, active, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            profile.id,
            game.as_str(),
            profile.name,
            enabled,
            from_current,
            chrono::Utc::now().timestamp()
        ],
    )
    .map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(profile)
}

#[tauri::command]
pub fn switch_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    game: GameId,
    profile_id: String,
) -> CmdResult<Profile> {
    let mods_dir = require_mods_dir(&state, game)?;
    let mut db = state.db();
    save_leaving_profile(&db, game, &mods_dir, &profile_id)?;
    let tx = db.transaction().map_err(err)?;
    let row = tx
        .query_row(
            "SELECT id, name, enabled_mods, active FROM profiles WHERE game = ?1 AND id = ?2",
            params![game.as_str(), profile_id],
            profile_row,
        )
        .optional()
        .map_err(err)?
        .ok_or("Профиль не найден")?;
    let mut profile = decode_profile(game, row)?;
    let paths = mod_paths(&mods_dir)
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(err)?;

    let enabled: HashSet<_> = profile.enabled_mods.iter().map(String::as_str).collect();
    let mut errors = Vec::new();
    let mut switched = Vec::new();
    for path in paths {
        let Some(folder) = path.file_name() else {
            continue;
        };
        let folder = folder.to_string_lossy();
        let id = strip_disabled(&folder);
        let target_enabled = enabled.contains(id.as_str());
        let current_enabled = !is_disabled_name(&folder);
        if target_enabled == current_enabled {
            continue;
        }
        if find_mod_path(&mods_dir, &id).as_deref() != Some(path.as_path()) {
            errors.push(format!(
                "«{id}»: не удалось однозначно определить папку мода"
            ));
            continue;
        }
        match set_enabled_on_disk(&mods_dir, &id, target_enabled) {
            Ok(_) => switched.push((id, current_enabled)),
            Err(error) => errors.push(format!("«{id}»: {error}")),
        }
    }

    if !errors.is_empty() {
        // Half a profile is worse than none: put the mods back and keep the old profile active.
        for (id, was_enabled) in switched.into_iter().rev() {
            if let Err(error) = set_enabled_on_disk(&mods_dir, &id, was_enabled) {
                errors.push(format!("«{id}»: не удалось вернуть прежнее состояние: {error}"));
            }
        }
        drop(tx);
        drop(db);
        emit_mods_changed(&app, game);
        return Err(errors.join("\n"));
    }
    tx.execute(
        "UPDATE profiles SET active = (id = ?2) WHERE game = ?1 AND (active = 1 OR id = ?2)",
        params![game.as_str(), profile_id],
    )
    .map_err(err)?;
    tx.commit().map_err(err)?;
    drop(db);
    emit_mods_changed(&app, game);
    profile.active = true;
    Ok(profile)
}

#[tauri::command]
pub fn rename_profile(
    state: State<'_, AppState>,
    game: GameId,
    profile_id: String,
    name: String,
) -> CmdResult<()> {
    let changed = state
        .db()
        .execute(
            "UPDATE profiles SET name = ?1 WHERE game = ?2 AND id = ?3",
            params![name, game.as_str(), profile_id],
        )
        .map_err(err)?;
    if changed == 0 {
        return Err("Профиль не найден".into());
    }
    Ok(())
}

#[tauri::command]
pub fn delete_profile(
    state: State<'_, AppState>,
    game: GameId,
    profile_id: String,
) -> CmdResult<()> {
    state
        .db()
        .execute(
            "DELETE FROM profiles WHERE game = ?1 AND id = ?2",
            params![game.as_str(), profile_id],
        )
        .map_err(err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_profile_being_left_keeps_changes_made_outside_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let mods_dir = dir.path().join("Mods");
        fs::create_dir_all(mods_dir.join("Foo")).unwrap();
        fs::create_dir(mods_dir.join("DISABLED_Bar")).unwrap();
        let db = crate::db::open(&dir.path().join("profiles.db")).unwrap();
        db.execute_batch(
            "INSERT INTO profiles VALUES
             ('current', 'zzz', 'Current', '[\"Bar\"]', 1, 0),
             ('target', 'zzz', 'Target', '[]', 0, 0);",
        )
        .unwrap();
        // Bar was switched off and Foo on in Explorer.
        save_leaving_profile(&db, GameId::Zzz, &mods_dir, "target").unwrap();
        let stored = |id: &str| -> String {
            db.query_row("SELECT enabled_mods FROM profiles WHERE id = ?1", [id], |row| row.get(0)).unwrap()
        };
        assert_eq!(stored("current"), r#"["Foo"]"#);
        assert_eq!(stored("target"), "[]");
        // Re-applying the active profile restores it instead of overwriting it.
        db.execute("UPDATE profiles SET enabled_mods = '[\"Bar\"]' WHERE id = 'current'", []).unwrap();
        save_leaving_profile(&db, GameId::Zzz, &mods_dir, "current").unwrap();
        assert_eq!(stored("current"), r#"["Bar"]"#);
    }
}

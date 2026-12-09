//! RabbitFX (glow / decensor shader library for ZZZ mods): checks for the library itself and
//! the format fix of its official "RabbitFX Fixer" (GameBanana 531649), done natively so nothing
//! has to be downloaded and executed.
//!
//! The fixer rewrites old `ps-t17 = ResourceX` / `ps-t18 = ResourceX` (and RabbitFX resources
//! without `ref`) to `Resource\RabbitFX\GlowMap = ref ResourceX` ..., keeping the original next to
//! the file as `DISABLED_RABBITFXBACKUP_<name>.ini` (its own `--restore` understands these copies).

use crate::conflicts::decode_ini;
use crate::library;
use crate::models::{CmdResult, GameId};
use crate::state::AppState;
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::State;
use walkdir::WalkDir;

const BACKUP_PREFIX: &str = "DISABLED_RABBITFXBACKUP_";

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RabbitFxStatus {
    /// Checks run for this game (the fixer is made for ZZZ).
    pub supported: bool,
    /// Enabled mods that are RabbitFX itself (`namespace = RabbitFX`). More than one crashes the game.
    pub cores: Vec<String>,
    /// Enabled mods that use RabbitFX.
    pub dependents: Vec<String>,
    /// Enabled mods with lines in the old format.
    pub outdated: Vec<String>,
    pub outdated_lines: usize,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RabbitFxFixReport {
    pub files: usize,
    pub lines: usize,
    pub mods: Vec<String>,
    /// Files that needed a fix but could not be written back in their encoding.
    pub skipped: Vec<String>,
}

/// New form of one line, if the fixer would change it.
fn fix_line(line: &str) -> Option<String> {
    let indent = &line[..line.len() - line.trim_start().len()];
    let (field, value) = line.trim_start().split_once('=')?;
    let value = value.trim_start();
    if !value.get(..8)?.eq_ignore_ascii_case("resource") {
        return None;
    }
    let target = match field.trim().to_ascii_lowercase().as_str() {
        "ps-t17" | "resource\\rabbitfx\\glowmap" => "GlowMap",
        "ps-t18" | "resource\\rabbitfx\\fxmap" => "FXMap",
        "resource\\rabbitfx\\diffuse" => "Diffuse",
        "resource\\rabbitfx\\lightmap" => "Lightmap",
        "resource\\rabbitfx\\materialmap" => "Materialmap",
        "resource\\rabbitfx\\stockingmap" => "Stockingmap",
        _ => return None,
    };
    Some(format!("{indent}Resource\\RabbitFX\\{target} = ref {value}"))
}

/// Fixed text and the number of changed lines.
fn fix_text(text: &str) -> (String, usize) {
    let mut changed = 0;
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        match fix_line(body) {
            Some(fixed) => {
                changed += 1;
                out.push_str(&fixed);
                out.push_str(&line[body.len()..]);
            }
            None => out.push_str(line),
        }
    }
    (out, changed)
}

/// Active .ini files of a mod, the way the fixer walks them (backups and disabled files skipped).
fn ini_files(root: &Path) -> impl Iterator<Item = PathBuf> {
    WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            name.ends_with(".ini") && !name.starts_with("disabled") && !name.starts_with("desktop")
        })
        .map(walkdir::DirEntry::into_path)
}

#[derive(Default)]
struct ModFacts {
    core: bool,
    uses: bool,
    outdated_lines: usize,
}

fn mod_facts(root: &Path) -> ModFacts {
    let mut facts = ModFacts::default();
    for path in ini_files(root) {
        let Ok(bytes) = fs::read(&path) else { continue };
        let (text, _) = decode_ini(&bytes);
        let lower = text.to_ascii_lowercase();
        let is_core = lower.lines().any(|line| {
            line.split_once('=').is_some_and(|(field, value)| {
                field.trim() == "namespace" && value.split(';').next().unwrap_or_default().trim() == "rabbitfx"
            })
        });
        facts.core |= is_core;
        facts.uses |= !is_core && lower.contains("rabbitfx\\");
        facts.outdated_lines += fix_text(&text).1;
    }
    facts.uses |= facts.outdated_lines > 0 && !facts.core;
    facts
}

fn status(mods_dir: &Path) -> RabbitFxStatus {
    let mut status = RabbitFxStatus { supported: true, ..RabbitFxStatus::default() };
    for installed in library::scan_mods(mods_dir).into_iter().filter(|m| m.enabled) {
        let facts = mod_facts(Path::new(&installed.path));
        if facts.core {
            status.cores.push(installed.name.clone());
        }
        if facts.uses {
            status.dependents.push(installed.name.clone());
        }
        if facts.outdated_lines > 0 {
            status.outdated.push(installed.name);
            status.outdated_lines += facts.outdated_lines;
        }
    }
    status
}

#[tauri::command(async)]
pub fn rabbitfx_status(state: State<'_, AppState>, game: GameId) -> CmdResult<RabbitFxStatus> {
    if game != GameId::Zzz {
        return Ok(RabbitFxStatus::default());
    }
    let Some(mods_dir) = crate::games::mods_dir(&state, game) else {
        return Ok(RabbitFxStatus::default());
    };
    Ok(status(&mods_dir))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let directory = path.parent().ok_or_else(|| std::io::Error::other("Нет папки файла"))?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    file.write_all(bytes)?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn fix_mods(mods_dir: &Path) -> RabbitFxFixReport {
    let mut report = RabbitFxFixReport::default();
    // Like the official fixer: every mod, disabled ones too, so enabling them later just works.
    for installed in library::scan_mods(mods_dir) {
        let mut touched = false;
        for path in ini_files(Path::new(&installed.path)) {
            let Ok(bytes) = fs::read(&path) else { continue };
            let (text, encoding) = decode_ini(&bytes);
            let (fixed, lines) = fix_text(&text);
            if lines == 0 {
                continue;
            }
            let display = path.strip_prefix(mods_dir).unwrap_or(&path).display().to_string();
            let round_trips = encoding.encode(&text).as_deref() == Some(&bytes[..]);
            let Some(updated) = encoding.encode(&fixed).filter(|_| round_trips) else {
                report.skipped.push(display);
                continue;
            };
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let backup = path.with_file_name(format!("{BACKUP_PREFIX}{name}"));
            // Keep the oldest copy: it is the real original if the mod was fixed before.
            if !backup.exists() && fs::write(&backup, &bytes).is_err() {
                report.skipped.push(display);
                continue;
            }
            if write_atomic(&path, &updated).is_err() {
                report.skipped.push(display);
                continue;
            }
            report.files += 1;
            report.lines += lines;
            touched = true;
        }
        if touched {
            report.mods.push(installed.name);
        }
    }
    report
}

#[tauri::command(async)]
pub fn rabbitfx_fix(state: State<'_, AppState>, game: GameId) -> CmdResult<RabbitFxFixReport> {
    if game != GameId::Zzz {
        return Err("Фикс RabbitFX нужен только для ZZZ".into());
    }
    let mods_dir = crate::games::require_mods_dir(&state, game)?;
    Ok(fix_mods(&mods_dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_old_lines_like_the_official_fixer() {
        assert_eq!(fix_line("ps-t17 = ResourceGlow").as_deref(), Some("Resource\\RabbitFX\\GlowMap = ref ResourceGlow"));
        assert_eq!(fix_line("  PS-T18=resourceFX ; c").as_deref(), Some("  Resource\\RabbitFX\\FXMap = ref resourceFX ; c"));
        assert_eq!(
            fix_line("Resource\\RabbitFX\\Lightmap = ResourceLM").as_deref(),
            Some("Resource\\RabbitFX\\Lightmap = ref ResourceLM")
        );
        assert_eq!(fix_line("Resource\\RabbitFX\\GlowMap = ref ResourceGlow"), None);
        assert_eq!(fix_line("ps-t17 = null"), None);
        assert_eq!(fix_line("ps-t0 = ResourceDiffuse"), None);
        assert_eq!(fix_line("; ps-t17 = ResourceGlow"), None);
    }

    #[test]
    fn fixes_mods_keeps_line_endings_and_the_first_backup() {
        let root = tempfile::tempdir().unwrap();
        let core = root.path().join("RabbitFX");
        fs::create_dir(&core).unwrap();
        fs::write(core.join("RabbitFX.ini"), "namespace = RabbitFX\r\n[KeyCensor]\r\nkey = \\\r\n").unwrap();
        let glow = root.path().join("DISABLED_Glow");
        fs::create_dir(&glow).unwrap();
        let ini = glow.join("A.ini");
        let original = "[TextureOverrideA]\r\nhash = 1\r\nps-t17 = ResourceGlow\r\nrun = CommandList\\RabbitFX\\Run\r\n";
        fs::write(&ini, original).unwrap();
        fs::write(glow.join("DISABLED_RABBITFXBACKUP_A.ini"), "older").unwrap();
        let user = root.path().join("User");
        fs::create_dir(&user).unwrap();
        fs::write(user.join("B.ini"), "[TextureOverrideB]\nps-t18 = ResourceFX\n").unwrap();

        let before = status(root.path());
        assert_eq!(before.cores, ["RabbitFX"]);
        assert_eq!(before.dependents, ["User"]); // the disabled mod does not count
        assert_eq!(before.outdated_lines, 1);

        let report = fix_mods(root.path());
        assert_eq!((report.files, report.lines), (2, 2));
        assert!(report.skipped.is_empty());
        assert_eq!(
            fs::read_to_string(&ini).unwrap(),
            "[TextureOverrideA]\r\nhash = 1\r\nResource\\RabbitFX\\GlowMap = ref ResourceGlow\r\nrun = CommandList\\RabbitFX\\Run\r\n"
        );
        assert_eq!(fs::read_to_string(glow.join("DISABLED_RABBITFXBACKUP_A.ini")).unwrap(), "older");
        assert_eq!(
            fs::read_to_string(user.join("DISABLED_RABBITFXBACKUP_B.ini")).unwrap(),
            "[TextureOverrideB]\nps-t18 = ResourceFX\n"
        );
        assert_eq!(status(root.path()).outdated_lines, 0);
        assert_eq!(fix_mods(root.path()).files, 0);
    }
}

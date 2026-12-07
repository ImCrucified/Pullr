//! Conflict detection between enabled XXMI mods.

use crate::library;
use crate::models::{err, CmdResult, Conflict, ConflictKind, GameId, Severity};
use crate::state::AppState;
use rusqlite::Connection;
use sha1::{Digest, Sha1};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::{fs, thread};
use tauri::State;
use walkdir::WalkDir;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OverrideKind {
    Texture,
    Shader,
    ShaderRegexp,
}

impl OverrideKind {
    fn accepts_hash(self, hash: &str) -> bool {
        let valid_length = match self {
            Self::Texture => hash.len() == 8,
            Self::Shader => hash.len() == 16,
            Self::ShaderRegexp => matches!(hash.len(), 8 | 16),
        };
        valid_length && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
    }
}

struct HashUse {
    hash: String,
    first_index: Option<u32>,
    // Keep source information in the parser output. Detection groups by target alone.
    #[allow(dead_code)]
    section: String,
    #[allow(dead_code)]
    kind: OverrideKind,
}

struct KeyUse {
    key: String,
    #[allow(dead_code)]
    section: String,
}

#[derive(Default)]
struct ParsedIni {
    hashes: Vec<HashUse>,
    keys: Vec<KeyUse>,
    has_mesh_override: bool,
}

enum Section<'a> {
    Override {
        name: &'a str,
        kind: OverrideKind,
        hash: Option<&'a str>,
        first_index: Option<u32>,
    },
    Key(&'a str),
    Other,
}

impl<'a> Section<'a> {
    fn new(name: &'a str) -> Self {
        let lower_name = name.to_ascii_lowercase();
        let kind = if lower_name.starts_with("textureoverride") {
            OverrideKind::Texture
        } else if lower_name.starts_with("shaderoverride") {
            OverrideKind::Shader
        } else if lower_name.starts_with("shaderregexp") {
            OverrideKind::ShaderRegexp
        } else if lower_name.starts_with("key") {
            return Self::Key(name);
        } else {
            return Self::Other;
        };

        Self::Override {
            name,
            kind,
            hash: None,
            first_index: None,
        }
    }

    fn finish(self, parsed: &mut ParsedIni) {
        if let Self::Override {
            name,
            kind,
            hash: Some(hash),
            first_index,
        } = self
        {
            parsed.hashes.push(HashUse {
                hash: hash.to_ascii_lowercase(),
                first_index,
                section: name.to_owned(),
                kind,
            });
        }
    }
}

fn decode_ini(bytes: &[u8]) -> Cow<'_, str> {
    if let Some(utf8) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(utf8);
    }
    if let Some(utf16) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let units = utf16
            .chunks(2)
            .map(|pair| match pair {
                [low, high] => u16::from_le_bytes([*low, *high]),
                _ => 0xfffd,
            })
            .collect::<Vec<_>>();
        return Cow::Owned(String::from_utf16_lossy(&units));
    }

    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => decode_gbk(bytes)
            .map(Cow::Owned)
            .unwrap_or_else(|| String::from_utf8_lossy(bytes)),
    }
}

#[cfg(windows)]
fn decode_gbk(bytes: &[u8]) -> Option<String> {
    const GBK_CODE_PAGE: u32 = 936;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            input: *const u8,
            input_len: i32,
            output: *mut u16,
            output_len: i32,
        ) -> i32;
    }

    let input_len = i32::try_from(bytes.len()).ok()?;
    // A GBK input byte produces at most one UTF-16 code unit. Flags 0 allow replacement characters.
    let mut output = vec![0; bytes.len()];
    // SAFETY: Both buffers are valid for the specified lengths and do not overlap.
    let written = unsafe {
        MultiByteToWideChar(
            GBK_CODE_PAGE,
            0,
            bytes.as_ptr(),
            input_len,
            output.as_mut_ptr(),
            input_len,
        )
    };
    (written > 0).then(|| String::from_utf16_lossy(&output[..written as usize]))
}

#[cfg(not(windows))]
fn decode_gbk(_bytes: &[u8]) -> Option<String> {
    None
}

fn normalize_key(value: &str) -> String {
    value
        .to_lowercase()
        .split_whitespace()
        .filter(|token| !matches!(*token, "no_modifiers" | "no_ctrl" | "no_alt" | "no_shift"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Full-line `;` comments, plus inline ` ; comment` tails. A `;` that is itself the whole
/// value (`key = ;` binds the semicolon key) is kept.
fn strip_comment(line: &str) -> &str {
    let line = line.trim();
    if line.starts_with(';') {
        return "";
    }
    let bytes = line.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b';' && i > 0 && bytes[i - 1].is_ascii_whitespace() {
            let before = line[..i].trim_end();
            let value_empty = before.ends_with('=');
            if !value_empty {
                return before;
            }
        }
    }
    line
}

fn parse_ini(path: &Path) -> ParsedIni {
    let mut parsed = ParsedIni::default();
    let Ok(bytes) = fs::read(path) else {
        return parsed;
    };
    let text = decode_ini(&bytes);
    let mut section = Section::Other;

    for line in text.lines() {
        let line = strip_comment(line);
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            section.finish(&mut parsed);
            section = header
                .strip_suffix(']')
                .map_or(Section::Other, |name| Section::new(name.trim()));
            continue;
        }

        // Only static INI fields matter here. Command-list control flow is not evaluated.
        let Some((field, value)) = line.split_once('=') else {
            continue;
        };
        let field = field.trim();
        let value = value.trim();
        match &mut section {
            Section::Override {
                kind,
                hash,
                first_index,
                ..
            } => {
                if field.eq_ignore_ascii_case("hash") && kind.accepts_hash(value) {
                    *hash = Some(value);
                } else if field.eq_ignore_ascii_case("match_first_index") {
                    *first_index = value.parse().ok();
                } else if *kind == OverrideKind::Texture
                    && ["this", "ib", "vb0"]
                        .iter()
                        .any(|slot| field.eq_ignore_ascii_case(slot))
                    && !value.is_empty()
                {
                    parsed.has_mesh_override = true;
                }
            }
            Section::Key(name)
                if field.eq_ignore_ascii_case("key") || field.eq_ignore_ascii_case("back") =>
            {
                let key = normalize_key(value);
                if !key.is_empty() {
                    parsed.keys.push(KeyUse {
                        key,
                        section: (*name).to_owned(),
                    });
                }
            }
            _ => {}
        }
    }
    section.finish(&mut parsed);
    parsed
}

type HashTarget = (String, Option<u32>);

#[derive(Default)]
struct ModUses {
    hashes: Vec<HashTarget>,
    keys: HashSet<String>,
    gb_id: Option<u64>,
    has_mesh_override: bool,
}

fn read_mod_uses(path: &Path) -> ModUses {
    let mut uses = ModUses {
        gb_id: library::read_meta(path).gb_id,
        ..ModUses::default()
    };
    let entries = WalkDir::new(path)
        .into_iter()
        .filter_entry(|entry| !library::is_disabled_name(&entry.file_name().to_string_lossy()))
        .filter_map(Result::ok);

    for file in entries {
        let is_ini = file
            .path()
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ini"));
        if !file.file_type().is_file() || !is_ini {
            continue;
        }
        let parsed = parse_ini(file.path());
        uses.has_mesh_override |= parsed.has_mesh_override;
        uses.hashes.extend(
            parsed
                .hashes
                .into_iter()
                .map(|hash_use| (hash_use.hash, hash_use.first_index)),
        );
        uses.keys
            .extend(parsed.keys.into_iter().map(|key_use| key_use.key));
    }

    uses.hashes.sort_unstable();
    uses.hashes.dedup();
    uses
}

fn read_mods_in_parallel(mods: &[&(String, PathBuf)]) -> Vec<ModUses> {
    let worker_count = thread::available_parallelism().map_or(1, |count| count.get().min(12));
    let chunk_size = mods.len().div_ceil(worker_count);
    let mut uses = Vec::with_capacity(mods.len());
    uses.resize_with(mods.len(), ModUses::default);
    thread::scope(|scope| {
        for (mod_chunk, use_chunk) in mods.chunks(chunk_size).zip(uses.chunks_mut(chunk_size)) {
            scope.spawn(move || {
                for (entry, mod_uses) in mod_chunk.iter().zip(use_chunk) {
                    *mod_uses = read_mod_uses(&entry.1);
                }
            });
        }
    });
    uses
}

fn hash_detail((hash, first_index): &HashTarget) -> String {
    match first_index {
        Some(index) => format!("{hash} (match_first_index = {index})"),
        None => hash.clone(),
    }
}

fn conflict(
    kind: ConflictKind,
    severity: Severity,
    mods: Vec<String>,
    mut details: Vec<String>,
    title: String,
) -> Conflict {
    details.sort_unstable();
    details.dedup();
    let kind_id = match kind {
        ConflictKind::Hash => "hash",
        ConflictKind::KeyBinding => "keyBinding",
        ConflictKind::Duplicate => "duplicate",
    };
    // Mod IDs are Windows folder names. NUL separates entries without colliding with those names.
    let identity = format!("{kind_id}|{}|{}", mods.join("\0"), details.join("\0"));
    let digest = Sha1::digest(identity.as_bytes());
    Conflict {
        id: hex::encode(&digest[..8]),
        kind,
        severity,
        mods,
        details,
        title,
        ignored: false,
    }
}

fn record_duplicates(
    duplicates: &mut HashMap<[usize; 2], Vec<String>>,
    group: &[usize],
    details: &[String],
) {
    for (index, &first) in group.iter().enumerate() {
        for &second in &group[index + 1..] {
            duplicates
                .entry([first, second])
                .or_default()
                .extend_from_slice(details);
        }
    }
}

/// Pure detection over (mod_id, mod_path) pairs of enabled mods. No DB access.
pub fn detect(mods: &[(String, PathBuf)]) -> Vec<Conflict> {
    let mut mods: Vec<_> = mods
        .iter()
        .filter(|(_, path)| {
            !path
                .file_name()
                .is_some_and(|name| library::is_disabled_name(&name.to_string_lossy()))
        })
        .collect();
    mods.sort_unstable();
    mods.dedup_by(|left, right| left.0 == right.0);
    if mods.len() < 2 {
        return Vec::new();
    }

    let uses = read_mods_in_parallel(&mods);
    let mut hash_groups: HashMap<&HashTarget, Vec<usize>> = HashMap::new();
    let mut key_groups: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut gb_groups: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut signatures: HashMap<&[HashTarget], Vec<usize>> = HashMap::new();
    for (index, uses) in uses.iter().enumerate() {
        for hash in &uses.hashes {
            hash_groups.entry(hash).or_default().push(index);
        }
        for key in &uses.keys {
            key_groups.entry(key).or_default().push(index);
        }
        if let Some(gb_id) = uses.gb_id {
            gb_groups.entry(gb_id).or_default().push(index);
        }
        // Three different hash values are required, even when one hash targets multiple indices.
        let changes = uses.hashes.windows(2).filter(|pair| pair[0].0 != pair[1].0);
        if changes.take(2).count() == 2 {
            signatures.entry(&uses.hashes).or_default().push(index);
        }
    }

    let mut duplicates = HashMap::new();
    for (gb_id, group) in gb_groups.into_iter().filter(|(_, group)| group.len() > 1) {
        record_duplicates(&mut duplicates, &group, &[format!("GameBanana #{gb_id}")]);
    }
    for (hashes, group) in signatures.into_iter().filter(|(_, group)| group.len() > 1) {
        let details: Vec<_> = hashes.iter().map(hash_detail).collect();
        record_duplicates(&mut duplicates, &group, &details);
    }

    let mut by_mod_set: HashMap<Vec<usize>, Vec<String>> = HashMap::new();
    for (hash, group) in hash_groups {
        match group.as_slice() {
            [] | [_] => continue,
            &[first, second] if duplicates.contains_key(&[first, second]) => continue,
            _ => by_mod_set.entry(group).or_default().push(hash_detail(hash)),
        }
    }

    let mod_ids = |group: &[usize]| group.iter().map(|&index| mods[index].0.clone()).collect();
    let mut conflicts = Vec::new();
    for (pair, details) in duplicates {
        conflicts.push(conflict(
            ConflictKind::Duplicate,
            Severity::Error,
            mod_ids(&pair),
            details,
            "Мод установлен дважды".into(),
        ));
    }
    for (group, details) in by_mod_set {
        // Libraries often hook shared hashes only to run commands. Without a TextureOverride
        // that replaces a mesh/texture anywhere in the mod, treat the overlap as a warning.
        let severity = if group.iter().any(|&index| !uses[index].has_mesh_override) {
            Severity::Warning
        } else {
            Severity::Error
        };
        let title = format!(
            "Одинаковые хеши в {} модах ({} шт.)",
            group.len(),
            details.len()
        );
        conflicts.push(conflict(
            ConflictKind::Hash,
            severity,
            mod_ids(&group),
            details,
            title,
        ));
    }
    for (key, group) in key_groups.into_iter().filter(|(_, group)| group.len() > 1) {
        conflicts.push(conflict(
            ConflictKind::KeyBinding,
            Severity::Warning,
            mod_ids(&group),
            vec![key.to_owned()],
            format!("Одна клавиша «{key}» в {} модах", group.len()),
        ));
    }
    conflicts.sort_unstable_by(|a, b| {
        (a.severity == Severity::Warning)
            .cmp(&(b.severity == Severity::Warning))
            .then_with(|| b.details.len().cmp(&a.details.len()))
            .then_with(|| a.id.cmp(&b.id))
    });
    conflicts
}

fn mark_ignored(db: &Connection, game: GameId, conflicts: &mut [Conflict]) -> rusqlite::Result<()> {
    let mut query = db.prepare("SELECT conflict_id FROM conflict_ignores WHERE game = ?1")?;
    let ids = query
        .query_map([game.as_str()], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<HashSet<_>>>()?;
    for conflict in conflicts {
        conflict.ignored = ids.contains(&conflict.id);
    }
    Ok(())
}

#[tauri::command]
pub fn scan_conflicts(state: State<'_, AppState>, game: GameId) -> CmdResult<Vec<Conflict>> {
    let mods_dir = crate::games::require_mods_dir(&state, game)?;
    let mods: Vec<_> = library::scan_mods(&mods_dir)
        .into_iter()
        .filter(|installed| installed.enabled)
        .map(|installed| (installed.id, PathBuf::from(installed.path)))
        .collect();
    let mut conflicts = detect(&mods);
    mark_ignored(&state.db(), game, &mut conflicts)
        .map_err(|error| err(format!("Не удалось прочитать список исключений: {error}")))?;
    Ok(conflicts)
}

fn set_ignored(
    db: &Connection,
    game: GameId,
    conflict_id: &str,
    ignored: bool,
) -> rusqlite::Result<()> {
    let sql = if ignored {
        "INSERT INTO conflict_ignores (game, conflict_id) VALUES (?1, ?2) ON CONFLICT DO NOTHING"
    } else {
        "DELETE FROM conflict_ignores WHERE game = ?1 AND conflict_id = ?2"
    };
    db.execute(sql, [game.as_str(), conflict_id])?;
    Ok(())
}

#[tauri::command]
pub fn ignore_conflict(
    state: State<'_, AppState>,
    game: GameId,
    conflict_id: String,
    ignored: bool,
) -> CmdResult<()> {
    set_ignored(&state.db(), game, &conflict_id, ignored)
        .map_err(|error| err(format!("Не удалось обновить список исключений: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ModMeta;
    use std::fmt::Write as _;
    use std::io;
    use std::time::Instant;

    const MESH: &str =
        "[TextureOverrideCyreneHeadADiffuse]\nhash = 94281d71\nthis = ResourceHead\n";

    fn fixture(root: &Path, name: &str, ini: &str) -> (String, PathBuf) {
        let path = root.join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("mod.ini"), ini).unwrap();
        (name.to_owned(), path)
    }

    #[test]
    fn two_mods_with_the_same_mesh_hash() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", MESH);
        let b = fixture(root.path(), "B", MESH);
        let found = detect(&[a, b]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::Hash);
        assert_eq!(found[0].severity, Severity::Error);
        assert_eq!(found[0].mods, ["A", "B"]);
        assert_eq!(found[0].details, ["94281d71"]);
        assert_eq!(found[0].title, "Одинаковые хеши в 2 модах (1 шт.)");
        assert!(!found[0].ignored);
    }

    #[test]
    fn different_first_indices_are_separate_targets() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", &format!("{MESH}match_first_index = 0"));
        let b = fixture(
            root.path(),
            "B",
            &format!("{MESH}match_first_index = 12345"),
        );
        let c = fixture(root.path(), "C", MESH);
        assert!(detect(&[a, b, c]).is_empty());
    }

    #[test]
    fn disabled_files_and_subtrees_are_ignored() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", MESH);
        let b = fixture(root.path(), "B", "");
        fs::write(b.1.join("DISABLED_x.ini"), MESH).unwrap();
        let disabled = b.1.join("dIsAbLeD简").join("deep");
        fs::create_dir_all(&disabled).unwrap();
        fs::write(disabled.join("active.ini"), MESH).unwrap();
        let c = fixture(root.path(), "disabled_C", MESH);
        assert!(detect(&[a, b, c]).is_empty());
    }

    #[test]
    fn nested_ini_paths_support_fullwidth_and_cyrillic_names() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "Hide UI＆UID", MESH);
        let b = fixture(root.path(), "Мод", "");
        let nested = b.1.join("2-简 武器鎏光");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("голова.InI"), MESH).unwrap();
        let found = detect(&[a, b]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].mods, ["Hide UI＆UID", "Мод"]);
    }

    #[test]
    fn normalizes_key_and_back_bindings() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(
            root.path(),
            "A",
            "[KeyA]\nkey = VK_UP\nback = CTRL x\nkey = vk_up\nkey = no_ctrl\n",
        );
        let b = fixture(
            root.path(),
            "B",
            "[kEyB]\nKEY = no_modifiers  vk_up\nBACK = No_Ctrl NO_ALT no_shift\tcTrL X ; toggle\n",
        );
        let found = detect(&[a, b]);
        assert_eq!(found.len(), 2);
        assert!(found
            .iter()
            .all(|item| item.kind == ConflictKind::KeyBinding
                && item.severity == Severity::Warning
                && item.mods == ["A", "B"]));
        assert!(found.iter().any(|item| item.details == ["ctrl x"]));
        assert!(found
            .iter()
            .any(|item| item.title == "Одна клавиша «vk_up» в 2 модах"));
    }

    #[test]
    fn decodes_lossy_utf16_le_with_bom() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", MESH);
        let b = fixture(root.path(), "B", "");
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(
            MESH.replace("CyreneHeadADiffuse", "材质")
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        bytes.push(0x00);
        let path = b.1.join("mod.ini");
        fs::write(&path, bytes).unwrap();
        assert_eq!(parse_ini(&path).hashes[0].section, "TextureOverride材质");
        let found = detect(&[a, b]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].details, ["94281d71"]);
    }

    #[cfg(windows)]
    #[test]
    fn decodes_legacy_gbk_with_invalid_trailing_byte() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("gbk.ini");
        fs::write(
            &path,
            b"[TextureOverride\xb2\xe2\xca\xd4]\nhash = 94281d71\n; invalid tail \x81",
        )
        .unwrap();
        let parsed = parse_ini(&path);
        assert_eq!(parsed.hashes.len(), 1);
        assert_eq!(parsed.hashes[0].section, "TextureOverride测试");
        assert_eq!(parsed.hashes[0].hash, "94281d71");
    }

    #[test]
    fn parses_only_relevant_sections_from_utf8_bom() {
        let root = tempfile::tempdir().unwrap();
        let contents = concat!(
            "\u{feff}[sHaDeRoVeRrIdE光] ; upper-case fields\n",
            "MATCH_FIRST_INDEX = 12\nHASH = ABCDEF0123456789 ; inline comment\n",
            "[ShaderRegexpOther]\nhash = 00000001\n",
            "[TextureOverrideInvalid]\nhash = 94281d7z\n",
            "[Constants]\nhash = 94281d71\nkey = vk_q\n",
            "[Present]\nthis = Resource\n",
            "[CommandListA]\nhash = 94281d71\n",
            "[KeyA]\nkey = '\n",
        );
        let (_, path) = fixture(root.path(), "A", contents);
        let parsed = parse_ini(&path.join("mod.ini"));
        assert!(!parsed.has_mesh_override);
        assert_eq!(parsed.hashes.len(), 2);
        assert_eq!(parsed.hashes[0].kind, OverrideKind::Shader);
        assert_eq!(parsed.hashes[0].hash, "abcdef0123456789");
        assert_eq!(parsed.hashes[0].first_index, Some(12));
        assert_eq!(parsed.hashes[1].kind, OverrideKind::ShaderRegexp);
        assert_eq!(parsed.keys.len(), 1);
        assert_eq!(parsed.keys[0].key, "'");
        assert_eq!(parsed.keys[0].section, "KeyA");
    }

    #[test]
    fn shared_gamebanana_id_replaces_hash_conflict_for_the_pair() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", MESH);
        let b = fixture(root.path(), "B", MESH);
        let meta = ModMeta {
            gb_id: Some(123),
            ..ModMeta::default()
        };
        library::write_meta(&a.1, &meta).unwrap();
        library::write_meta(&b.1, &meta).unwrap();
        let found = detect(&[a, b]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].mods, ["A", "B"]);
        assert_eq!(found[0].kind, ConflictKind::Duplicate);
        assert_eq!(found[0].severity, Severity::Error);
        assert_eq!(found[0].title, "Мод установлен дважды");
        assert_eq!(found[0].details, ["GameBanana #123"]);
    }

    #[test]
    fn three_mods_sharing_a_hash_have_one_conflict() {
        let root = tempfile::tempdir().unwrap();
        let mods = ["C", "A", "B"].map(|name| fixture(root.path(), name, MESH));
        let found = detect(&mods);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::Hash);
        assert_eq!(found[0].mods, ["A", "B", "C"]);
        assert_eq!(found[0].details, ["94281d71"]);
    }

    #[test]
    fn duplicate_pair_does_not_hide_a_three_mod_overlap() {
        let root = tempfile::tempdir().unwrap();
        let mods = ["C", "A", "B"].map(|name| fixture(root.path(), name, MESH));
        for (_, path) in &mods[1..] {
            let meta = ModMeta {
                gb_id: Some(456),
                ..ModMeta::default()
            };
            library::write_meta(path, &meta).unwrap();
        }
        let found = detect(&mods);
        assert_eq!(found.len(), 2);
        assert!(found
            .iter()
            .any(|item| item.kind == ConflictKind::Hash && item.mods == ["A", "B", "C"]));
        assert!(found
            .iter()
            .any(|item| item.kind == ConflictKind::Duplicate && item.mods == ["A", "B"]));
    }

    #[test]
    fn identical_hash_signatures_are_duplicates_regardless_of_section_order() {
        let root = tempfile::tempdir().unwrap();
        let second = "[TextureOverrideB]\nhash = 00000002\nmatch_first_index = 2\n";
        let third = "[TextureOverrideC]\nhash = 00000003\n";
        let a = fixture(root.path(), "A", &format!("{MESH}{second}{third}"));
        let b = fixture(
            root.path(),
            "B",
            &format!("{third}{second}match_index_count = 9\n{MESH}"),
        );
        fs::write(b.1.join("repeat.ini"), MESH).unwrap();
        let found = detect(&[a, b]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::Duplicate);
        assert_eq!(
            found[0].details,
            ["00000002 (match_first_index = 2)", "00000003", "94281d71"]
        );
    }

    #[test]
    fn three_targets_for_one_hash_do_not_form_a_duplicate_signature() {
        let root = tempfile::tempdir().unwrap();
        let contents: String = (0..3)
            .map(|index| format!("{MESH}match_first_index = {index}\n"))
            .collect();
        let a = fixture(root.path(), "A", &contents);
        let b = fixture(root.path(), "B", &contents);
        let found = detect(&[a, b]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::Hash);
        assert_eq!(found[0].details.len(), 3);
    }

    #[test]
    fn texture_override_without_a_replacement_is_a_library_warning() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", MESH);
        let b = fixture(
            root.path(),
            "B",
            "[TextureOverrideHook]\nhash = 94281d71\nif $enabled == 1\nrun = CommandListHook\n$seen = 1\nendif\n[ShaderOverrideOther]\nib = ResourceFoo\n",
        );
        let found = detect(&[a, b]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::Hash);
        assert_eq!(found[0].severity, Severity::Warning);
    }

    #[test]
    fn merges_hashes_by_mod_set_and_keeps_stable_ids_and_sort_order() {
        let root = tempfile::tempdir().unwrap();
        let shared_two = "[TextureOverrideB]\nhash = 00000002\nmatch_first_index = 4\n";
        let shared_three = "[TextureOverrideC]\nhash = 00000003\n";
        let keys = "[KeyA]\nkey = vk_up\n";
        let mods = [
            fixture(
                root.path(),
                "A",
                &format!("{MESH}{shared_two}{shared_three}{keys}"),
            ),
            fixture(
                root.path(),
                "B",
                &format!("{shared_two}{MESH}{shared_three}[TextureOverrideD]\nhash = 00000004\n"),
            ),
            fixture(
                root.path(),
                "C",
                &format!("{shared_three}ib = ResourceBody\n{keys}"),
            ),
        ];
        let before = detect(&mods);
        assert_eq!(before.len(), 3);
        assert_eq!(before[0].kind, ConflictKind::Hash);
        assert_eq!(before[0].severity, Severity::Error);
        assert_eq!(before[0].mods, ["A", "B"]);
        assert_eq!(
            before[0].details,
            ["00000002 (match_first_index = 4)", "94281d71"]
        );
        assert_eq!(before[1].kind, ConflictKind::Hash);
        assert_eq!(before[1].severity, Severity::Error);
        assert_eq!(before[1].mods, ["A", "B", "C"]);
        assert_eq!(before[2].kind, ConflictKind::KeyBinding);
        assert_eq!(before[2].severity, Severity::Warning);
        let mut reversed = mods;
        reversed.reverse();
        let after = detect(&reversed);
        let ids = |items: &[Conflict]| items.iter().map(|item| item.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&before), ids(&after));
        assert!(before.iter().all(
            |item| item.id.len() == 16 && item.id.bytes().all(|byte| byte.is_ascii_hexdigit())
        ));
    }

    #[test]
    fn ignore_state_is_per_game_and_idempotent() {
        let root = tempfile::tempdir().unwrap();
        let db = crate::db::open(&root.path().join("conflicts.db")).unwrap();
        let a = fixture(root.path(), "A", MESH);
        let b = fixture(root.path(), "B", MESH);
        let mut found = detect(&[a, b]);
        let id = found[0].id.clone();
        set_ignored(&db, GameId::Zzz, &id, true).unwrap();
        set_ignored(&db, GameId::Zzz, &id, true).unwrap();
        mark_ignored(&db, GameId::Zzz, &mut found).unwrap();
        assert!(found[0].ignored);
        mark_ignored(&db, GameId::Hsr, &mut found).unwrap();
        assert!(!found[0].ignored);
        set_ignored(&db, GameId::Hsr, &id, true).unwrap();
        set_ignored(&db, GameId::Zzz, &id, false).unwrap();
        set_ignored(&db, GameId::Zzz, &id, false).unwrap();
        mark_ignored(&db, GameId::Zzz, &mut found).unwrap();
        assert!(!found[0].ignored);
        mark_ignored(&db, GameId::Hsr, &mut found).unwrap();
        assert!(found[0].ignored);
    }

    #[test]
    #[ignore = "timed synthetic scan of 200 mods"]
    fn scan_two_hundred_mods() {
        const MOD_COUNT: usize = 200;
        const FILES_PER_MOD: usize = 16;
        const HASHES_PER_FILE: usize = 24;
        const SHARED_HASHES: usize = 8;

        let root = tempfile::tempdir().unwrap();
        let mut mods = Vec::new();
        for mod_index in 0..MOD_COUNT {
            let name = format!("mod-{mod_index:03}");
            let path = root.path().join(&name);
            fs::create_dir(&path).unwrap();
            for file_index in 0..FILES_PER_MOD {
                let mut contents = String::new();
                for hash_index in 0..HASHES_PER_FILE {
                    let hash = if file_index == 0 && hash_index < SHARED_HASHES {
                        hash_index
                    } else {
                        SHARED_HASHES
                            + (mod_index * FILES_PER_MOD + file_index) * HASHES_PER_FILE
                            + hash_index
                    };
                    writeln!(
                        contents,
                        "[TextureOverride{hash:08x}]\nhash = {hash:08x}\nthis = Resource"
                    )
                    .unwrap();
                }
                fs::write(path.join(format!("{file_index:02}.ini")), contents).unwrap();
            }
            mods.push((name, path));
        }

        let start = Instant::now();
        let found = detect(&mods);
        println!(
            "{MOD_COUNT} модов, {} INI, {} записей о хешах | {} мс",
            MOD_COUNT * FILES_PER_MOD,
            MOD_COUNT * FILES_PER_MOD * HASHES_PER_FILE,
            start.elapsed().as_millis()
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::Hash);
        assert_eq!(found[0].severity, Severity::Error);
        assert_eq!(found[0].mods.len(), MOD_COUNT);
        assert_eq!(found[0].details.len(), SHARED_HASHES);
    }

    #[test]
    #[ignore = "read-only smoke test of local XXMI Launcher folders"]
    fn real_xxmi_mods_read_only() -> io::Result<()> {
        let Some(appdata) = std::env::var_os("APPDATA") else {
            println!("APPDATA не задана");
            return Ok(());
        };
        let root = PathBuf::from(appdata).join("XXMI Launcher");
        for importer in ["ZZMI", "SRMI", "EFMI"] {
            let folder = root.join(importer).join("Mods");
            let entries = match fs::read_dir(folder) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    println!("{importer} | папка Mods отсутствует");
                    continue;
                }
                Err(error) => return Err(error),
            };
            let mut mods = Vec::new();
            for entry in entries {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if !library::is_disabled_name(&name) && entry.path().is_dir() {
                    mods.push((name, entry.path()));
                }
            }

            let start = Instant::now();
            let found = detect(&mods);
            let mut hashes = 0;
            let mut key_bindings = 0;
            let mut duplicates = 0;
            let mut errors = 0;
            for item in &found {
                match item.kind {
                    ConflictKind::Hash => hashes += 1,
                    ConflictKind::KeyBinding => key_bindings += 1,
                    ConflictKind::Duplicate => duplicates += 1,
                }
                errors += usize::from(item.severity == Severity::Error);
            }
            println!(
                "{importer} | модов {} | конфликтов {} | хеши {hashes} | клавиши {key_bindings} | дубликаты {duplicates} | ошибок {errors} | предупреждений {} | {} мс",
                mods.len(), found.len(), found.len() - errors, start.elapsed().as_millis()
            );
        }
        Ok(())
    }
}

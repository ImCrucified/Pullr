//! Conflict detection between enabled XXMI mods.

use crate::library;
use crate::models::{err, CmdResult, Conflict, ConflictKind, GameId, Severity};
use crate::state::AppState;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::{fs, thread};
use tauri::State;
use walkdir::WalkDir;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OverrideKind {
    Texture,
    Shader,
}

impl OverrideKind {
    fn accepts_hash(self, hash: &str) -> bool {
        let valid_length = match self {
            Self::Texture => hash.len() == 8,
            Self::Shader => hash.len() == 16,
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

#[derive(Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeySite {
    pub ini_path: String,
    pub section: String,
    pub line: u32,
    pub field: String,
    pub raw: String,
    pub normalized: String,
    /// Switched off in Pullr: the line is commented out with [`KEY_OFF`].
    #[serde(default)]
    pub disabled: bool,
    /// `type` of the key section: cycle / toggle / hold / activate (None = activate).
    #[serde(default)]
    pub action: Option<String>,
    /// First `$variable = a, b, c` of the section and how many values it cycles through.
    #[serde(default)]
    pub variable: Option<String>,
    #[serde(default)]
    pub states: Option<u32>,
    /// The section has a `condition` (usually "only while the character is on screen").
    #[serde(default)]
    pub conditional: bool,
}

/// Facts about a [Key...] section that apply to all of its key / back lines.
#[derive(Default)]
struct KeyInfo {
    action: Option<String>,
    variable: Option<String>,
    states: Option<u32>,
    conditional: bool,
}

impl KeyInfo {
    fn apply(self, sites: &mut [KeySite]) {
        for site in sites {
            site.action.clone_from(&self.action);
            site.variable.clone_from(&self.variable);
            site.states = self.states;
            site.conditional = self.conditional;
        }
    }
}

/// Prefix of a key / back line switched off in Pullr. 3DMigoto sees a comment; Pullr can restore it.
const KEY_OFF: &str = ";pullr-off ";

#[derive(Default)]
struct ParsedIni {
    hashes: Vec<HashUse>,
    keys: Vec<KeySite>,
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

pub(crate) enum IniEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Gbk,
}

impl IniEncoding {
    pub(crate) fn encode(&self, text: &str) -> Option<Vec<u8>> {
        match self {
            Self::Utf8 => Some(text.as_bytes().to_vec()),
            Self::Utf8Bom => {
                let mut bytes = vec![0xef, 0xbb, 0xbf];
                bytes.extend_from_slice(text.as_bytes());
                Some(bytes)
            }
            Self::Utf16Le => {
                let mut bytes = vec![0xff, 0xfe];
                bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
                Some(bytes)
            }
            Self::Gbk => encode_gbk(text),
        }
    }
}

pub(crate) fn decode_ini(bytes: &[u8]) -> (Cow<'_, str>, IniEncoding) {
    if let Some(utf8) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return (String::from_utf8_lossy(utf8), IniEncoding::Utf8Bom);
    }
    if let Some(utf16) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let units = utf16
            .chunks(2)
            .map(|pair| match pair {
                [low, high] => u16::from_le_bytes([*low, *high]),
                _ => 0xfffd,
            })
            .collect::<Vec<_>>();
        return (Cow::Owned(String::from_utf16_lossy(&units)), IniEncoding::Utf16Le);
    }

    match std::str::from_utf8(bytes) {
        Ok(text) => (Cow::Borrowed(text), IniEncoding::Utf8),
        Err(_) => match decode_gbk(bytes) {
            Some(text) => (Cow::Owned(text), IniEncoding::Gbk),
            None => (String::from_utf8_lossy(bytes), IniEncoding::Utf8),
        },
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

#[cfg(windows)]
fn encode_gbk(text: &str) -> Option<Vec<u8>> {
    const GBK_CODE_PAGE: u32 = 936;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WideCharToMultiByte(
            code_page: u32,
            flags: u32,
            input: *const u16,
            input_len: i32,
            output: *mut u8,
            output_len: i32,
            default_char: *const u8,
            used_default_char: *mut i32,
        ) -> i32;
    }

    let input: Vec<_> = text.encode_utf16().collect();
    let input_len = i32::try_from(input.len()).ok()?;
    let output_len = input_len.checked_mul(2)?;
    let mut output = vec![0; output_len as usize];
    // SAFETY: Both buffers are valid for the specified lengths and do not overlap.
    let written = unsafe {
        WideCharToMultiByte(
            GBK_CODE_PAGE,
            0,
            input.as_ptr(),
            input_len,
            output.as_mut_ptr(),
            output_len,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    if written <= 0 {
        return None;
    }
    output.truncate(written as usize);
    Some(output)
}

#[cfg(not(windows))]
fn encode_gbk(_text: &str) -> Option<Vec<u8>> {
    None
}

const CTRL: u8 = 1;
const ALT: u8 = 2;
const SHIFT: u8 = 4;
const MODIFIERS: [(&str, u8); 3] = [("ctrl", CTRL), ("alt", ALT), ("shift", SHIFT)];

/// A key binding as 3DMigoto checks it: the modifiers that must be held, the ones that must not
/// (`no_ctrl`, `no_modifiers`), and the key. A modifier the binding does not mention is not
/// checked at all, so `1` fires on Ctrl+1 too.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct KeyBind {
    held: u8,
    excluded: u8,
    key: String,
}

impl KeyBind {
    fn parse(value: &str) -> Self {
        let mut held = 0;
        let mut excluded = 0;
        let mut keys = Vec::new();
        for token in value.to_lowercase().split_whitespace() {
            if token == "no_modifiers" {
                excluded |= CTRL | ALT | SHIFT;
            } else if let Some(name) = token.strip_prefix("no_") {
                excluded |= modifier_bit(&canonical_key(name)).unwrap_or(0);
            } else {
                let key = canonical_key(token);
                match modifier_bit(&key) {
                    Some(bit) => held |= bit,
                    None => keys.push(key),
                }
            }
        }
        // "no_ctrl ctrl x" can never fire as written; read it as the "ctrl x" its author meant.
        Self { held, excluded: excluded & !held, key: keys.join(" ") }
    }

    fn is_empty(&self) -> bool {
        self.held == 0 && self.key.is_empty()
    }

    /// Comparable text: held modifiers in a fixed order, then the key (`no_*` dropped).
    fn normalized(&self) -> String {
        MODIFIERS
            .iter()
            .filter(|(_, bit)| self.held & bit != 0)
            .map(|(name, _)| *name)
            .chain((!self.key.is_empty()).then_some(self.key.as_str()))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Does the key pressed with exactly the `chord` modifiers held fire this binding?
    fn fires_on(&self, chord: u8) -> bool {
        self.held & !chord == 0 && self.excluded & chord == 0
    }
}

fn modifier_bit(key: &str) -> Option<u8> {
    MODIFIERS.iter().find(|(name, _)| *name == key).map(|(_, bit)| *bit)
}

/// One comparable form of a key: lowercase, `no_*` dropped, modifiers first in a fixed order,
/// no `VK_` prefix, punctuation written as its key name ("." == "vk_oem_period" == "oem_period").
fn normalize_key(value: &str) -> String {
    KeyBind::parse(value).normalized()
}

fn canonical_key(token: &str) -> String {
    // 3DMigoto takes key names with and without the VK_ prefix: "F1" == "VK_F1".
    let name = token.strip_prefix("vk_").unwrap_or(token);
    let name = match name {
        ";" => "oem_1",
        "/" => "oem_2",
        "`" => "oem_3",
        "[" => "oem_4",
        "\\" => "oem_5",
        "]" => "oem_6",
        "'" => "oem_7",
        "=" => "oem_plus",
        "-" => "oem_minus",
        "," => "oem_comma",
        "." => "oem_period",
        "control" | "lcontrol" | "rcontrol" => "ctrl",
        "menu" | "lmenu" | "rmenu" => "alt",
        "lshift" | "rshift" => "shift",
        _ => name,
    };
    name.to_owned()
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

/// A TextureOverride field that replaces what is drawn: the mesh (`this`, `ib`, `vb0`) or a
/// texture slot (`ps-t0`, `vs-t1`…). Library mods hook shared hashes only to `run` commands.
fn replaces_content(field: &str) -> bool {
    let field = field.to_ascii_lowercase();
    matches!(field.as_str(), "this" | "ib" | "vb0")
        || ["ps-t", "vs-t"].iter().any(|prefix| {
            field
                .strip_prefix(prefix)
                .is_some_and(|slot| !slot.is_empty() && slot.bytes().all(|b| b.is_ascii_digit()))
        })
}

fn key_field(field: &str) -> Option<&'static str> {
    ["key", "back"]
        .into_iter()
        .find(|name| field.eq_ignore_ascii_case(name))
}

fn parse_ini(path: &Path, root: &Path) -> io::Result<ParsedIni> {
    let mut parsed = ParsedIni::default();
    let bytes = fs::read(path)?;
    let (text, _) = decode_ini(&bytes);
    let ini_path = path.strip_prefix(root).map_err(io::Error::other)?.to_string_lossy();
    let mut section = Section::Other;
    let mut key_start = 0;
    let mut key_info = KeyInfo::default();

    for (line_number, line) in (1..=u32::MAX).zip(text.lines()) {
        if let (Section::Key(name), Some(off)) = (&section, line.trim_start().strip_prefix(KEY_OFF)) {
            if let Some((field, value)) = strip_comment(off).split_once('=') {
                if let Some(field) = key_field(field.trim()) {
                    let value = value.trim();
                    parsed.keys.push(KeySite {
                        ini_path: ini_path.to_string(),
                        section: (*name).to_owned(),
                        line: line_number,
                        field: field.to_owned(),
                        raw: value.to_owned(),
                        normalized: normalize_key(value),
                        disabled: true,
                        ..KeySite::default()
                    });
                }
            }
            continue;
        }
        let line = strip_comment(line);
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            std::mem::take(&mut key_info).apply(&mut parsed.keys[key_start..]);
            key_start = parsed.keys.len();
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
                } else if *kind == OverrideKind::Texture && replaces_content(field) && !value.is_empty() {
                    parsed.has_mesh_override = true;
                }
            }
            Section::Key(name) => {
                if let Some(field) = key_field(field) {
                    parsed.keys.push(KeySite {
                        ini_path: ini_path.to_string(),
                        section: (*name).to_owned(),
                        line: line_number,
                        field: field.to_owned(),
                        raw: value.to_owned(),
                        normalized: normalize_key(value),
                        ..KeySite::default()
                    });
                } else if field.eq_ignore_ascii_case("type") {
                    key_info.action = Some(value.to_ascii_lowercase());
                } else if field.eq_ignore_ascii_case("condition") {
                    key_info.conditional = true;
                } else if let Some(variable) = field.strip_prefix('$') {
                    if key_info.variable.is_none() {
                        // "0, 30, 60  // comment": `//` is not an INI comment, but it is not a value either.
                        let values = value.split("//").next().unwrap_or_default();
                        let count = values.split(',').filter(|v| !v.trim().is_empty()).count();
                        key_info.variable = Some(variable.to_owned());
                        key_info.states = u32::try_from(count).ok();
                    }
                }
            }
            _ => {}
        }
    }
    key_info.apply(&mut parsed.keys[key_start..]);
    section.finish(&mut parsed);
    Ok(parsed)
}

type HashTarget = (String, Option<u32>);
/// GameBanana mod and file, plus the mod's hashes.
type GbContent<'a> = ((u64, Option<u64>), &'a [HashTarget]);

#[derive(Default)]
struct ModUses {
    hashes: Vec<HashTarget>,
    keys: HashSet<KeyBind>,
    /// GameBanana mod and file: different files of one GB mod are separate add-ons, not duplicates.
    gb_id: Option<(u64, Option<u64>)>,
    has_mesh_override: bool,
}

fn mod_ini_files(path: &Path) -> impl Iterator<Item = walkdir::DirEntry> {
    WalkDir::new(path)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0 || !library::is_disabled_name(&entry.file_name().to_string_lossy())
        })
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file() && is_ini(entry.path()))
}

fn is_ini(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ini"))
}

fn read_mod_uses(path: &Path) -> ModUses {
    let meta = library::read_meta(path);
    let mut uses = ModUses {
        gb_id: meta.gb_id.map(|id| (id, meta.gb_file_id)),
        ..ModUses::default()
    };
    for file in mod_ini_files(path) {
        let Ok(parsed) = parse_ini(file.path(), path) else {
            continue;
        };
        uses.has_mesh_override |= parsed.has_mesh_override;
        uses.hashes.extend(
            parsed
                .hashes
                .into_iter()
                .map(|hash_use| (hash_use.hash, hash_use.first_index)),
        );
        uses.keys.extend(
            parsed
                .keys
                .into_iter()
                .filter(|site| !site.disabled)
                .map(|site| KeyBind::parse(&site.raw))
                .filter(|bind| !bind.is_empty()),
        );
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
pub fn detect(
    mods: &[(String, PathBuf)],
    characters: Option<&HashMap<String, String>>,
) -> Vec<Conflict> {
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
    let character_names: Vec<_> = mods
        .iter()
        .map(|(id, _)| {
            characters
                .and_then(|names| names.get(id))
                .map(|name| name.trim())
                .filter(|name| !name.is_empty() && !crate::library::is_sentinel_character(name))
                .map(str::to_lowercase)
        })
        .collect();
    let mut hash_groups: HashMap<&HashTarget, Vec<usize>> = HashMap::new();
    // Same GameBanana file *and* same content. One archive can hold several mod folders (one
    // per character or part); they share the file id but are not the same mod installed twice.
    let mut gb_groups: HashMap<GbContent<'_>, Vec<usize>> = HashMap::new();
    let mut signatures: HashMap<&[HashTarget], Vec<usize>> = HashMap::new();
    for (index, uses) in uses.iter().enumerate() {
        for hash in &uses.hashes {
            hash_groups.entry(hash).or_default().push(index);
        }
        if let Some(gb_id) = uses.gb_id {
            gb_groups.entry((gb_id, &uses.hashes)).or_default().push(index);
        }
        // Three different hash values are required, even when one hash targets multiple indices.
        let changes = uses.hashes.windows(2).filter(|pair| pair[0].0 != pair[1].0);
        if changes.take(2).count() == 2 {
            signatures.entry(&uses.hashes).or_default().push(index);
        }
    }

    // A section without match_first_index applies to every draw call of its hash, so it also
    // overlaps another mod's section for one part of it (the same hash with match_first_index).
    let whole: HashMap<&str, Vec<usize>> = hash_groups
        .iter()
        .filter(|(target, _)| target.1.is_none())
        .map(|(target, group)| (target.0.as_str(), group.clone()))
        .collect();
    for (target, group) in &mut hash_groups {
        if let (Some(_), Some(extra)) = (target.1, whole.get(target.0.as_str())) {
            group.extend(extra);
            group.sort_unstable();
            group.dedup();
        }
    }

    // Keys are compared between mods of one character. A mod without a known character takes
    // the character of the mods it shares hashes with, when they all agree.
    let mut seen_with: Vec<HashSet<&str>> = vec![HashSet::new(); mods.len()];
    for group in hash_groups.values() {
        for &index in group {
            if character_names[index].is_none() {
                seen_with[index].extend(group.iter().filter_map(|&other| character_names[other].as_deref()));
            }
        }
    }
    let key_owner: Vec<Option<&str>> = (0..mods.len())
        .map(|index| {
            character_names[index].as_deref().or_else(|| {
                let mut names = seen_with[index].iter();
                match (names.next(), names.next()) {
                    (Some(name), None) => Some(*name),
                    _ => None,
                }
            })
        })
        .collect();
    let mut binds: HashMap<(&str, &str), Vec<(usize, &KeyBind)>> = HashMap::new();
    for (index, uses) in uses.iter().enumerate() {
        if let Some(owner) = key_owner[index] {
            for bind in &uses.keys {
                binds.entry((owner, bind.key.as_str())).or_default().push((index, bind));
            }
        }
    }
    // A conflict is one key press that fires binds of two or more mods: `1` and `ctrl 1` both
    // fire on Ctrl+1, `no_ctrl 1` and `ctrl 1` never fire together.
    let mut key_groups: HashMap<(&str, String), Vec<usize>> = HashMap::new();
    for ((owner, _), list) in &binds {
        for (_, chord) in list {
            let mut group: Vec<usize> = list
                .iter()
                .filter(|(_, bind)| bind.fires_on(chord.held))
                .map(|(index, _)| *index)
                .collect();
            group.dedup(); // pushed in mod order
            if group.len() > 1 {
                key_groups.insert((owner, chord.normalized()), group);
            }
        }
    }

    let mut duplicates = HashMap::new();
    for (((gb_id, _), _), group) in gb_groups.into_iter().filter(|(_, group)| group.len() > 1) {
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
            let first = &character_names[group[0]];
            let all_known = group.iter().all(|&index| character_names[index].is_some());
            if all_known && group.iter().any(|&index| &character_names[index] != first) {
                continue;
            }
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
    // One card per set of mods sharing keys (e.g. two mods both cycling on 1..5).
    let mut keys_by_mod_set: HashMap<Vec<usize>, Vec<String>> = HashMap::new();
    for ((_, key), group) in key_groups {
        keys_by_mod_set.entry(group).or_default().push(key);
    }
    for (group, mut keys) in keys_by_mod_set {
        keys.sort_unstable();
        let title = match keys.as_slice() {
            [key] => format!("Одна клавиша «{key}» в {} модах", group.len()),
            _ => format!(
                "Одинаковые клавиши ({}) в {} модах",
                keys.iter().map(|k| format!("«{k}»")).collect::<Vec<_>>().join(", "),
                group.len()
            ),
        };
        conflicts.push(conflict(
            ConflictKind::KeyBinding,
            Severity::Warning,
            mod_ids(&group),
            keys,
            title,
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

#[tauri::command(async)]
pub fn scan_conflicts(
    state: State<'_, AppState>,
    game: GameId,
    characters: Option<HashMap<String, String>>,
) -> CmdResult<Vec<Conflict>> {
    let Some(mods_dir) = crate::games::mods_dir(&state, game) else {
        return Ok(Vec::new());
    };
    let mods: Vec<_> = library::scan_mods(&mods_dir)
        .into_iter()
        .filter(|installed| installed.enabled)
        .map(|installed| (installed.id, PathBuf::from(installed.path)))
        .collect();
    let mut conflicts = detect(&mods, characters.as_ref());
    mark_ignored(&state.db(), game, &mut conflicts)
        .map_err(|error| err(format!("Не удалось прочитать список исключений: {error}")))?;
    Ok(conflicts)
}

fn resolve_mod_path(mods_dir: &Path, mod_id: &str) -> CmdResult<PathBuf> {
    library::find_mod_path(mods_dir, mod_id).ok_or_else(|| format!("Мод «{mod_id}» не найден"))
}

/// Number of key / back bindings in a mod (for the "keys" button on mod cards).
pub fn mod_key_count(root: &Path) -> usize {
    mod_ini_files(root)
        .filter_map(|file| parse_ini(file.path(), root).ok())
        .map(|parsed| parsed.keys.len())
        .sum()
}

#[tauri::command(async)]
pub fn conflict_key_sites(
    state: State<'_, AppState>,
    game: GameId,
    mod_id: String,
) -> CmdResult<Vec<KeySite>> {
    let Some(mods_dir) = crate::games::mods_dir(&state, game) else {
        return Ok(Vec::new());
    };
    let root = resolve_mod_path(&mods_dir, &mod_id)?;
    let mut sites = Vec::new();
    for file in mod_ini_files(&root) {
        let parsed = parse_ini(file.path(), &root)
            .map_err(|error| format!("Не удалось прочитать {}: {error}", file.path().display()))?;
        sites.extend(parsed.keys);
    }
    sites.sort_unstable_by(|a, b| a.ini_path.cmp(&b.ini_path).then(a.line.cmp(&b.line)));
    Ok(sites)
}

fn resolve_mod_ini(root: &Path, relative_path: &Path) -> CmdResult<PathBuf> {
    if relative_path.has_root() || !is_ini(relative_path) {
        return Err("Укажите относительный путь к INI-файлу мода".into());
    }
    let root = root.canonicalize().map_err(|error| format!("Папка мода недоступна: {error}"))?;
    let path = root.join(relative_path).canonicalize()
        .map_err(|error| format!("INI-файл недоступен: {error}"))?;
    if !path.starts_with(&root) || !path.is_file() || !is_ini(&path) {
        return Err("Укажите INI-файл внутри папки мода".into());
    }
    Ok(path)
}

fn valid_key_value(value: &str) -> bool {
    let value = value.trim_matches(' ');
    !value.is_empty()
        && value.split(' ').filter(|token| !token.is_empty()).all(|token| {
            let token = token.to_ascii_lowercase();
            token.bytes().all(|byte| byte.is_ascii_alphanumeric())
                || matches!(token.as_str(), "no_modifiers" | "no_ctrl" | "no_alt" | "no_shift")
                || token.strip_prefix("vk_").is_some_and(|name| {
                    !name.is_empty()
                        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                })
        })
}

fn replace_key_value(bytes: &[u8], line: u32, new_value: &str) -> CmdResult<Vec<u8>> {
    if !valid_key_value(new_value) {
        return Err("Недопустимое сочетание клавиш".into());
    }
    let (text, encoding) = decode_ini(bytes);
    let Some(line_index) = line.checked_sub(1) else {
        return Err("Номер строки начинается с 1".into());
    };
    let mut lines = text.split_inclusive('\n');
    let offset = lines.by_ref().take(line_index as usize).map(str::len).sum::<usize>();
    let line = lines.next().ok_or_else(|| "Строка INI-файла не найдена".to_owned())?;
    let (field, value) = line.split_once('=').filter(|(field, _)| key_field(field.trim()).is_some())
        .ok_or_else(|| "В указанной строке нет параметра key или back".to_owned())?;
    let value = value.trim_end_matches(['\r', '\n']);
    let value_start = offset + field.len() + 1 + value.len() - value.trim_start().len();
    let value_len = strip_comment(line).split_once('=').map_or(0, |(_, value)| value.trim().len());

    // The parser tolerates damaged input. Only write when all original bytes can round-trip.
    let encoding_error = || "Не удалось сохранить исходную кодировку INI-файла".to_owned();
    if encoding.encode(&text).as_deref() != Some(bytes) {
        return Err(encoding_error());
    }
    let mut text = text.into_owned();
    text.replace_range(value_start..value_start + value_len, new_value.trim_matches(' '));
    encoding.encode(&text).ok_or_else(encoding_error)
}

/// Comment a key / back line out with [`KEY_OFF`] or restore it, keeping encoding and line endings.
fn toggle_key_line(bytes: &[u8], line: u32, enabled: bool) -> CmdResult<Vec<u8>> {
    let (text, encoding) = decode_ini(bytes);
    let encoding_error = || "Не удалось сохранить исходную кодировку INI-файла".to_owned();
    if encoding.encode(&text).as_deref() != Some(bytes) {
        return Err(encoding_error());
    }
    let line_index = line.checked_sub(1).ok_or("Номер строки начинается с 1")? as usize;
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    let target = lines.get_mut(line_index).ok_or("Строка INI-файла не найдена")?;
    let indent_len = target.len() - target.trim_start().len();
    let (indent, rest) = target.split_at(indent_len);
    let is_key = |s: &str| s.split_once('=').is_some_and(|(field, _)| key_field(field.trim()).is_some());
    let updated = match (rest.strip_prefix(KEY_OFF), enabled) {
        (Some(original), true) if is_key(original) => format!("{indent}{original}"),
        (None, false) if is_key(rest) => format!("{indent}{KEY_OFF}{rest}"),
        (Some(_), false) | (None, true) => return Ok(bytes.to_vec()),
        _ => return Err("В указанной строке нет параметра key или back".into()),
    };
    *target = updated;
    encoding.encode(&lines.concat()).ok_or_else(encoding_error)
}

fn save_rebound_ini(path: &Path, original: &[u8], updated: &[u8]) -> io::Result<()> {
    let directory = path.parent().ok_or_else(|| io::Error::other("Нет папки INI-файла"))?;
    let mut backup_path = path.as_os_str().to_os_string();
    backup_path.push(".bak");
    let mut backup = tempfile::NamedTempFile::new_in(directory)?;
    backup.write_all(original)?;
    match backup.persist_noclobber(backup_path) {
        Ok(_) => {}
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.error),
    }

    let mut replacement = tempfile::NamedTempFile::new_in(directory)?;
    replacement.write_all(updated)?;
    replacement.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[tauri::command]
pub fn rebind_key(
    state: State<'_, AppState>,
    game: GameId,
    mod_id: String,
    ini_path: String,
    line: u32,
    new_value: String,
) -> CmdResult<()> {
    let mods_dir = crate::games::require_mods_dir(&state, game)?;
    let root = resolve_mod_path(&mods_dir, &mod_id)?;
    let path = resolve_mod_ini(&root, Path::new(&ini_path))?;
    let original = fs::read(&path).map_err(|error| format!("Не удалось прочитать INI-файл: {error}"))?;
    // A new key for a switched-off bind switches it back on.
    let enabled = toggle_key_line(&original, line, true)?;
    let updated = replace_key_value(&enabled, line, &new_value)?;
    save_rebound_ini(&path, &original, &updated)
        .map_err(|error| format!("Не удалось сохранить INI-файл: {error}"))
}

/// Switch one key / back binding of a mod off (commented out) or back on.
#[tauri::command]
pub fn set_key_enabled(
    state: State<'_, AppState>,
    game: GameId,
    mod_id: String,
    ini_path: String,
    line: u32,
    enabled: bool,
) -> CmdResult<()> {
    let mods_dir = crate::games::require_mods_dir(&state, game)?;
    let root = resolve_mod_path(&mods_dir, &mod_id)?;
    let path = resolve_mod_ini(&root, Path::new(&ini_path))?;
    let original = fs::read(&path).map_err(|error| format!("Не удалось прочитать INI-файл: {error}"))?;
    let updated = toggle_key_line(&original, line, enabled)?;
    if updated == original {
        return Ok(());
    }
    save_rebound_ini(&path, &original, &updated)
        .map_err(|error| format!("Не удалось сохранить INI-файл: {error}"))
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
        let found = detect(&[a, b], None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::Hash);
        assert_eq!(found[0].severity, Severity::Error);
        assert_eq!(found[0].mods, ["A", "B"]);
        assert_eq!(found[0].details, ["94281d71"]);
        assert_eq!(found[0].title, "Одинаковые хеши в 2 модах (1 шт.)");
        assert!(!found[0].ignored);
    }

    #[test]
    fn different_first_indices_are_separate_targets_but_the_whole_hash_overlaps_both() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", &format!("{MESH}match_first_index = 0"));
        let b = fixture(
            root.path(),
            "B",
            &format!("{MESH}match_first_index = 12345"),
        );
        let c = fixture(root.path(), "C", MESH);
        // A section without match_first_index fires on every draw call of the hash.
        let mut found: Vec<_> = detect(&[a, b, c], None).into_iter().map(|c| c.mods).collect();
        found.sort();
        assert_eq!(found, [["A", "C"], ["B", "C"]]);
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
        assert!(detect(&[a, b, c], None).is_empty());
    }

    #[test]
    fn nested_ini_paths_support_fullwidth_and_cyrillic_names() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "Hide UI＆UID", MESH);
        let b = fixture(root.path(), "Мод", "");
        let nested = b.1.join("2-简 武器鎏光");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("голова.InI"), MESH).unwrap();
        let found = detect(&[a, b], None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].mods, ["Hide UI＆UID", "Мод"]);
    }

    #[test]
    fn groups_normalized_key_and_back_bindings_for_the_same_character() {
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
        let c = fixture(root.path(), "C", "[KeyC]\nkey = vk_up\n");
        let characters = HashMap::from([
            ("A".to_owned(), " Фаенон ".to_owned()),
            ("B".to_owned(), "фаенон".to_owned()),
            ("C".to_owned(), "Кирена".to_owned()),
        ]);
        let found = detect(&[a, b, c], Some(&characters));
        // Both shared keys of the same mod pair are merged into one card.
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::KeyBinding);
        assert_eq!(found[0].severity, Severity::Warning);
        assert_eq!(found[0].mods, ["A", "B"]);
        assert_eq!(found[0].details, ["ctrl x", "up"]);
        assert_eq!(found[0].title, "Одинаковые клавиши («ctrl x», «up») в 2 модах");
    }

    #[test]
    fn a_key_without_modifiers_also_fires_with_them() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", "[KeyA]
key = 1
key = no_ctrl 2
key = ctrl 3
key = VK_F1
");
        let b = fixture(root.path(), "B", "[KeyB]
key = ctrl 1
key = ctrl 2
key = alt 3
key = f1
");
        let characters = HashMap::from([("A".to_owned(), "Эллен".to_owned()), ("B".to_owned(), "Эллен".to_owned())]);
        let found = detect(&[a, b], Some(&characters));
        assert_eq!(found.len(), 1);
        // Ctrl+1 fires both; F1 == VK_F1; "no_ctrl 2" never fires with Ctrl; Ctrl+3 and Alt+3 differ.
        assert_eq!(found[0].details, ["ctrl 1", "f1"]);
    }

    #[test]
    fn a_mod_without_character_is_compared_with_the_mods_it_shares_hashes_with() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", &format!("{MESH}[KeyA]
key = x
"));
        let b = fixture(root.path(), "B", &format!("{MESH}[KeyB]
key = x
"));
        let characters = HashMap::from([("A".to_owned(), "Кирена".to_owned())]);
        let found = detect(&[a, b], Some(&characters));
        assert!(found.iter().any(|c| c.kind == ConflictKind::KeyBinding && c.mods == ["A", "B"]));
    }

    #[test]
    fn a_whole_hash_overlaps_one_part_of_it() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", "[TextureOverrideBody]
hash = 94281d71
ib = ResourceIB
");
        let b = fixture(root.path(), "B", "[TextureOverrideBodyPart]
hash = 94281d71
match_first_index = 1234
ps-t0 = ResourceDiffuse
");
        let found = detect(&[a, b], None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::Hash);
        // Replacing a texture slot is real content, not a library hook: an error.
        assert_eq!(found[0].severity, Severity::Error);
    }

    #[test]
    fn different_characters_can_share_a_key() {
        let root = tempfile::tempdir().unwrap();
        let mods = ["A", "B"].map(|name| fixture(root.path(), name, "[KeyA]\nkey = Q\n"));
        let characters = HashMap::from([
            ("A".to_owned(), "Фаенон".to_owned()),
            ("B".to_owned(), "Кирена".to_owned()),
        ]);
        assert!(detect(&mods, Some(&characters)).is_empty());
    }

    #[test]
    fn unknown_characters_can_share_a_key_with_anyone() {
        let root = tempfile::tempdir().unwrap();
        let mods = ["A", "B", "C"].map(|name| fixture(root.path(), name, "[KeyA]\nkey = Q\n"));
        let characters = HashMap::from([
            ("A".to_owned(), "Кирена".to_owned()),
            ("B".to_owned(), "  ".to_owned()),
        ]);
        assert!(detect(&mods, Some(&characters)).is_empty());
        assert!(detect(&mods, None).is_empty());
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
        assert_eq!(parse_ini(&path, &b.1).unwrap().hashes[0].section, "TextureOverride材质");
        let found = detect(&[a, b], None);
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
        let parsed = parse_ini(&path, root.path()).unwrap();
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
        let parsed = parse_ini(&path.join("mod.ini"), &path).unwrap();
        assert!(!parsed.has_mesh_override);
        // [ShaderRegexp…] sections match shader code by pattern: their `hash` is not a target.
        assert_eq!(parsed.hashes.len(), 1);
        assert_eq!(parsed.hashes[0].kind, OverrideKind::Shader);
        assert_eq!(parsed.hashes[0].hash, "abcdef0123456789");
        assert_eq!(parsed.hashes[0].first_index, Some(12));
        assert_eq!(parsed.keys.len(), 1);
        assert_eq!(
            parsed.keys[0],
            KeySite {
                ini_path: "mod.ini".into(),
                section: "KeyA".into(),
                line: 16,
                field: "key".into(),
                raw: "'".into(),
                normalized: "oem_7".into(),
                ..KeySite::default()
            }
        );
    }

    #[test]
    fn records_nested_key_sites_inside_a_disabled_mod() {
        let root = tempfile::tempdir().unwrap();
        let (_, mod_path) = fixture(root.path(), "DISABLED_A", "");
        assert_eq!(library::find_mod_path(root.path(), "A").unwrap(), mod_path);
        let relative_path = Path::new("папка").join("config.ini");
        fs::create_dir(mod_path.join("папка")).unwrap();
        let path = mod_path.join(&relative_path);
        fs::write(&path, "[KeySwap]\r\n\r\n BACK = No_Shift  VK_F1 ; переключить\nkey = \n").unwrap();
        let entry = mod_ini_files(&mod_path).find(|entry| entry.path() == path).unwrap();
        let sites = parse_ini(entry.path(), &mod_path).unwrap().keys;
        assert_eq!(sites.len(), 2);
        assert_eq!(
            sites[0],
            KeySite {
                ini_path: relative_path.to_string_lossy().into_owned(),
                section: "KeySwap".into(),
                line: 3,
                field: "back".into(),
                raw: "No_Shift  VK_F1".into(),
                normalized: "f1".into(),
                ..KeySite::default()
            }
        );
        assert_eq!(sites[1].line, 4);
        assert!(sites[1].raw.is_empty());
    }

    #[test]
    fn switching_a_key_off_and_on_round_trips() {
        let original = b"\xef\xbb\xbf[KeySwap]\r\n  key = ctrl vk_f1 ; swap\r\nback = x\r\n";
        let off = toggle_key_line(original, 2, false).unwrap();
        assert_eq!(&off[..], &b"\xef\xbb\xbf[KeySwap]\r\n  ;pullr-off key = ctrl vk_f1 ; swap\r\nback = x\r\n"[..]);
        assert_eq!(toggle_key_line(&off, 2, false).unwrap(), off);
        assert_eq!(toggle_key_line(&off, 2, true).unwrap(), original);
        assert!(toggle_key_line(original, 1, false).is_err());

        let root = tempfile::tempdir().unwrap();
        let (_, path) = fixture(root.path(), "A", "");
        fs::write(path.join("mod.ini"), &off).unwrap();
        let sites = parse_ini(&path.join("mod.ini"), &path).unwrap().keys;
        assert_eq!(sites.len(), 2);
        assert!(sites[0].disabled);
        assert_eq!(sites[0].raw, "ctrl vk_f1");
        assert!(!sites[1].disabled);
    }

    #[test]
    fn key_sites_describe_their_section() {
        let root = tempfile::tempdir().unwrap();
        let ini = "[KeySwapHue]\ncondition = $active == 1\nkey = 1\nkey = XB_A\ntype = cycle\n$hue = 0, 45, 90  // hue\n[KeyPlain]\nkey = alt shift ctrl .\n";
        let (_, path) = fixture(root.path(), "A", ini);
        let sites = parse_ini(&path.join("mod.ini"), &path).unwrap().keys;
        assert_eq!(sites.len(), 3);
        for site in &sites[..2] {
            assert_eq!(site.action.as_deref(), Some("cycle"));
            assert_eq!(site.variable.as_deref(), Some("hue"));
            assert_eq!(site.states, Some(3));
            assert!(site.conditional);
        }
        assert_eq!(sites[2].action, None);
        assert!(!sites[2].conditional);
        assert_eq!(sites[2].normalized, "ctrl alt shift oem_period");
        assert_eq!(normalize_key("no_modifiers VK_OEM_PERIOD"), normalize_key("."));
    }

    #[test]
    fn switched_off_keys_do_not_conflict() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", "[KeyA]\nkey = F1\n");
        let b = fixture(root.path(), "B", "[KeyB]\n;pullr-off key = F1\n");
        let names = HashMap::from([("A".to_owned(), "X".to_owned()), ("B".to_owned(), "X".to_owned())]);
        assert!(detect(&[a, b], Some(&names)).is_empty());
    }

    #[test]
    fn rebind_preserves_bom_comments_and_line_endings() {
        let original = "[Key切换]\r\n\t BaCk  =  NO_SHIFT F1 \t; переключить\r\nkey = A\n; хвост";
        let expected = "[Key切换]\r\n\t BaCk  =  Ctrl VK_OEM_1 \t; переключить\r\nkey = A\n; хвост";
        let utf8_bom = |text: &str| [b"\xef\xbb\xbf", text.as_bytes()].concat();
        let utf16_le = |text: &str| {
            let mut bytes = vec![0xff, 0xfe];
            bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            bytes
        };
        for (original, expected) in [
            (utf8_bom(original), utf8_bom(expected)),
            (utf16_le(original), utf16_le(expected)),
            (original.as_bytes().to_vec(), expected.as_bytes().to_vec()),
        ] {
            assert_eq!(replace_key_value(&original, 2, "Ctrl VK_OEM_1").unwrap(), expected);
        }
    }

    #[cfg(windows)]
    #[test]
    fn rebind_preserves_gbk_text() {
        let original = b"[Key\xb2\xe2\xca\xd4]\r\nkey = A ; \xb2\xe2\xca\xd4\r\n";
        let expected = b"[Key\xb2\xe2\xca\xd4]\r\nkey = B ; \xb2\xe2\xca\xd4\r\n";
        assert_eq!(replace_key_value(original, 2, "B").unwrap(), expected);
    }

    #[test]
    fn rebind_validates_the_line_and_new_value() {
        let original = b"[KeyA]\nkey = ; ; bind semicolon\n; key = H\ntype = cycle\nback =   ";
        for line in [0, 1, 3, 4, 6] {
            assert!(replace_key_value(original, line, "A").is_err());
        }
        for value in ["", "  ", "VK_", "ctrl\tA", "a\nb", "A ; comment", "no_foo", "A=1"] {
            assert!(replace_key_value(original, 2, value).is_err(), "{value:?}");
        }
        let updated = replace_key_value(original, 2, "no_modifiers 7").unwrap();
        assert_eq!(updated, b"[KeyA]\nkey = no_modifiers 7 ; bind semicolon\n; key = H\ntype = cycle\nback =   ");
        assert!(replace_key_value(&updated, 5, "F2").unwrap().ends_with(b"back =   F2"));
    }

    #[test]
    fn rebind_keeps_the_first_backup_and_rejects_paths_outside_the_mod() {
        let root = tempfile::tempdir().unwrap();
        let original = "[KeyA]\nkey = A";
        let (_, mod_path) = fixture(root.path(), "A", original);
        let (_, sibling_path) = fixture(root.path(), "AB", original);
        assert!(resolve_mod_ini(&mod_path, &Path::new("..").join("AB").join("mod.ini")).is_err());
        assert!(resolve_mod_ini(&mod_path, &sibling_path.join("mod.ini")).is_err());
        let path = resolve_mod_ini(&mod_path, Path::new("mod.ini")).unwrap();
        let first = replace_key_value(original.as_bytes(), 2, "B").unwrap();
        save_rebound_ini(&path, original.as_bytes(), &first).unwrap();
        let second = replace_key_value(&fs::read(&path).unwrap(), 2, "C").unwrap();
        save_rebound_ini(&path, &first, &second).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"[KeyA]\nkey = C");
        assert_eq!(fs::read(mod_path.join("mod.ini.bak")).unwrap(), original.as_bytes());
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
        let found = detect(&[a, b], None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].mods, ["A", "B"]);
        assert_eq!(found[0].kind, ConflictKind::Duplicate);
        assert_eq!(found[0].severity, Severity::Error);
        assert_eq!(found[0].title, "Мод установлен дважды");
        assert_eq!(found[0].details, ["GameBanana #123"]);
    }

    #[test]
    fn different_files_of_one_gamebanana_mod_are_not_duplicates() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", "[KeyA]
key = F1
");
        let b = fixture(root.path(), "B", "[KeyB]
key = F2
");
        for (file, (_, path)) in [(1, &a), (2, &b)] {
            let meta = ModMeta {
                gb_id: Some(123),
                gb_file_id: Some(file),
                ..ModMeta::default()
            };
            library::write_meta(path, &meta).unwrap();
        }
        assert!(detect(&[a, b], None).is_empty());
    }

    #[test]
    fn folders_of_one_archive_are_not_duplicates() {
        // One GameBanana file unpacked into two mod folders with different content.
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", MESH);
        let b = fixture(root.path(), "B", "[TextureOverrideOther]
hash = 0badf00d
this = ResourceB
");
        let meta = ModMeta {
            gb_id: Some(123),
            gb_file_id: Some(7),
            ..ModMeta::default()
        };
        library::write_meta(&a.1, &meta).unwrap();
        library::write_meta(&b.1, &meta).unwrap();
        assert!(detect(&[a, b], None).is_empty());
    }

    #[test]
    fn three_mods_sharing_a_hash_have_one_conflict() {
        let root = tempfile::tempdir().unwrap();
        let mods = ["C", "A", "B"].map(|name| fixture(root.path(), name, MESH));
        let found = detect(&mods, None);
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
        let found = detect(&mods, None);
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
        let found = detect(&[a, b], None);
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
        let found = detect(&[a, b], None);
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
        let found = detect(&[a, b], None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::Hash);
        assert_eq!(found[0].severity, Severity::Warning);
    }

    #[test]
    fn shared_hashes_for_different_known_characters_require_mesh_overrides() {
        let root = tempfile::tempdir().unwrap();
        let a = fixture(root.path(), "A", MESH);
        let b = fixture(root.path(), "B", "[TextureOverrideHook]\nhash = 94281d71\n");
        let c = fixture(root.path(), "C", MESH);
        let characters = HashMap::from([
            ("A".to_owned(), "Фаенон".to_owned()),
            ("B".to_owned(), "Кирена".to_owned()),
            ("C".to_owned(), "Кирена".to_owned()),
        ]);
        assert!(detect(&[a.clone(), b.clone()], Some(&characters)).is_empty());
        let found = detect(&[a.clone(), c], Some(&characters));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ConflictKind::Hash);
        assert_eq!(found[0].severity, Severity::Error);

        let same_character = HashMap::from([
            ("A".to_owned(), " Кирена ".to_owned()),
            ("B".to_owned(), "киРена".to_owned()),
        ]);
        let found = detect(&[a, b], Some(&same_character));
        assert_eq!(found.len(), 1);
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
        let characters = HashMap::from([
            ("A".to_owned(), "Кирена".to_owned()),
            ("C".to_owned(), "Кирена".to_owned()),
        ]);
        let before = detect(&mods, Some(&characters));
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
        let after = detect(&reversed, Some(&characters));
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
        let mut found = detect(&[a, b], None);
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
        let found = detect(&mods, None);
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
            let found = detect(&mods, None);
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

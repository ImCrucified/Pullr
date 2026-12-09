//! Shared data contracts between the Rust backend and the React frontend.
//! Every struct is serialized as camelCase JSON. Mirror: `src/types.ts`.
//! DO NOT change field names without updating `src/types.ts`.

use serde::{Deserialize, Serialize};

pub type CmdResult<T> = Result<T, String>;

/// Convert any displayable error into the String error used by commands.
pub fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameId {
    Zzz,
    Hsr,
    Genshin,
    Endfield,
}

impl GameId {
    pub const ALL: [GameId; 4] = [GameId::Zzz, GameId::Hsr, GameId::Genshin, GameId::Endfield];

    pub fn as_str(&self) -> &'static str {
        match self {
            GameId::Zzz => "zzz",
            GameId::Hsr => "hsr",
            GameId::Genshin => "genshin",
            GameId::Endfield => "endfield",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    pub id: GameId,
    pub name: String,
    pub short_name: String,
    /// XXMI importer name: ZZMI / SRMI / GIMI / EFMI
    pub importer: String,
    pub gb_game_id: u64,
    /// Resolved Mods folder (custom override or XXMI default), if it exists.
    pub mods_dir: Option<String>,
    pub xxmi_found: bool,
    /// Importer listed in XXMI `enabled_importers`.
    pub importer_enabled: bool,
    pub mod_count: usize,
    pub enabled_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMod {
    /// Stable id = folder name without the `DISABLED_`/`DISABLED` prefix.
    pub id: String,
    /// Actual folder name on disk (may include `DISABLED_`).
    pub folder: String,
    pub path: String,
    pub name: String,
    pub enabled: bool,
    pub character: Option<String>,
    pub gb_id: Option<u64>,
    pub gb_file_id: Option<u64>,
    /// GameBanana file name the mod was installed from (newer installs only).
    pub gb_file_name: Option<String>,
    pub author: Option<String>,
    /// GameBanana member id of the author, if known.
    pub author_id: Option<u64>,
    /// Unix seconds
    pub installed_at: Option<i64>,
    /// GameBanana `_tsDateModified` at install time (unix seconds)
    pub gb_date_modified: Option<i64>,
    /// Absolute path to a preview image (png/jpg) if any.
    pub preview: Option<String>,
    /// Remote thumbnail URL (from GameBanana) if known.
    pub thumbnail_url: Option<String>,
    pub has_update: bool,
    pub ini_count: usize,
    /// key / back bindings in the mod's active .ini files (switched-off ones included).
    pub key_count: usize,
    pub size_bytes: u64,
}

/// Metadata we write into `<mod>/.gachamods.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModMeta {
    pub name: Option<String>,
    pub gb_id: Option<u64>,
    pub gb_file_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gb_file_name: Option<String>,
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<u64>,
    pub character: Option<String>,
    pub installed_at: Option<i64>,
    pub gb_date_modified: Option<i64>,
    pub thumbnail_url: Option<String>,
}

/// GameBanana member (mod author) profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GbMember {
    pub id: u64,
    pub name: String,
    pub title: Option<String>,
    pub avatar: Option<String>,
    /// Wide profile picture, if the member has one.
    pub banner: Option<String>,
    pub profile_url: String,
    pub join_date: Option<i64>,
    pub subscribers: u64,
    pub online: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GbModSummary {
    pub id: u64,
    pub name: String,
    pub author: Option<String>,
    pub author_id: Option<u64>,
    pub author_avatar: Option<String>,
    pub thumbnail: Option<String>,
    pub category_id: Option<u64>,
    pub category_name: Option<String>,
    pub downloads: u64,
    pub likes: u64,
    pub views: u64,
    pub date_added: i64,
    pub date_modified: i64,
    pub nsfw: bool,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GbPage {
    pub records: Vec<GbModSummary>,
    pub total: u64,
    pub page: u32,
    pub per_page: u32,
    pub is_complete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GbCategory {
    pub id: u64,
    pub name: String,
    pub parent_id: Option<u64>,
    pub item_count: u64,
    pub icon_url: Option<String>,
}

/// A playable character = a subcategory of the game's "Character Skins"/"Skins" category.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GbCharacter {
    pub category_id: u64,
    pub name: String,
    pub icon_url: Option<String>,
    pub item_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GbFile {
    pub id: u64,
    pub filename: String,
    pub size: u64,
    pub download_url: String,
    pub description: Option<String>,
    pub date_added: i64,
    pub download_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GbModDetail {
    pub summary: GbModSummary,
    pub description_html: String,
    pub images: Vec<String>,
    pub files: Vec<GbFile>,
    /// Plain-text changelog entries, newest first.
    pub changelog: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Extracting,
    Installing,
    Done,
    Error,
}

/// Emitted as event `download-progress` on every change.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTask {
    pub id: String,
    pub game: GameId,
    pub gb_id: u64,
    pub file_id: u64,
    pub name: String,
    pub thumbnail: Option<String>,
    pub status: DownloadStatus,
    /// 0.0 ..= 1.0
    pub progress: f32,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub error: Option<String>,
    /// Installed mod id(s) once done.
    pub installed_mod_ids: Vec<String>,
    /// Update of an installed mod: its folder is replaced in place.
    #[serde(default)]
    pub replace_mod_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictKind {
    /// Same `hash = ...` overridden by 2+ enabled mods.
    Hash,
    /// Same toggle key bound by 2+ enabled mods.
    KeyBinding,
    /// Same GameBanana mod / identical files installed twice.
    Duplicate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    /// Stable id: sha1(kind + sorted mod ids + sorted details)[..16]
    pub id: String,
    pub kind: ConflictKind,
    pub severity: Severity,
    /// InstalledMod ids involved.
    pub mods: Vec<String>,
    /// Hashes / key names / file names involved.
    pub details: Vec<String>,
    /// Human-readable summary in Russian.
    pub title: String,
    pub ignored: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub game: GameId,
    pub name: String,
    pub enabled_mods: Vec<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub mod_id: String,
    pub gb_id: u64,
    pub installed_date: Option<i64>,
    pub remote_date: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCandidate {
    pub mod_id: String,
    pub folder: String,
    /// GameBanana id parsed from mod.json url, if any (confident link).
    pub linked_gb_id: Option<u64>,
    /// Best guesses from GameBanana search by name.
    pub suggestions: Vec<GbModSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Custom Mods dir per game (overrides XXMI default).
    pub mods_dirs: std::collections::HashMap<String, String>,
    pub xxmi_path: Option<String>,
    pub show_nsfw: bool,
    pub auto_check_updates: bool,
    pub last_game: Option<GameId>,
    #[serde(default)]
    pub launch: std::collections::HashMap<String, LaunchConfig>,
    #[serde(default = "default_visible_games")]
    pub visible_games: Vec<GameId>,
}

fn default_visible_games() -> Vec<GameId> {
    GameId::ALL.to_vec()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mods_dirs: Default::default(),
            xxmi_path: None,
            show_nsfw: false,
            auto_check_updates: true,
            last_game: None,
            launch: Default::default(),
            visible_games: default_visible_games(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LaunchSource {
    #[default]
    Xxmi,
    Steam,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchConfig {
    #[serde(default)]
    pub source: LaunchSource,
    pub steam_app_id: Option<u32>,
    pub game_exe: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamGame {
    pub app_id: u32,
    pub install_dir: String,
    pub exe: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchInfo {
    pub steam: Option<SteamGame>,
    pub steam_found: bool,
    pub steam_account: Option<String>,
    pub steam_running: bool,
    pub launch_options: Option<String>,
    pub xxmi_option_registered: bool,
    pub game_exe: Option<String>,
    pub recommended_launch_options: String,
}

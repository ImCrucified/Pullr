//! Local, read-only discovery of the pull-history link.
//!
//! miHoYo games (Unity + embedded Chromium): the history page is cached in
//! `<install>/<Game>_Data/webCaches/<ver>/Cache/Cache_Data/data_2`; the install folder is taken from
//! the Unity player log (works for HoYoPlay, Steam, Epic...), then Steam / XXMI / user-set folders.
//! Endfield: the webview SDK logs the history URL with `u8_token` to `sdklogs/HGWebview.log`.
//! Nothing here touches the network. The link is returned to the caller in memory only.

use crate::models::{GameId, LaunchConfig, Settings};
use regex::Regex;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverInfo {
    pub found: bool,
    /// Host of the found link (safe to show), e.g. "gs.hoyoverse.com".
    pub host: Option<String>,
    /// Game data folder or log file used.
    pub source: Option<String>,
    /// Human-readable Russian status.
    pub message: String,
}

pub struct Discovered {
    pub url: Option<String>,
    pub info: DiscoverInfo,
}

fn data_dir_names(game: GameId) -> &'static [&'static str] {
    match game {
        GameId::Genshin => &["GenshinImpact_Data", "YuanShen_Data"],
        GameId::Hsr => &["StarRail_Data"],
        GameId::Zzz => &["ZenlessZoneZero_Data"],
        GameId::Endfield => &[],
    }
}

/// `%USERPROFILE%\AppData\LocalLow`
fn local_low() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join("AppData").join("LocalLow"))
}

/// Unity log folders (global + CN [U]).
fn log_dirs(game: GameId) -> Vec<PathBuf> {
    let Some(ll) = local_low() else { return vec![] };
    let rel: &[&str] = match game {
        GameId::Genshin => &["miHoYo/Genshin Impact", "miHoYo/原神"],
        GameId::Hsr => &["Cognosphere/Star Rail", "miHoYo/崩坏：星穹铁道"],
        GameId::Zzz => &["miHoYo/ZenlessZoneZero", "miHoYo/绝区零"],
        GameId::Endfield => &["Gryphline/Endfield", "Hypergryph/Endfield"],
    };
    rel.iter().map(|r| r.split('/').fold(ll.clone(), |p, s| p.join(s))).collect()
}

/// Read a file the game may hold open. std opens with FILE_SHARE_READ|WRITE|DELETE on Windows; if
/// that still fails, copy it to a temp file first.
pub fn read_shared(path: &Path) -> Option<Vec<u8>> {
    if let Ok(bytes) = std::fs::read(path) {
        return Some(bytes);
    }
    let tmp = tempfile::NamedTempFile::new().ok()?;
    std::fs::copy(path, tmp.path()).ok()?;
    std::fs::read(tmp.path()).ok()
}

/// Game data folder (`...\StarRail_Data`) mentioned in a Unity player log.
/// Formats seen: `Loading player data from D:/x/StarRail_Data/data.unity3d`,
/// `[Subsystems] Discovering subsystems at path D:/x/ZenlessZoneZero_Data/UnitySubsystems`,
/// Genshin `output_log.txt`: any `X:/.../GenshinImpact_Data` path.
pub fn data_dir_from_log(text: &str, game: GameId) -> Option<PathBuf> {
    let names = data_dir_names(game);
    if names.is_empty() {
        return None;
    }
    let alt = names.iter().map(|n| regex::escape(n)).collect::<Vec<_>>().join("|");
    let re = Regex::new(&format!(r#"([A-Za-z]:[/\\][^\r\n"<>|*?]*?(?:{alt}))(?:[/\\]|\s|$)"#)).ok()?;
    re.captures(text).map(|c| PathBuf::from(normalize_path(&c[1])))
}

/// Forward slashes and JSON-escaped `\\` -> single backslashes.
fn normalize_path(p: &str) -> String {
    let mut s = p.replace('/', "\\");
    while s.contains("\\\\") {
        s = s.replace("\\\\", "\\");
    }
    s
}

/// Find `<Game>_Data` inside (or as) `dir`, a few levels deep (Steam ZZZ:
/// `Zenless Zone Zero/games/ZenlessZoneZero Game/ZenlessZoneZero_Data`).
pub fn find_data_dir(dir: &Path, game: GameId) -> Option<PathBuf> {
    let names = data_dir_names(game);
    let is_data = |p: &Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| names.iter().any(|x| x.eq_ignore_ascii_case(n)))
    };
    if is_data(dir) && dir.is_dir() {
        return Some(dir.to_path_buf());
    }
    walkdir::WalkDir::new(dir)
        .max_depth(3)
        .into_iter()
        .filter_entry(|e| e.file_type().is_dir())
        .flatten()
        .find(|e| is_data(e.path()))
        .map(|e| e.into_path())
}

/// `data_2` files of a data folder, newest first.
pub fn cache_files(data_dir: &Path) -> Vec<PathBuf> {
    let web = data_dir.join("webCaches");
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    let mut push = |p: PathBuf| {
        if let Ok(m) = std::fs::metadata(&p) {
            if m.is_file() {
                found.push((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), p));
            }
        }
    };
    push(web.join("Cache").join("Cache_Data").join("data_2"));
    if let Ok(entries) = std::fs::read_dir(&web) {
        for e in entries.flatten() {
            push(e.path().join("Cache").join("Cache_Data").join("data_2"));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, p)| p).collect()
}

/// Game marker that must appear in a link (`game_biz`, page path or API path).
fn game_marker(game: GameId) -> &'static str {
    match game {
        GameId::Genshin => "hk4e",
        GameId::Hsr => "hkrpg",
        GameId::Zzz => "nap",
        GameId::Endfield => "ef-webview",
    }
}

fn is_url_byte(b: u8) -> bool {
    (0x21..0x7f).contains(&b) && b != b'"' && b != b'\'' && b != b'<' && b != b'>' && b != b'\\'
}

fn find_all(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return vec![];
    }
    let first = needle[0];
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay[i] == first && &hay[i..i + needle.len()] == needle {
            out.push(i);
        }
        i += 1;
    }
    out
}

/// All http(s) URLs in `bytes` that contain `key` (e.g. `authkey=`), in file order.
fn urls_with(bytes: &[u8], key: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for pos in find_all(bytes, key) {
        // walk back over URL bytes to the scheme
        let mut start = pos;
        while start > 0 && is_url_byte(bytes[start - 1]) && pos - start < 8192 {
            start -= 1;
        }
        let seg = &bytes[start..pos];
        let Some(rel) = find_all(seg, b"http").into_iter().filter(|&i| {
            seg[i..].starts_with(b"https://") || seg[i..].starts_with(b"http://")
        }).last() else {
            continue;
        };
        let begin = start + rel;
        let mut end = pos;
        while end < bytes.len() && is_url_byte(bytes[end]) {
            end += 1;
        }
        let url = String::from_utf8_lossy(&bytes[begin..end]).into_owned();
        if out.last() != Some(&url) {
            out.push(url);
        }
    }
    out
}

pub fn query_param<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    let q = url.split_once('?')?.1;
    let q = q.split('#').next().unwrap_or(q);
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then_some(v)
    })
}

pub fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    Some(host.to_ascii_lowercase())
}

/// Newest gacha link with an authkey in a miHoYo web cache blob. Candidates are ranked by their
/// `timestamp=` param, then by position (Chromium appends newer entries; Starward takes the last).
pub fn extract_hoyo_url(bytes: &[u8], game: GameId) -> Option<String> {
    let marker = game_marker(game);
    let mut best: Option<(i64, usize, String)> = None;
    for (i, url) in urls_with(bytes, b"authkey=").into_iter().enumerate() {
        let lower = url.to_ascii_lowercase();
        if !lower.contains(marker) || !lower.contains("gacha") {
            continue;
        }
        if query_param(&url, "authkey").is_none_or(|v| v.is_empty()) {
            continue;
        }
        let ts = query_param(&url, "timestamp").and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
        if best.as_ref().is_none_or(|(bt, bi, _)| (ts, i) >= (*bt, *bi)) {
            best = Some((ts, i, url));
        }
    }
    best.map(|(_, _, u)| u)
}

/// Endfield webview URL with a `u8_token` (webview log or the webview's HTTP cache).
/// Prefers the headhunting page itself; otherwise any ef-webview page that also names the server.
pub fn extract_endfield_url(bytes: &[u8]) -> Option<String> {
    let urls: Vec<String> = urls_with(bytes, b"u8_token=")
        .into_iter()
        .filter(|u| {
            host_of(u).is_some_and(|h| h == "ef-webview.gryphline.com" || h == "ef-webview.hypergryph.com")
                && query_param(u, "u8_token").is_some_and(|t| !t.is_empty())
        })
        .collect();
    let gacha = urls.iter().rev().find(|u| u.contains("/page/gacha"));
    let with_server = || urls.iter().rev().find(|u| query_param(u, "server").is_some_and(|s| !s.is_empty()));
    gacha.or_else(with_server).cloned()
}

/// Where Endfield may keep the URL, newest first: since late 2026 the webview (QtWebEngine,
/// `%LOCALAPPDATA%\PlatformProcess`) no longer logs it, but its HTTP cache still holds it.
fn endfield_sources() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    if let Some(local) = dirs::data_local_dir() {
        let cache = local.join("PlatformProcess").join("Cache");
        for name in ["data_1", "data_0", "data_2", "data_3"] {
            files.push(cache.join(name));
        }
    }
    for dir in log_dirs(GameId::Endfield) {
        files.push(dir.join("sdklogs").join("HGWebview.log"));
    }
    let modified = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    files.retain(|p| p.is_file());
    files.sort_by_key(|p| std::cmp::Reverse(modified(p)));
    files
}

/// Candidate data folders, best first and de-duplicated.
fn candidate_data_dirs(game: GameId, settings: &Settings, user_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut add = |p: Option<PathBuf>| {
        if let Some(p) = p {
            let canon = |x: &Path| std::fs::canonicalize(x).unwrap_or_else(|_| x.to_path_buf());
            let key = canon(&p);
            if p.is_dir() && !dirs.iter().any(|d| canon(d) == key) {
                dirs.push(p);
            }
        }
    };
    if let Some(d) = user_dir {
        add(find_data_dir(d, game));
    }
    for log_dir in log_dirs(game) {
        for name in ["Player.log", "Player-prev.log", "output_log.txt"] {
            let Some(bytes) = read_shared(&log_dir.join(name)) else { continue };
            // the path is printed in the first lines; don't scan megabytes
            let head = &bytes[..bytes.len().min(256 * 1024)];
            add(data_dir_from_log(&String::from_utf8_lossy(head), game));
        }
    }
    let launch: LaunchConfig = settings.launch.get(game.as_str()).cloned().unwrap_or_default();
    add(launch
        .game_exe
        .as_ref()
        .and_then(|exe| Path::new(exe).parent().and_then(|d| find_data_dir(d, game))));
    add(crate::steam::detect_game(game).and_then(|g| find_data_dir(Path::new(&g.install_dir), game)));
    add(crate::games::xxmi_game_folder(settings, game).and_then(|d| find_data_dir(&d, game)));
    dirs
}

pub fn discover(game: GameId, settings: &Settings, user_dir: Option<&Path>) -> Discovered {
    if game == GameId::Endfield {
        return discover_endfield();
    }
    let dirs = candidate_data_dirs(game, settings, user_dir);
    if dirs.is_empty() {
        return Discovered {
            url: None,
            info: DiscoverInfo {
                found: false,
                host: None,
                source: None,
                message: "Папка игры не найдена. Запустите игру или укажите папку игры вручную.".into(),
            },
        };
    }
    let mut caches: Vec<(SystemTime, PathBuf, PathBuf)> = Vec::new();
    for d in &dirs {
        for f in cache_files(d) {
            let t = std::fs::metadata(&f).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            caches.push((t, f, d.clone()));
        }
    }
    caches.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, file, dir) in &caches {
        let Some(bytes) = read_shared(file) else { continue };
        if let Some(url) = extract_hoyo_url(&bytes, game) {
            let host = host_of(&url);
            return Discovered {
                url: Some(url),
                info: DiscoverInfo {
                    found: true,
                    host,
                    source: Some(dir.to_string_lossy().into_owned()),
                    message: "Ссылка на историю найдена".into(),
                },
            };
        }
    }
    Discovered {
        url: None,
        info: DiscoverInfo {
            found: false,
            host: None,
            source: Some(dirs[0].to_string_lossy().into_owned()),
            message: "Ссылка не найдена. Откройте историю круток в игре, затем нажмите «Обновить из игры».".into(),
        },
    }
}

fn discover_endfield() -> Discovered {
    let mut seen_log = None;
    for log in endfield_sources() {
        let Some(bytes) = read_shared(&log) else { continue };
        seen_log.get_or_insert_with(|| log.to_string_lossy().into_owned());
        if let Some(url) = extract_endfield_url(&bytes) {
            return Discovered {
                info: DiscoverInfo {
                    found: true,
                    host: host_of(&url),
                    source: Some(log.to_string_lossy().into_owned()),
                    message: "Ссылка на историю найдена".into(),
                },
                url: Some(url),
            };
        }
    }
    Discovered {
        url: None,
        info: DiscoverInfo {
            found: false,
            host: None,
            message: if seen_log.is_some() {
                "Ссылка не найдена. Откройте в игре «Записи поиска» (история круток), затем нажмите «Обновить из игры».".into()
            } else {
                "Журнал игры не найден. Запустите игру и откройте историю круток.".into()
            },
            source: seen_log,
        },
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "SECRETKEY%2Fabc%3D%3D";

    fn blob(parts: &[&str]) -> Vec<u8> {
        let mut b = vec![0u8, 1, 2, 0xff, 0x80];
        for p in parts {
            b.extend_from_slice(b"\x00\x00binary-junk\x01\x02");
            b.extend_from_slice(p.as_bytes());
            b.extend_from_slice(b"\x00\xff\xfe");
        }
        b
    }

    #[test]
    fn extracts_latest_gacha_url_from_cache_blob() {
        let old = format!("1/0/https://gs.hoyoverse.com/hkrpg/event/e20211215gacha-v2/index.html?authkey_ver=1&sign_type=2&timestamp=1700000000&authkey={KEY}OLD&game_biz=hkrpg_global#/log");
        let new = format!("1/0/https://gs.hoyoverse.com/hkrpg/event/e20211215gacha-v2/index.html?authkey_ver=1&sign_type=2&timestamp=1700009999&region=prod_official_eur&authkey={KEY}&lang=ru&game_biz=hkrpg_global#/log");
        let other_game = format!("https://gs.hoyoverse.com/nap/event/e20230424gacha/index.html?timestamp=1800000000&authkey={KEY}ZZZ&game_biz=nap_global");
        let no_key = "https://gs.hoyoverse.com/hkrpg/event/e20211215gacha-v2/index.html?timestamp=1900000000&authkey=&x=1";
        let bytes = blob(&[&new, &old, &other_game, no_key]);
        let url = extract_hoyo_url(&bytes, GameId::Hsr).unwrap();
        assert!(url.starts_with("https://gs.hoyoverse.com/hkrpg/"));
        assert_eq!(query_param(&url, "authkey"), Some(KEY));
        assert_eq!(query_param(&url, "region"), Some("prod_official_eur"));
        assert!(url.ends_with("#/log"));
        assert!(extract_hoyo_url(&bytes, GameId::Zzz).unwrap().contains("authkey=SECRETKEY%2Fabc%3D%3DZZZ"));
        assert!(extract_hoyo_url(&bytes, GameId::Genshin).is_none());
        assert!(extract_hoyo_url(b"\x00nothing here\x00", GameId::Hsr).is_none());
    }

    #[test]
    fn extracts_api_style_url_and_stops_at_terminators() {
        let api = format!("https://public-operation-hk4e-sg.hoyoverse.com/gacha_info/api/getGachaLog?win_mode=fullscreen&authkey={KEY}&lang=ru&gacha_type=301&game_biz=hk4e_global\"trailing");
        let url = extract_hoyo_url(&blob(&[&api]), GameId::Genshin).unwrap();
        assert!(url.ends_with("game_biz=hk4e_global"));
    }

    #[test]
    fn extracts_endfield_url_from_log() {
        let log = "[info] open url https://ef-webview.gryphline.com/page/gacha_char?lang=ru-ru&u8_token=AAA%2BBBB&server=3&pool_id=x\n\
                   [info] other https://example.com/?u8_token=EVIL\n\
                   [info] open url https://ef-webview.gryphline.com/page/gacha_char?lang=en-us&u8_token=NEWER&server=2 more\n";
        let url = extract_endfield_url(log.as_bytes()).unwrap();
        assert_eq!(query_param(&url, "u8_token"), Some("NEWER"));
        assert_eq!(query_param(&url, "server"), Some("2"));
        assert!(extract_endfield_url(b"nothing").is_none());
        // Webview cache: bulletin pages carry the same token but no server; the gacha page wins.
        let cache = b"\x00https://ef-webview.gryphline.com/page/gate_bulletin?platform=Windows&u8_token=T1&channel=6\x00\x01            https://ef-webview.gryphline.com/page/gacha_char?pool_id=special_1_7_1&u8_token=T2&lang=ru-ru&server=3\x00            https://ef-webview.gryphline.com/version_briefing/latest?u8_token=T3&server=3\x00";
        let url = extract_endfield_url(cache).unwrap();
        assert_eq!(query_param(&url, "u8_token"), Some("T2"));
        let only_bulletin = b"\x00https://ef-webview.gryphline.com/version_briefing/latest?u8_token=T3&server=3\x00            https://ef-webview.gryphline.com/page/gate_bulletin?u8_token=T1&channel=6\x00";
        assert_eq!(query_param(&extract_endfield_url(only_bulletin).unwrap(), "u8_token"), Some("T3"));
    }

    #[test]
    fn parses_data_dir_from_player_logs() {
        let zzz = "Compressed File Name x.zip\nInitialize engine version: 2019.4.40f1\n[Subsystems] Discovering subsystems at path D:/SteamLibrary/steamapps/common/Zenless Zone Zero/games/ZenlessZoneZero Game/ZenlessZoneZero_Data/UnitySubsystems\nGfxDevice";
        assert_eq!(
            data_dir_from_log(zzz, GameId::Zzz).unwrap(),
            PathBuf::from(r"D:\SteamLibrary\steamapps\common\Zenless Zone Zero\games\ZenlessZoneZero Game\ZenlessZoneZero_Data")
        );
        let hsr = "Loading player data from D:/Game/HoYoPlay/games/Star Rail Games/StarRail_Data/data.unity3d\n[HoYoChannel]";
        assert_eq!(
            data_dir_from_log(hsr, GameId::Hsr).unwrap(),
            PathBuf::from(r"D:\Game\HoYoPlay\games\Star Rail Games\StarRail_Data")
        );
        let gi = "Warmup file C:/Program Files/Genshin Impact/Genshin Impact game/GenshinImpact_Data/StreamingAssets/x\r\n";
        assert_eq!(
            data_dir_from_log(gi, GameId::Genshin).unwrap(),
            PathBuf::from(r"C:\Program Files\Genshin Impact\Genshin Impact game\GenshinImpact_Data")
        );
        let cyr = "Loading player data from E:/Игры/Star Rail/StarRail_Data/data.unity3d";
        assert_eq!(data_dir_from_log(cyr, GameId::Hsr).unwrap(), PathBuf::from(r"E:\Игры\Star Rail\StarRail_Data"));
        assert!(data_dir_from_log(hsr, GameId::Zzz).is_none());
    }

    #[test]
    fn finds_nested_data_dir_and_newest_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("games").join("ZenlessZoneZero Game").join("ZenlessZoneZero_Data");
        let old = data.join("webCaches").join("2.54.0.0").join("Cache").join("Cache_Data");
        let new = data.join("webCaches").join("2.56.0.0").join("Cache").join("Cache_Data");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("data_2"), b"old").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(new.join("data_2"), b"new").unwrap();
        assert_eq!(find_data_dir(tmp.path(), GameId::Zzz).unwrap(), data);
        let files = cache_files(&data);
        assert_eq!(files.len(), 2);
        assert_eq!(std::fs::read(&files[0]).unwrap(), b"new");
    }

    /// Read-only check on this machine: prints only whether a link exists and its host.
    /// Run: `cargo test real_machine_discovery -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_machine_discovery() {
        let settings = Settings::default();
        for game in [GameId::Zzz, GameId::Hsr, GameId::Genshin, GameId::Endfield] {
            let dirs = if game == GameId::Endfield { vec![] } else { candidate_data_dirs(game, &settings, None) };
            let d = discover(game, &settings, None);
            println!(
                "{:?}: data dirs={:?} found={} host={:?} source={:?} msg={}",
                game, dirs, d.info.found, d.info.host, d.info.source, d.info.message
            );
            if let Some(url) = &d.url {
                // never print the link itself
                println!("  has authkey/token: {}", url.contains("authkey=") || url.contains("u8_token="));
            }
        }
    }
}

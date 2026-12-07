use crate::models::{GameId, SteamGame};
use anyhow::{anyhow, bail, Context, Result};
use std::fs;
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

const STEAM_FALLBACK: &str = r"C:\Program Files (x86)\Steam";
static CONFIG_WRITE: Mutex<()> = Mutex::new(());

pub fn steam_root() -> PathBuf {
    let output = windows_command("reg")
        .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"])
        .output();
    if let Ok(output) = output {
        if output.status.success() {
            if let Some(path) = String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(|line| line.split_once("REG_SZ"))
                .find_map(|(name, path)| {
                    let path = path.trim();
                    (name.trim().eq_ignore_ascii_case("SteamPath") && !path.is_empty())
                        .then(|| PathBuf::from(path))
                })
            {
                return path;
            }
        }
    }
    PathBuf::from(STEAM_FALLBACK)
}

fn windows_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    command
}

fn steam_running() -> Result<bool> {
    let output = windows_command("tasklist")
        .args(["/FI", "IMAGENAME eq steam.exe", "/FO", "CSV", "/NH"])
        .output()
        .context("Не удалось проверить, запущен ли Steam")?;
    if !output.status.success() {
        bail!("Не удалось проверить, запущен ли Steam");
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix('"'))
        .filter_map(|line| line.split('"').next())
        .any(|image| image.eq_ignore_ascii_case("steam.exe")))
}

pub fn is_steam_running() -> bool {
    steam_running().unwrap_or(false)
}

pub fn known_game_exe(dir: &Path, game: GameId) -> Option<PathBuf> {
    let names: &[&str] = match game {
        GameId::Zzz => &["ZenlessZoneZero.exe"],
        GameId::Hsr => &["StarRail.exe"],
        GameId::Genshin => &["GenshinImpact.exe", "YuanShen.exe"],
        GameId::Endfield => &["Endfield.exe"],
    };
    names
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

fn library_paths(root: &Path) -> Vec<PathBuf> {
    let mut paths = vec![root.to_path_buf()];
    let Ok(text) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) else {
        return paths;
    };
    let Ok(vdf) = parse(&text) else { return paths };
    let Some(folders) = vdf.get("libraryfolders").and_then(Value::object) else {
        return paths;
    };
    for (key, entry) in &folders.entries {
        if key.parse::<u32>().is_err() {
            continue;
        }
        // Old Steam files store an indexed path directly.
        let value = entry
            .object()
            .and_then(|folder| folder.get("path"))
            .unwrap_or(entry);
        if let Some(path) = value.string().filter(|path| !path.is_empty()) {
            let path = PathBuf::from(path);
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

pub fn detect_game(game: GameId) -> Option<SteamGame> {
    find_game(game, None)
}

pub fn find_game(game: GameId, app_id: Option<u32>) -> Option<SteamGame> {
    find_game_in(&steam_root(), game, app_id)
}

fn find_game_in(root: &Path, game: GameId, app_id: Option<u32>) -> Option<SteamGame> {
    let name = crate::games::game_def(game).name.to_ascii_lowercase();
    let mut without_exe = None;
    for library in library_paths(root) {
        let apps = library.join("steamapps");
        let Ok(entries) = fs::read_dir(&apps) else {
            continue;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            let manifest_id = path
                .file_name()
                .and_then(|file| file.to_str())
                .and_then(|file| file.strip_prefix("appmanifest_"))
                .and_then(|file| file.strip_suffix(".acf"))
                .and_then(|id| id.parse::<u32>().ok());
            let Some(manifest_id) = manifest_id else {
                continue;
            };
            if app_id.is_some_and(|id| id != manifest_id) {
                continue;
            }
            let Ok(text) = fs::read_to_string(path) else {
                continue;
            };
            let Ok(vdf) = parse(&text) else { continue };
            let Some(app) = vdf.get("AppState").and_then(Value::object) else {
                continue;
            };
            let matches_name = app
                .get("name")
                .and_then(Value::string)
                .is_some_and(|value| value.to_ascii_lowercase().contains(&name));
            if app_id.is_none() && !matches_name {
                continue;
            }
            let Some(folder) = app.get("installdir").and_then(Value::string) else {
                continue;
            };
            if !matches!(
                Path::new(folder)
                    .components()
                    .collect::<Vec<_>>()
                    .as_slice(),
                [std::path::Component::Normal(_)]
            ) {
                continue;
            }
            let install_dir = apps.join("common").join(folder);
            let exe = known_game_exe(&install_dir, game).or_else(|| {
                fs::read_dir(&install_dir)
                    .ok()?
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.extension()
                            .and_then(|ext| ext.to_str())
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                            && path.is_file()
                    })
                    .min()
            });
            let found = SteamGame {
                app_id: manifest_id,
                install_dir: install_dir.to_string_lossy().into_owned(),
                exe: exe.map(|path| path.to_string_lossy().into_owned()),
            };
            if found.exe.is_some() {
                return Some(found);
            }
            without_exe.get_or_insert(found);
        }
    }
    without_exe
}

fn local_configs() -> Result<Vec<PathBuf>> {
    let userdata = steam_root().join("userdata");
    let accounts = match fs::read_dir(&userdata) {
        Ok(accounts) => accounts,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).context("Не удалось прочитать папку Steam userdata"),
    };
    let mut configs = Vec::new();
    for account in accounts {
        let account = account?;
        if account
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
            .is_none()
        {
            continue;
        }
        let config = account.path().join("config/localconfig.vdf");
        match config.metadata() {
            Ok(metadata) if metadata.is_file() => {
                configs.push((metadata.modified().ok(), config));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("Не удалось прочитать {}", config.display()))
            }
        }
    }
    configs.sort_by(|left, right| right.0.cmp(&left.0).then(left.1.cmp(&right.1)));
    Ok(configs.into_iter().map(|(_, config)| config).collect())
}

fn active_account() -> Option<u32> {
    let output = windows_command("reg")
        .args([
            "query",
            r"HKCU\Software\Valve\Steam\ActiveProcess",
            "/v",
            "ActiveUser",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let (_, value) = text.lines().find_map(|line| line.split_once("REG_DWORD"))?;
    let account = u32::from_str_radix(value.trim().strip_prefix("0x")?, 16).ok()?;
    (account != 0).then_some(account)
}

pub fn launch_options(app_id: u32) -> Option<String> {
    let configs = local_configs().ok()?;
    let active = active_account().map(|account| account.to_string());
    let config = configs
        .iter()
        .find(|config| {
            let account = config
                .parent()
                .and_then(Path::parent)
                .and_then(Path::file_name);
            active
                .as_deref()
                .is_some_and(|active| account == Some(active.as_ref()))
        })
        .or_else(|| configs.first())?;
    let text = fs::read_to_string(config).ok()?;
    let vdf = parse(&text).ok()?;
    current_options(&vdf, &app_id.to_string()).map(String::from)
}

#[allow(dead_code)]
pub fn set_launch_options(app_id: u32, value: Option<&str>) -> Result<()> {
    update_launch_options(app_id, |_| value.map(String::from))
}

pub fn update_launch_options(
    app_id: u32,
    update: impl Fn(Option<&str>) -> Option<String>,
) -> Result<()> {
    let _guard = CONFIG_WRITE
        .lock()
        .map_err(|_| anyhow!("Не удалось заблокировать настройки Steam"))?;
    require_steam_closed()?;
    let configs = local_configs()?;
    if configs.is_empty() {
        bail!("Файл localconfig.vdf не найден. Войдите в Steam, затем закройте его и повторите.");
    }
    let app_id = app_id.to_string();
    let mut pending = Vec::new();
    for path in configs {
        let read_error = || format!("Не удалось прочитать {}", path.display());
        let text = fs::read_to_string(&path).with_context(read_error)?;
        let vdf = parse(&text).with_context(read_error)?;
        let old = current_options(&vdf, &app_id);
        let new = update(old);
        if old != new.as_deref() {
            let edited = edit_options(&text, &vdf, &app_id, new.as_deref())?;
            let mut backup = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            backup.write_all(text.as_bytes())?;
            backup.as_file().sync_all()?;
            let mut replacement = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            replacement.write_all(edited.as_bytes())?;
            replacement.as_file().sync_all()?;
            pending.push((path, backup, replacement));
        }
    }
    for (path, backup, replacement) in pending {
        require_steam_closed()?;
        backup
            .persist(path.with_extension("vdf.bak"))
            .map_err(|error| error.error)
            .with_context(|| format!("Не удалось сохранить копию {}", path.display()))?;
        replacement
            .persist(&path)
            .map_err(|error| error.error)
            .with_context(|| format!("Не удалось обновить {}", path.display()))?;
    }
    Ok(())
}

fn require_steam_closed() -> Result<()> {
    if steam_running()? {
        bail!("Полностью закройте Steam, включая значок в области уведомлений, и повторите.");
    }
    Ok(())
}

#[derive(Default)]
struct Map {
    entries: Vec<(String, Value)>,
    close: usize,
}

impl Map {
    fn get(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .rev()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value)
    }
}

struct Value {
    data: Data,
    pair: Range<usize>,
    token: Range<usize>,
}

enum Data {
    String(String),
    Object(Map),
}

impl Value {
    fn object(&self) -> Option<&Map> {
        match &self.data {
            Data::Object(map) => Some(map),
            Data::String(_) => None,
        }
    }

    fn string(&self) -> Option<&str> {
        match &self.data {
            Data::String(text) => Some(text),
            Data::Object(_) => None,
        }
    }
}

struct Parser<'a> {
    input: &'a str,
    offset: usize,
}

fn parse(input: &str) -> Result<Map> {
    Parser {
        input,
        offset: if input.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            0
        },
    }
    .map(0)
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.input.as_bytes().get(self.offset).copied()
    }

    fn skip(&mut self) -> Result<()> {
        loop {
            while self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
                self.offset += 1;
            }
            let rest = &self.input[self.offset..];
            if rest.starts_with("//") {
                self.offset += rest.find('\n').unwrap_or(rest.len());
            } else if let Some(comment) = rest.strip_prefix("/*") {
                self.offset += comment
                    .find("*/")
                    .ok_or_else(|| anyhow!("Незакрытый комментарий VDF"))?
                    + 4;
            } else {
                return Ok(());
            }
        }
    }

    fn atom(&mut self) -> Result<String> {
        let start = self.offset;
        if self.peek() == Some(b'"') {
            self.offset += 1;
            let mut bytes = Vec::new();
            while let Some(byte) = self.peek() {
                self.offset += 1;
                match byte {
                    b'"' => return Ok(String::from_utf8(bytes)?),
                    b'\\' if matches!(self.peek(), Some(b'"' | b'\\')) => {
                        bytes.push(self.peek().unwrap());
                        self.offset += 1;
                    }
                    _ => bytes.push(byte),
                }
            }
            bail!("Незакрытая строка VDF");
        }
        while self
            .peek()
            .is_some_and(|byte| !byte.is_ascii_whitespace() && !b"{}\"".contains(&byte))
        {
            self.offset += 1;
        }
        if self.offset == start {
            bail!("Ожидалось значение VDF");
        }
        Ok(self.input[start..self.offset].into())
    }

    fn map(&mut self, depth: usize) -> Result<Map> {
        if depth > 64 {
            bail!("Слишком глубокая вложенность VDF");
        }
        let mut map = Map::default();
        loop {
            self.skip()?;
            let start = self.offset;
            match self.peek() {
                None if depth == 0 => {
                    map.close = start;
                    return Ok(map);
                }
                Some(b'}') if depth > 0 => {
                    self.offset += 1;
                    map.close = start;
                    return Ok(map);
                }
                None | Some(b'}') => bail!("Непарная скобка VDF"),
                _ => {}
            }
            let key = self.atom()?;
            self.skip()?;
            let token_start = self.offset;
            let data = if self.peek() == Some(b'{') {
                self.offset += 1;
                Data::Object(self.map(depth + 1)?)
            } else {
                Data::String(self.atom()?)
            };
            let token_end = self.offset;
            self.skip()?;
            // A KeyValues entry can have a trailing platform condition.
            let pair_end = if self.peek() == Some(b'[') {
                let rest = &self.input[self.offset..];
                self.offset += rest
                    .find(']')
                    .ok_or_else(|| anyhow!("Незакрытое условие VDF"))?
                    + 1;
                self.offset
            } else {
                token_end
            };
            map.entries.push((
                key,
                Value {
                    data,
                    pair: start..pair_end,
                    token: token_start..token_end,
                },
            ));
        }
    }
}

fn options_path(app: &str) -> [&str; 7] {
    [
        "UserLocalConfigStore",
        "Software",
        "Valve",
        "Steam",
        "apps",
        app,
        "LaunchOptions",
    ]
}

fn current_options<'a>(vdf: &'a Map, app: &str) -> Option<&'a str> {
    let fields = options_path(app);
    let (key, sections) = fields.split_last()?;
    let map = sections
        .iter()
        .try_fold(vdf, |map, section| map.get(section)?.object())?;
    map.get(key)?.string()
}

fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn edit_options(text: &str, vdf: &Map, app: &str, value: Option<&str>) -> Result<String> {
    let mut output = text.to_owned();
    let fields = options_path(app);
    let mut map = vdf;
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    for (depth, key) in fields.iter().enumerate() {
        let Some(entry) = map.get(key) else {
            if let Some(value) = value {
                let remaining = &fields[depth..];
                let mut insertion = String::from(newline);
                for (offset, field) in remaining.iter().enumerate() {
                    let indent = "\t".repeat(depth + offset);
                    insertion.push_str(&format!("{indent}{}", quote(field)));
                    if offset + 1 == remaining.len() {
                        insertion.push_str(&format!("\t\t{}{newline}", quote(value)));
                    } else {
                        insertion.push_str(&format!("{newline}{indent}{{{newline}"));
                    }
                }
                for offset in (0..remaining.len() - 1).rev() {
                    let indent = "\t".repeat(depth + offset);
                    insertion.push_str(&format!("{indent}}}{newline}"));
                }
                let line_start = text[..map.close].rfind('\n').map_or(0, |index| index + 1);
                let offset = if text[line_start..map.close].trim().is_empty() {
                    insertion.drain(..newline.len());
                    line_start
                } else {
                    map.close
                };
                output.insert_str(offset, &insertion);
            }
            return Ok(output);
        };
        if depth + 1 == fields.len() {
            if entry.string().is_none() {
                bail!("Некорректное поле LaunchOptions в VDF");
            }
            match value {
                Some(value) => output.replace_range(entry.token.clone(), &quote(value)),
                None => {
                    let start = text[..entry.pair.start]
                        .rfind('\n')
                        .map_or(0, |index| index + 1);
                    let end = text[entry.pair.end..]
                        .find('\n')
                        .map(|index| entry.pair.end + index);
                    let range = match end {
                        Some(end)
                            if text[start..entry.pair.start].trim().is_empty()
                                && text[entry.pair.end..end].trim().is_empty() =>
                        {
                            start..end + 1
                        }
                        _ => entry.pair.clone(),
                    };
                    output.replace_range(range, "");
                }
            }
            return Ok(output);
        }
        map = entry
            .object()
            .ok_or_else(|| anyhow!("Некорректный раздел VDF: {key}"))?;
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bom_comments_conditions_paths_and_escaped_quotes() {
        let input = r#"
            // header
            libraryfolders {
                "0" { path "D:\\Игры\\Steam" label "\"Библиотека\"" [WIN32] }
                "1" "E:\Games" /* old format */
            }
        "#;
        let vdf = parse(&format!("\u{feff}{input}")).unwrap();
        let folders = vdf.get("LIBRARYFOLDERS").unwrap().object().unwrap();
        let first = folders.get("0").unwrap().object().unwrap();
        assert_eq!(first.get("path").unwrap().string(), Some(r"D:\Игры\Steam"));
        assert_eq!(first.get("label").unwrap().string(), Some("\"Библиотека\""));
        assert_eq!(folders.get("1").unwrap().string(), Some(r"E:\Games"));
        assert!(parse("root { comment \"unclosed").is_err());
    }

    #[test]
    fn replaces_only_target_value_and_preserves_comments_and_formatting() {
        let input = concat!(
            "\u{feff}UserLocalConfigStore { Software { Valve { Steam { apps {\r\n",
            "  11 { LaunchOptions \"-old\" }\r\n",
            "  12 {\r\n    \"LaunchOptions\"\t\"-old\" // keep\r\n  }\r\n",
            "} } } } }\r\n"
        );
        let value = r#""C:\XXMI Launcher.exe" --nogui %COMMAND%"#;
        let edited = edit_options(input, &parse(input).unwrap(), "12", Some(value)).unwrap();
        assert_eq!(
            edited,
            input.replace("\"-old\" // keep", &format!("{} // keep", quote(value)))
        );
        assert_eq!(current_options(&parse(&edited).unwrap(), "12"), Some(value));
        let edited = edit_options(&edited, &parse(&edited).unwrap(), "12", None).unwrap();
        assert!(edited.contains(" // keep\r\n"));
        assert_eq!(
            current_options(&parse(&edited).unwrap(), "11"),
            Some("-old")
        );
        assert_eq!(current_options(&parse(&edited).unwrap(), "12"), None);
    }

    #[test]
    fn inserts_missing_nested_sections_and_removes_added_line() {
        let original = "UserLocalConfigStore\r\n{\r\n\t\"Other\" \"keep\"\r\n}\r\n";
        let added = edit_options(original, &parse(original).unwrap(), "12", Some("-arg")).unwrap();
        let vdf = parse(&added).unwrap();
        assert_eq!(current_options(&vdf, "12"), Some("-arg"));
        assert_eq!(added.matches('\n').count(), added.matches("\r\n").count());
        assert!(added.contains("\t\"Other\" \"keep\"\r\n"));
        let removed = edit_options(&added, &vdf, "12", None).unwrap();
        assert_eq!(current_options(&parse(&removed).unwrap(), "12"), None);
        assert!(!removed.contains("LaunchOptions"));
    }

    #[test]
    fn detects_manifests_in_a_secondary_library() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("Steam");
        let library = fixture.path().join("Игры");
        let apps = library.join("steamapps");
        let install = apps.join("common").join("Installed Game");
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::create_dir_all(&install).unwrap();
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                "libraryfolders {{ \"1\" {{ path {} }} }}",
                quote(library.to_str().unwrap())
            ),
        )
        .unwrap();
        fs::write(
            apps.join("appmanifest_42.acf"),
            r#"AppState { name "GENSHIN IMPACT (Global)" installdir "Installed Game" }"#,
        )
        .unwrap();
        fs::write(install.join("Generic.exe"), "").unwrap();
        let found = find_game_in(&root, GameId::Genshin, None).unwrap();
        assert_eq!(found.app_id, 42);
        assert_eq!(
            found.exe.as_deref().map(Path::new),
            Some(install.join("Generic.exe").as_path())
        );
        fs::write(install.join("YuanShen.exe"), "").unwrap();
        let found = find_game_in(&root, GameId::Genshin, Some(42)).unwrap();
        assert_eq!(
            found.exe.as_deref().map(Path::new),
            Some(install.join("YuanShen.exe").as_path())
        );
        assert!(find_game_in(&root, GameId::Zzz, None).is_none());
    }
}

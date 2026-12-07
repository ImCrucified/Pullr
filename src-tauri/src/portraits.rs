use crate::{gamebanana::get_json, models::GameId, state::AppState};
use reqwest::Url;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use tauri::State;

const NANOKA: &str = "https://static.nanoka.cc";
const ENKA_ICONS: &str = "https://enka.network/ui";
const ENDFIELD_CODEX: &str = "https://akendfield.tools";
const ZZZ_STEAM_AVATARS: &str =
    "https://shared.akamai.steamstatic.com/community_assets/images/items/4162040";
const CACHE_TTL: i64 = 7 * 24 * 60 * 60;
const CACHE_VERSION: &str = "2";

fn normalize(name: &str) -> String {
    name.bytes()
        .filter(u8::is_ascii_alphanumeric)
        .map(|c| char::from(c.to_ascii_lowercase()))
        .collect()
}

async fn portrait_json(state: &AppState, source: &str) -> Option<Value> {
    let mut url = Url::parse(source).ok()?;
    url.query_pairs_mut()
        .append_pair("gachamods", CACHE_VERSION);
    get_json(state, url, CACHE_TTL).await.ok()
}

async fn load_catalog(state: &AppState, game: &str) -> BTreeMap<String, Value> {
    let Some(manifest) = portrait_json(state, &format!("{NANOKA}/manifest.json")).await else {
        return BTreeMap::new();
    };
    let versions = &manifest[game];
    let load = |channel: &str| {
        let version = versions[channel].as_str().filter(|version| {
            !version.is_empty()
                && version
                    .bytes()
                    .all(|c| c.is_ascii_digit() || c == b'.' || c == b'+')
        });
        async move {
            let version = version?;
            portrait_json(state, &format!("{NANOKA}/{game}/{version}/character.json")).await
        }
    };
    let (live, latest) = tokio::join!(load("live"), load("latest"));
    [live, latest]
        .into_iter()
        .flatten()
        .filter_map(|catalog| catalog.as_object().cloned())
        .flatten()
        .collect()
}

fn nanoka_portrait(game: GameId, id: &str, row: &Value) -> Option<String> {
    let asset = match game {
        GameId::Zzz => {
            let number = row["icon"].as_str()?.strip_prefix("IconRole")?;
            format!("zzz/IconRoleCircle{number}")
        }
        GameId::Hsr => {
            if id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            format!("hsr/avatarroundicon/{id}")
        }
        GameId::Genshin => {
            let icon = row["icon"].as_str()?;
            if !icon.starts_with("UI_AvatarIcon_")
                || !icon.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                return None;
            }
            format!("gi/{icon}")
        }
        GameId::Endfield => return None,
    };
    Some(format!("{NANOKA}/assets/{asset}.webp"))
}

fn aliases(game: GameId, id: &str, row: &Value) -> &'static [&'static str] {
    match (game, id) {
        (GameId::Genshin, _) => match row["icon"].as_str() {
            Some("UI_AvatarIcon_PlayerBoy") => &["Aether", "Traveler Aether", "Traveler Male"],
            Some("UI_AvatarIcon_PlayerGirl") => &["Lumine", "Traveler Lumine", "Traveler Female"],
            _ => &[],
        },
        (GameId::Hsr, "8001") => &[
            "Trailblazer",
            "Caelus",
            "Trailblazer Destruction",
            "Caelus Destruction",
        ],
        (GameId::Hsr, "8002") => &["Stelle", "Stelle Destruction"],
        (GameId::Hsr, "8003") => &["Trailblazer Preservation", "Caelus Preservation"],
        (GameId::Hsr, "8004") => &["Stelle Preservation"],
        (GameId::Hsr, "8005") => &["Trailblazer Harmony", "Caelus Harmony"],
        (GameId::Hsr, "8006") => &["Stelle Harmony"],
        (GameId::Hsr, "8007") => &["Trailblazer Remembrance", "Caelus Remembrance"],
        (GameId::Hsr, "8008") => &["Stelle Remembrance"],
        (GameId::Hsr, "8009") => &["Trailblazer Elation", "Caelus Elation"],
        (GameId::Hsr, "8010") => &["Stelle Elation"],
        (GameId::Hsr, "1001") => &["March 7th Preservation"],
        (GameId::Hsr, "1224") => &["March 7th Hunt", "March 7th The Hunt"],
        (GameId::Hsr, "1213") => &["Imbibitor Lunae"],
        (GameId::Hsr, "1414") => &["Permansor Terrae"],
        (GameId::Hsr, "1506") => &["Silver Wolf Lv.999"],
        (GameId::Hsr, "1511") => &["Aha"],
        (GameId::Zzz, "1011") => &["Anby Demara"],
        (GameId::Zzz, "1021") => &["Nekomiya Mana"],
        (GameId::Zzz, "1031") => &["Nicole Demara"],
        (GameId::Zzz, "1051") => &["Yidhari Murphy"],
        (GameId::Zzz, "1061") => &["Corin Wickes"],
        (GameId::Zzz, "1071") => &["Caesar King"],
        (GameId::Zzz, "1081") => &["Billy Kid"],
        (GameId::Zzz, "1091") => &["Hoshimi Miyabi"],
        (GameId::Zzz, "1101") => &["Koleda Belobog"],
        (GameId::Zzz, "1111") => &["Anton Ivanov"],
        (GameId::Zzz, "1121") => &["Ben Bigger"],
        (GameId::Zzz, "1141") => &["Von Lycaon"],
        (GameId::Zzz, "1151") => &["Luciana de Montefio"],
        (GameId::Zzz, "1171") => &["Burnice White"],
        (GameId::Zzz, "1181") => &["Grace Howard"],
        (GameId::Zzz, "1191") => &["Ellen Joe"],
        (GameId::Zzz, "1201") => &["Asaba Harumasa"],
        (GameId::Zzz, "1211") => &["Alexandrina Sebastiane"],
        (GameId::Zzz, "1221") => &["Yanagi Tsukishiro"],
        (GameId::Zzz, "1261") => &["Jane Doe"],
        (GameId::Zzz, "1271") => &["Seth Lowell"],
        (GameId::Zzz, "1281") => &["Piper Wheel"],
        (GameId::Zzz, "1291") => &["Hugo Vlad"],
        (GameId::Zzz, "1301") => &["Orphie Magnusson", "Orphie and Magus"],
        (GameId::Zzz, "1321") => &["Evelyn Chevalier"],
        (GameId::Zzz, "1331") => &["Vivian Banshee"],
        (GameId::Zzz, "1351") => &["Pulchra Fellini"],
        (GameId::Zzz, "1401") => &["Alice Thymefield"],
        (GameId::Zzz, "1411") => &["Yuzuha Ukinami"],
        (GameId::Zzz, "1441") => &["Komano Manato"],
        (GameId::Zzz, "1451") => &["Lucia Elowen"],
        (GameId::Zzz, "1561") => &["Velina Airgid"],
        (GameId::Zzz, "1571") => &["Norma Hollowell"],
        (GameId::Zzz, "1581") => &["Remielle Dan"],
        (GameId::Zzz, "1591") => &["Sigrid de L'Azur"],
        (GameId::Zzz, "1611") => &["Claret Flint"],
        (GameId::Zzz, "1621") => &["Roxy Ifrita Pryce"],
        (GameId::Zzz, "1631") => &["Severian Lowell"],
        (GameId::Zzz, "1641") => &["Phoenix Reffaella"],
        _ => &[],
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Portrait {
    /// Normalized (a-z0-9) key of the display name.
    pub key: String,
    /// Proper English display name.
    pub name: String,
    pub url: String,
    /// Other normalized keys that resolve to this portrait.
    pub aliases: Vec<String>,
}

fn valid_portrait_name(name: &str) -> bool {
    let name = name.trim();
    !name.contains(['_', '{', '}'])
        && name.chars().any(char::is_alphabetic)
        && !matches!(
            name.to_ascii_lowercase().as_str(),
            "nickname" | "test" | "test character" | "placeholder" | "dummy"
        )
}

/// One entry per character: `(display name, all known names, url)`.
fn index_portraits(
    entries: impl IntoIterator<Item = (String, Vec<String>, String)>,
) -> Vec<Portrait> {
    let mut portraits: Vec<Portrait> = Vec::new();
    let mut display_keys: HashMap<String, usize> = HashMap::new();
    let mut claimed: HashMap<String, usize> = HashMap::new();
    let mut first_names: HashMap<String, Option<usize>> = HashMap::new();
    for (display, names, url) in entries {
        let key = normalize(&display);
        if key.is_empty() || !valid_portrait_name(&display) {
            continue;
        }
        let index = *display_keys.entry(key.clone()).or_insert_with(|| {
            let index = portraits.len();
            portraits.push(Portrait {
                key: key.clone(),
                name: display.trim().to_string(),
                url,
                aliases: Vec::new(),
            });
            index
        });
        claimed.entry(key.clone()).or_insert(index);
        for name in std::iter::once(&display).chain(names.iter()) {
            let alias = normalize(name);
            if alias.is_empty() || !valid_portrait_name(name) {
                continue;
            }
            if claimed.get(&alias).copied().unwrap_or(index) == index
                && alias != key
                && !portraits[index].aliases.contains(&alias)
            {
                claimed.insert(alias.clone(), index);
                portraits[index].aliases.push(alias);
            } else if !claimed.contains_key(&alias) {
                claimed.insert(alias, index);
            }
            if let Some(first) = name
                .split_whitespace()
                .next()
                .map(normalize)
                .filter(|key| !key.is_empty())
            {
                let candidate = first_names.entry(first).or_insert(Some(index));
                if candidate.is_some_and(|existing| existing != index) {
                    *candidate = None;
                }
            }
        }
    }
    for (name, index) in first_names {
        if let Some(index) = index {
            if let std::collections::hash_map::Entry::Vacant(slot) = claimed.entry(name.clone()) {
                slot.insert(index);
                portraits[index].aliases.push(name);
            }
        }
    }
    for portrait in &mut portraits {
        portrait.aliases.sort();
    }
    portraits
}

fn clean_name(name: &str) -> String {
    name.replace("<unbreak>", "").replace("</unbreak>", "")
}

fn portrait_urls(game: GameId, catalog: &BTreeMap<String, Value>) -> Vec<Portrait> {
    let entries = catalog.iter().filter_map(|(id, row)| {
        let url = nanoka_portrait(game, id, row)?;
        let en = row["en"].as_str().map(clean_name).unwrap_or_default();
        let extra: Vec<String> = aliases(game, id, row)
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        let prefer_alias = game == GameId::Zzz
            || en.is_empty()
            || en.contains('{')
            || en.eq_ignore_ascii_case("traveler");
        let display = match (game, id.parse::<u32>().ok(), extra.first()) {
            (GameId::Hsr, Some(id @ 8001..=8010), _) => {
                if id % 2 == 1 { "Caelus".into() } else { "Stelle".into() }
            }
            (GameId::Hsr, Some(1224), Some(alias)) => alias.clone(),
            (_, _, Some(alias)) if prefer_alias => alias.clone(),
            _ => en.clone(),
        };
        let names = std::iter::once(en).chain(extra).collect();
        Some((display, names, url))
    });
    let mut portraits = index_portraits(entries);
    if game == GameId::Genshin
        && !portraits
            .iter()
            .any(|p| p.key == "paimon" || p.aliases.iter().any(|a| a == "paimon"))
    {
        portraits.push(Portrait {
            key: "paimon".into(),
            name: "Paimon".into(),
            url: format!("{ENKA_ICONS}/UI_AvatarIcon_Paimon.png"),
            aliases: Vec::new(),
        });
    }
    if game == GameId::Zzz {
        // The playable-agent catalog excludes the two Proxies.
        for (name, image) in [
            ("Belle", "3547f5f36e0ce524946c797baa1d19bbae7b85dd"),
            ("Wise", "daa1e918c7a5b9348a914d0e3de54b0e9fc13727"),
        ] {
            let key = normalize(name);
            if !portraits.iter().any(|p| p.key == key) {
                portraits.push(Portrait {
                    key,
                    name: name.into(),
                    url: format!("{ZZZ_STEAM_AVATARS}/{image}.jpg"),
                    aliases: Vec::new(),
                });
            }
        }
    }
    portraits
}

async fn endfield_portraits(state: &AppState) -> Vec<Portrait> {
    let url = format!("{ENDFIELD_CODEX}/data/codex-chunks/operator-index.json");
    let Some(catalog) = portrait_json(state, &url).await else {
        return Vec::new();
    };
    let entries = catalog
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["id"].as_str()?;
            let name = row["englishName"].as_str().or_else(|| row["name"].as_str())?;
            let names: Vec<String> = match id {
                "chr_0002_endminm" => vec![
                    name.into(),
                    "Endministrator M".into(),
                    "Endministrator Male".into(),
                    "Male Endministrator".into(),
                ],
                "chr_0003_endminf" => vec![
                    "Endministrator F".into(),
                    "Endministrator Female".into(),
                    "Female Endministrator".into(),
                ],
                _ => vec![name.into()],
            };
            let path = row["imageUrl"].as_str()?;
            if !path.starts_with("/assets/codex-operators/") {
                return None;
            }
            let url = match id {
                // The codex only has a vertical preview for this upcoming operator.
                "chr_0039_mimino" => format!(
                    "{ENDFIELD_CODEX}/cdn-cgi/image/format=png,width=152,height=152,fit=cover,gravity=top{path}"
                ),
                _ => format!("{ENDFIELD_CODEX}{path}"),
            };
            Some((names[0].clone(), names, url))
        });
    index_portraits(entries)
}

/// Character release times (item_id -> unix seconds) from Nanoka; empty when offline.
/// Used by the pull history to tell a banner's featured character from off-rate ones.
pub async fn release_dates(state: &AppState, game: GameId) -> HashMap<String, i64> {
    let code = match game {
        GameId::Zzz => "zzz",
        GameId::Hsr => "hsr",
        GameId::Genshin => "gi",
        GameId::Endfield => return HashMap::new(),
    };
    load_catalog(state, code)
        .await
        .into_iter()
        .filter_map(|(id, row)| {
            let release = match &row["release"] {
                Value::Number(n) => n.as_i64(),
                Value::String(s) => chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
                    .ok()
                    .map(|t| t.and_utc().timestamp()),
                _ => None,
            }?;
            Some((id, release))
        })
        .collect()
}

#[tauri::command]
pub async fn character_portraits(
    state: State<'_, AppState>,
    game: GameId,
) -> Result<Vec<Portrait>, String> {
    let code = match game {
        GameId::Zzz => "zzz",
        GameId::Hsr => "hsr",
        GameId::Genshin => "gi",
        GameId::Endfield => return Ok(endfield_portraits(&state).await),
    };
    Ok(portrait_urls(game, &load_catalog(&state, code).await))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Flattens portraits into the key/alias -> url lookup the frontend builds.
    fn lookup(portraits: &[Portrait]) -> HashMap<String, String> {
        let mut map = HashMap::new();
        for p in portraits {
            map.entry(p.key.clone()).or_insert_with(|| p.url.clone());
            for alias in &p.aliases {
                map.entry(alias.clone()).or_insert_with(|| p.url.clone());
            }
        }
        map
    }

    #[test]
    fn uses_avatar_assets_and_matches_category_names() {
        let zzz_list = portrait_urls(
            GameId::Zzz,
            &BTreeMap::from([
                ("1191".into(), json!({"en": "Ellen", "icon": "IconRole21"})),
                (
                    "1301".into(),
                    json!({"en": "Orphie & Magus", "icon": "IconRole49"}),
                ),
            ]),
        );
        let zzz = lookup(&zzz_list);
        assert_eq!(zzz["ellen"], zzz["ellenjoe"]);
        assert!(zzz["ellenjoe"].ends_with("/IconRoleCircle21.webp"));
        assert_eq!(zzz["orphiemagnusson"], zzz["orphieandmagus"]);
        assert!(zzz_list.iter().any(|p| p.name == "Ellen Joe" && p.key == "ellenjoe"));
        assert!(zzz_list.iter().any(|p| p.name == "Belle"));
        let genshin_list = portrait_urls(
            GameId::Genshin,
            &BTreeMap::from([
                (
                    "10000005-2".into(),
                    json!({"en": "Traveler", "icon": "UI_AvatarIcon_PlayerBoy"}),
                ),
                (
                    "10000007-2".into(),
                    json!({"en": "Traveler", "icon": "UI_AvatarIcon_PlayerGirl"}),
                ),
            ]),
        );
        let genshin = lookup(&genshin_list);
        assert_eq!(genshin["traveler"], genshin["aether"]);
        assert!(genshin["lumine"].ends_with("/UI_AvatarIcon_PlayerGirl.webp"));
        assert!(genshin_list.iter().any(|p| p.name == "Aether"));
        assert!(genshin_list.iter().any(|p| p.name == "Paimon"));
        let hsr_list = portrait_urls(
            GameId::Hsr,
            &BTreeMap::from([
                ("1002".into(), json!({"en": "Dan Heng"})),
                ("1213".into(), json!({"en": "Dan Heng • Imbibitor Lunae"})),
                ("1511".into(), json!({"en": "Aeon ★ Aha"})),
                ("8001".into(), json!({"en": "{NICKNAME}"})),
                ("8002".into(), json!({"en": "{NICKNAME}"})),
            ]),
        );
        let hsr = lookup(&hsr_list);
        assert_eq!(hsr["trailblazer"], hsr["caelus"]);
        assert_ne!(hsr["stelle"], hsr["caelus"]);
        assert_eq!(hsr["danhengimbibitorlunae"], hsr["imbibitorlunae"]);
        assert!(hsr["aha"].ends_with("/avatarroundicon/1511.webp"));
        assert!(!hsr.contains_key("dan"));
        assert!(!hsr.contains_key("nickname"));
        assert!(hsr_list.iter().all(|p| !p.name.contains('{')));
    }

    #[test]
    fn keeps_proper_names_and_collapses_duplicate_proxies_and_travelers() {
        let zzz = portrait_urls(
            GameId::Zzz,
            &BTreeMap::from([
                ("1".into(), json!({"en": "Avatar_Female_Size03_Secilia", "icon": "IconRole1"})),
                ("2".into(), json!({"en": "Avatar_Male_Size01", "icon": "IconRole2"})),
                ("3".into(), json!({"en": "123 !", "icon": "IconRole3"})),
                ("4".into(), json!({"en": "Placeholder", "icon": "IconRole4"})),
                ("5".into(), json!({"en": "Belle", "icon": "IconRole5"})),
                ("6".into(), json!({"en": "Belle", "icon": "IconRole6"})),
            ]),
        );
        assert_eq!(zzz.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Belle", "Wise"]);

        let hsr = portrait_urls(
            GameId::Hsr,
            &(8001..=8010).map(|id| (id.to_string(), json!({"en": "{NICKNAME}"}))).collect(),
        );
        assert_eq!(hsr.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Caelus", "Stelle"]);
        let urls = lookup(&hsr);
        assert_eq!(urls["trailblazerharmony"], urls["caelus"]);
        assert_eq!(urls["stelleelation"], urls["stelle"]);

        let genshin = portrait_urls(
            GameId::Genshin,
            &BTreeMap::from([
                ("10000005-2".into(), json!({"en": "Traveler", "icon": "UI_AvatarIcon_PlayerBoy"})),
                ("10000005-3".into(), json!({"en": "Traveler", "icon": "UI_AvatarIcon_PlayerBoy"})),
                ("10000007-2".into(), json!({"en": "Traveler", "icon": "UI_AvatarIcon_PlayerGirl"})),
                ("10000135".into(), json!({"en": "Traveler", "icon": "UI_AvatarIcon_PlayerGirl"})),
            ]),
        );
        assert_eq!(genshin.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Aether", "Lumine", "Paimon"]);
    }

    #[test]
    fn indexes_first_names_only_when_unique() {
        let portraits = lookup(&index_portraits([
            ("Alice Thymefield".into(), vec!["Alice Thymefield".into()], "alice".into()),
            ("Jane Doe".into(), vec!["Jane Doe".into()], "jane doe".into()),
            ("Jane Smith".into(), vec!["Jane Smith".into()], "jane smith".into()),
        ]));
        assert_eq!(portraits["alice"], portraits["alicethymefield"]);
        assert!(!portraits.contains_key("jane"));
    }
}

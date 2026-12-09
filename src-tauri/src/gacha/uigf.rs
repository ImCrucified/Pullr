//! Exchange formats.
//! - UIGF v4.x (uigf.org): `hk4e` / `hkrpg` / `nap` arrays of `{uid, timezone, lang, list}` — import + export.
//! - Legacy import: UIGF v2.x/v3.0 (Genshin, `info.uid` + root `list`) and SRGF v1.0 (HSR).
//! - Endfield has no standard; we use our own documented format:
//!   ```json
//!   { "info": { "format": "pullr-endfield", "version": 1, "export_timestamp": 0, "export_app": "Pullr",
//!               "timezone": 8 },
//!     "accounts": [ { "uid": "...", "region": "...", "lang": "ru-ru",
//!       "list": [ { "id": "char-123", "seq_id": "123", "banner": "special|standard|beginner|weapon",
//!                   "pool_type": "...", "pool_id": "...", "item_id": "...", "name": "...",
//!                   "item_type": "Character|Weapon", "rank": 6, "time": "YYYY-MM-DD HH:MM:SS (UTC+8)",
//!                   "free": false, "pool_name": "banner name, optional" } ] } ] }
//!   ```

use super::{AccountMeta, Record};
use crate::models::GameId;
use serde::Serialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Clone)]
pub struct ParsedAccount {
    pub game: GameId,
    pub uid: String,
    pub meta: AccountMeta,
    pub records: Vec<Record>,
}

pub struct ExportAccount {
    pub uid: String,
    pub meta: AccountMeta,
    pub records: Vec<Record>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub game: GameId,
    pub uid: String,
    pub added: usize,
    pub total: usize,
}

fn key_of(game: GameId) -> &'static str {
    match game {
        GameId::Genshin => "hk4e",
        GameId::Hsr => "hkrpg",
        GameId::Zzz => "nap",
        GameId::Endfield => "endfield",
    }
}

fn s(v: &Value, k: &str) -> Option<String> {
    match &v[k] {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// One UIGF list item -> Record. Returns None for malformed items.
fn record_from_uigf(game: GameId, item: &Value) -> Option<Record> {
    let id = s(item, "id")?;
    let ord = id.parse::<i64>().ok()?;
    let gacha_type = s(item, "gacha_type")?;
    let banner = match game {
        // pity pool: UIGF uigf_gacha_type (400 -> 301); fall back for v2 files without it
        GameId::Genshin => s(item, "uigf_gacha_type").unwrap_or_else(|| if gacha_type == "400" { "301".into() } else { gacha_type.clone() }),
        _ => gacha_type.clone(),
    };
    Some(Record {
        ord,
        banner_type: banner,
        gacha_type,
        gacha_id: s(item, "gacha_id"),
        item_id: s(item, "item_id"),
        name: s(item, "name").unwrap_or_default(),
        item_type: s(item, "item_type"),
        rank: s(item, "rank_type").and_then(|r| r.parse().ok()).unwrap_or(3),
        time: s(item, "time")?,
        free: false,
        raw: Some(item.to_string()),
        id,
    })
}

fn records_of(game: GameId, list: &Value) -> Vec<Record> {
    list.as_array().map(|a| a.iter().filter_map(|i| record_from_uigf(game, i)).collect()).unwrap_or_default()
}

/// Parse any supported file. `current` decides the game of legacy single-game files when ambiguous.
pub fn parse_any(text: &str, current: GameId) -> Result<Vec<ParsedAccount>, String> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "Файл не является JSON".to_string())?;
    let info = &v["info"];
    if info["format"].as_str() == Some("pullr-endfield") {
        return parse_endfield(&v);
    }
    let mut out = Vec::new();
    // UIGF v4
    for game in [GameId::Genshin, GameId::Hsr, GameId::Zzz] {
        let Some(arr) = v[key_of(game)].as_array() else { continue };
        for acc in arr {
            let Some(uid) = s(acc, "uid") else { continue };
            let records = records_of(game, &acc["list"]);
            out.push(ParsedAccount {
                game,
                uid,
                meta: AccountMeta {
                    region: None,
                    timezone: acc["timezone"].as_i64().map(|t| t as i32),
                    lang: s(acc, "lang"),
                },
                records,
            });
        }
    }
    if !out.is_empty() {
        return Ok(out);
    }
    // Legacy: UIGF v2/v3 (Genshin) or SRGF (HSR): info.uid + root list
    if v["list"].is_array() {
        let uid = s(info, "uid").ok_or("В файле нет UID")?;
        let game = if info.get("srgf_version").is_some() {
            GameId::Hsr
        } else if info.get("uigf_version").is_some() {
            GameId::Genshin
        } else {
            current
        };
        if game == GameId::Endfield {
            return Err("Неизвестный формат файла".into());
        }
        let tz = info["region_time_zone"].as_i64().map(|t| t as i32);
        return Ok(vec![ParsedAccount {
            game,
            uid,
            meta: AccountMeta { region: None, timezone: tz, lang: s(info, "lang") },
            records: records_of(game, &v["list"]),
        }]);
    }
    Err("Неизвестный формат файла: ожидается UIGF v4, UIGF v3 или SRGF".into())
}

fn uid_value(uid: &str) -> Value {
    // UIGF v4 declares uid as integer; keep a string when it is not numeric
    uid.parse::<u64>().map(Value::from).unwrap_or_else(|_| Value::from(uid))
}

pub fn export_uigf(game: GameId, accounts: &[ExportAccount]) -> Value {
    let section: Vec<Value> = accounts
        .iter()
        .map(|a| {
            let list: Vec<Value> = a
                .records
                .iter()
                .map(|r| {
                    let mut m = Map::new();
                    if game == GameId::Genshin {
                        m.insert("uigf_gacha_type".into(), r.banner_type.clone().into());
                        m.insert("gacha_type".into(), r.gacha_type.clone().into());
                    } else {
                        // hkrpg: gacha_type is the queried type; nap: UIGF enum = real_gacha_type
                        m.insert("gacha_type".into(), r.banner_type.clone().into());
                        m.insert("gacha_id".into(), r.gacha_id.clone().unwrap_or_default().into());
                    }
                    m.insert("item_id".into(), r.item_id.clone().unwrap_or_default().into());
                    m.insert("count".into(), "1".into());
                    m.insert("time".into(), r.time.clone().into());
                    m.insert("name".into(), r.name.clone().into());
                    m.insert("item_type".into(), r.item_type.clone().unwrap_or_default().into());
                    m.insert("rank_type".into(), r.rank.to_string().into());
                    m.insert("id".into(), r.id.clone().into());
                    Value::Object(m)
                })
                .collect();
            let mut acc = json!({ "uid": uid_value(&a.uid), "timezone": a.meta.timezone.unwrap_or(8), "list": list });
            if let Some(lang) = &a.meta.lang {
                acc["lang"] = normalize_lang(lang).into();
            }
            acc
        })
        .collect();
    let mut root = json!({
        "info": {
            "export_timestamp": chrono::Utc::now().timestamp(),
            "export_app": "Pullr",
            "export_app_version": env!("CARGO_PKG_VERSION"),
            "version": "v4.0"
        }
    });
    root[key_of(game)] = Value::Array(section);
    root
}

/// API `lang` ("ru", "en-us") -> UIGF lang ("ru-ru", "en-us").
fn normalize_lang(lang: &str) -> String {
    let l = lang.to_ascii_lowercase();
    match l.as_str() {
        "ru" => "ru-ru".into(),
        "en" => "en-us".into(),
        "ja" => "ja-jp".into(),
        "ko" => "ko-kr".into(),
        "zh" | "zh-cn" => "zh-cn".into(),
        _ => l,
    }
}

pub fn export_endfield(accounts: &[ExportAccount]) -> Value {
    let accs: Vec<Value> = accounts
        .iter()
        .map(|a| {
            let list: Vec<Value> = a
                .records
                .iter()
                .map(|r| {
                    json!({
                        "id": r.id,
                        "seq_id": r.ord.to_string(),
                        "banner": r.banner_type,
                        "pool_type": r.gacha_type,
                        "pool_id": r.gacha_id,
                        "item_id": r.item_id,
                        "name": r.name,
                        "item_type": r.item_type,
                        "rank": r.rank,
                        "time": r.time,
                        "free": r.free,
                        "pool_name": pool_name(r),
                    })
                })
                .collect();
            json!({ "uid": a.uid, "region": a.meta.region, "lang": a.meta.lang, "list": list })
        })
        .collect();
    json!({
        "info": {
            "format": "pullr-endfield",
            "version": 1,
            "export_timestamp": chrono::Utc::now().timestamp(),
            "export_app": "Pullr",
            "export_app_version": env!("CARGO_PKG_VERSION"),
            "timezone": 8
        },
        "accounts": accs
    })
}

/// Banner name of an Endfield record (`poolName` of the API record), shown on the banner card.
fn pool_name(r: &Record) -> Option<String> {
    let raw: Value = serde_json::from_str(r.raw.as_deref()?).ok()?;
    raw["poolName"].as_str().filter(|name| !name.is_empty()).map(String::from)
}

fn parse_endfield(v: &Value) -> Result<Vec<ParsedAccount>, String> {
    let accs = v["accounts"].as_array().ok_or("В файле нет аккаунтов")?;
    let mut out = Vec::new();
    for a in accs {
        let Some(uid) = s(a, "uid") else { continue };
        let records = a["list"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|i| {
                        Some(Record {
                            id: s(i, "id")?,
                            ord: s(i, "seq_id")?.parse().ok()?,
                            banner_type: s(i, "banner")?,
                            gacha_type: s(i, "pool_type").unwrap_or_default(),
                            gacha_id: s(i, "pool_id"),
                            item_id: s(i, "item_id"),
                            name: s(i, "name").unwrap_or_default(),
                            item_type: s(i, "item_type"),
                            rank: i["rank"].as_u64().unwrap_or(4) as u8,
                            time: s(i, "time")?,
                            free: i["free"].as_bool().unwrap_or(false),
                            // the banner name is read from the API record; keep it in the same shape
                            raw: s(i, "pool_name").map(|name| json!({ "poolName": name }).to_string()),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(ParsedAccount {
            game: GameId::Endfield,
            uid,
            meta: AccountMeta { region: s(a, "region"), timezone: Some(8), lang: s(a, "lang") },
            records,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(id: &str, banner: &str, gt: &str, rank: u8) -> Record {
        Record {
            id: id.into(),
            ord: id.parse().unwrap(),
            banner_type: banner.into(),
            gacha_type: gt.into(),
            gacha_id: Some("2003".into()),
            item_id: Some("1205".into()),
            name: "Blade".into(),
            item_type: Some("Character".into()),
            rank,
            time: "2023-07-01 12:00:00".into(),
            free: false,
            raw: None,
        }
    }

    fn strip(mut r: Record) -> Record {
        r.raw = None;
        r
    }

    #[test]
    fn uigf_v4_round_trip_for_each_game() {
        for (game, recs) in [
            (GameId::Genshin, vec![rec("1688000000000000001", "301", "400", 5), rec("1688000000000000002", "200", "200", 4)]),
            (GameId::Hsr, vec![rec("1688000000000000011", "11", "11", 5)]),
            (GameId::Zzz, vec![rec("1688000000000000021", "2", "2", 4)]),
        ] {
            let meta = AccountMeta { region: None, timezone: Some(1), lang: Some("ru".into()) };
            let v = export_uigf(game, &[ExportAccount { uid: "700123456".into(), meta, records: recs.clone() }]);
            assert_eq!(v["info"]["version"], "v4.0");
            assert_eq!(v[key_of(game)][0]["uid"], 700123456u64);
            assert_eq!(v[key_of(game)][0]["lang"], "ru-ru");
            let text = serde_json::to_string(&v).unwrap();
            let parsed = parse_any(&text, GameId::Endfield).unwrap();
            assert_eq!(parsed.len(), 1);
            let p = &parsed[0];
            assert_eq!((p.game, p.uid.as_str(), p.meta.timezone), (game, "700123456", Some(1)));
            let back: Vec<Record> = p.records.iter().cloned().map(strip).collect();
            let mut expect = recs.clone();
            if game == GameId::Genshin {
                // Genshin has no gacha_id in UIGF
                for r in &mut expect {
                    r.gacha_id = None;
                }
            }
            assert_eq!(back, expect);
        }
    }

    #[test]
    fn imports_legacy_uigf_v3_and_srgf() {
        let v3 = r#"{"info":{"uid":"100000001","lang":"en-us","uigf_version":"v3.0","region_time_zone":8},
            "list":[{"gacha_type":"400","item_id":"","count":"1","time":"2023-01-01 00:00:00","name":"Mona","item_type":"Character","rank_type":"5","id":"1672500000000000001"}]}"#;
        let p = parse_any(v3, GameId::Hsr).unwrap();
        assert_eq!(p[0].game, GameId::Genshin);
        assert_eq!(p[0].records[0].banner_type, "301");
        assert_eq!(p[0].records[0].item_id, None);
        let srgf = r#"{"info":{"uid":"800000001","srgf_version":"v1.0","region_time_zone":8},
            "list":[{"gacha_id":"2001","gacha_type":"11","item_id":"1205","count":"1","time":"2023-07-01 00:00:00","name":"Blade","item_type":"Character","rank_type":"5","id":"1688000000000000001"}]}"#;
        let p = parse_any(srgf, GameId::Genshin).unwrap();
        assert_eq!((p[0].game, p[0].records[0].banner_type.as_str()), (GameId::Hsr, "11"));
        assert!(parse_any("{}", GameId::Hsr).is_err());
        assert!(parse_any("not json", GameId::Hsr).is_err());
    }

    #[test]
    fn endfield_round_trip() {
        let r = Record {
            id: "char-120".into(),
            ord: 120,
            banner_type: "special".into(),
            gacha_type: "E_CharacterGachaPoolType_Special".into(),
            gacha_id: Some("special_1".into()),
            item_id: Some("chr_1".into()),
            name: "Laevatain".into(),
            item_type: Some("Character".into()),
            rank: 6,
            time: "2025-01-16 12:00:00".into(),
            free: true,
            raw: None,
        };
        let v = export_endfield(&[ExportAccount { uid: "server-3".into(), meta: AccountMeta::default(), records: vec![r.clone()] }]);
        let p = parse_any(&serde_json::to_string(&v).unwrap(), GameId::Endfield).unwrap();
        assert_eq!(p[0].game, GameId::Endfield);
        assert_eq!(p[0].records, vec![r.clone()]);

        // The banner name survives the round trip (the rest of the raw API record is not kept).
        let named = Record { raw: Some(r#"{"poolName":"Огонь и сталь","seqId":"120"}"#.into()), ..r };
        let v = export_endfield(&[ExportAccount { uid: "server-3".into(), meta: AccountMeta::default(), records: vec![named.clone()] }]);
        let p = parse_any(&serde_json::to_string(&v).unwrap(), GameId::Endfield).unwrap();
        assert_eq!(pool_name(&p[0].records[0]).as_deref(), Some("Огонь и сталь"));
    }
}

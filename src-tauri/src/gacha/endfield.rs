//! Arknights: Endfield headhunting history (ef-webview API, token from the game's webview log).
//! Requests go only to ef-webview.gryphline.com / ef-webview.hypergryph.com (+ u8.gryphline.com
//! confirm_server for global). Account tokens / passwords are never asked for or stored.
//! API shape per AceDroidX/arknights-gacha-export API.md and ak-endfield-gacha-link-gen [V];
//! response envelope `{code, msg, data:{list, hasMore}}` is [U] — parsed leniently.

use super::discover::{host_of, query_param};
use super::stats::banner_def;
use super::{paginate, AccountMeta, GachaProgress, Page, Record, SyncReport, EXPIRED};
use crate::models::GameId;
use crate::state::AppState;
use serde_json::Value;
use std::time::Duration;

const DELAY: Duration = Duration::from_millis(350);

/// Community-maintained Endfield banner table (official content API + archives, updated daily):
/// poolId -> featured 6★ (`up6_name`) and the full pool. Public data, no user info is sent.
const POOL_TABLE: &str =
    "https://raw.githubusercontent.com/Thanatosoul/Endfield-Gacha-Assets/master/public/data/GachaPoolTable.json";

/// poolId -> featured 6★ item id. Empty when offline; the stats then fall back to inference.
pub async fn featured_items(state: &AppState) -> std::collections::HashMap<String, String> {
    let Ok(url) = reqwest::Url::parse(POOL_TABLE) else { return Default::default() };
    let Ok(table) = crate::gamebanana::get_json(state, url, 6 * 60 * 60).await else { return Default::default() };
    parse_pool_table(&table)
}

pub fn parse_pool_table(table: &Value) -> std::collections::HashMap<String, String> {
    let Some(pools) = table.as_object() else { return Default::default() };
    pools
        .iter()
        .filter_map(|(pool_id, p)| {
            let up = p["up6_name"].as_str().filter(|n| !n.is_empty())?;
            let id = p["all"].as_array()?.iter().find(|a| a["name"].as_str() == Some(up) && a["rarity"].as_u64() == Some(6))?;
            Some((pool_id.clone(), id["id"].as_str()?.to_string()))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct EfLink {
    pub base: &'static str,
    pub cn: bool,
    /// URL-encoded as found in the link.
    pub token: String,
    pub server: String,
    pub lang: String,
    /// Account id if the link carries one [U]; else the caller picks/creates an account.
    pub uid: Option<String>,
}

pub fn parse_link(url: &str) -> Result<EfLink, String> {
    let bad = || "Это не ссылка на историю поиска Endfield. Откройте историю в игре и повторите.".to_string();
    let host = host_of(url.trim()).ok_or_else(bad)?;
    let (base, cn) = match host.as_str() {
        "ef-webview.gryphline.com" => ("https://ef-webview.gryphline.com", false),
        "ef-webview.hypergryph.com" => ("https://ef-webview.hypergryph.com", true),
        _ => return Err(bad()),
    };
    let token = query_param(url, "u8_token").or_else(|| query_param(url, "token")).filter(|t| !t.is_empty()).ok_or_else(bad)?;
    let server = query_param(url, "server")
        .or_else(|| query_param(url, "server_id"))
        .unwrap_or(if cn { "1" } else { "3" });
    let lang = query_param(url, "lang").unwrap_or("ru-ru");
    let uid = ["uid", "role_id", "roleId"]
        .iter()
        .find_map(|k| query_param(url, k))
        .filter(|v| !v.is_empty() && v.len() <= 64)
        .map(String::from);
    Ok(EfLink { base, cn, token: token.into(), server: server.into(), lang: lang.into(), uid })
}

/// Char pool type -> stored banner key.
pub const CHAR_POOLS: &[(&str, &str)] = &[
    ("E_CharacterGachaPoolType_Special", "special"),
    ("E_CharacterGachaPoolType_Standard", "standard"),
    ("E_CharacterGachaPoolType_Beginner", "beginner"),
];

fn s(v: &Value, k: &str) -> Option<String> {
    match &v[k] {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Endfield timestamps are ms; shown in UTC+8 like the in-game history.
pub fn format_ts(ms: i64) -> String {
    let tz = chrono::FixedOffset::east_opt(8 * 3600).unwrap();
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| t.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

/// Raw list entry -> Record. Gifts / non-draw entries return None (but still move the cursor).
pub fn record_from_api(item: &Value, weapon: bool, banner: &str) -> Option<Record> {
    if item["kind"].as_str().is_some_and(|k| k != "draw") {
        return None;
    }
    let seq = s(item, "seqId")?;
    let ord = seq.parse::<i64>().ok()?;
    let (id_key, name_key, kind) = if weapon { ("weaponId", "weaponName", "weapon") } else { ("charId", "charName", "char") };
    let name = s(item, name_key)?;
    let ts = s(item, "gachaTs").and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    Some(Record {
        id: format!("{kind}-{seq}"),
        ord,
        banner_type: banner.to_string(),
        gacha_type: s(item, "poolType").unwrap_or_else(|| banner.to_string()),
        gacha_id: s(item, "poolId"),
        item_id: s(item, id_key),
        name,
        item_type: Some(if weapon { "Weapon" } else { "Character" }.into()),
        rank: item["rarity"].as_u64().or_else(|| s(item, "rarity").and_then(|r| r.parse().ok())).unwrap_or(4) as u8,
        time: format_ts(ts),
        free: item["isFree"].as_bool().unwrap_or(false),
        raw: Some(item.to_string()),
    })
}

/// `{code, msg, data:{list, hasMore}}` -> Page.
pub fn parse_response(body: &Value, weapon: bool, banner: &str) -> Result<Page, String> {
    let code = body["code"].as_i64().or_else(|| body["status"].as_i64()).unwrap_or(0);
    if code == 40100 || code == 401 {
        return Err(EXPIRED.into());
    }
    if code != 0 {
        let msg = body["msg"].as_str().or_else(|| body["message"].as_str()).unwrap_or("");
        return Err(format!("Ошибка API ({code}): {msg}"));
    }
    let data = &body["data"];
    let list = data["list"].as_array().cloned().unwrap_or_default();
    Ok(Page {
        cursor: list.last().and_then(|i| s(i, "seqId")),
        has_more: data["hasMore"].as_bool().unwrap_or(false) && !list.is_empty(),
        items: list.iter().filter_map(|i| record_from_api(i, weapon, banner)).collect(),
    })
}

async fn get_json(http: &reqwest::Client, url: &str) -> Result<Value, String> {
    let mut last = "Нет соединения с сервером игры".to_string();
    for attempt in 0..3u64 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(2 * attempt)).await;
        }
        match http.get(url).timeout(Duration::from_secs(15)).send().await {
            Ok(r) => {
                let status = r.status();
                if status.as_u16() == 401 {
                    return Err(EXPIRED.into());
                }
                return r
                    .json::<Value>()
                    .await
                    .map_err(|_| format!("Некорректный ответ сервера (HTTP {})", status.as_u16()));
            }
            Err(e) => {
                last = if e.is_timeout() { "Сервер не отвечает (таймаут)".into() } else { "Нет соединения с сервером игры".into() };
            }
        }
    }
    Err(last)
}

fn common_query(link: &EfLink) -> String {
    format!("lang={}&token={}&server_id={}", link.lang, link.token, link.server)
}

/// Global accounts confirm the server before reading records (gryphline script). Best effort.
async fn confirm_server(http: &reqwest::Client, link: &EfLink) {
    if link.cn {
        return;
    }
    let token = percent_decode(&link.token);
    let _ = http
        .post("https://u8.gryphline.com/game/role/v1/confirm_server")
        .timeout(Duration::from_secs(15))
        .json(&serde_json::json!({ "token": token, "serverId": link.server }))
        .send()
        .await;
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub async fn sync(
    http: &reqwest::Client,
    state: &AppState,
    url: &str,
    target: Option<String>,
    emit: &(dyn Fn(GachaProgress) + Send + Sync),
) -> Result<SyncReport, String> {
    let game = GameId::Endfield;
    let link = parse_link(url)?;
    confirm_server(http, &link).await;
    let meta = AccountMeta { region: Some(format!("server {}", link.server)), timezone: Some(8), lang: Some(link.lang.clone()) };
    let q = common_query(&link);

    // Banner list: char pool types + every weapon pool.
    let mut jobs: Vec<(bool, String, String, Option<String>)> = CHAR_POOLS
        .iter()
        .map(|(pt, key)| (false, key.to_string(), format!("{}/api/record/char?{q}&pool_type={pt}", link.base), None))
        .collect();
    let pools = get_json(http, &format!("{}/api/record/weapon/pool?{q}", link.base)).await?;
    if pools["code"].as_i64() == Some(40100) {
        return Err(EXPIRED.into());
    }
    let pool_list = pools["data"].as_array().cloned().or_else(|| pools["data"]["list"].as_array().cloned()).unwrap_or_default();
    for p in pool_list {
        if let Some(id) = s(&p, "poolId") {
            jobs.push((true, "weapon".into(), format!("{}/api/record/weapon?{q}&pool_id={id}", link.base), Some(id)));
        }
    }

    // Without an account id (none in the link, none picked by the user) the accounts made for this
    // server are tried in turn: the history goes to the one it continues. Two accounts on one
    // server must not be merged, and the stop mark of one must not cut the other's history short.
    let explicit = target.or_else(|| link.uid.clone());
    let base = format!("server-{}", link.server);
    let candidates = match &explicit {
        Some(uid) => vec![uid.clone()],
        None => super::server_accounts(&state.db(), game, &base),
    };
    let mut chosen = None;
    for uid in candidates {
        let fetched = fetch_jobs(http, state, &jobs, &uid, emit).await?;
        if explicit.is_some() || continues(&state.db(), game, &uid, &fetched.boundaries) {
            chosen = Some((uid, fetched));
            break;
        }
    }
    let (uid, fetched) = match chosen {
        Some(found) => found,
        None => {
            let uid = super::free_account_id(&state.db(), game, &base);
            let fetched = fetch_jobs(http, state, &jobs, &uid, emit).await?;
            (uid, fetched)
        }
    };

    super::upsert_account(&state.db(), game, &uid, &meta, false).map_err(crate::models::err)?;
    let mut added = 0;
    for records in &fetched.records {
        added += super::insert_records(&mut state.db(), game, &uid, records).map_err(crate::models::err)?;
    }
    {
        let conn = state.db();
        super::upsert_account(&conn, game, &uid, &meta, true).map_err(crate::models::err)?;
        super::set_default(&conn, game, &uid).map_err(crate::models::err)?;
    }
    Ok(SyncReport { total: super::total_for(state, game, &uid), uid, added, skipped: vec![] })
}

/// New records of every banner, plus the first already-known record each banner reached.
struct Fetched {
    records: Vec<Vec<Record>>,
    boundaries: Vec<Record>,
}

async fn fetch_jobs(
    http: &reqwest::Client,
    state: &AppState,
    jobs: &[(bool, String, String, Option<String>)],
    uid: &str,
    emit: &(dyn Fn(GachaProgress) + Send + Sync),
) -> Result<Fetched, String> {
    let game = GameId::Endfield;
    let mut fetched = Fetched { records: Vec::new(), boundaries: Vec::new() };
    let mut first = true;
    for (weapon, key, base_url, pool) in jobs {
        let def = banner_def(game, key);
        let known = super::max_ord(&state.db(), game, uid, key, pool.as_deref());
        if !first {
            tokio::time::sleep(DELAY).await;
        }
        first = false;
        let progress = |fetched| emit(GachaProgress { game, uid: uid.to_owned(), banner: key.clone(), banner_name: def.name.into(), fetched });
        progress(0);
        let boundary = std::sync::Mutex::new(None::<Record>);
        let records = paginate(
            |cursor, _page| {
                let url = if cursor == "0" { base_url.clone() } else { format!("{base_url}&seq_id={cursor}") };
                let weapon = *weapon;
                let key = key.clone();
                let boundary = &boundary;
                async move {
                    let body = get_json(http, &url).await?;
                    let page = parse_response(&body, weapon, &key)?;
                    if let Some(known) = known {
                        let mut slot = boundary.lock().unwrap_or_else(|e| e.into_inner());
                        if slot.is_none() {
                            *slot = page.items.iter().find(|item| item.ord <= known).cloned();
                        }
                    }
                    Ok(page)
                }
            },
            known,
            DELAY,
            progress,
        )
        .await?;
        fetched.boundaries.extend(boundary.into_inner().unwrap_or_else(|e| e.into_inner()));
        fetched.records.push(records);
    }
    Ok(fetched)
}

/// Does the fetched history continue the account's stored one? Every banner that reached the
/// stored records must meet the very same record there (a pull of another account with the same
/// sequence number has another time or item).
fn continues(conn: &rusqlite::Connection, game: GameId, uid: &str, boundaries: &[Record]) -> bool {
    boundaries.iter().all(|record| {
        super::stored_record(conn, game, uid, &record.id)
            .is_some_and(|(time, name)| time == record.time && name == record.name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn another_accounts_history_does_not_continue_the_stored_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = crate::db::open(&dir.path().join("t.db")).unwrap();
        let game = GameId::Endfield;
        let rec = |seq: i64, time: &str, name: &str| Record {
            id: format!("char-{seq}"),
            ord: seq,
            banner_type: "standard".into(),
            gacha_type: "standard".into(),
            gacha_id: None,
            item_id: None,
            name: name.into(),
            item_type: None,
            rank: 4,
            time: time.into(),
            free: false,
            raw: None,
        };
        for uid in ["server-3", "server-30"] {
            super::super::upsert_account(&conn, game, uid, &AccountMeta::default(), true).unwrap();
        }
        super::super::insert_records(&mut conn, game, "server-3", &[rec(5, "2026-01-01 10:00:00", "A")]).unwrap();
        // The same pull: the same account. Nothing reached: nothing speaks against it.
        assert!(continues(&conn, game, "server-3", &[rec(5, "2026-01-01 10:00:00", "A")]));
        assert!(continues(&conn, game, "server-3", &[]));
        // The same sequence number with another time or item, or a pull the account never had.
        assert!(!continues(&conn, game, "server-3", &[rec(5, "2026-02-01 10:00:00", "A")]));
        assert!(!continues(&conn, game, "server-3", &[rec(4, "2025-12-01 10:00:00", "A")]));
        // server-30 is another server, not a second account of server 3.
        assert_eq!(super::super::server_accounts(&conn, game, "server-3"), ["server-3"]);
        assert_eq!(super::super::free_account_id(&conn, game, "server-3"), "server-3-2");
        assert_eq!(super::super::free_account_id(&conn, game, "server-4"), "server-4");
    }

    #[test]
    fn parses_link_and_rejects_foreign_hosts() {
        let l = parse_link("https://ef-webview.gryphline.com/page/gacha?lang=en-us&u8_token=A%2BB&server=2").unwrap();
        assert_eq!((l.base, l.cn, l.token.as_str(), l.server.as_str()), ("https://ef-webview.gryphline.com", false, "A%2BB", "2"));
        assert!(parse_link("https://evil.com/?u8_token=x&server=2").is_err());
        let table = serde_json::json!({
            "special_1_7_1": {"up6_name": "Kay", "all": [{"id": "chr_0040_sweetpie", "name": "Kay", "rarity": 6}, {"id": "chr_0025_ardelia", "name": "Ardelia", "rarity": 6}]},
            "standard": {"up6_name": "", "all": []}
        });
        let m = parse_pool_table(&table);
        assert_eq!(m.get("special_1_7_1").map(String::as_str), Some("chr_0040_sweetpie"));
        assert!(!m.contains_key("standard"));
        assert!(parse_link("https://ef-webview.hypergryph.com/x?lang=zh").is_err());
        assert_eq!(percent_decode("A%2BB%3D"), "A+B=");
    }

    #[test]
    fn parses_records_skipping_gifts_but_keeping_cursor() {
        let body = json!({"code":0,"msg":"","data":{"hasMore":true,"list":[
            {"kind":"draw","charId":"chr_1","charName":"Laevatain","rarity":6,"isFree":false,"isNew":true,"gachaTs":"1737000000000","seqId":"120","poolId":"special_1","poolName":"X"},
            {"kind":"draw","charId":"chr_2","charName":"Ash","rarity":4,"isFree":true,"gachaTs":"1737000000000","seqId":"119","poolId":"special_1"},
            {"kind":"gift_testimonial","nameText":"gift","poolId":"special_1","gachaTs":"1737000000000","seqId":"118"}
        ]}});
        let p = parse_response(&body, false, "special").unwrap();
        assert_eq!(p.items.len(), 2);
        assert_eq!(p.cursor.as_deref(), Some("118"), "cursor follows the raw list incl. gifts");
        assert!(p.has_more);
        assert_eq!(p.items[0].id, "char-120");
        assert_eq!(p.items[0].rank, 6);
        assert_eq!(p.items[0].time, "2025-01-16 12:00:00");
        assert!(p.items[1].free);
        let expired = json!({"code":40100,"msg":"token invalid"});
        assert_eq!(parse_response(&expired, false, "special").unwrap_err(), EXPIRED);
    }
}

//! miHoYo pull history API (Genshin hk4e / HSR hkrpg / ZZZ nap).
//! The request host is always one of the fixed official API hosts below; the link only supplies the
//! query string (authkey etc.), so a pasted link can never redirect requests elsewhere.

use super::discover::{host_of, query_param};
use super::stats::{banners, BannerDef};
use super::{paginate, AccountMeta, GachaProgress, Page, Record, SyncReport, EXPIRED};
use crate::models::GameId;
use crate::state::AppState;
use serde_json::Value;
use std::time::Duration;

const PAGE_SIZE: usize = 20;
const DELAY: Duration = Duration::from_millis(350);

#[derive(Debug, Clone, PartialEq)]
pub struct HoyoLink {
    pub cn: bool,
    /// Query string without page/size/end_id/gacha_type/real_gacha_type and without `#...`.
    pub query: String,
    pub lang: Option<String>,
}

fn biz(game: GameId) -> &'static str {
    match game {
        GameId::Genshin => "hk4e",
        GameId::Hsr => "hkrpg",
        GameId::Zzz => "nap",
        GameId::Endfield => "",
    }
}

/// Validate a history link (web page or API link) and keep its query for API requests.
pub fn parse_link(game: GameId, url: &str) -> Result<HoyoLink, String> {
    let url = url.trim();
    let bad = || "Это не ссылка на историю круток. Скопируйте ссылку из окна истории в игре.".to_string();
    let host = host_of(url).ok_or_else(bad)?;
    if query_param(url, "authkey").is_none_or(|k| k.is_empty()) {
        return Err(bad());
    }
    let game_biz = query_param(url, "game_biz").unwrap_or("");
    let marker = biz(game);
    let lower = url.to_ascii_lowercase();
    let biz_game = ["hk4e", "hkrpg", "nap"].into_iter().find(|b| game_biz.starts_with(&format!("{b}_")));
    if biz_game.is_some_and(|b| b != marker) || (biz_game.is_none() && !lower.contains(&format!("/{marker}"))) {
        return Err("Ссылка от другой игры".into());
    }
    let cn = if game_biz.ends_with("_cn") {
        true
    } else if game_biz.ends_with("_global") {
        false
    } else {
        host.ends_with("mihoyo.com") && !host.contains("-os") && !host.contains("sea")
    };
    let q = url.split_once('?').map(|x| x.1).unwrap_or("");
    let q = q.split('#').next().unwrap_or(q);
    let query = q
        .split('&')
        .filter(|kv| !kv.is_empty())
        .filter(|kv| {
            let k = kv.split('=').next().unwrap_or("");
            !matches!(k, "page" | "size" | "end_id" | "gacha_type" | "real_gacha_type" | "init_type")
        })
        .collect::<Vec<_>>()
        .join("&");
    Ok(HoyoLink { cn, query, lang: query_param(url, "lang").map(String::from) })
}

/// Official API endpoint (Starward GachaLogClient constants). HSR collab banners use getLdGachaLog.
pub fn api_base(game: GameId, cn: bool, banner: &str) -> &'static str {
    let ld = game == GameId::Hsr && matches!(banner, "21" | "22");
    match (game, cn, ld) {
        (GameId::Genshin, false, _) => "https://public-operation-hk4e-sg.hoyoverse.com/gacha_info/api/getGachaLog",
        (GameId::Genshin, true, _) => "https://public-operation-hk4e.mihoyo.com/gacha_info/api/getGachaLog",
        (GameId::Hsr, false, false) => "https://public-operation-hkrpg-sg.hoyoverse.com/common/hkrpg_gacha_record/api/getGachaLog",
        (GameId::Hsr, false, true) => "https://public-operation-hkrpg-sg.hoyoverse.com/common/hkrpg_gacha_record/api/getLdGachaLog",
        (GameId::Hsr, true, false) => "https://public-operation-hkrpg.mihoyo.com/common/hkrpg_gacha_record/api/getGachaLog",
        (GameId::Hsr, true, true) => "https://public-operation-hkrpg.mihoyo.com/common/hkrpg_gacha_record/api/getLdGachaLog",
        (GameId::Zzz, false, _) => "https://public-operation-nap-sg.hoyoverse.com/common/gacha_record/api/getGachaLog",
        (GameId::Zzz, true, _) => "https://public-operation-nap.mihoyo.com/common/gacha_record/api/getGachaLog",
        (GameId::Endfield, ..) => unreachable!("Endfield uses its own client"),
    }
}

pub fn page_url(game: GameId, link: &HoyoLink, banner: &str, end_id: &str, page: u32, size: usize) -> String {
    let type_key = if game == GameId::Zzz { "real_gacha_type" } else { "gacha_type" };
    format!(
        "{}?{}&{type_key}={banner}&page={page}&size={size}&end_id={end_id}",
        api_base(game, link.cn, banner),
        link.query
    )
}

fn s(v: &Value, k: &str) -> Option<String> {
    match &v[k] {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// API item -> Record. `banner` = queried type (pity pool); Genshin 400 is folded into 301 this way.
pub fn record_from_api(item: &Value, banner: &str) -> Option<Record> {
    let id = s(item, "id")?;
    let ord = id.parse::<i64>().ok()?;
    Some(Record {
        ord,
        banner_type: banner.to_string(),
        gacha_type: s(item, "gacha_type").unwrap_or_else(|| banner.to_string()),
        gacha_id: s(item, "gacha_id"),
        item_id: s(item, "item_id"),
        name: s(item, "name").unwrap_or_default(),
        item_type: s(item, "item_type"),
        rank: s(item, "rank_type").and_then(|r| r.parse().ok()).unwrap_or(3),
        time: s(item, "time").unwrap_or_default(),
        free: false,
        raw: Some(item.to_string()),
        id,
    })
}

pub struct ApiPage {
    pub page: Page,
    pub uid: Option<String>,
    pub region: Option<String>,
    pub timezone: Option<i32>,
}

/// Map a response body to a page or a Russian error. Never echoes the request URL.
pub fn parse_response(body: &Value, banner: &str, size: usize) -> Result<ApiPage, ApiError> {
    let code = body["retcode"].as_i64().unwrap_or(-1);
    let msg = body["message"].as_str().unwrap_or("");
    if code != 0 {
        let lower = msg.to_ascii_lowercase();
        return Err(if code == -101 || code == -100 || lower.contains("authkey") {
            ApiError::Expired
        } else if code == -110 || lower.contains("frequently") {
            ApiError::TooFast
        } else {
            ApiError::Other(format!("Ошибка API ({code}): {msg}"))
        });
    }
    let data = &body["data"];
    let list = data["list"].as_array().cloned().unwrap_or_default();
    let items: Vec<Record> = list.iter().filter_map(|i| record_from_api(i, banner)).collect();
    Ok(ApiPage {
        uid: list.first().and_then(|i| s(i, "uid")),
        region: s(data, "region"),
        timezone: data["region_time_zone"].as_i64().map(|t| t as i32),
        page: Page {
            cursor: list.last().and_then(|i| s(i, "id")),
            has_more: list.len() >= size,
            items,
        },
    })
}

#[derive(Debug)]
pub enum ApiError {
    Expired,
    TooFast,
    Other(String),
}

impl ApiError {
    fn text(self) -> String {
        match self {
            ApiError::Expired => EXPIRED.into(),
            ApiError::TooFast => "Сервер просит подождать — повторите через минуту".into(),
            ApiError::Other(s) => s,
        }
    }
}

async fn fetch_page(
    http: &reqwest::Client,
    game: GameId,
    link: &HoyoLink,
    banner: &str,
    end_id: &str,
    page: u32,
    size: usize,
) -> Result<ApiPage, ApiError> {
    let url = page_url(game, link, banner, end_id, page, size);
    let mut last = ApiError::Other("Нет ответа от сервера".into());
    for attempt in 0..4 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(2 * attempt)).await;
        }
        // reqwest errors may contain the URL (with authkey): never surface them verbatim.
        let resp = match http.get(&url).timeout(Duration::from_secs(15)).send().await {
            Ok(r) => r,
            Err(e) => {
                last = ApiError::Other(if e.is_timeout() {
                    "Сервер не отвечает (таймаут)".into()
                } else {
                    "Нет соединения с сервером игры".into()
                });
                continue;
            }
        };
        let status = resp.status();
        let Ok(body) = resp.json::<Value>().await else {
            last = ApiError::Other(format!("Некорректный ответ сервера (HTTP {})", status.as_u16()));
            continue;
        };
        match parse_response(&body, banner, size) {
            Err(ApiError::TooFast) => last = ApiError::TooFast,
            other => return other,
        }
    }
    Err(last)
}

pub async fn sync(
    http: &reqwest::Client,
    state: &AppState,
    game: GameId,
    url: &str,
    target: Option<String>,
    emit: &(dyn Fn(GachaProgress) + Send + Sync),
) -> Result<SyncReport, String> {
    let link = parse_link(game, url)?;
    let defs: Vec<BannerDef> = banners(game).to_vec();

    // 1. Probe for uid / region (also validates the authkey) with small pages.
    let mut probe = None;
    for def in &defs {
        match fetch_page(http, game, &link, def.key, "0", 1, 5).await {
            Ok(p) if p.uid.is_some() => {
                probe = Some(p);
                break;
            }
            Ok(_) => {}
            Err(ApiError::Expired) => return Err(EXPIRED.into()),
            Err(e) if def.optional => drop(e),
            Err(e) => return Err(e.text()),
        }
        tokio::time::sleep(DELAY).await;
    }
    let Some(probe) = probe else {
        return Err("История пуста: на этом аккаунте ещё нет круток".into());
    };
    let data_uid = probe.uid.clone().unwrap_or_default();
    let uid = target.unwrap_or(data_uid);
    let meta = AccountMeta { region: probe.region.clone(), timezone: probe.timezone, lang: link.lang.clone() };
    super::upsert_account(&state.db(), game, &uid, &meta, false).map_err(crate::models::err)?;

    // 2. Every banner, newest first, until the stored stop mark.
    let mut added = 0;
    let mut skipped = Vec::new();
    for def in &defs {
        let known = super::max_ord(&state.db(), game, &uid, def.key, None);
        emit(GachaProgress { game, uid: uid.clone(), banner: def.key.into(), banner_name: def.name.into(), fetched: 0 });
        let result = paginate(
            |end_id, page| {
                let link = &link;
                async move {
                    fetch_page(http, game, link, def.key, &end_id, page, PAGE_SIZE)
                        .await
                        .map(|p| p.page)
                        .map_err(|e| match e {
                            ApiError::Expired => EXPIRED.to_string(),
                            other => other.text(),
                        })
                }
            },
            known,
            DELAY,
            |fetched| emit(GachaProgress { game, uid: uid.clone(), banner: def.key.into(), banner_name: def.name.into(), fetched }),
        )
        .await;
        let records = match result {
            Ok(r) => r,
            Err(e) if e == EXPIRED => return Err(e),
            Err(_) if def.optional => {
                skipped.push(def.name.to_string());
                continue;
            }
            Err(e) => return Err(format!("{}: {e}", def.name)),
        };
        added += super::insert_records(&mut state.db(), game, &uid, &records).map_err(crate::models::err)?;
        tokio::time::sleep(DELAY).await;
    }
    {
        let conn = state.db();
        super::upsert_account(&conn, game, &uid, &meta, true).map_err(crate::models::err)?;
        super::set_default(&conn, game, &uid).map_err(crate::models::err)?;
    }
    Ok(SyncReport { total: super::total_for(state, game, &uid), uid, added, skipped })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builds_api_urls_on_official_hosts_only() {
        let page = "https://evil.example.com/hkrpg/event/e20211215gacha-v2/index.html?authkey_ver=1&sign_type=2&auth_appid=webview_gacha&gacha_type=11&page=3&end_id=5&authkey=AB%2Bc%3D&lang=ru&game_biz=hkrpg_global#/log";
        let link = parse_link(GameId::Hsr, page).unwrap();
        assert!(!link.cn);
        assert_eq!(link.lang.as_deref(), Some("ru"));
        assert!(!link.query.contains("page=") && !link.query.contains("end_id") && !link.query.contains("#"));
        let url = page_url(GameId::Hsr, &link, "21", "0", 1, 20);
        assert!(url.starts_with("https://public-operation-hkrpg-sg.hoyoverse.com/common/hkrpg_gacha_record/api/getLdGachaLog?"));
        assert!(url.contains("authkey=AB%2Bc%3D"), "authkey is kept as-is, not re-encoded");
        assert!(url.ends_with("&gacha_type=21&page=1&size=20&end_id=0"));

        let zzz = parse_link(GameId::Zzz, "https://webstatic.mihoyo.com/nap/event/e20230424gacha/index.html?authkey=X&game_biz=nap_cn").unwrap();
        assert!(zzz.cn);
        assert!(page_url(GameId::Zzz, &zzz, "2", "0", 1, 20).contains("public-operation-nap.mihoyo.com/common/gacha_record/api/getGachaLog?authkey=X&game_biz=nap_cn&real_gacha_type=2"));
    }

    #[test]
    fn rejects_wrong_game_and_missing_authkey() {
        let gi = "https://gs.hoyoverse.com/genshin/event/e20190909gacha-v3/index.html?authkey=X&game_biz=hk4e_global";
        assert!(parse_link(GameId::Genshin, gi).is_ok());
        assert_eq!(parse_link(GameId::Hsr, gi).unwrap_err(), "Ссылка от другой игры");
        assert!(parse_link(GameId::Hsr, "https://gs.hoyoverse.com/hkrpg/x?lang=ru").is_err());
        assert!(parse_link(GameId::Hsr, "hello").is_err());
    }

    #[test]
    fn parses_pages_and_errors() {
        let body = json!({"retcode":0,"message":"OK","data":{"page":"1","size":"20","list":[
            {"uid":"700000001","gacha_type":"400","item_id":"","count":"1","time":"2024-01-01 10:00:00","name":"Raiden Shogun","lang":"en-us","item_type":"Character","rank_type":"5","id":"1704070800000000002"},
            {"uid":"700000001","gacha_type":"301","item_id":"","count":"1","time":"2024-01-01 10:00:00","name":"Slingshot","lang":"en-us","item_type":"Weapon","rank_type":"3","id":"1704070800000000001"}
        ],"region":"os_euro","region_time_zone":1}});
        let p = parse_response(&body, "301", 20).unwrap();
        assert_eq!(p.uid.as_deref(), Some("700000001"));
        assert_eq!(p.timezone, Some(1));
        assert_eq!(p.page.items.len(), 2);
        assert_eq!(p.page.items[0].banner_type, "301");
        assert_eq!(p.page.items[0].gacha_type, "400");
        assert_eq!(p.page.items[0].rank, 5);
        assert_eq!(p.page.cursor.as_deref(), Some("1704070800000000001"));
        assert!(!p.page.has_more);
        let expired = json!({"retcode":-101,"message":"authkey timeout","data":null});
        assert!(matches!(parse_response(&expired, "301", 20), Err(ApiError::Expired)));
        assert_eq!(ApiError::Expired.text(), EXPIRED);
        let fast = json!({"retcode":-110,"message":"visit too frequently","data":null});
        assert!(matches!(parse_response(&fast, "301", 20), Err(ApiError::TooFast)));
    }
}

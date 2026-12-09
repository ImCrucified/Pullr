//! Pull history ("История круток") for Genshin / HSR / ZZZ (miHoYo API) and Arknights: Endfield.
//!
//! Flow: discover the history link locally (game web cache / webview log) -> fetch every banner page
//! by page (incremental: stop at the newest stored record) -> store in SQLite -> compute pity locally.
//! The link / authkey / token lives only in memory for the duration of a sync: it is never stored,
//! logged or sent anywhere except the official game API hosts (see `hoyo::api_base`, `endfield`).

pub mod discover;
pub mod endfield;
pub mod hoyo;
pub mod stats;
pub mod uigf;

use crate::models::{err, CmdResult, GameId};
use crate::state::AppState;
use once_cell::sync::Lazy;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashSet;
use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

pub const EXPIRED: &str = "Ссылка устарела — откройте историю круток в игре и повторите";

/// One pull as stored in `gacha_records`.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub id: String,
    pub ord: i64,
    pub banner_type: String,
    pub gacha_type: String,
    pub gacha_id: Option<String>,
    pub item_id: Option<String>,
    pub name: String,
    pub item_type: Option<String>,
    pub rank: u8,
    pub time: String,
    pub free: bool,
    pub raw: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GachaAccount {
    pub game: GameId,
    pub uid: String,
    pub label: Option<String>,
    pub region: Option<String>,
    pub last_sync: Option<i64>,
    pub is_default: bool,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GachaProgress {
    pub game: GameId,
    pub uid: String,
    pub banner: String,
    pub banner_name: String,
    pub fetched: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub uid: String,
    pub added: usize,
    pub total: i64,
    /// Banners that failed for a non-auth reason and were skipped.
    pub skipped: Vec<String>,
}

/// Account metadata from a sync / import.
#[derive(Debug, Clone, Default)]
pub struct AccountMeta {
    pub region: Option<String>,
    pub timezone: Option<i32>,
    pub lang: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------------------------

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn upsert_account(conn: &Connection, game: GameId, uid: &str, meta: &AccountMeta, synced: bool) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO gacha_accounts (game, uid, region, timezone, lang, last_sync, is_default, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)
         ON CONFLICT(game, uid) DO UPDATE SET
            region = COALESCE(excluded.region, region),
            timezone = COALESCE(excluded.timezone, timezone),
            lang = COALESCE(excluded.lang, lang),
            last_sync = COALESCE(excluded.last_sync, last_sync)",
        params![game.as_str(), uid, meta.region, meta.timezone, meta.lang, synced.then(now), now()],
    )?;
    // The first account of a game becomes the shown one.
    let has_default: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM gacha_accounts WHERE game = ?1 AND is_default = 1)",
        [game.as_str()],
        |r| r.get(0),
    )?;
    if !has_default {
        set_default(conn, game, uid)?;
    }
    Ok(())
}

pub fn set_default(conn: &Connection, game: GameId, uid: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE gacha_accounts SET is_default = (uid = ?2) WHERE game = ?1",
        params![game.as_str(), uid],
    )?;
    Ok(())
}

pub fn account_meta(conn: &Connection, game: GameId, uid: &str) -> AccountMeta {
    conn.query_row(
        "SELECT region, timezone, lang FROM gacha_accounts WHERE game = ?1 AND uid = ?2",
        params![game.as_str(), uid],
        |r| Ok(AccountMeta { region: r.get(0)?, timezone: r.get(1)?, lang: r.get(2)? }),
    )
    .unwrap_or_default()
}

/// Insert records, ignoring ones already stored. Returns how many were new.
pub fn insert_records(conn: &mut Connection, game: GameId, uid: &str, records: &[Record]) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let mut added = 0;
    {
        let mut stmt = tx.prepare(
            "INSERT OR IGNORE INTO gacha_records
             (game, uid, id, ord, banner_type, gacha_type, gacha_id, item_id, name, item_type, rank, time, free, raw)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        )?;
        for r in records {
            added += stmt.execute(params![
                game.as_str(), uid, r.id, r.ord, r.banner_type, r.gacha_type, r.gacha_id, r.item_id,
                r.name, r.item_type, r.rank, r.time, r.free, r.raw
            ])?;
        }
    }
    tx.commit()?;
    Ok(added)
}

/// Records of an account, oldest first. `banner` = None -> all banners.
pub fn load_records(conn: &Connection, game: GameId, uid: &str, banner: Option<&str>) -> rusqlite::Result<Vec<Record>> {
    let mut stmt = conn.prepare(
        "SELECT id, ord, banner_type, gacha_type, gacha_id, item_id, name, item_type, rank, time, free, raw
         FROM gacha_records WHERE game = ?1 AND uid = ?2 AND (?3 IS NULL OR banner_type = ?3)
         ORDER BY time, ord",
    )?;
    let rows = stmt.query_map(params![game.as_str(), uid, banner], |r| {
        Ok(Record {
            id: r.get(0)?,
            ord: r.get(1)?,
            banner_type: r.get(2)?,
            gacha_type: r.get(3)?,
            gacha_id: r.get(4)?,
            item_id: r.get(5)?,
            name: r.get(6)?,
            item_type: r.get(7)?,
            rank: r.get(8)?,
            time: r.get(9)?,
            free: r.get(10)?,
            raw: r.get(11)?,
        })
    })?;
    rows.collect()
}

/// Newest stored `ord` for a banner (optionally a single Endfield pool) — the incremental stop mark.
pub fn max_ord(conn: &Connection, game: GameId, uid: &str, banner: &str, pool: Option<&str>) -> Option<i64> {
    conn.query_row(
        "SELECT MAX(ord) FROM gacha_records
         WHERE game = ?1 AND uid = ?2 AND banner_type = ?3 AND (?4 IS NULL OR gacha_id = ?4)",
        params![game.as_str(), uid, banner, pool],
        |r| r.get::<_, Option<i64>>(0),
    )
    .ok()
    .flatten()
}

/// Time and item of a stored record.
pub fn stored_record(conn: &Connection, game: GameId, uid: &str, id: &str) -> Option<(String, String)> {
    conn.query_row(
        "SELECT time, name FROM gacha_records WHERE game = ?1 AND uid = ?2 AND id = ?3",
        params![game.as_str(), uid, id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .ok()
    .flatten()
}

/// `base` and `base-2`, `base-3`…: accounts made for links that name no account (oldest first).
fn is_numbered(uid: &str, base: &str) -> bool {
    uid == base
        || uid
            .strip_prefix(base)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

pub fn server_accounts(conn: &Connection, game: GameId, base: &str) -> Vec<String> {
    let Ok(mut stmt) = conn.prepare("SELECT uid FROM gacha_accounts WHERE game = ?1 ORDER BY created_at, uid") else {
        return Vec::new();
    };
    stmt.query_map([game.as_str()], |r| r.get::<_, String>(0))
        .map(|rows| rows.flatten().filter(|uid| is_numbered(uid, base)).collect())
        .unwrap_or_default()
}

/// First unused id of `base`, `base-2`, `base-3`…
pub fn free_account_id(conn: &Connection, game: GameId, base: &str) -> String {
    let taken = server_accounts(conn, game, base);
    std::iter::once(base.to_owned())
        .chain((2..).map(|n| format!("{base}-{n}")))
        .find(|uid| !taken.contains(uid))
        .expect("an unused id")
}

fn count_records(conn: &Connection, game: GameId, uid: &str) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM gacha_records WHERE game = ?1 AND uid = ?2",
        params![game.as_str(), uid],
        |r| r.get(0),
    )
    .unwrap_or(0)
}

// ---------------------------------------------------------------------------------------------
// Pagination (shared by the miHoYo and Endfield clients)
// ---------------------------------------------------------------------------------------------

/// One API page. `cursor` = id/seqId of the last RAW entry (incl. ones we skip, e.g. Endfield gifts).
#[derive(Debug, Clone, Default)]
pub struct Page {
    pub items: Vec<Record>,
    pub cursor: Option<String>,
    pub has_more: bool,
}

const MAX_PAGES: u32 = 5000;

/// Fetch pages newest -> oldest until the API runs out or a record at/below `known_max` (already
/// stored) shows up. Returns only the new records. Nothing is written until the whole banner is
/// fetched, so an interrupted sync never leaves a gap below the stop mark.
pub async fn paginate<F, Fut>(
    mut fetch: F,
    known_max: Option<i64>,
    delay: Duration,
    mut on_progress: impl FnMut(usize),
) -> Result<Vec<Record>, String>
where
    F: FnMut(String, u32) -> Fut,
    Fut: Future<Output = Result<Page, String>>,
{
    let mut out = Vec::new();
    let mut cursor = "0".to_string();
    for page in 1..=MAX_PAGES {
        if page > 1 && !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let p = fetch(cursor.clone(), page).await?;
        let mut stop = false;
        for item in p.items {
            if known_max.is_some_and(|k| item.ord <= k) {
                stop = true;
                break;
            }
            out.push(item);
        }
        on_progress(out.len());
        match p.cursor {
            Some(next) if !stop && p.has_more && next != cursor => cursor = next,
            _ => break,
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

static SYNCING: Lazy<Mutex<HashSet<GameId>>> = Lazy::new(|| Mutex::new(HashSet::new()));

struct SyncGuard(GameId);
impl Drop for SyncGuard {
    fn drop(&mut self) {
        SYNCING.lock().unwrap().remove(&self.0);
    }
}

fn game_dir_key(game: GameId) -> String {
    format!("gacha.game_dir.{}", game.as_str())
}

#[tauri::command]
pub fn gacha_accounts(state: State<'_, AppState>, game: GameId) -> CmdResult<Vec<GachaAccount>> {
    let conn = state.db();
    let mut stmt = conn
        .prepare(
            "SELECT a.uid, a.label, a.region, a.last_sync, a.is_default,
                    (SELECT COUNT(*) FROM gacha_records r WHERE r.game = a.game AND r.uid = a.uid)
             FROM gacha_accounts a WHERE a.game = ?1 ORDER BY a.created_at, a.uid",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map([game.as_str()], |r| {
            Ok(GachaAccount {
                game,
                uid: r.get(0)?,
                label: r.get(1)?,
                region: r.get(2)?,
                last_sync: r.get(3)?,
                is_default: r.get::<_, i64>(4)? != 0,
                total: r.get(5)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

#[tauri::command]
pub fn gacha_set_active(state: State<'_, AppState>, game: GameId, uid: String) -> CmdResult<()> {
    set_default(&state.db(), game, &uid).map_err(err)
}

#[tauri::command]
pub fn gacha_rename_account(state: State<'_, AppState>, game: GameId, uid: String, label: Option<String>) -> CmdResult<()> {
    let label = label.map(|l| l.trim().to_string()).filter(|l| !l.is_empty());
    state
        .db()
        .execute(
            "UPDATE gacha_accounts SET label = ?3 WHERE game = ?1 AND uid = ?2",
            params![game.as_str(), uid, label],
        )
        .map_err(err)?;
    Ok(())
}

/// Create an empty account entry (to direct an import into it).
#[tauri::command]
pub fn gacha_create_account(state: State<'_, AppState>, game: GameId, uid: String, label: Option<String>) -> CmdResult<()> {
    let uid = uid.trim().to_string();
    if uid.is_empty() || uid.len() > 64 {
        return Err("Укажите UID или название аккаунта".into());
    }
    let conn = state.db();
    upsert_account(&conn, game, &uid, &AccountMeta::default(), false).map_err(err)?;
    if let Some(label) = label.map(|l| l.trim().to_string()).filter(|l| !l.is_empty()) {
        conn.execute(
            "UPDATE gacha_accounts SET label = ?3 WHERE game = ?1 AND uid = ?2",
            params![game.as_str(), uid, label],
        )
        .map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
pub fn gacha_delete_account(state: State<'_, AppState>, game: GameId, uid: String) -> CmdResult<()> {
    let mut conn = state.db();
    let tx = conn.transaction().map_err(err)?;
    tx.execute("DELETE FROM gacha_records WHERE game = ?1 AND uid = ?2", params![game.as_str(), uid])
        .map_err(err)?;
    tx.execute("DELETE FROM gacha_accounts WHERE game = ?1 AND uid = ?2", params![game.as_str(), uid])
        .map_err(err)?;
    let next: Option<String> = tx
        .query_row(
            "SELECT uid FROM gacha_accounts WHERE game = ?1 AND NOT EXISTS
                (SELECT 1 FROM gacha_accounts WHERE game = ?1 AND is_default = 1)
             ORDER BY created_at LIMIT 1",
            [game.as_str()],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    if let Some(next) = next {
        set_default(&tx, game, &next).map_err(err)?;
    }
    tx.commit().map_err(err)
}

#[tauri::command]
pub fn gacha_get_game_dir(state: State<'_, AppState>, game: GameId) -> Option<String> {
    crate::db::kv_get(&state.db(), &game_dir_key(game))
}

#[tauri::command]
pub fn gacha_set_game_dir(state: State<'_, AppState>, game: GameId, path: Option<String>) -> CmdResult<()> {
    let conn = state.db();
    match path.filter(|p| !p.trim().is_empty()) {
        Some(p) => {
            if !std::path::Path::new(&p).is_dir() {
                return Err("Папка не существует".into());
            }
            crate::db::kv_set(&conn, &game_dir_key(game), &p).map_err(err)
        }
        None => conn
            .execute("DELETE FROM kv WHERE key = ?1", [game_dir_key(game)])
            .map(|_| ())
            .map_err(err),
    }
}

fn user_game_dir(state: &AppState, game: GameId) -> Option<std::path::PathBuf> {
    crate::db::kv_get(&state.db(), &game_dir_key(game)).map(std::path::PathBuf::from)
}

/// Look for the history link on disk without fetching anything. Never returns the link itself.
#[tauri::command(async)]
pub fn gacha_discover(state: State<'_, AppState>, game: GameId) -> CmdResult<discover::DiscoverInfo> {
    // Reads large web caches: runs off the UI thread.
    let settings = state.settings.lock().unwrap().clone();
    Ok(discover::discover(game, &settings, user_game_dir(&state, game).as_deref()).info)
}

#[tauri::command]
pub async fn gacha_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    game: GameId,
    url: Option<String>,
    target_uid: Option<String>,
) -> CmdResult<SyncReport> {
    if !SYNCING.lock().unwrap().insert(game) {
        return Err("Обновление уже идёт".into());
    }
    let _guard = SyncGuard(game);
    let url = match url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty()) {
        Some(u) => u,
        None => {
            let settings = state.settings.lock().unwrap().clone();
            let found = discover::discover(game, &settings, user_game_dir(&state, game).as_deref());
            found.url.ok_or_else(|| found.info.message.clone())?
        }
    };
    let target = target_uid.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
    let http = state.http.clone();
    let emit = |p: GachaProgress| {
        let _ = app.emit("gacha-progress", p);
    };
    let report = if game == GameId::Endfield {
        endfield::sync(&http, &state, &url, target, &emit).await?
    } else {
        hoyo::sync(&http, &state, game, &url, target, &emit).await?
    };
    Ok(report)
}

/// Release dates (featured-item inference) and, for Endfield, the banner table of featured items.
async fn item_data(
    state: &AppState,
    game: GameId,
) -> (std::collections::HashMap<String, i64>, std::collections::HashMap<String, String>) {
    let featured = async {
        if game == GameId::Endfield { endfield::featured_items(state).await } else { Default::default() }
    };
    tokio::join!(crate::portraits::release_dates(state, game), featured)
}

#[tauri::command]
pub async fn gacha_stats(state: State<'_, AppState>, game: GameId, uid: String) -> CmdResult<stats::GachaStats> {
    let records = load_records(&state.db(), game, &uid, None).map_err(err)?;
    let (release, featured) = item_data(&state, game).await;
    Ok(stats::account_stats(game, &records, release, featured))
}

#[tauri::command]
pub async fn gacha_banner_records(
    state: State<'_, AppState>,
    game: GameId,
    uid: String,
    banner: String,
) -> CmdResult<Vec<stats::RecordView>> {
    let all = load_records(&state.db(), game, &uid, None).map_err(err)?;
    let records: Vec<_> = all.iter().filter(|r| r.banner_type == banner).cloned().collect();
    let (release, featured) = item_data(&state, game).await;
    Ok(stats::record_views(game, &banner, &all, &records, release, featured))
}

#[tauri::command(async)]
pub fn gacha_import(
    state: State<'_, AppState>,
    game: GameId,
    path: String,
    target_uid: Option<String>,
) -> CmdResult<Vec<uigf::ImportResult>> {
    let text = std::fs::read_to_string(&path).map_err(|e| format!("Не удалось прочитать файл: {e}"))?;
    let parsed = uigf::parse_any(&text, game)?;
    let target = target_uid.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
    let mut conn = state.db();
    let mut out = Vec::new();
    for mut acc in parsed {
        // A chosen target only redirects data of the current game.
        if acc.game == game {
            if let Some(t) = &target {
                acc.uid = t.clone();
            }
        }
        upsert_account(&conn, acc.game, &acc.uid, &acc.meta, false).map_err(err)?;
        let added = insert_records(&mut conn, acc.game, &acc.uid, &acc.records).map_err(err)?;
        out.push(uigf::ImportResult { game: acc.game, uid: acc.uid, added, total: acc.records.len() });
    }
    if let Some(first) = out.iter().find(|r| r.game == game) {
        set_default(&conn, game, &first.uid).map_err(err)?;
    }
    Ok(out)
}

/// Export one account (or every account of the game when `uid` is None) to `path`.
#[tauri::command(async)]
pub fn gacha_export(state: State<'_, AppState>, game: GameId, uid: Option<String>, path: String) -> CmdResult<usize> {
    let conn = state.db();
    let uids: Vec<String> = match uid {
        Some(u) => vec![u],
        None => {
            let mut stmt = conn.prepare("SELECT uid FROM gacha_accounts WHERE game = ?1").map_err(err)?;
            let rows = stmt.query_map([game.as_str()], |r| r.get(0)).map_err(err)?;
            rows.collect::<Result<_, _>>().map_err(err)?
        }
    };
    let mut accounts = Vec::new();
    let mut count = 0;
    for uid in uids {
        let records = load_records(&conn, game, &uid, None).map_err(err)?;
        count += records.len();
        let meta = account_meta(&conn, game, &uid);
        accounts.push(uigf::ExportAccount { uid, meta, records });
    }
    drop(conn);
    let json = if game == GameId::Endfield {
        uigf::export_endfield(&accounts)
    } else {
        uigf::export_uigf(game, &accounts)
    };
    let text = serde_json::to_string_pretty(&json).map_err(err)?;
    std::fs::write(&path, text).map_err(|e| format!("Не удалось сохранить файл: {e}"))?;
    Ok(count)
}

/// Total stored records for `uid` (used by the sync reports).
pub(crate) fn total_for(state: &AppState, game: GameId, uid: &str) -> i64 {
    count_records(&state.db(), game, uid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(ord: i64) -> Record {
        Record {
            id: ord.to_string(),
            ord,
            banner_type: "1".into(),
            gacha_type: "1".into(),
            gacha_id: None,
            item_id: None,
            name: format!("item{ord}"),
            item_type: None,
            rank: 3,
            time: "2024-01-01 00:00:00".into(),
            free: false,
            raw: None,
        }
    }

    /// Fake API: newest first, `size` per page, cursor = last id of the page.
    fn mock_pages(all: Vec<i64>, size: usize) -> impl FnMut(String, u32) -> std::future::Ready<Result<Page, String>> {
        move |cursor: String, _page| {
            let start = if cursor == "0" {
                0
            } else {
                all.iter().position(|&x| x.to_string() == cursor).map(|i| i + 1).unwrap_or(all.len())
            };
            let chunk: Vec<i64> = all[start..].iter().take(size).copied().collect();
            std::future::ready(Ok(Page {
                cursor: chunk.last().map(|x| x.to_string()),
                has_more: chunk.len() == size,
                items: chunk.into_iter().map(rec).collect(),
            }))
        }
    }

    #[tokio::test]
    async fn paginates_everything_without_known_records() {
        let all: Vec<i64> = (1..=45).rev().collect();
        let mut pages = 0;
        let got = paginate(mock_pages(all, 20), None, Duration::ZERO, |_| pages += 1).await.unwrap();
        assert_eq!(got.len(), 45);
        assert_eq!(got.first().unwrap().ord, 45);
        assert_eq!(got.last().unwrap().ord, 1);
        assert_eq!(pages, 3);
    }

    #[tokio::test]
    async fn stops_at_first_known_record() {
        let all: Vec<i64> = (1..=100).rev().collect();
        let calls = std::cell::Cell::new(0);
        let mut inner = mock_pages(all, 20);
        let fetch = |c: String, p: u32| {
            calls.set(calls.get() + 1);
            inner(c, p)
        };
        let got = paginate(fetch, Some(70), Duration::ZERO, |_| {}).await.unwrap();
        assert_eq!(got.len(), 30);
        assert!(got.iter().all(|r| r.ord > 70));
        assert_eq!(calls.get(), 2, "must not request pages past the stop mark");
    }

    #[tokio::test]
    async fn stops_on_short_page_and_on_error() {
        let got = paginate(mock_pages(vec![3, 2, 1], 20), None, Duration::ZERO, |_| {}).await.unwrap();
        assert_eq!(got.len(), 3);
        let failing = |_c: String, _p: u32| std::future::ready(Err::<Page, _>(EXPIRED.to_string()));
        assert_eq!(paginate(failing, None, Duration::ZERO, |_| {}).await.unwrap_err(), EXPIRED);
    }

    #[test]
    fn storage_is_idempotent_and_tracks_stop_mark() {
        let mut conn = crate::db::open(std::path::Path::new(":memory:")).unwrap();
        let recs: Vec<Record> = (1..=5).map(rec).collect();
        upsert_account(&conn, GameId::Hsr, "100", &AccountMeta::default(), true).unwrap();
        assert_eq!(insert_records(&mut conn, GameId::Hsr, "100", &recs).unwrap(), 5);
        assert_eq!(insert_records(&mut conn, GameId::Hsr, "100", &recs).unwrap(), 0);
        assert_eq!(max_ord(&conn, GameId::Hsr, "100", "1", None), Some(5));
        assert_eq!(max_ord(&conn, GameId::Hsr, "100", "2", None), None);
        assert_eq!(load_records(&conn, GameId::Hsr, "100", Some("1")).unwrap().len(), 5);
        let default: bool = conn
            .query_row("SELECT is_default FROM gacha_accounts WHERE uid = '100'", [], |r| r.get(0))
            .unwrap();
        assert!(default, "first account becomes the shown one");
    }
}

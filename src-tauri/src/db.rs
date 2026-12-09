//! SQLite storage (app data dir / gachamods.db). Owned by the integrator; modules use
//! `state.db()` to get a locked connection. Schema changes go here only.

use rusqlite::Connection;
use std::path::Path;

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        CREATE TABLE IF NOT EXISTS kv (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        -- HTTP response cache for GameBanana (key = full URL)
        CREATE TABLE IF NOT EXISTS gb_cache (
            url TEXT PRIMARY KEY,
            body TEXT NOT NULL,
            fetched_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS profiles (
            id TEXT PRIMARY KEY,
            game TEXT NOT NULL,
            name TEXT NOT NULL,
            enabled_mods TEXT NOT NULL,   -- JSON array of mod ids
            active INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS conflict_ignores (
            game TEXT NOT NULL,
            conflict_id TEXT NOT NULL,
            PRIMARY KEY (game, conflict_id)
        );
        -- remote state for update checks
        CREATE TABLE IF NOT EXISTS update_state (
            game TEXT NOT NULL,
            mod_id TEXT NOT NULL,
            gb_id INTEGER NOT NULL,
            remote_date INTEGER NOT NULL,
            checked_at INTEGER NOT NULL,
            PRIMARY KEY (game, mod_id)
        );
        -- Pull history (gacha/). One row per game account; uid is the account key.
        CREATE TABLE IF NOT EXISTS gacha_accounts (
            game TEXT NOT NULL,
            uid TEXT NOT NULL,
            label TEXT,
            region TEXT,
            timezone INTEGER,
            lang TEXT,
            last_sync INTEGER,
            is_default INTEGER NOT NULL DEFAULT 0,  -- account shown on the page
            created_at INTEGER NOT NULL,
            PRIMARY KEY (game, uid)
        );
        -- Records accumulate forever (the games only show 3-6 months / Endfield 90 days).
        CREATE TABLE IF NOT EXISTS gacha_records (
            game TEXT NOT NULL,
            uid TEXT NOT NULL,
            id TEXT NOT NULL,
            ord INTEGER NOT NULL,          -- numeric record id / seqId, for ordering
            banner_type TEXT NOT NULL,     -- pity pool (Genshin 400 -> 301)
            gacha_type TEXT NOT NULL,      -- type as returned by the API
            gacha_id TEXT,                 -- HSR/ZZZ gacha_id, Endfield poolId
            item_id TEXT,
            name TEXT NOT NULL,
            item_type TEXT,
            rank INTEGER NOT NULL,
            time TEXT NOT NULL,            -- server local time "YYYY-MM-DD HH:MM:SS"
            free INTEGER NOT NULL DEFAULT 0,
            raw TEXT,
            UNIQUE (game, uid, id)
        );
        CREATE INDEX IF NOT EXISTS gacha_records_banner
            ON gacha_records (game, uid, banner_type, time, ord);
        "#,
    )?;
    // The GameBanana cache only saves requests for minutes and serves as an offline fallback:
    // a month-old page is of no use either way, and the table would otherwise grow forever.
    conn.execute(
        "DELETE FROM gb_cache WHERE fetched_at < CAST(strftime('%s', 'now') AS INTEGER) - 30 * 86400",
        [],
    )?;
    Ok(conn)
}

pub fn kv_get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
        .ok()
}

pub fn kv_set(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO kv(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}

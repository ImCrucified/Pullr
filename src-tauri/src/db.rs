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
        "#,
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

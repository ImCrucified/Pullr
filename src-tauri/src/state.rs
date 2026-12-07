//! Global app state managed by Tauri (`app.state::<AppState>()`).

use crate::models::{DownloadTask, Settings};
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

pub struct AppState {
    pub data_dir: PathBuf,
    db: Mutex<Connection>,
    pub settings: Mutex<Settings>,
    pub downloads: Mutex<HashMap<String, DownloadTask>>,
    pub http: reqwest::Client,
}

impl AppState {
    pub fn new(data_dir: PathBuf) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&data_dir)?;
        let conn = crate::db::open(&data_dir.join("gachamods.db"))?;
        let settings = crate::db::kv_get(&conn, "settings")
            .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .unwrap_or_default();
        let http = reqwest::Client::builder()
            .user_agent("GachaMods/0.1 (+mod manager)")
            .timeout(std::time::Duration::from_secs(60))
            .build()?;
        Ok(Self {
            data_dir,
            db: Mutex::new(conn),
            settings: Mutex::new(settings),
            downloads: Mutex::new(HashMap::new()),
            http,
        })
    }

    pub fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().expect("db mutex poisoned")
    }

    pub fn save_settings(&self) -> anyhow::Result<()> {
        let s = self.settings.lock().unwrap().clone();
        crate::db::kv_set(&self.db(), "settings", &serde_json::to_string(&s)?)?;
        Ok(())
    }

    /// Temp dir for downloads/extraction.
    pub fn temp_dir(&self) -> PathBuf {
        let p = self.data_dir.join("tmp");
        let _ = std::fs::create_dir_all(&p);
        p
    }
}

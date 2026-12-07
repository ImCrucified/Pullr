# GachaMods — common rules for all agents

Desktop mod manager (Tauri 2 + React/TS) for ZZZ / Honkai Star Rail / Genshin / Arknights Endfield.
It works ON TOP of XXMI Launcher: mods are folders inside `%APPDATA%\XXMI Launcher\<IMPORTER>\Mods`
(ZZMI, SRMI, GIMI, EFMI). XXMI ignores any file or folder whose name starts with `DISABLED`
(case-insensitive) — that is how mods are turned off. Mods come from GameBanana (apiv11).

## Hard rules
- Edit ONLY the files assigned to you. Shared contracts are owned by the integrator:
  `src-tauri/src/models.rs`, `db.rs`, `state.rs`, `lib.rs`, `games.rs`, `Cargo.toml`,
  `src/types.ts`, `src/api.ts`, `src/hooks.ts`, `src/store.ts`, `src/components/*`, `src/lib/utils.ts`.
  If you truly need a contract change, DO NOT edit it — write the request at the end of your final message.
- Keep the public function signatures that already exist in your files (other modules call them).
- Never touch real user mod folders in tests; use `tempfile` dirs.
- User-facing strings are in Russian.
- Rust: no `unwrap()` on IO/network in commands — return `Err(String)` (see `models::err`).
- Windows-only app; paths may contain Cyrillic/CJK/fullwidth chars (e.g. `Hide UI＆UID`, `2-简 武器鎏光`). Never assume ASCII.
- Rust toolchain: prepend `%USERPROFILE%\.cargo\bin` to PATH. Check with `cargo check` in `src-tauri`
  (and `cargo test` for your module). Do NOT run `npm run tauri dev`.

## Helpers you can use
- `games::require_mods_dir(&state, game) -> CmdResult<PathBuf>`, `games::game_def(game).gb_game_id / .importer`
- `library::{strip_disabled, is_disabled_name, read_meta, write_meta, find_mod_path, set_enabled_on_disk, emit_mods_changed, scan_mods, META_FILE}`
- `state.db()` → locked `rusqlite::Connection` (schema in `db.rs`), `state.http` (reqwest client with UA), `state.temp_dir()`
- Events: `download-progress` (DownloadTask), `mods-changed` (GameId), `deep-link` ({game, gbId, fileId})

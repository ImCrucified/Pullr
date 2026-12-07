# Task: gamebanana.rs + install.rs  (read docs/AGENTS-COMMON.md first)

Files you own: `src-tauri/src/gamebanana.rs`, `src-tauri/src/install.rs`. Keep all existing pub signatures.
You have network access — inspect real API responses with curl before writing parsers
(send header `User-Agent: GachaMods/0.1`). Parse with `serde_json::Value` defensively: GameBanana fields are
often missing / null / differently typed (e.g. `_aPreviewMedia` may be `[]` or object).

## gamebanana.rs  (base `https://gamebanana.com/apiv11`)
Game ids: zzz 19567, hsr 18366, genshin 8552, endfield 21842 (`games::game_def(g).gb_game_id`).

- Cached GET helper `get_json(state, url, ttl_secs) -> CmdResult<Value>` using table `gb_cache` (url, body,
  fetched_at). Fresh cache → return it. On HTTP 429/5xx or network error → retry up to 2× with backoff
  (1s, 3s), then fall back to stale cache if present, else Err("GameBanana недоступен: ..."). Don't hold
  the db MutexGuard across `.await`.
- `gb_list_mods(game, page, sort, category_id, search)`:
  `Mod/Index?_nPage={page}&_nPerpage=24&_aFilters[Generic_Game]={gbGameId}` +
  `&_aFilters[Generic_Category]={cat}` when category given, sort: new→`_sSort=Generic_Newest`,
  updated→`Generic_LatestUpdated`, popular→`Generic_MostDownloaded`, likes→`Generic_MostLiked`
  (verify these names against the API; fix if different). Search: `&_sSearchString=...` or use
  `Util/Search/Results?_sModelName=Mod&_sSearchString=...&_idGameRow=...` if Index doesn't support it — check.
  TTL 10 min. Map records → GbModSummary (thumbnail = `_aPreviewMedia._aImages[0]._sBaseUrl + "/" + _sFile530`
  (or `_sFile220`/`_sFile`), author = `_aSubmitter._sName`, avatar `_aSubmitter._sAvi`, category
  `_aRootCategory`/`_aCategory`, `_nLikeCount`, `_nViewCount`, `_tsDateAdded`, `_tsDateModified`,
  `_bHasContentRatings`/`_sInitialVisibility` → nsfw, `_sProfileUrl`). downloads may only be in ProfilePage —
  use 0 when absent. `total = _aMetadata._nRecordCount`, `is_complete = _aMetadata._bIsComplete`.
- `characters(game)`: `Mod/Categories?_idGameRow={id}&_sSort=a_to_z&_bShowEmpty=true` returns ROOT categories
  (for ZZZ: "Character Skins" 30305, "Bangboo Skins", "UI", "Other/Misc"). Find the root whose name contains
  "Skins" and "Character" (fallback: name == "Skins" or largest count), then fetch its children with
  `Mod/Categories?_idCategoryRow={rootId}&_sSort=a_to_z&_bShowEmpty=true` (verify param name). Each child =
  GbCharacter {category_id, name, icon_url, item_count}. TTL 24h. Must work for all 4 games — test each.
- `fetch_detail(gb_id)`: `Mod/{id}/ProfilePage` TTL 5 min → GbModDetail: description_html = `_sText`,
  images = all preview images (full size `_sBaseUrl/_sFile`), files from `_aFiles` (`_idRow`, `_sFile`,
  `_nFilesize`, `_sDownloadUrl`, `_sDescription`, `_tsDateAdded`, `_nDownloadCount`), changelog from
  `_aUpdates` if present (else `Mod/{id}/Updates`... optional), tags from `_aTags`, summary.downloads =
  `_nDownloadCount`. summary.category = `_aCategory`.
- `search(game, query)`: up to 10 GbModSummary for that game.

## install.rs
- Download queue: `install_mod(game, gb_id, file_id)` → creates DownloadTask (uuid id, status queued),
  stores in `state.downloads`, emits `download-progress`, spawns `tauri::async_runtime::spawn` worker, returns id.
  Worker: fetch_detail → find file (by id; if file_id == 0 pick the newest file) → stream download with reqwest
  `bytes_stream()` into `state.temp_dir()/<uuid>.<ext>` emitting progress at most every 150ms → status
  extracting → `install_archive` (in `spawn_blocking`) → done with installed ids. Meta: gb_id, gb_file_id,
  name = mod name, author, character = category name, installed_at = now, gb_date_modified, thumbnail_url.
  Any error → status error + message. Always delete the temp archive. Emit `mods-changed` on success.
  Limit concurrency to 2 downloads (tokio Semaphore in a `once_cell::sync::Lazy`).
- `install_archive(archive, mods_dir, meta, temp)`:
  * detect type by magic bytes (zip `PK\x03\x04`, 7z `7z\xBC\xAF\x27\x1C`, rar `Rar!`) not extension.
    zip via `zip` crate (handle non-UTF8 names: use `enclosed_name()`; guard against zip-slip), 7z via
    `sevenz_rust::decompress_file`, rar via `unrar` crate. Unsupported → Err in Russian.
  * extract into `temp/<uuid>/`. Find "mod roots": directories that directly contain at least one `.ini`
    (not DISABLED*). If a root is nested inside another root keep only the outermost. If the extracted
    dir has exactly one top-level folder and it is a root → install that folder. Multiple independent roots
    (e.g. variants) → install each as its own mod. If ini files sit directly at extract root → mod folder
    name = sanitized meta.name.
  * destination name: original folder name (sanitized for Windows). If it exists already AND its
    `.gachamods.json` has the same gb_id → this is an update: preserve enabled/disabled state, replace
    contents (delete old to recycle bin via `trash`, then move). Otherwise add suffix ` (2)`, ` (3)`.
  * move with `std::fs::rename`; if it fails (cross-device), copy recursively then delete.
  * write meta (`library::write_meta`) into each installed folder. Return ids (strip_disabled of folder names).
- `install_from_url(game, url)`: accept `https://gamebanana.com/mods/<id>` (also `/mods/download/<id>`),
  returns the gb id; frontend then opens the mod page (no install). Err if not parseable.
- `list_downloads` (newest first), `clear_downloads` (remove done/error).
- `check_updates(game)`: for installed mods with gb_id (via `library::scan_mods`), fetch detail (TTL ok,
  sleep 300ms between), upsert `update_state(game, mod_id, gb_id, remote_date=summary.date_modified,
  checked_at)`; return UpdateInfo where remote_date > installed gb_date_modified (+60s tolerance).
- `update_mod(game, mod_id)`: read meta gb_id → `install_mod(game, gb_id, 0)` (newest file); return task id.
- `handle_deep_link(app, url)`: formats
  `gachamods://install/<itemtype>/<itemId>/<fileId>` and `gachamods://mod/<itemId>` (also tolerate a
  comma variant `gachamods:<downloadUrl>,<itemtype>,<itemId>` used by GameBanana 1-click). Determine game:
  fetch detail, read `_aGame._idRow` from the ProfilePage JSON and map to GameId (expose a small helper in
  gamebanana.rs `pub async fn game_of(state, gb_id) -> CmdResult<GameId>`). Then if fileId present →
  start install_mod; always emit `deep-link` {game, gbId, fileId} (camelCase) and focus the main window.
  Run async via `tauri::async_runtime::spawn`. Log errors, never panic.

## Tests
- `#[cfg(test)]`: build a zip in a tempdir with layout `Outer/ModA/a.ini`, `Outer/ModA/tex.dds`,
  `Outer/readme.txt` → install_archive installs `ModA` with meta file. Another: `x.ini` at root → folder
  named from meta.name. Zip-slip entry (`../evil.ini`) must be skipped.
- An `#[ignore]` network test that lists 1 page + characters for each game (run it once yourself with
  `cargo test -- --ignored gb_live` and report counts).

Done = `cargo check` + `cargo test install` pass. Final message: summary, the real sort/search param names
you verified, character counts per game, any contract change requests.

# Task: library.rs + profiles.rs  (read docs/AGENTS-COMMON.md first)

Files you own: `src-tauri/src/library.rs` (only the part below the `TODO(codex-library)` line —
keep the helpers above it unchanged), `src-tauri/src/profiles.rs`.

## library.rs
1. `scan_mods(mods_dir) -> Vec<InstalledMod>`: every top-level DIRECTORY in mods_dir is one mod.
   - `id = strip_disabled(folder)`, `enabled = !is_disabled_name(folder)`.
   - name: `.gachamods.json` name → else folder id.
   - metadata priority: `.gachamods.json` (ModMeta) → `mod.json` (fields `character`, `url`, `imagePath`;
     parse gb id from url like `https://gamebanana.com/mods/123456`) → `.JASM_ModConfig.json` (`imagePath`).
     Note: some `mod.json` files are not valid UTF-8 — read bytes and use `String::from_utf8_lossy`.
   - preview: the meta imagePath if it exists, else first file matching `preview*.{png,jpg,jpeg,webp,gif}`
     or `.JASM_Cover.*`, else any png/jpg in the top level. Absolute path string.
   - `ini_count`: number of `.ini` files recursively whose file name is not DISABLED*, `size_bytes`: total size (walkdir).
   - `has_update`: from `update_state` table is NOT available here (no state) — leave false; `list_mods` fills it
     (see below).
   - Sort: enabled first, then name case-insensitive.
   - Loose files at top level (e.g. `RabbitFXFixer.exe`, `.zip`, `.py`) are ignored.
2. `count_mods` exists — keep.
3. `start_watcher(app)`: spawn a thread with `notify::recommended_watcher` watching (non-recursive) the
   Mods dir of every game that has one (resolve via `app.state::<AppState>()` + `games::mods_dir`).
   Debounce ~700ms and emit `mods-changed` with the GameId. Must not panic if no dirs exist.
4. Commands (signatures already stubbed — keep names/params):
   - `list_mods(game)`: `require_mods_dir` → `scan_mods`; then set `has_update = true` for mods whose
     `update_state.remote_date > gb_date_modified` (table `update_state`, key (game, mod_id)).
   - `set_mod_enabled(game, mod_id, enabled)`: `set_enabled_on_disk`, rescan that mod, emit `mods-changed`,
     return the updated InstalledMod. Also, if a profile is active for this game (`profiles.active = 1`),
     update its `enabled_mods` JSON to the current enabled set.
   - `delete_mod`: move folder to recycle bin with `trash::delete`; emit `mods-changed`.
   - `set_mod_character(game, mod_id, character)`: update `.gachamods.json` (read_meta/write_meta).
   - `open_mod_folder(game, mod_id: Option)`: open the mod folder (or Mods dir if None) with
     `std::process::Command::new("explorer").arg(path)`.
   - `import_scan(game)`: for every mod WITHOUT gb_id in `.gachamods.json`:
       * if `mod.json` url has a gamebanana id → `linked_gb_id = Some(id)`, no suggestions;
       * else `suggestions = crate::gamebanana::search(&state, game, &clean_name).await` (top 5),
         where clean_name strips version suffixes like `v1.4`, `_1.0`, `by X`, brackets, underscores.
         If search errors, use empty suggestions (don't fail the whole scan). Sleep 350ms between searches.
   - `link_mod(game, mod_id, gb_id)`: `crate::gamebanana::fetch_detail(&state, gb_id).await` and write
     ModMeta {gb_id, name (keep existing if set), author, thumbnail_url, gb_date_modified = summary.date_modified,
     character = existing or detail.summary.category_name when that category is a character}. Keep installed_at.
   - `install_local_archive(game, path)`: call `crate::install::install_archive(Path::new(&path), &mods_dir,
     ModMeta{installed_at: now, ..Default}, &state.temp_dir())`, emit `mods-changed`, return ids.

## profiles.rs  (table `profiles`, `enabled_mods` = JSON array of mod ids)
- `list_profiles(game)` ordered by created_at.
- `create_profile(game, name, from_current)`: id = uuid v4; enabled_mods = current enabled mod ids if
  from_current else empty; the new profile becomes active (deactivate others of that game).
- `switch_profile(game, profile_id)`: for every installed mod set enabled = (id ∈ profile.enabled_mods) via
  `set_enabled_on_disk` (skip ones already in the right state; collect errors and return them joined if any
  rename failed, but apply as many as possible). Mark profile active. Emit `mods-changed`. Return profile.
- `rename_profile`, `delete_profile` (deleting the active one just leaves no active profile).

## Tests (`#[cfg(test)]` in library.rs)
- strip_disabled cases: `DISABLED_Foo`, `DISABLED Foo`, `disabledFoo`, `Foo`.
- scan_mods on a tempdir with: enabled mod with `mod.json` (non-UTF8 bytes in `character`), a disabled mod,
  a loose .exe file → 2 mods, right enabled flags, preview found.

Done = `cargo check` and `cargo test library` pass. Final message: short summary + any contract change requests.

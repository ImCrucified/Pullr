# Task: conflicts.rs  (read docs/AGENTS-COMMON.md first)

File you own: `src-tauri/src/conflicts.rs` (+ test fixtures under `src-tauri/tests/fixtures/conflicts/` if you want).

## Background: 3DMigoto / XXMI ini
Mods are folders with `.ini` files (any depth). Sections in `[Brackets]`, `key = value` lines, `;` comments,
case-insensitive section names and keys. Relevant sections:
- `[TextureOverride*]` / `[ShaderOverride*]` / `[ShaderRegexp*]`: contain `hash = 94281d71` (8 hex chars;
  ShaderOverride hashes are 16 hex). Optional `match_first_index = N` (also `match_index_count`) —
  same hash with DIFFERENT match_first_index values targets different parts and is NOT a conflict.
  Two enabled mods overriding the same (hash, match_first_index) → the later-loaded one wins → visual conflict.
  Note: `if/endif` blocks inside sections, `$vars`, `run = CommandList...` lines — just ignore.
- `[Key*]` sections: `key = ...` (e.g. `key = VK_UP`, `key = no_modifiers ctrl x`, `key =  '`). Normalize:
  lowercase, collapse whitespace, drop `no_modifiers`/`no_ctrl`/`no_alt`/`no_shift` tokens. Optional `back = `
  key also counts. Same normalized key in two different mods → KeyBinding conflict (Warning).
- Ignore files whose name starts with DISABLED (case-insensitive) and any file inside a DISABLED* subfolder.
- Ignore `[Constants]`, `[Present]`, `[Resource*]`, `[CommandList*]` etc.
- Some mods (RabbitFX, global UI shaders) are "libraries" and intentionally hook shared hashes; still report
  them but as Warning if one of the two mods has no `[TextureOverride*]` with `this =`/`ib =`/`vb0 =`
  (i.e. only `run =`/`$` lines) — a heuristic, document it in code.
- ini text may be UTF-8 with BOM, UTF-16 LE with BOM, or legacy GBK — decode lossy, never fail the scan.

## Implement
- `parse_ini(path) -> ParsedIni { hashes: Vec<HashUse{hash, first_index: Option<u32>, section, kind}>, keys: Vec<KeyUse{key, section}> }`
- `pub fn detect(mods: &[(String, PathBuf)]) -> Vec<Conflict>` (pure, no DB):
  * Hash: group by (hash lowercase, first_index). For each group touching ≥2 different mods, produce ONE
    Conflict per unordered SET of mods (merge all shared hashes of the same mod-set into `details`, sorted,
    dedup). severity Error unless the library heuristic above → Warning.
    title (Russian): `"Одинаковые хеши в {n} модах ({k} шт.)"`.
  * KeyBinding: per normalized key with ≥2 mods → one Conflict per (key, mod-set);
    title `"Одна клавиша «{key}» в {n} модах"`, Warning.
  * Duplicate: two mods whose `.gachamods.json` gb_id is equal → Error, title `"Мод установлен дважды"`;
    also two mods with identical sorted set of all (hash,index) pairs (and ≥3 hashes) → Error, same title.
    Don't additionally emit a Hash conflict for a mod-set already reported as Duplicate.
  * id = first 16 hex chars of sha1(kind + "|" + sorted mods joined + "|" + sorted details joined).
  * Sort output: Error before Warning, then by number of details desc.
  * Performance: mods may have dozens of ini files and thousands of hashes; use HashMaps; parse files in
    parallel with `std::thread::scope` (chunks) — target < 1s for 200 mods.
- `scan_conflicts(game)`: `games::require_mods_dir` → `library::scan_mods` → enabled ones → `detect` →
  set `ignored` from table `conflict_ignores(game, conflict_id)`.
- `ignore_conflict(game, conflict_id, ignored)`: insert/delete row.

## Tests (must be thorough — this is the core feature)
Build fixtures in tempdirs:
1. Two mods both with `[TextureOverrideCyreneHeadADiffuse] hash = 94281d71` → 1 Hash Error conflict with
   detail `94281d71`.
2. Same hash, different `match_first_index` (0 vs 12345) → no conflict.
3. Hash in a `DISABLED_x.ini` file of mod B → no conflict.
4. `key = VK_UP` in mod A and `key = no_modifiers  vk_up` in mod B → KeyBinding warning.
5. UTF-16LE BOM ini parsed correctly.
6. Two mods with same gb_id in `.gachamods.json` → Duplicate, and no extra Hash conflict for that pair.
7. Three mods sharing one hash → single conflict listing 3 mods.
8. Id stability: same input in different order → same ids.
Also run (read-only!) `detect` over the real folders `%APPDATA%\XXMI Launcher\ZZMI\Mods`, `SRMI\Mods`,
`EFMI\Mods` in an `#[ignore]` test that only PRINTS results (never writes there) and report the output summary.

Done = `cargo check` + `cargo test conflicts` pass. Final message: summary + real-folder results + any contract requests.

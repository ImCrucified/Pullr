# Task (OpenCode): GameSelect, Dashboard, Profiles, Settings pages
Read docs/AGENTS-COMMON.md and docs/AGENTS-FRONTEND.md first. Files: src/pages/GameSelect.tsx, src/pages/Dashboard.tsx, src/pages/Profiles.tsx, src/pages/Settings.tsx.

## GameSelect.tsx — route "/" (rendered WITHOUT the sidebar layout, full screen)
- Full-height centered screen, title "GachaMods" + subtitle "Выберите игру".
- 4 large tiles in a row (2×2 on narrow): data from `useGames()`; style each with
  `GAME_META[id].gradient` (bg-gradient-to-br) and accent color border on hover; big short name
  (ZZZ / HSR / Genshin / Endfield), full name, importer badge (ZZMI...), stats "Модов: N · включено K".
- Status line per tile: if `modsDir` → green "XXMI найден"; else if xxmiFound && !importerEnabled →
  warn "Включите {importer} в XXMI Launcher"; else if !xxmiFound → danger "XXMI Launcher не найден".
  Tiles without modsDir are still clickable (user may set a folder in Settings).
- Click → `useApp().setGame(id)` then navigate("/dashboard").
- Footer link-button "Указать папку модов вручную" → after picking game, navigate("/settings").

## Dashboard.tsx
- Hero card (h-56) for the current game with GAME_META gradient, game name, "Папка модов: {modsDir}".
- Stat tiles row: Установлено (modCount), Включено, Конфликты (non-ignored, danger tone, click → /conflicts),
  Обновления (mods with hasUpdate, click → /library), В загрузке (active downloads).
- "Новое на GameBanana": horizontal row/grid of 8 newest mods (`api.gbListMods(game,1,"new",null,null)`,
  useQuery key ["gb-list", game, "new", null, ""]), cards → /store/:id. Button "Весь магазин" → /store.
- "Популярное": same with sort "popular".
- If modsDir is null: warning card with explanation + Button "Открыть настройки".

## Profiles.tsx
- `useProfiles(game)`. PageHeader "Профили" / "Наборы включённых модов. Переключение включает и выключает моды".
- Button "Новый профиль" → Modal: name Input + checkbox "Из текущих включённых модов" (default on) →
  `api.createProfile`. List of profile cards: name, "Модов: N", Badge "Активный" (ok) if active,
  actions: "Применить" (`api.switchProfile`, then invalidate ["profiles",game],["mods",game],["conflicts",game]),
  rename (Modal), delete (confirm Modal). Show error text if switch fails (e.g. game running locks files).
- Empty state: "Профилей пока нет" + hint about creating one from current mods.

## Settings.tsx
- `api.getSettings()` (useQuery ["settings"]) + `useGames()`.
- Section "Папки модов": per game row: name, current modsDir (monospace, muted) or "не найдена", buttons
  "Выбрать…" (`open({directory:true})` from "@tauri-apps/plugin-dialog" → `api.setModsDir(game, path)`),
  "Сбросить" (`api.setModsDir(game, null)`), "Открыть" (`api.openModFolder(game, null)`). Invalidate ["games"].
- Section "XXMI Launcher": path Input (settings.xxmiPath, placeholder "%APPDATA%\\XXMI Launcher (авто)") + "Выбрать…".
- Section "Магазин": Switch "Показывать NSFW моды" (showNsfw), Switch "Автоматически проверять обновления".
- Save via `api.saveSettings(settings)` on each change, then invalidate ["settings"], ["games"].
- Section "О программе": version 0.1.0, text about 1-click: "Ссылки gachamods:// открываются в приложении".

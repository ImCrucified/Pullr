# Task (OpenCode): Library, Characters, Conflicts pages
Read docs/AGENTS-COMMON.md and docs/AGENTS-FRONTEND.md first. Files: src/pages/Library.tsx, src/pages/Characters.tsx, src/pages/Conflicts.tsx.

## Library.tsx — installed mods of current game
- PageHeader "Библиотека" / "{n} модов · {k} включено". Actions: icon Button "Открыть папку"
  (`api.openModFolder(game, null)`), Button "Импорт / привязка" (opens ImportModal, below), Button
  "Проверить обновления" (`api.checkUpdates(game)` then invalidate ["mods", game]; show "Найдено обновлений: N"),
  primary Button "Установить из файла" → `open({ filters:[{name:"Архив",extensions:["zip","7z","rar"]}] })`
  from "@tauri-apps/plugin-dialog" → `api.installLocalArchive(game, path)`.
- Toolbar: search Input; Tabs: Все / Включённые / Выключенные / С обновлениями / С конфликтами (counts);
  character Select (all distinct `mod.character` + "Без персонажа").
- Conflicted mod ids = union of `mods` of non-ignored conflicts from `useConflicts(game)`.
- Card: image `fileUrl(mod.preview)` or `mod.thumbnailUrl` or a placeholder gradient with first letter;
  badges: "Обновление" (warn) if hasUpdate, "Конфликт" (danger) if conflicted, "GameBanana" (accent) if gbId;
  name, character muted; bottom: Switch(enabled) → `api.setModEnabled` (optimistic: setQueryData then
  invalidate ["mods",game],["conflicts",game],["games"]); icon buttons: open folder, update (if hasUpdate →
  `api.updateMod` + navigate /downloads), delete (Trash, confirm Modal "Мод будет перемещён в корзину") →
  `api.deleteMod`. Clicking the card opens a side/Modal with details: folder, path, size(formatBytes),
  iniCount, installedAt, character editor (Input + Save → `api.setModCharacter`), "Открыть на GameBanana"
  if gbId (navigate `/store/${gbId}`).
- Disabled mods rendered with opacity-60 grayscale image.
- ImportModal: `api.importScan(game)` (show Spinner — can take long). List each candidate: folder name;
  if linkedGbId → button "Привязать" → `api.linkMod(game, modId, linkedGbId)`; else up to 5 suggestion
  mini-cards (thumb, name, author) each with "Это он" → linkMod; "Пропустить". Invalidate mods after linking.

## Characters.tsx — the per-character library
- PageHeader "Персонажи" / "Моды по персонажам". Search Input to filter characters.
- Data: `useGbCharacters(game)` (list of characters with icon + GameBanana count) and `useMods(game)`.
  Match installed mods to a character: case-insensitive compare of `mod.character` with character name
  (also allow contains either way, ignore spaces/punctuation). Unmatched mods go to a pseudo-card
  "Другое / UI".
- Grid of character tiles (icon 80px round-xl, name, "Установлено: N" + "На GB: itemCount").
  Characters with installed mods first, then alphabetical. Highlight tiles with an enabled conflict.
- Selecting a tile (state, not route) opens a panel below/at right: installed mods for that character
  (compact rows: preview, name, Switch, Badge conflict) + Button "Найти ещё на GameBanana" →
  navigate(`/store?category=${categoryId}`). Show a hint if 2+ mods of the same character are enabled:
  "Включено несколько модов на одного персонажа — они могут конфликтовать".
- If characters query fails (offline) still show installed mods grouped by `mod.character`.

## Conflicts.tsx
- `useConflicts(game)` + `useMods(game)` (map id → mod for names/previews).
- PageHeader "Конфликты" / "{n} конфликтов между включёнными модами". Action: Button "Пересканировать"
  (refetch), Tabs: Активные / Скрытые (ignored).
- Info line: "Конфликт по хешам значит, что два мода заменяют одну и ту же модель/текстуру — в игре
  применится только один. Конфликт клавиш — одна кнопка переключает сразу несколько модов."
- Each conflict = Card (like DMM): header with icon by kind (hash → Layers, keyBinding → Keyboard,
  duplicate → Copy), title, Badge severity (Ошибка danger / Предупреждение warn), right side button
  "Отметить как норм" (`api.ignoreConflict(game,id,true)`; in Скрытые tab → "Вернуть" with false).
  Body: numbered rows of involved mods (preview 28px, name, character) each with button "Выключить"
  → api.setModEnabled(game, modId, false) and invalidate mods+conflicts.
  Collapsible "Детали ({details.length})" showing details as monospace chips (max 50, then "+N").
- Grid 2 columns on wide screens. Empty state with CheckCircle "Конфликтов не найдено 🎉".

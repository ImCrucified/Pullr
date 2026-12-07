# Task (OpenCode): Store, ModDetail, Downloads pages
Read docs/AGENTS-COMMON.md and docs/AGENTS-FRONTEND.md first. Files: src/pages/Store.tsx, src/pages/ModDetail.tsx, src/pages/Downloads.tsx.

## Store.tsx — GameBanana catalog for current game
- PageHeader "Магазин" / "Моды с GameBanana для {game name}". Actions: Button "Добавить по ссылке" →
  Modal with Input for a gamebanana URL → `api.installFromUrl(game, url)` returns gbId → navigate(`/store/${gbId}`).
- Toolbar: search Input (debounce 400ms), character Select (from `useGbCharacters(game)`, first option
  "Все персонажи" = null; option label `${name} (${itemCount})`), sort Select (new "Новые", updated
  "Обновлённые", popular "Популярные", likes "По лайкам").
- Read initial character filter from URL query `?category=<id>` (useSearchParams) — Characters page links here.
- `useInfiniteQuery` over `api.gbListMods(game, page, sort, categoryId, search)`, page starts at 1,
  next page while `!isComplete && records.length > 0`. "Показать ещё" button at bottom (and/or
  IntersectionObserver auto-load).
- Hide `nsfw` records unless settings.showNsfw (`api.getSettings()` via useQuery key ["settings"]).
- Card: thumbnail, name, author, category name small badge, likes (Heart) / views (Eye) with formatNumber,
  timeAgo(dateModified). Mark "Установлен" badge if `useMods(game)` contains a mod with same gbId.
  Card click → `/store/${id}`. Round download icon button on card → navigate to detail too.

## ModDetail.tsx — `/store/:gbId`
- `useGbDetail(Number(gbId))`. "← Назад" ghost button (navigate(-1)).
- Hero banner: first image as background (h-64, object-cover, dark gradient overlay), name big, category.
- Info strip of 4 small cards: Персонаж/категория, Автор (avatar), Загрузки, Лайки; then dates (added/modified).
- Buttons: "Открыть на GameBanana" (use `openUrl` from "@tauri-apps/plugin-opener" with summary.url),
  primary "Установить": if 1 file → `api.installMod(game, gbId, file.id)` directly; if several → Modal list
  of files (filename, formatBytes(size), description, timeAgo(dateAdded), downloadCount) each with
  "Установить" button. After starting → show small success text "Добавлено в загрузки" with link to /downloads.
  If already installed (useMods gbId match) show Badge "Установлен" and button label "Переустановить".
- Tabs: "Описание" (render `descriptionHtml` with dangerouslySetInnerHTML inside div.gb-html — it's
  GameBanana HTML, acceptable), "Галерея" (grid of images, click → Modal with large image), "Файлы"
  (same file list), "Изменения" (changelog list or Empty).

## Downloads.tsx
- `useDownloads()`; PageHeader "Загрузки" with Button "Очистить завершённые" → `api.clearDownloads()` then
  invalidate ["downloads"].
- List rows: thumbnail 64px, name, status label in Russian (queued "В очереди", downloading "Скачивание",
  extracting "Распаковка", installing "Установка", done "Готово", error "Ошибка"), progress bar (accent) with
  `formatBytes(bytesDone)/formatBytes(bytesTotal)`, error text red. Done rows: button "В библиотеку" → /library.
- Empty state with Download icon "Загрузок пока нет" + Button "Открыть магазин".

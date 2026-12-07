# GachaMods frontend — rules for page agents  (also read docs/AGENTS-COMMON.md)

Stack: React 19 + TypeScript (strict, noUnusedLocals) + Tailwind v4 + react-router 7 (HashRouter) +
TanStack Query 5 + zustand + lucide-react. UI language: Russian. Dark theme only.

## Use what exists (DO NOT edit these files)
- `src/api.ts` → `api.*` typed Tauri calls, `events.*`. Never call `invoke` directly.
- `src/types.ts` → all data types.
- `src/hooks.ts` → `useGames, useMods(game), useConflicts(game), useProfiles(game), useDownloads, useGbCharacters(game), useGbDetail(gbId)`.
  Query keys are documented at the top of hooks.ts; after mutations call `queryClient.invalidateQueries`
  (`useQueryClient()`) on the right keys. For GameBanana lists use `useQuery` / `useInfiniteQuery` with key
  `["gb-list", game, sort, categoryId, search]`.
- `src/store.ts` → `useGame()` current game id, `useApp()` (setGame, libraryView).
- `src/components/ui.tsx` → Button, Input, Switch, Badge, Card, Spinner, Empty, PageHeader, Tabs, Select, Modal.
- `src/lib/utils.ts` → cn, fileUrl(localPath) for <img>, formatNumber, formatBytes, timeAgo, GAME_META, errorText.
- Tailwind theme colors: bg, panel, panel-2, line, muted, text, accent, accent-2, ok, warn, danger
  (e.g. `bg-panel border-line text-muted`).
- Layout (sidebar + topbar) is already done; a page renders just its content.

## Visual reference (Deadlock Mod Manager style)
- Page = PageHeader (title + subtitle + right-side actions) → toolbar row (search Input with Search icon,
  Select filters, Tabs) → responsive card grid `grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-4`.
- Mod card: image 16:10 on top (object-cover, rounded top), small badges overlay top-right
  (e.g. "Обновление", "Конфликт", "Установлен"), below: bold name (1 line truncate), "by Author" muted,
  bottom row: stats or actions (Switch for enable, trash icon button).
- Empty states via `<Empty>`; loading via `<Spinner>`; errors shown as a red text block with errorText(e).
- Rounded-xl, subtle borders, hover border accent. No external UI libs, no new npm deps.

## Hard rules
- Only edit the page files assigned to you (`src/pages/<Name>.tsx`); you may add page-private components
  inside the same file. If you need something shared, write the request in your final message.
- `npx tsc --noEmit` must show NO errors in YOUR files (ignore errors in files other agents are editing).
- Images from GameBanana are remote https URLs → plain <img src>. Local previews → `fileUrl(mod.preview)`.
- Navigation: `useNavigate()`; routes: /dashboard /store /store/:gbId /library /characters /conflicts
  /downloads /profiles /settings, and "/" = game picker.

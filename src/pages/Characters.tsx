// Персонажи — библиотека модов, сгруппированная по персонажам.
import { useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Search } from "lucide-react";
import { useConflicts, useMods } from "../hooks";
import { useGame } from "../store";
import { Badge, CharAvatar, Empty, Input, PageHeader, Select, Spinner } from "../components/ui";
import { cn } from "../lib/utils";
import { norm, OTHER_LABEL, searchKeys, useAllCharacters } from "../lib/characters";

type SortKey = "installed" | "name" | "popular";
type Filter = "all" | "mods";
const SORTS: { value: SortKey; label: string }[] = [
  { value: "installed", label: "Сначала с модами" },
  { value: "name", label: "По имени" },
  { value: "popular", label: "По популярности на GB" },
];

function Chip({ active, onClick, children }: { active: boolean; onClick: () => void; children: React.ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      className={cn(
        "h-8 rounded-full border px-3.5 text-xs font-medium transition-colors cursor-pointer",
        active ? "border-accent bg-accent/15 text-accent-2" : "border-line bg-panel text-muted hover:border-accent/50 hover:text-text",
      )}
    >
      {children}
    </button>
  );
}

export default function Characters() {
  const game = useGame();
  const navigate = useNavigate();
  const all = useAllCharacters(game);
  const modsQ = useMods(game);
  const conflictsQ = useConflicts(game);
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [sort, setSort] = useState<SortKey>("installed");

  const mods = modsQ.data ?? [];

  const conflicted = useMemo(() => {
    const s = new Set<string>();
    for (const c of conflictsQ.data ?? []) {
      if (c.ignored) continue;
      for (const id of c.mods) s.add(id);
    }
    return s;
  }, [conflictsQ.data]);

  const groups = useMemo(() => {
    const conflictKeys = new Set<string>();
    for (const m of mods) {
      if (m.enabled && conflicted.has(m.id)) conflictKeys.add(all.byModId.get(m.id) ?? "other");
    }
    const list = all.list.map((c) => ({ ...c, conflict: conflictKeys.has(c.key) }));
    const otherCount = mods.filter((m) => !all.byModId.has(m.id)).length;
    if (otherCount > 0) {
      list.push({
        key: "other", name: OTHER_LABEL, categoryId: null, iconUrl: null, hiRes: false, itemCount: 0,
        installed: otherCount, enabled: mods.filter((m) => !all.byModId.has(m.id) && m.enabled).length,
        conflict: conflictKeys.has("other"),
      });
    }
    return list;
  }, [all.list, all.byModId, mods, conflicted]);

  const qs = useMemo(() => searchKeys(search.trim()), [search]);
  const withModsCount = useMemo(() => groups.filter((g) => g.installed > 0).length, [groups]);
  const visible = useMemo(() => {
    let list = qs.length ? groups.filter((g) => qs.some((q) => norm(g.name).includes(q))) : groups;
    if (filter === "mods") list = list.filter((g) => g.installed > 0);
    const byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name, "ru");
    const other = (g: { key: string }) => (g.key === "other" ? 1 : 0);
    return [...list].sort((a, b) => {
      if (other(a) !== other(b)) return other(a) - other(b);
      if (sort === "name") return byName(a, b);
      if (sort === "popular") return b.itemCount - a.itemCount || byName(a, b);
      const ai = a.installed > 0 ? 0 : 1;
      const bi = b.installed > 0 ? 0 : 1;
      return ai - bi || b.installed - a.installed || byName(a, b);
    });
  }, [groups, qs, filter, sort]);

  return (
    <div>
      <PageHeader title="Персонажи" subtitle="Моды по персонажам" />

      <div className="mb-4 flex flex-wrap items-center gap-3">
        <Input
          icon={<Search />}
          placeholder="Поиск персонажа…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          className="w-full sm:w-64"
        />
        <div className="flex items-center gap-1.5">
          <Chip active={filter === "all"} onClick={() => setFilter("all")}>Все · {groups.length}</Chip>
          <Chip active={filter === "mods"} onClick={() => setFilter("mods")}>С модами · {withModsCount}</Chip>
        </div>
        <Select<SortKey> value={sort} onChange={setSort} options={SORTS} className="ml-auto" />
      </div>

      {modsQ.isLoading || all.isLoading ? (
        <div className="flex justify-center py-20"><Spinner /></div>
      ) : (
        <div>
          {all.gbError && (
            <div className="mb-3 rounded-lg border border-warn/40 bg-warn/10 px-3 py-2 text-xs text-warn">
              Не удалось получить список персонажей с GameBanana — показаны только установленные моды.
            </div>
          )}
          {visible.length === 0 ? (
            <Empty
              icon={<Search />}
              title={mods.length === 0 ? "Модов пока нет" : "Персонажи не найдены"}
              hint={
                mods.length === 0
                  ? "Установите моды — они появятся здесь, сгруппированные по персонажам."
                  : "Попробуйте изменить запрос."
              }
            />
          ) : (
            <div className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-4">
              {visible.map((g) => {
                const has = g.installed > 0;
                return (
                  <button
                    key={g.key}
                    type="button"
                    onClick={() => navigate(`/characters/${encodeURIComponent(g.key)}`)}
                    className={cn(
                      "group flex flex-col items-center gap-3 rounded-xl border bg-panel px-3 pb-3.5 pt-4 text-center transition-all duration-200 cursor-pointer",
                      "hover:-translate-y-0.5 hover:border-accent hover:shadow-[0_10px_28px_-14px_color-mix(in_oklab,var(--color-accent)_60%,transparent)]",
                      g.conflict ? "border-warn/60" : "border-line",
                    )}
                  >
                    <div className="relative">
                      <div className={cn("rounded-full p-1 ring-2 transition-colors", has ? "ring-accent" : "ring-line group-hover:ring-accent/50")}>
                        <CharAvatar name={g.name} src={g.iconUrl} hiRes={g.hiRes} size={84} className={cn("!rounded-full", !has && "opacity-80")} />
                      </div>
                      {has && (
                        <span className="absolute -right-1 -top-1 grid h-6 min-w-6 place-items-center rounded-full border-2 border-panel bg-accent px-1 text-[11px] font-bold leading-none text-on-accent">
                          {g.installed}
                        </span>
                      )}
                    </div>
                    <div className="min-w-0 w-full">
                      <div className="truncate text-sm font-semibold" title={g.name}>{g.name}</div>
                      <div className="mt-0.5 truncate text-xs text-muted">
                        {g.categoryId !== null ? `${g.itemCount} на GB` : has ? "Свои моды" : " "}
                      </div>
                    </div>
                    {g.conflict && <Badge tone="warn" className="-mt-1">Конфликт</Badge>}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

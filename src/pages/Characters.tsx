// Персонажи — библиотека модов, сгруппированная по персонажам.
import { useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Search } from "lucide-react";
import { useConflicts, useMods } from "../hooks";
import { useGame } from "../store";
import { Badge, CharAvatar, Empty, Input, PageHeader, Spinner } from "../components/ui";
import { cn } from "../lib/utils";
import { norm, OTHER_LABEL, searchKeys, useAllCharacters } from "../lib/characters";

export default function Characters() {
  const game = useGame();
  const navigate = useNavigate();
  const all = useAllCharacters(game);
  const modsQ = useMods(game);
  const conflictsQ = useConflicts(game);
  const [search, setSearch] = useState("");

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
    list.sort((a, b) => {
      const ai = a.installed > 0 ? 0 : 1;
      const bi = b.installed > 0 ? 0 : 1;
      if (ai !== bi) return ai - bi;
      return a.name.localeCompare(b.name, "ru");
    });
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
  const visible = useMemo(
    () => (qs.length ? groups.filter((g) => qs.some((q) => norm(g.name).includes(q))) : groups),
    [groups, qs],
  );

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
            <div className="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-4">
              {visible.map((g) => (
                <button
                  key={g.key}
                  type="button"
                  onClick={() => navigate(`/characters/${encodeURIComponent(g.key)}`)}
                  className={cn(
                    "flex flex-col items-center gap-2 rounded-xl border border-line bg-panel p-3 text-center transition-colors cursor-pointer hover:border-accent/60",
                    g.conflict && "ring-1 ring-warn/60",
                  )}
                >
                  <CharAvatar name={g.name} src={g.iconUrl} hiRes={g.hiRes} size={80} />
                  <div className="w-full truncate text-sm font-medium" title={g.name}>{g.name}</div>
                  <div className="text-xs text-muted">
                    Установлено: {g.installed}
                    {g.categoryId !== null && <> · На GB: {g.itemCount}</>}
                  </div>
                  {g.conflict && <Badge tone="warn">Конфликт</Badge>}
                </button>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

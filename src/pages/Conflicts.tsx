// Конфликты — моды, заменяющие одни и те же ресурсы.
import { useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { CheckCircle2, ChevronDown, ChevronRight, Copy, Info, Keyboard, Layers, RefreshCw, Wrench } from "lucide-react";
import { api } from "../api";
import { useConflicts, useMods } from "../hooks";
import RebindModal from "../components/RebindModal";
import { useGame } from "../store";
import { Badge, Button, Card, Empty, PageHeader, Spinner, Tabs } from "../components/ui";
import { errorText, fileUrl } from "../lib/utils";
import type { Conflict, ConflictKind, InstalledMod } from "../types";
import { characterLabel } from "../lib/characters";
import { distinctLabel } from "../lib/modGroups";

type TabKey = "active" | "hidden";

const KIND_META: Record<ConflictKind, { label: string; icon: typeof Layers }> = {
  hash: { label: "Конфликт по хешам", icon: Layers },
  keyBinding: { label: "Конфликт клавиш", icon: Keyboard },
  duplicate: { label: "Дубликат мода", icon: Copy },
};

function ConflictCard({
  conflict,
  modMap,
  hidden,
  onIgnore,
  onDisable,
  onRebind,
}: {
  conflict: Conflict;
  modMap: Map<string, InstalledMod>;
  hidden: boolean;
  onIgnore: (ignored: boolean) => void;
  onDisable: (modId: string) => void;
  onRebind: (modId: string) => void;
}) {
  const [detailsOpen, setDetailsOpen] = useState(false);
  const kind = KIND_META[conflict.kind] ?? KIND_META.hash;
  const KindIcon = kind.icon;
  const shownDetails = conflict.details.slice(0, 50);
  const rest = conflict.details.length - shownDetails.length;

  return (
    <Card className="p-4">
      <div className="flex items-start gap-3">
        <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-panel-2 text-muted">
          <KindIcon className="size-4" />
        </span>
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-sm font-semibold break-words">{conflict.title}</span>
            <Badge tone={conflict.severity === "error" ? "danger" : "warn"}>
              {conflict.severity === "error" ? "Ошибка" : "Предупреждение"}
            </Badge>
            {conflict.ignored && <Badge>Скрыт</Badge>}
          </div>
          <div className="mt-0.5 text-xs text-muted">{kind.label}</div>
        </div>
        <Button size="sm" onClick={() => onIgnore(!hidden)}>
          {hidden ? "Вернуть" : "Отметить как норм"}
        </Button>
      </div>

      <div className="mt-3 space-y-2">
        {conflict.mods.map((modId, i) => {
          const mod = modMap.get(modId);
          const img = mod ? fileUrl(mod.preview) ?? mod.thumbnailUrl : undefined;
          // files of one mod share its name: the file/folder tells them apart
          const sameName = !!mod && conflict.mods.some((id) => id !== modId && modMap.get(id)?.name === mod.name);
          return (
            <div
              key={modId}
              className="flex items-center gap-3 rounded-lg border border-line bg-panel-2/60 px-3 py-2"
            >
              <span className="w-4 shrink-0 text-xs text-muted">{i + 1}.</span>
              {img ? (
                <img src={img} alt="" loading="lazy" className="size-7 shrink-0 rounded object-cover bg-bg" />
              ) : (
                <div className="grid size-7 shrink-0 place-items-center rounded bg-bg text-[10px] font-bold text-muted">
                  {(mod?.name ?? "?").trim().charAt(0).toUpperCase()}
                </div>
              )}
              <div className="min-w-0 flex-1">
                <div className="truncate text-sm" title={mod?.folder ?? modId}>
                  {mod?.name ?? modId}
                  {sameName && mod && <span className="text-muted"> — {distinctLabel(mod, modMap.values())}</span>}
                </div>
                <div className="truncate text-xs text-muted">
                  {characterLabel(mod?.character) ?? "Без персонажа"}
                  {mod?.author ? ` · ${mod.author}` : ""}
                </div>
              </div>
              {conflict.kind === "keyBinding" && mod && (
                <Button size="sm" variant="secondary" onClick={() => onRebind(modId)}>
                  <Wrench className="size-3.5" /> Перебиндить
                </Button>
              )}
              <Button
                size="sm"
                disabled={!mod?.enabled}
                onClick={() => onDisable(modId)}
              >
                Выключить
              </Button>
            </div>
          );
        })}
      </div>

      {conflict.details.length > 0 && (
        <div className="mt-3">
          <button
            type="button"
            onClick={() => setDetailsOpen((v) => !v)}
            className="flex items-center gap-1 text-xs text-muted hover:text-text cursor-pointer"
          >
            {detailsOpen ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
            Детали ({conflict.details.length})
          </button>
          {detailsOpen && (
            <div className="mt-2 flex flex-wrap gap-1.5">
              {shownDetails.map((d, i) => (
                <code
                  key={`${d}-${i}`}
                  className="max-w-full truncate rounded border border-line bg-bg/70 px-1.5 py-0.5 font-mono text-[11px] text-muted"
                  title={d}
                >
                  {d}
                </code>
              ))}
              {rest > 0 && <span className="text-[11px] text-muted">+{rest}</span>}
            </div>
          )}
        </div>
      )}
    </Card>
  );
}

export default function Conflicts() {
  const game = useGame();
  const qc = useQueryClient();
  const modsQ = useMods(game);
  const conflictsQ = useConflicts(game);
  const [rebind, setRebind] = useState<InstalledMod | null>(null);

  const [tab, setTab] = useState<TabKey>("active");
  const [scanBusy, setScanBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const modMap = useMemo(() => {
    const m = new Map<string, InstalledMod>();
    for (const mod of modsQ.data ?? []) m.set(mod.id, mod);
    return m;
  }, [modsQ.data]);

  const all = conflictsQ.data ?? [];
  const active = useMemo(() => all.filter((c) => !c.ignored), [all]);
  const hidden = useMemo(() => all.filter((c) => c.ignored), [all]);
  const list = tab === "active" ? active : hidden;

  async function rescan() {
    setErr(null);
    setScanBusy(true);
    try {
      const r = await conflictsQ.refetch();
      if (r.isError) setErr(errorText(r.error));
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setScanBusy(false);
    }
  }

  async function setIgnored(conflict: Conflict, ignored: boolean) {
    setErr(null);
    try {
      await api.ignoreConflict(game, conflict.id, ignored);
      await qc.invalidateQueries({ queryKey: ["conflicts", game] });
    } catch (e) {
      setErr(errorText(e));
    }
  }

  async function disableMod(modId: string) {
    setErr(null);
    try {
      await api.setModEnabled(game, modId, false);
      await Promise.all([
        qc.invalidateQueries({ queryKey: ["mods", game] }),
        qc.invalidateQueries({ queryKey: ["conflicts", game] }),
      ]);
    } catch (e) {
      setErr(errorText(e));
    }
  }

  return (
    <div>
      <PageHeader
        title="Конфликты"
        subtitle={`${active.length} конфликтов между включёнными модами`}
        actions={
          <Button loading={scanBusy} onClick={() => void rescan()}>
            <RefreshCw className="size-4" /> Пересканировать
          </Button>
        }
      />

      <div className="mb-4 flex flex-wrap items-center gap-3">
        <Tabs<TabKey>
          value={tab}
          onChange={setTab}
          items={[
            { value: "active", label: "Активные", count: active.length },
            { value: "hidden", label: "Скрытые", count: hidden.length },
          ]}
        />
      </div>

      <div className="mb-4 flex items-start gap-2 rounded-lg border border-line bg-panel p-3 text-sm text-muted">
        <Info className="mt-0.5 size-4 shrink-0 text-accent-2" />
        <span>
          Конфликт по хешам значит, что два мода заменяют одну и ту же модель/текстуру — в игре применится только
          один. Конфликт клавиш — одна кнопка переключает сразу несколько модов.
        </span>
      </div>

      {err && (
        <div className="mb-4 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>
      )}

      {conflictsQ.isLoading ? (
        <div className="flex justify-center py-20"><Spinner /></div>
      ) : conflictsQ.isError ? (
        <div className="rounded-lg border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
          {errorText(conflictsQ.error)}
        </div>
      ) : list.length === 0 ? (
        <Empty
          icon={<CheckCircle2 />}
          title={tab === "active" ? "Конфликтов не найдено" : "Скрытых конфликтов нет"}
          hint={tab === "active" ? "Моды не пересекаются — всё в порядке." : undefined}
        />
      ) : (
        <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
          {list.map((c) => (
            <ConflictCard
              key={c.id}
              conflict={c}
              modMap={modMap}
              hidden={tab === "hidden"}
              onIgnore={(ignored) => void setIgnored(c, ignored)}
              onDisable={(modId) => void disableMod(modId)}
              onRebind={(modId) => setRebind(modMap.get(modId) ?? null)}
            />
          ))}
        </div>
      )}
      <RebindModal
        game={game}
        mod={rebind}
        siblings={rebind ? (modsQ.data ?? []) : []}
        onClose={() => setRebind(null)}
      />
    </div>
  );
}

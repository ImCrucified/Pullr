// Страница персонажа: установленные моды, конфликты, популярное на GameBanana.
import { useEffect, useMemo, useRef, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { AlertTriangle, ArrowLeft, ExternalLink } from "lucide-react";
import ModCard from "../components/ModCard";
import { api } from "../api";
import { useConflicts, useMods } from "../hooks";
import { useGame } from "../store";
import { Badge, Button, Card, CharAvatar, Empty, Spinner } from "../components/ui";
import GbModCard from "../components/GbModCard";
import RebindModal from "../components/RebindModal";
import ModVariantsModal from "../components/ModVariantsModal";
import { groupCardMod, groupMods, keysTarget, useGroupToggle, type ModGroup } from "../lib/modGroups";
import { canOpenAuthor, useOpenAuthor } from "../lib/authors";
import { errorText } from "../lib/utils";
import { OTHER_LABEL, useAllCharacters, type CharEntry } from "../lib/characters";
import type { InstalledMod } from "../types";

export default function CharacterDetail() {
  const { key: rawKey } = useParams();
  const key = decodeURIComponent(rawKey ?? "");
  const game = useGame();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const all = useAllCharacters(game);
  const modsQ = useMods(game);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [rebind, setRebind] = useState<InstalledMod | null>(null);
  const [variantsKey, setVariantsKey] = useState<string | null>(null);
  const [groupBusy, setGroupBusy] = useState<string | null>(null);
  const toggleGroup = useGroupToggle(game);
  const openAuthor = useOpenAuthor((e) => setErr(errorText(e)));

  const mods = useMemo(() => modsQ.data ?? [], [modsQ.data]);
  const isOther = key === "other";
  const entry = isOther
    ? { key, name: OTHER_LABEL, categoryId: null, iconUrl: null, hiRes: false, itemCount: 0, installed: 0, enabled: 0 }
    : all.byKey.get(key) ?? null;

  const myMods = useMemo(
    () => mods.filter((m) => (isOther ? !all.byModId.has(m.id) : all.byModId.get(m.id) === key)),
    [mods, all.byModId, key, isOther],
  );
  const myIds = useMemo(() => new Set(myMods.map((m) => m.id)), [myMods]);
  const myGroups = useMemo(() => groupMods(myMods), [myMods]);
  const variantsGroup = variantsKey ? myGroups.find((g) => g.key === variantsKey) ?? null : null;

  const conflictsQ = useConflicts(game);
  const conflicts = (conflictsQ.data ?? []).filter((c) => !c.ignored && c.mods.some((id) => myIds.has(id)));
  const conflictedIds = new Set(conflicts.flatMap((c) => c.mods));
  const modById = useMemo(() => new Map(mods.map((m) => [m.id, m])), [mods]);

  const popular = useQuery({
    queryKey: ["gb-list", game, "popular", entry?.categoryId ?? 0, "", "char-detail"],
    queryFn: () => api.gbListMods(game, 1, "popular", entry!.categoryId, null),
    enabled: !!entry?.categoryId,
    staleTime: 300_000,
  });

  // number of columns of the auto-fill grid, so the popular section always ends on a full row
  const popRef = useRef<HTMLDivElement>(null);
  const [cols, setCols] = useState(6);
  const popReady = !!popular.data;
  useEffect(() => {
    const el = popRef.current;
    if (!el) return;
    const calc = () => {
      const n = getComputedStyle(el).gridTemplateColumns.split(" ").filter(Boolean).length;
      if (n > 0) setCols(n);
    };
    calc();
    const ro = new ResizeObserver(calc);
    ro.observe(el);
    return () => ro.disconnect();
  }, [popReady]);

  async function toggle(m: InstalledMod, enabled: boolean) {
    setErr(null);
    setBusyId(m.id);
    try {
      await api.setModEnabled(game, m.id, enabled);
      await Promise.all([
        qc.invalidateQueries({ queryKey: ["mods", game] }),
        qc.invalidateQueries({ queryKey: ["conflicts", game] }),
        qc.invalidateQueries({ queryKey: ["games"] }),
      ]);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusyId(null);
    }
  }

  async function toggleWhole(g: ModGroup, enabled: boolean) {
    setErr(null);
    setGroupBusy(g.key);
    try {
      await toggleGroup(g, enabled);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setGroupBusy(null);
    }
  }

  const back = (
    <Button variant="ghost" onClick={() => navigate("/characters")}>
      <ArrowLeft className="size-4" /> Персонажи
    </Button>
  );

  if (modsQ.isLoading || all.isLoading) return <div><div className="mb-3">{back}</div><div className="flex justify-center py-20"><Spinner /></div></div>;
  if (!entry) return <div><div className="mb-3">{back}</div><Empty title="Персонаж не найден" /></div>;

  const enabledCount = myGroups.filter((g) => g.enabled.length > 0).length;

  return (
    <div>
      <div className="mb-3">{back}</div>

      <div className="overflow-hidden rounded-2xl border border-line bg-panel">
        <div className="flex flex-wrap items-center gap-6 p-6">
          <div className="rounded-full ring-2 ring-accent/60 ring-offset-4 ring-offset-panel">
            <CharAvatar name={entry.name} src={entry.iconUrl} hiRes={entry.hiRes} size={112} className="!rounded-full" />
          </div>
          <div className="min-w-0 flex-1">
            <h1 className="font-display text-3xl font-semibold leading-tight break-words">{entry.name}</h1>
            <div className="mt-3 flex flex-wrap items-center gap-2">
              <span className="rounded-full border border-line bg-bg/60 px-3 py-1 text-xs font-medium">Установлено <b className="ml-1 text-accent-2">{myGroups.length}</b></span>
              <span className="rounded-full border border-line bg-bg/60 px-3 py-1 text-xs font-medium">Включено <b className="ml-1 text-accent-2">{enabledCount}</b></span>
              {entry.categoryId !== null && entry.itemCount > 0 && (
                <span className="rounded-full border border-line bg-bg/60 px-3 py-1 text-xs font-medium text-muted">{entry.itemCount} на GB</span>
              )}
            </div>
            {enabledCount >= 2 && (
              <div className="mt-3 inline-flex items-center gap-2 rounded-lg border border-warn/40 bg-warn/10 px-2.5 py-1.5 text-xs text-warn">
                <AlertTriangle className="size-3.5" /> Включено несколько модов на одного персонажа
              </div>
            )}
          </div>
          {entry.categoryId !== null && (
            <Button variant="primary" onClick={() => navigate(`/store?category=${entry.categoryId}`)}>
              <ExternalLink className="size-4" /> Найти на GameBanana
            </Button>
          )}
        </div>
      </div>

      {err && <div className="mt-4 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>}

      <h2 className="mt-6 mb-3 font-display text-base font-semibold">Установленные моды</h2>
      {myMods.length === 0 ? (
        <Empty title="Модов не установлено" hint="Найдите моды для этого персонажа на GameBanana." />
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-4">
          {myGroups.map((g) => {
            const m = g.primary;
            return (
              <ModCard
                key={g.key}
                mod={groupCardMod(g)}
                charName={isOther ? null : entry.name}
                charIcon={entry.iconUrl}
                charHiRes={entry.hiRes}
                conflicted={g.mods.some((x) => conflictedIds.has(x.id))}
                busy={groupBusy === g.key}
                variants={{ total: g.mods.length, active: g.enabled.length, onOpen: () => setVariantsKey(g.key) }}
                onOpen={m.gbId !== null ? () => navigate(`/store/${m.gbId}`) : undefined}
                onToggle={(v) => void toggleWhole(g, v)}
                onOpenFolder={() => void api.openModFolder(game, m.id).catch((e) => setErr(errorText(e)))}
                onKeys={() => setRebind(keysTarget(g))}
                onAuthor={canOpenAuthor(m) ? () => void openAuthor(m) : undefined}
              />
            );
          })}
        </div>
      )}

      <h2 className="mt-8 mb-3 font-display text-base font-semibold">Конфликты</h2>
      {conflictsQ.isLoading ? (
        <Spinner />
      ) : conflicts.length === 0 ? (
        <div className="text-sm text-muted">Конфликтов нет.</div>
      ) : (
        <div className="space-y-3">
          {conflicts.map((c) => (
            <Card key={c.id} className="p-4">
              <div className="flex items-center gap-2">
                <Badge tone={c.severity === "error" ? "danger" : "warn"}>{c.kind === "keyBinding" ? "Клавиши" : c.kind === "hash" ? "Хеш" : "Дубликат"}</Badge>
                <div className="text-sm font-medium break-words">{c.title}</div>
              </div>
              {c.details.length > 0 && (
                <ul className="mt-2 list-disc pl-5 text-xs text-muted">
                  {c.details.slice(0, 5).map((d, i) => <li key={i} className="break-words">{d}</li>)}
                </ul>
              )}
              <div className="mt-3 space-y-2">
                {c.mods.map((id) => {
                  const m = modById.get(id);
                  if (!m) return null;
                  return (
                    <div key={id} className="flex flex-wrap items-center gap-2 rounded-lg border border-line bg-panel-2/60 p-2">
                      <span className="min-w-0 flex-1 truncate text-sm" title={m.name}>{m.name}</span>
                      {m.enabled && (
                        <Button size="sm" loading={busyId === id} onClick={() => void toggle(m, false)}>Выключить</Button>
                      )}
                      {c.kind === "keyBinding" && (
                        <Button size="sm" onClick={() => setRebind(m)}>Перебиндить</Button>
                      )}
                    </div>
                  );
                })}
              </div>
            </Card>
          ))}
        </div>
      )}

      {entry.categoryId !== null && (popular.isLoading || (popular.data?.records.length ?? 0) > 0) && (
        <>
          <div className="mb-3 mt-10 flex items-baseline gap-2"><h2 className="font-display text-base font-semibold">Популярное на GameBanana</h2><span className="text-xs text-muted">по числу скачиваний за всё время</span></div>
          {popular.isLoading ? (
            <Spinner />
          ) : (
            <div ref={popRef} className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-4">
              {popular.data!.records.slice(0, cols * (cols >= 6 ? 1 : 2)).map((m) => (
                <GbModCard key={m.id} mod={m} installed={mods.some((x) => x.gbId === m.id)} char={isOther ? null : (entry as CharEntry)} onOpen={() => navigate(`/store/${m.id}`)} />
              ))}
            </div>
          )}
        </>
      )}

      <ModVariantsModal
        group={variantsGroup}
        onClose={() => setVariantsKey(null)}
        conflictedIds={conflictedIds}
        busyId={busyId}
        onToggle={(m, v) => void toggle(m, v)}
        onKeys={(m) => setRebind(m)}
        onOpenFolder={(m) => void api.openModFolder(game, m.id).catch((e) => setErr(errorText(e)))}
      />
      <RebindModal game={game} mod={rebind} siblings={myMods} onClose={() => setRebind(null)} />
    </div>
  );
}

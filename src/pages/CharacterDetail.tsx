// Страница персонажа: установленные моды, конфликты, популярное на GameBanana.
import { useEffect, useMemo, useRef, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { AlertTriangle, ArrowLeft, ExternalLink, ImageOff } from "lucide-react";
import { api } from "../api";
import { useConflicts, useMods } from "../hooks";
import { useGame } from "../store";
import { Badge, Button, Card, CharAvatar, Empty, Spinner, Switch } from "../components/ui";
import NsfwImage from "../components/NsfwImage";
import { AutoImage } from "../components/RemoteImage";
import RebindModal from "../components/RebindModal";
import { cn, errorText, fileUrl, formatNumber } from "../lib/utils";
import { OTHER_LABEL, useAllCharacters } from "../lib/characters";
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

  const conflictsQ = useConflicts(game);
  const conflicts = (conflictsQ.data ?? []).filter((c) => !c.ignored && c.mods.some((id) => myIds.has(id)));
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

  const back = (
    <Button variant="ghost" onClick={() => navigate("/characters")}>
      <ArrowLeft className="size-4" /> Персонажи
    </Button>
  );

  if (modsQ.isLoading || all.isLoading) return <div><div className="mb-3">{back}</div><div className="flex justify-center py-20"><Spinner /></div></div>;
  if (!entry) return <div><div className="mb-3">{back}</div><Empty title="Персонаж не найден" /></div>;

  const enabledCount = myMods.filter((m) => m.enabled).length;

  return (
    <div>
      <div className="mb-3">{back}</div>

      <div className="flex flex-wrap items-center gap-5 rounded-2xl border border-line bg-panel p-5">
        <CharAvatar name={entry.name} src={entry.iconUrl} hiRes={entry.hiRes} size={128} />
        <div className="min-w-0 flex-1">
          <h1 className="font-display text-[28px] font-semibold leading-tight break-words">{entry.name}</h1>
          <div className="mt-1 text-sm text-muted">Установлено {myMods.length} · включено {enabledCount}</div>
          {enabledCount >= 2 && (
            <div className="mt-2 inline-flex items-center gap-2 rounded-lg border border-warn/40 bg-warn/10 px-2.5 py-1.5 text-xs text-warn">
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

      {err && <div className="mt-4 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>}

      <h2 className="mt-6 mb-3 font-display text-lg font-semibold">Установленные моды</h2>
      {myMods.length === 0 ? (
        <Empty title="Модов не установлено" hint="Найдите моды для этого персонажа на GameBanana." />
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-4">
          {myMods.map((m) => {
            const img = fileUrl(m.preview) ?? m.thumbnailUrl ?? undefined;
            return (
              <Card key={m.id} className="flex flex-col">
                <div className="relative aspect-[16/10] bg-panel-2">
                  {img ? (
                    <AutoImage src={img} className="absolute inset-0" imgClassName={cn(!m.enabled && "opacity-60 grayscale")} />
                  ) : (
                    <div className="absolute inset-0 grid place-items-center text-muted"><ImageOff className="size-8" /></div>
                  )}
                </div>
                <div className="flex items-center gap-2 p-3">
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-sm font-semibold" title={m.name}>{m.name}</div>
                    <div className="truncate text-xs text-muted">{m.author ? `by ${m.author}` : "Автор неизвестен"}</div>
                  </div>
                  <Switch checked={m.enabled} disabled={busyId === m.id} onChange={(v) => void toggle(m, v)} />
                </div>
              </Card>
            );
          })}
        </div>
      )}

      <h2 className="mt-8 mb-3 font-display text-lg font-semibold">Конфликты</h2>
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
          <h2 className="mt-8 mb-3 font-display text-lg font-semibold">Популярное на GameBanana</h2>
          {popular.isLoading ? (
            <Spinner />
          ) : (
            <div ref={popRef} className="grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-4">
              {popular.data!.records.slice(0, cols * (cols >= 6 ? 1 : 2)).map((m) => (
                <Card key={m.id} onClick={() => navigate(`/store/${m.id}`)} className="flex flex-col">
                  <div className="relative aspect-[16/10] bg-panel-2">
                    {m.thumbnail ? (
                      <NsfwImage src={m.thumbnail} nsfw={m.nsfw} revealKey={m.id} alt={m.name} className="absolute inset-0" />
                    ) : (
                      <div className="absolute inset-0 grid place-items-center text-muted"><ImageOff className="size-8" /></div>
                    )}
                  </div>
                  <div className="p-3 min-w-0">
                    <div className="truncate text-sm font-semibold" title={m.name}>{m.name}</div>
                    <div className="truncate text-xs text-muted">
                      {m.author ? `by ${m.author}` : "Автор неизвестен"}
                      {m.downloads ? ` · ${formatNumber(m.downloads)} загрузок` : ""}
                    </div>
                  </div>
                </Card>
              ))}
            </div>
          )}
        </>
      )}

      <RebindModal game={game} mod={rebind} siblings={myMods} onClose={() => setRebind(null)} />
    </div>
  );
}

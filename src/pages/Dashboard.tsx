import { useMemo, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { AlertTriangle, ArrowRight, CheckCircle2, Download, FolderOpen, Layers, RefreshCw, Sparkles, TrendingUp } from "lucide-react";
import { api } from "../api";
import { useConflicts, useDownloads, useGames, useMods } from "../hooks";
import { useGame } from "../store";
import { Button, Card, CharAvatar, Spinner } from "../components/ui";
import GameIcon from "../components/GameIcon";
import { useAllCharacters, type CharEntry } from "../lib/characters";
import GbModCard from "../components/GbModCard";
import { cn, errorText, GAME_META } from "../lib/utils";
import type { GameId, GbModSummary, GbSort } from "../types";

function Stat({ label, value, icon, tone, onClick, link }: { label: string; value: number; icon: ReactNode; tone?: "danger" | "warn"; onClick?: () => void; link?: boolean }) {
  const hot = (tone === "danger" || tone === "warn") && value > 0;
  return (
    <Card onClick={onClick} className="group p-4">
      <div className="flex items-center gap-3">
        <span
          className={cn(
            "grid size-9 shrink-0 place-items-center rounded-lg bg-panel-2 text-muted [&>svg]:size-4.5",
            tone === "danger" && hot && "bg-danger/15 text-danger",
            tone === "warn" && hot && "bg-warn/15 text-warn",
          )}
        >
          {icon}
        </span>
        <div className="min-w-0 flex-1">
          <div className="truncate text-xs text-muted">{label}</div>
          <div className={cn("text-xl font-semibold leading-tight tabular-nums", tone === "danger" && hot && "text-danger", tone === "warn" && hot && "text-warn")}>
            {value}
          </div>
        </div>
        {link && <ArrowRight className="size-4 shrink-0 text-muted transition-transform group-hover:translate-x-0.5 group-hover:text-accent" />}
      </div>
    </Card>
  );
}

function GbRow({ game, sort, title, icon }: { game: GameId; sort: GbSort; title: string; icon: ReactNode }) {
  const navigate = useNavigate();
  const q = useQuery({
    queryKey: ["gb-list", game, sort, null, ""],
    queryFn: () => api.gbListMods(game, 1, sort, null, null),
    staleTime: 300_000,
  });
  const records: GbModSummary[] = (q.data?.records ?? []).slice(0, 8);
  const characters = useAllCharacters(game);
  const installed = useMods(game).data;
  const installedIds = useMemo(
    () => new Set((installed ?? []).map((m) => m.gbId).filter((x): x is number => x != null)),
    [installed],
  );
  const charByCategory = useMemo(() => {
    const m = new Map<number, CharEntry>();
    for (const c of characters.list) if (c.categoryId !== null) m.set(c.categoryId, c);
    return m;
  }, [characters.list]);

  return (
    <section className="mt-12">
      <div className="mb-4 flex items-center justify-between">
        <h2 className="flex items-center gap-2 text-base font-semibold [&>svg]:size-4 [&>svg]:text-muted">
          {icon}
          {title}
        </h2>
        <Button variant="ghost" size="sm" onClick={() => navigate("/store")}>
          Весь каталог <ArrowRight className="size-3.5" />
        </Button>
      </div>
      {q.isLoading ? (
        <div className="grid place-items-center py-10"><Spinner /></div>
      ) : q.error ? (
        <div className="rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{errorText(q.error)}</div>
      ) : (
        <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
          {records.map((mod) => (
            <GbModCard
              key={mod.id}
              mod={mod}
              installed={installedIds.has(mod.id)}
              char={mod.categoryId !== null ? charByCategory.get(mod.categoryId) ?? null : null}
              onOpen={() => navigate(`/store/${mod.id}`)}
            />
          ))}
        </div>
      )}
    </section>
  );
}

export default function Dashboard() {
  const game = useGame();
  const navigate = useNavigate();
  const info = (useGames().data ?? []).find((g) => g.id === game);
  const mods = useMods(game).data ?? [];
  const conflicts = (useConflicts(game).data ?? []).filter((c) => !c.ignored);
  const downloads = (useDownloads().data ?? []).filter((d) => d.status !== "done" && d.status !== "error");
  const meta = GAME_META[game];
  const all = useAllCharacters(game);
  // Featured characters: those with installed mods first, then the most popular on GameBanana.
  const featured = useMemo(
    () =>
      all.list
        .filter((c) => c.iconUrl)
        .sort((a, b) => b.installed - a.installed || b.itemCount - a.itemCount)
        .slice(0, 8),
    [all.list],
  );
  const enabled = mods.filter((m) => m.enabled).length;

  return (
    <div>
      <div className="rounded-2xl border border-line bg-panel p-6">
        <div className="flex flex-wrap items-center gap-x-6 gap-y-5">
          <div className="flex min-w-0 items-center gap-4">
            <GameIcon game={game} size={64} className="ring-1 ring-white/10" />
            <div className="min-w-0">
              <h1 className="text-2xl font-semibold leading-tight">{info?.name ?? meta.label}</h1>
              <p className="mt-1 text-sm text-muted">
                {info?.modsDir
                  ? `${mods.length} ${mods.length === 1 ? "мод" : "модов"} установлено, включено ${enabled}`
                  : "Моды этой игры пока недоступны"}
              </p>
            </div>
          </div>
          {info && !info.modsDir ? (
            <div className="ml-auto flex items-center gap-3">
              <span className="max-w-64 text-sm text-muted">
                {info.xxmiFound
                  ? `Включите ${info.importer} в XXMI Launcher или укажите папку вручную.`
                  : "XXMI Launcher не найден — укажите папку Mods вручную."}
              </span>
              <Button variant="primary" onClick={() => navigate("/settings")}>
                <FolderOpen className="size-4" /> Укажите папку модов
              </Button>
            </div>
          ) : (
            featured.length > 0 && (
              <div className="ml-auto flex flex-wrap items-center gap-2">
                {featured.map((c) => (
                  <button
                    key={c.key}
                    type="button"
                    title={c.name}
                    aria-label={c.name}
                    onClick={() => navigate(`/characters/${encodeURIComponent(c.key)}`)}
                    className="cursor-pointer rounded-xl transition-transform duration-200 hover:scale-105"
                  >
                    <CharAvatar name={c.name} src={c.iconUrl} hiRes={c.hiRes} size={52} />
                  </button>
                ))}
              </div>
            )
          )}
        </div>
      </div>

      <div className="mt-5 grid grid-cols-2 gap-4 md:grid-cols-5">
        <Stat label="Установлено" value={mods.length} icon={<Layers />} onClick={() => navigate("/library")} />
        <Stat label="Включено" value={mods.filter((m) => m.enabled).length} icon={<CheckCircle2 />} onClick={() => navigate("/library")} />
        <Stat label="Конфликты" value={conflicts.length} icon={<AlertTriangle />} tone="danger" link onClick={() => navigate("/conflicts")} />
        <Stat label="Обновления" value={mods.filter((m) => m.hasUpdate).length} icon={<RefreshCw />} tone="warn" link onClick={() => navigate("/library")} />
        <Stat label="В загрузке" value={downloads.length} icon={<Download />} onClick={() => navigate("/downloads")} />
      </div>

      <GbRow game={game} sort="new" title="Новое на GameBanana" icon={<Sparkles />} />
      <GbRow game={game} sort="popular" title="Популярное по скачиваниям" icon={<TrendingUp />} />
    </div>
  );
}

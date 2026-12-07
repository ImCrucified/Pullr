import type { ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { AlertTriangle, ArrowRight, CheckCircle2, Download, FolderOpen, ImageOff, Layers, RefreshCw, Sparkles, TrendingUp } from "lucide-react";
import { api } from "../api";
import { useConflicts, useDownloads, useGames, useMods } from "../hooks";
import { useGame } from "../store";
import { Badge, Button, Card, Spinner } from "../components/ui";
import NsfwImage from "../components/NsfwImage";
import { cn, errorText, formatNumber, GAME_META, timeAgo } from "../lib/utils";
import type { GameId, GbModSummary, GbSort } from "../types";

function Stat({ label, value, icon, tone, onClick }: { label: string; value: number; icon: ReactNode; tone?: "danger" | "warn"; onClick?: () => void }) {
  return (
    <Card onClick={onClick} className="p-4">
      <div className="flex items-center justify-between text-xs text-muted">
        {label}
        <span className={cn("grid size-7 place-items-center rounded-md bg-panel-2 [&>svg]:size-4", tone === "danger" && value > 0 && "bg-danger/15 text-danger", tone === "warn" && value > 0 && "bg-warn/15 text-warn")}>
          {icon}
        </span>
      </div>
      <div className={cn("mt-2 text-2xl font-bold tabular-nums", tone === "danger" && value > 0 && "text-danger", tone === "warn" && value > 0 && "text-warn")}>
        {value}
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

  return (
    <section className="mt-8">
      <div className="mb-3 flex items-center justify-between">
        <h2 className="flex items-center gap-2 text-lg font-semibold [&>svg]:size-5 [&>svg]:text-accent-2">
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
            <Card key={mod.id} onClick={() => navigate(`/store/${mod.id}`)} className="flex flex-col">
              <div className="relative aspect-[16/10] bg-panel-2">
                {mod.thumbnail ? (
                  <NsfwImage src={mod.thumbnail} nsfw={mod.nsfw} revealKey={mod.id} alt={mod.name} className="absolute inset-0" />
                ) : (
                  <div className="absolute inset-0 grid place-items-center text-muted"><ImageOff className="size-7" /></div>
                )}
                {mod.nsfw && <Badge overlay tone="danger" className="absolute top-2 right-2 z-10">18+</Badge>}
              </div>
              <div className="min-w-0 p-3">
                <div className="truncate text-sm font-semibold" title={mod.name}>{mod.name}</div>
                <div className="truncate text-xs text-muted">{mod.author ? `by ${mod.author}` : "Автор неизвестен"}</div>
                <div className="mt-2 flex items-center justify-between gap-2 text-[11px] text-muted">
                  <span className="truncate">{mod.categoryName ?? ""}</span>
                  <span className="shrink-0">{sort === "popular" ? `♥ ${formatNumber(mod.likes)}` : timeAgo(mod.dateModified)}</span>
                </div>
              </div>
            </Card>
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

  return (
    <div>
      <div className={cn("relative overflow-hidden rounded-2xl border border-line bg-gradient-to-br p-7", meta.gradient)}>
        <div className="pointer-events-none absolute -right-4 -bottom-8 select-none text-[160px] font-black leading-none text-white/5">
          {info?.shortName ?? game.toUpperCase()}
        </div>
        <div className="flex items-center gap-2">
          <Badge tone="accent">{info?.importer ?? "XXMI"}</Badge>
          {info?.modsDir ? <Badge tone="ok">Папка модов найдена</Badge> : <Badge tone="warn">Папка модов не найдена</Badge>}
        </div>
        <h1 className="mt-10 text-3xl font-bold">{info?.name ?? meta.label}</h1>
        <div className="mt-1 truncate font-mono text-xs text-muted" title={info?.modsDir ?? ""}>
          {info?.modsDir ? `Папка модов: ${info.modsDir}` : "Укажите папку модов в настройках"}
        </div>
      </div>

      {info && !info.modsDir && (
        <Card className="mt-4 flex items-center justify-between gap-4 border-warn/40 p-4">
          <div className="text-sm">
            <div className="font-medium text-warn">Папка модов не найдена</div>
            <div className="text-muted">
              {info.xxmiFound
                ? `Включите ${info.importer} в XXMI Launcher или укажите папку вручную.`
                : "XXMI Launcher не найден. Установите его или укажите папку Mods вручную."}
            </div>
          </div>
          <Button onClick={() => navigate("/settings")}><FolderOpen className="size-4" /> Открыть настройки</Button>
        </Card>
      )}

      <div className="mt-4 grid grid-cols-2 gap-4 md:grid-cols-5">
        <Stat label="Установлено" value={mods.length} icon={<Layers />} onClick={() => navigate("/library")} />
        <Stat label="Включено" value={mods.filter((m) => m.enabled).length} icon={<CheckCircle2 />} onClick={() => navigate("/library")} />
        <Stat label="Конфликты" value={conflicts.length} icon={<AlertTriangle />} tone="danger" onClick={() => navigate("/conflicts")} />
        <Stat label="Обновления" value={mods.filter((m) => m.hasUpdate).length} icon={<RefreshCw />} tone="warn" onClick={() => navigate("/library")} />
        <Stat label="В загрузке" value={downloads.length} icon={<Download />} onClick={() => navigate("/downloads")} />
      </div>

      <GbRow game={game} sort="new" title="Новое на GameBanana" icon={<Sparkles />} />
      <GbRow game={game} sort="popular" title="Популярное" icon={<TrendingUp />} />
    </div>
  );
}

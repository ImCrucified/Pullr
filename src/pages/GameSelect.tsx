// Выбор игры — полноэкранный стартовый экран без сайдбара.
import { useState, type CSSProperties } from "react";
import { useNavigate } from "react-router-dom";
import { ChevronRight, FolderOpen } from "lucide-react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { useGames } from "../hooks";
import { useApp } from "../store";
import { Button, Modal, PullrLogo, Spinner } from "../components/ui";
import GameIcon from "../components/GameIcon";
import { cn, errorText } from "../lib/utils";
import { GAME_THEME } from "../lib/theme";
import type { GameId, GameInfo } from "../types";
import { APP_VERSION } from "../lib/version";

type StatusTone = "ok" | "warn" | "danger";

function gameStatus(game: GameInfo): { tone: StatusTone; text: string } {
  if (game.modsDir) return { tone: "ok", text: "Готово к работе" };
  if (game.xxmiFound && !game.importerEnabled) return { tone: "warn", text: `Включите ${game.importer} в XXMI Launcher` };
  if (!game.xxmiFound) return { tone: "danger", text: "XXMI Launcher не найден" };
  return { tone: "warn", text: "Папка модов не найдена" };
}

function modsWord(n: number) {
  const m10 = n % 10, m100 = n % 100;
  if (m10 === 1 && m100 !== 11) return "мод";
  if (m10 >= 2 && m10 <= 4 && (m100 < 12 || m100 > 14)) return "мода";
  return "модов";
}

function GameTile({ game, onPick }: { game: GameInfo; onPick: () => void }) {
  const t = GAME_THEME[game.id];
  const status = gameStatus(game);
  return (
    <button
      type="button"
      onClick={onPick}
      style={{ "--g": t.accent } as CSSProperties}
      className={cn(
        "group relative flex h-[clamp(320px,50vh,400px)] flex-col overflow-hidden rounded-2xl border border-line p-6 text-left cursor-pointer",
        "bg-[color-mix(in_oklab,var(--g)_5%,var(--color-panel))]",
        "transition-[border-color,background-color] duration-200 hover:border-[var(--g)] focus-visible:border-[var(--g)]",
      )}
    >
      <span aria-hidden className="pointer-events-none absolute inset-0 bg-[linear-gradient(160deg,color-mix(in_oklab,var(--g)_14%,transparent)_0%,transparent_60%)]" />

      <div className="relative flex items-start justify-between gap-3">
        <GameIcon game={game.id} size={72} className="shadow-xl shadow-black/50 ring-1 ring-white/15" />
        <span className="rounded-md bg-bg/60 px-2 py-1 text-[11px] text-muted">{game.importer}</span>
      </div>

      <div className="relative mt-auto">
        <div className="text-[clamp(26px,2.4vw,34px)] font-semibold leading-none break-words text-[var(--g)]">{game.shortName}</div>
        <div className="mt-2 text-sm text-text/85">{game.name}</div>

        <div className="mt-5 font-display text-3xl font-semibold tabular-nums">
          {game.modCount}
          <span className="ml-2 font-sans text-sm font-normal text-muted">
            {modsWord(game.modCount)}, включено {game.enabledCount}
          </span>
        </div>
        <div className="mt-4 flex items-center gap-2">
          <span
            title={status.text}
            className={cn(
              "inline-flex min-w-0 items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs backdrop-blur-sm",
              status.tone === "ok" && "border-ok/30 bg-ok/10 text-ok",
              status.tone === "warn" && "border-warn/30 bg-warn/10 text-warn",
              status.tone === "danger" && "border-danger/30 bg-danger/10 text-danger",
            )}
          >
            <span className="size-1.5 shrink-0 rounded-full bg-current" />
            <span className="truncate">{status.text}</span>
          </span>
          <ChevronRight className="ml-auto size-5 shrink-0 text-muted transition-transform group-hover:translate-x-1 group-hover:text-[var(--g)]" />
        </div>
      </div>
    </button>
  );
}

export default function GameSelect() {
  const gamesQ = useGames();
  const settings = useQuery({ queryKey: ["settings"], queryFn: api.getSettings }).data;
  const allGames = gamesQ.data ?? [];
  const vis = settings?.visibleGames;
  const filtered = vis && vis.length ? allGames.filter((g) => vis.includes(g.id)) : allGames;
  const games = filtered.length ? filtered : allGames;
  const setGame = useApp((s) => s.setGame);
  const navigate = useNavigate();
  const [manualOpen, setManualOpen] = useState(false);

  function pick(id: GameId) {
    setGame(id);
    navigate("/dashboard");
  }

  function pickManual(id: GameId) {
    setGame(id);
    setManualOpen(false);
    navigate("/settings");
  }

  return (
    <div className="flex min-h-screen flex-col justify-center px-10 py-10">
      <div className="mx-auto w-full min-w-0 max-w-[1400px]">
        <div className="mb-8 flex items-end justify-between gap-6">
          <div>
            <div className="flex items-center gap-3">
              <PullrLogo size={40} />
              <span className="font-display text-xl font-semibold">Pullr</span>
              <span className="text-xs text-muted/70">v{APP_VERSION}</span>
            </div>
            <h1 className="mt-6 font-display text-4xl font-bold leading-[1.05]">Какую игру модим?</h1>
            <p className="mt-2 max-w-xl text-sm text-muted">
              Моды ставятся в папки XXMI Launcher. Игру можно сменить в любой момент сверху окна.
            </p>
          </div>
          <Button variant="ghost" onClick={() => setManualOpen(true)}>
            <FolderOpen className="size-4" /> Указать папку модов вручную
          </Button>
        </div>

        {gamesQ.isLoading ? (
          <div className="flex justify-center py-16"><Spinner className="size-6" /></div>
        ) : gamesQ.isError ? (
          <div className="rounded-xl border border-danger/40 bg-danger/10 p-4 text-sm text-danger">{errorText(gamesQ.error)}</div>
        ) : (
          <div className="grid grid-cols-[repeat(auto-fit,minmax(260px,1fr))] gap-5">
            {games.map((game) => (
              <GameTile key={game.id} game={game} onPick={() => pick(game.id)} />
            ))}
          </div>
        )}
      </div>

      <Modal
        open={manualOpen}
        onClose={() => setManualOpen(false)}
        title="Для какой игры указать папку?"
        footer={<Button variant="ghost" onClick={() => setManualOpen(false)}>Отмена</Button>}
      >
        {games.length === 0 ? (
          <div className="flex justify-center py-6"><Spinner /></div>
        ) : (
          <div className="space-y-2">
            {games.map((game) => (
              <button
                key={game.id}
                type="button"
                onClick={() => pickManual(game.id)}
                className="flex w-full items-center gap-3 rounded-lg border border-line bg-panel-2/60 px-3 py-2.5 text-left transition-colors hover:border-accent cursor-pointer"
              >
                <span className="size-2.5 shrink-0 rounded-full" style={{ background: GAME_THEME[game.id].accent }} />
                <div className="min-w-0 flex-1">
                  <div className="text-sm font-medium">{game.name}</div>
                  <div className="truncate text-[11px] text-muted" title={game.modsDir ?? undefined}>
                    {game.modsDir ?? "папка не найдена"}
                  </div>
                </div>
                <ChevronRight className="size-4 shrink-0 text-muted" />
              </button>
            ))}
          </div>
        )}
      </Modal>
    </div>
  );
}

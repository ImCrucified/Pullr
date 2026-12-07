// Выбор игры — полноэкранный стартовый экран без сайдбара.
import { useState, type CSSProperties } from "react";
import { useNavigate } from "react-router-dom";
import { ChevronRight, FolderOpen } from "lucide-react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { useGames } from "../hooks";
import { useApp } from "../store";
import { Button, Modal, Spinner } from "../components/ui";
import GameIcon from "../components/GameIcon";
import { cn, errorText } from "../lib/utils";
import { GAME_THEME } from "../lib/theme";
import type { GameId, GameInfo } from "../types";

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
        "chamfer-lg group relative flex h-72 flex-col overflow-hidden p-6 text-left cursor-pointer",
        "bg-[color-mix(in_oklab,var(--g)_9%,var(--color-panel))] transition-colors",
        "hover:bg-[color-mix(in_oklab,var(--g)_18%,var(--color-panel))]",
      )}
    >
      {/* soft glow: a blurred copy of the game icon behind the tile content */}
      <span aria-hidden className="pointer-events-none absolute -left-6 -top-8 opacity-45 blur-2xl transition-opacity group-hover:opacity-70">
        <GameIcon game={game.id} size={140} />
      </span>
      <span className="absolute left-0 top-6 bottom-6 w-1 bg-[var(--g)] opacity-60 transition-opacity group-hover:opacity-100" />

      <div className="relative flex items-center gap-4">
        <GameIcon game={game.id} size={56} className="shadow-lg shadow-black/30" />
        <div className="min-w-0 text-xs text-muted">{game.importer}</div>
      </div>
      <div className="relative mt-3 font-display text-[clamp(20px,1.9vw,28px)] font-bold leading-tight break-words text-[var(--g)]">{game.shortName}</div>
      <span className="relative mt-1 text-sm text-text/85">{game.name}</span>

      <div className="mt-auto">
        <div className="font-display text-2xl font-semibold tabular-nums">
          {game.modCount}
          <span className="ml-1.5 font-sans text-sm font-normal text-muted">
            {modsWord(game.modCount)}, включено {game.enabledCount}
          </span>
        </div>
        <div
          className={cn(
            "mt-2 flex items-center gap-1.5 text-xs",
            status.tone === "ok" && "text-ok",
            status.tone === "warn" && "text-warn",
            status.tone === "danger" && "text-danger",
          )}
        >
          <span className="size-1.5 shrink-0 rounded-full bg-current" />
          <span className="truncate" title={status.text}>{status.text}</span>
          <ChevronRight className="ml-auto size-4 text-muted transition-transform group-hover:translate-x-0.5 group-hover:text-[var(--g)]" />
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
    <div className="flex min-h-screen flex-col justify-center px-10 py-12">
      <div className="mx-auto w-full min-w-0 max-w-[1400px]">
        <div className="mb-10 flex items-end justify-between gap-6">
          <div>
            <div className="flex items-center gap-3">
              <div className="chamfer grid size-10 place-items-center bg-accent font-display font-bold text-on-accent">G</div>
              <span className="font-display text-lg font-semibold">Pullr</span>
            </div>
            <h1 className="mt-8 font-display text-5xl font-bold leading-[1.05]">Какую игру модим?</h1>
            <p className="mt-3 max-w-xl text-muted">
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
          <div className="grid grid-cols-[repeat(auto-fit,minmax(240px,1fr))] gap-5">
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

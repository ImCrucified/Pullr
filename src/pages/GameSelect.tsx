// Выбор игры — полноэкранный стартовый экран без сайдбара.
import { useState, type CSSProperties } from "react";
import { useNavigate } from "react-router-dom";
import { ChevronRight, Gamepad2 } from "lucide-react";
import { useGames } from "../hooks";
import { useApp } from "../store";
import { Badge, Button, Modal, Spinner } from "../components/ui";
import { cn, errorText, GAME_META } from "../lib/utils";
import type { GameId, GameInfo } from "../types";

type StatusTone = "ok" | "warn" | "danger";

const TONE: Record<StatusTone, string> = {
  ok: "text-ok",
  warn: "text-warn",
  danger: "text-danger",
};

function gameStatus(game: GameInfo): { tone: StatusTone; text: string } {
  if (game.modsDir) return { tone: "ok", text: "XXMI найден" };
  if (game.xxmiFound && !game.importerEnabled) {
    return { tone: "warn", text: `Включите ${game.importer} в XXMI Launcher` };
  }
  if (!game.xxmiFound) return { tone: "danger", text: "XXMI Launcher не найден" };
  return { tone: "warn", text: "Папка модов не найдена" };
}

function GameTile({ game, onPick }: { game: GameInfo; onPick: () => void }) {
  const meta = GAME_META[game.id];
  const status = gameStatus(game);

  return (
    <button
      type="button"
      onClick={onPick}
      style={{ "--tile-accent": meta.accent } as CSSProperties}
      className={cn(
        "group relative flex min-h-52 flex-col overflow-hidden rounded-2xl border border-line bg-gradient-to-br p-5 text-left",
        "transition-all cursor-pointer hover:-translate-y-0.5 hover:border-[color:var(--tile-accent)] hover:shadow-xl hover:shadow-black/30",
        meta.gradient,
      )}
    >
      <div className="flex items-start justify-between gap-2">
        <span className="text-3xl font-black tracking-tight">{game.shortName}</span>
        <Badge>{game.importer}</Badge>
      </div>

      <div className="mt-auto pt-6">
        <div className="truncate text-sm font-semibold" title={game.name}>{game.name}</div>
        <div className="mt-1 text-xs text-muted">
          Модов: {game.modCount} · включено {game.enabledCount}
        </div>
        <div className={cn("mt-2 flex items-center gap-1.5 text-xs font-medium", TONE[status.tone])}>
          <span className="size-1.5 shrink-0 rounded-full bg-current" />
          <span className="truncate" title={status.text}>{status.text}</span>
        </div>
      </div>
    </button>
  );
}

export default function GameSelect() {
  const gamesQ = useGames();
  const games = gamesQ.data ?? [];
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
    <div className="relative flex min-h-screen flex-col items-center justify-center overflow-hidden px-6 py-12">
      <div className="pointer-events-none absolute -top-48 left-1/2 size-[42rem] -translate-x-1/2 rounded-full bg-accent/10 blur-3xl" />
      <div className="pointer-events-none absolute -right-40 -bottom-64 size-[32rem] rounded-full bg-accent-2/5 blur-3xl" />

      <div className="relative z-10 w-full max-w-5xl">
        <div className="mb-10 text-center">
          <div className="mx-auto mb-4 grid size-14 place-items-center rounded-2xl bg-accent text-2xl font-black text-white shadow-lg shadow-accent/30">
            G
          </div>
          <h1 className="text-4xl font-black tracking-tight">GachaMods</h1>
          <p className="mt-1 text-muted">Выберите игру</p>
        </div>

        {gamesQ.isLoading ? (
          <div className="flex justify-center py-16">
            <Spinner className="size-6" />
          </div>
        ) : gamesQ.isError ? (
          <div className="rounded-xl border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
            {errorText(gamesQ.error)}
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
            {games.map((game) => (
              <GameTile key={game.id} game={game} onPick={() => pick(game.id)} />
            ))}
          </div>
        )}

        <div className="mt-8 text-center">
          <button
            type="button"
            onClick={() => setManualOpen(true)}
            className="inline-flex items-center gap-2 text-sm text-muted transition-colors hover:text-text cursor-pointer"
          >
            <Gamepad2 className="size-4" />
            <span className="underline decoration-line underline-offset-4">
              Указать папку модов вручную
            </span>
          </button>
        </div>
      </div>

      <Modal
        open={manualOpen}
        onClose={() => setManualOpen(false)}
        title="Выберите игру"
        footer={<Button variant="ghost" onClick={() => setManualOpen(false)}>Отмена</Button>}
      >
        <p className="mb-3 text-sm text-muted">Для какой игры указать папку модов?</p>
        {gamesQ.isError ? (
          <div className="rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">
            {errorText(gamesQ.error)}
          </div>
        ) : games.length === 0 ? (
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
                <span
                  className="size-2.5 shrink-0 rounded-full"
                  style={{ background: GAME_META[game.id].accent }}
                />
                <div className="min-w-0 flex-1">
                  <div className="text-sm font-medium">{game.name}</div>
                  <div className="truncate font-mono text-[11px] text-muted" title={game.modsDir ?? undefined}>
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

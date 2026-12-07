// Bottom-right launch dock: the main action of the app, always reachable.
import { useState } from "react";
import { Gamepad2, Rocket } from "lucide-react";
import { api } from "../api";
import { useGameStatus, useMods } from "../hooks";
import { useGame } from "../store";
import { cn, errorText } from "../lib/utils";
import { Button } from "./ui";
import GameIcon from "./GameIcon";

export default function LaunchDock() {
  const game = useGame();
  const mods = useMods(game).data ?? [];
  const enabled = mods.filter((m) => m.enabled).length;
  const { status, canLaunch } = useGameStatus(game);
  const blockedTip = status?.message ?? "Папка модов не найдена — запуск недоступен";
  const [busy, setBusy] = useState<"modded" | "vanilla" | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function launch(modded: boolean) {
    setBusy(modded ? "modded" : "vanilla");
    setError(null);
    try {
      await api.launchGame(game, modded);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setTimeout(() => setBusy(null), 1500);
    }
  }

  return (
    <div className="pointer-events-none absolute bottom-6 right-6 z-30 flex max-w-[calc(100%-3rem)] flex-col items-end gap-2">
      {error && (
        <div className="pointer-events-auto max-w-sm truncate rounded-lg border border-danger/40 bg-danger/10 px-3 py-2 text-xs text-danger backdrop-blur-md" title={error}>
          {error}
        </div>
      )}
      <div
        className={cn(
          "pointer-events-auto flex flex-wrap items-center justify-end gap-2 rounded-2xl",
          "border border-line bg-panel p-2 shadow-[0_12px_28px_-10px_rgb(0_0_0/0.6)]",
          "shadow-[0_18px_50px_-10px_rgb(0_0_0/0.75),0_0_32px_-8px_color-mix(in_oklab,var(--color-accent)_40%,transparent),inset_0_1px_0_rgb(255_255_255/0.07)]",
        )}
      >
        <div className="hidden items-center gap-2 pl-2 pr-1 sm:flex">
          <GameIcon game={game} size={32} />
          <div className="leading-tight">
            <div className="text-xs font-medium">{enabled} из {mods.length}</div>
            <div className="text-[11px] text-muted">модов включено</div>
          </div>
        </div>
        <span aria-hidden className="hidden h-8 w-px bg-line sm:block" />
        <span title={canLaunch ? undefined : blockedTip}>
        <Button
          variant="primary"
          className="h-11 px-5"
          onClick={() => launch(true)}
          loading={busy === "modded"}
          disabled={!canLaunch}
          title={canLaunch ? "Запуск через XXMI Launcher" : blockedTip}
        >
          <Rocket className="size-4" /> Играть с модами ({enabled})
        </Button>
        </span>
        <span title={canLaunch ? undefined : blockedTip}>
        <Button
          variant="secondary"
          className="h-11"
          onClick={() => launch(false)}
          loading={busy === "vanilla"}
          disabled={!canLaunch}
          title={canLaunch ? "Запуск игры без модов" : blockedTip}
        >
          <Gamepad2 className="size-4" /> Без модов
        </Button>
        </span>
      </div>
    </div>
  );
}

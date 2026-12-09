// Bottom-right launch dock: the main action of the app, always reachable.
import { useState } from "react";
import { Check, Copy, Gamepad2, Rocket } from "lucide-react";
import { api } from "../api";
import { useGameStatus, useMods } from "../hooks";
import { useGame } from "../store";
import { cn, errorText } from "../lib/utils";
import { Button, Modal } from "./ui";
import GameIcon from "./GameIcon";
import { countMods } from "../lib/modGroups";

export default function LaunchDock() {
  const game = useGame();
  const mods = useMods(game).data ?? [];
  const { total: modTotal, enabled } = countMods(mods);
  const { status, canLaunch } = useGameStatus(game);
  const blockedTip = status?.message ?? "Папка модов не найдена — запуск недоступен";
  const [busy, setBusy] = useState<"modded" | "vanilla" | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Launch option to register in Steam; set when the one-time Steam setup is needed. */
  const [steamSetup, setSteamSetup] = useState<string | null>(null);
  const [settingUp, setSettingUp] = useState(false);
  const [copied, setCopied] = useState(false);

  async function launch(modded: boolean) {
    setBusy(modded ? "modded" : "vanilla");
    setError(null);
    try {
      await api.launchGame(game, modded);
    } catch (e) {
      const text = errorText(e);
      if (text.startsWith(STEAM_SETUP)) setSteamSetup(text.slice(STEAM_SETUP.length));
      else setError(text);
    } finally {
      setTimeout(() => setBusy(null), 1500);
    }
  }

  async function restartSteamAndPlay() {
    setSettingUp(true);
    setError(null);
    try {
      await api.setupSteamAndLaunch(game);
      setSteamSetup(null);
    } catch (e) {
      setSteamSetup(null);
      setError(errorText(e));
    } finally {
      setSettingUp(false);
    }
  }

  async function copyOption() {
    if (!steamSetup) return;
    await navigator.clipboard.writeText(steamSetup);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  }

  return (
    <>
    <Modal
      open={steamSetup !== null}
      onClose={() => !settingUp && setSteamSetup(null)}
      title="Для модов нужна разовая настройка Steam"
      footer={
        <>
          <Button variant="ghost" onClick={() => setSteamSetup(null)} disabled={settingUp}>Отмена</Button>
          <Button variant="secondary" onClick={copyOption} disabled={settingUp}>
            {copied ? <Check className="size-4" /> : <Copy className="size-4" />} {copied ? "Скопировано" : "Скопировать параметр"}
          </Button>
          <Button variant="primary" onClick={restartSteamAndPlay} loading={settingUp}>
            <Rocket className="size-4" /> Перезапустить Steam и играть
          </Button>
        </>
      }
    >
      <div className="space-y-3 text-sm">
        <p>
          Игра установлена через Steam и запускается только из него. Чтобы подключить моды, в свойства игры в Steam
          нужно один раз добавить параметр запуска XXMI.
        </p>
        <p className="text-muted">
          Steam сохраняет свои настройки при выходе, поэтому Pullr закроет Steam, пропишет параметр и снова запустит
          Steam вместе с игрой. Дальше «Играть с модами» будет работать сразу, без перезапуска.
        </p>
        {steamSetup && (
          <div>
            <div className="mb-1 text-[12px] text-muted">Или вставьте вручную: Steam → Свойства игры → Параметры запуска</div>
            <code className="block break-all rounded-lg border border-line bg-panel-2 px-3 py-2 text-[12px]">{steamSetup}</code>
          </div>
        )}
      </div>
    </Modal>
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
            <div className="text-xs font-medium">{enabled} из {modTotal}</div>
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
        {/* the game itself does not need the mods folder: only the modded launch is blocked */}
        <Button
          variant="secondary"
          className="h-11"
          onClick={() => launch(false)}
          loading={busy === "vanilla"}
          title="Запуск игры без модов"
        >
          <Gamepad2 className="size-4" /> Без модов
        </Button>
      </div>
    </div>
    </>
  );
}

const STEAM_SETUP = "STEAM_SETUP_REQUIRED|";

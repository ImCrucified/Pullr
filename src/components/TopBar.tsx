import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Rocket } from "lucide-react";
import { api } from "../api";
import { useGames, useMods, useProfiles } from "../hooks";
import { useApp, useGame } from "../store";
import { errorText, GAME_META } from "../lib/utils";
import { Button, Select } from "./ui";
import type { GameId } from "../types";

export default function TopBar() {
  const game = useGame();
  const setGame = useApp((s) => s.setGame);
  const qc = useQueryClient();
  const games = useGames().data ?? [];
  const mods = useMods(game).data ?? [];
  const profiles = useProfiles(game).data ?? [];
  const activeProfile = profiles.find((p) => p.active);
  const [launching, setLaunching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const enabled = mods.filter((m) => m.enabled).length;

  async function launch() {
    setLaunching(true);
    setError(null);
    try { await api.launchGame(game); } catch (e) { setError(errorText(e)); }
    finally { setTimeout(() => setLaunching(false), 1500); }
  }

  async function switchProfile(id: string) {
    try {
      await api.switchProfile(game, id);
      qc.invalidateQueries({ queryKey: ["profiles", game] });
      qc.invalidateQueries({ queryKey: ["mods", game] });
      qc.invalidateQueries({ queryKey: ["conflicts", game] });
    } catch (e) { setError(errorText(e)); }
  }

  return (
    <header className="h-16 shrink-0 border-b border-line flex items-center gap-3 px-7 bg-panel/40">
      <div className="size-2.5 rounded-full" style={{ background: GAME_META[game].accent }} />
      <Select<GameId>
        value={game}
        onChange={setGame}
        options={(games.length ? games : (Object.keys(GAME_META) as GameId[]).map((id) => ({ id, name: GAME_META[id].label })))
          .map((g) => ({ value: g.id, label: g.name }))}
      />
      {profiles.length > 0 && (
        <Select<string>
          value={activeProfile?.id ?? ""}
          onChange={switchProfile}
          options={[
            ...(activeProfile ? [] : [{ value: "", label: "Без профиля" }]),
            ...profiles.map((p) => ({ value: p.id, label: `Профиль: ${p.name}` })),
          ]}
        />
      )}
      <div className="flex-1" />
      {error && <div className="text-xs text-danger max-w-sm truncate" title={error}>{error}</div>}
      <Button variant="primary" onClick={launch} loading={launching} title="Запуск через XXMI Launcher">
        <Rocket className="size-4" /> Запустить с модами · {enabled}
      </Button>
    </header>
  );
}

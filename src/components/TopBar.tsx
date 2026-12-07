import { useState, type CSSProperties } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import { useGames, useProfiles } from "../hooks";
import { useApp, useGame } from "../store";
import { cn, errorText } from "../lib/utils";
import { GAME_THEME } from "../lib/theme";
import { Select } from "./ui";
import GameIcon from "./GameIcon";
import type { GameId } from "../types";

const ORDER: GameId[] = ["zzz", "hsr", "genshin", "endfield"];
const SHORT: Record<GameId, string> = { zzz: "ZZZ", hsr: "HSR", genshin: "Genshin", endfield: "Endfield" };

export default function TopBar() {
  const game = useGame();
  const setGame = useApp((s) => s.setGame);
  const qc = useQueryClient();
  const games = useGames().data ?? [];
  const visible = useQuery({ queryKey: ["settings"], queryFn: api.getSettings }).data?.visibleGames;
  const shown = visible && visible.length ? ORDER.filter((id) => visible.includes(id) || id === game) : ORDER;
  const profiles = useProfiles(game).data ?? [];
  const activeProfile = profiles.find((p) => p.active);
  const [error, setError] = useState<string | null>(null);

  async function switchProfile(id: string) {
    try {
      await api.switchProfile(game, id);
      qc.invalidateQueries({ queryKey: ["profiles", game] });
      qc.invalidateQueries({ queryKey: ["mods", game] });
      qc.invalidateQueries({ queryKey: ["conflicts", game] });
    } catch (e) { setError(errorText(e)); }
  }

  return (
    <header className="h-16 shrink-0 border-b border-line flex items-center gap-4 px-7">
      <div role="tablist" aria-label="Игра" className="flex items-center gap-1 rounded-lg border border-line bg-panel p-1">
        {shown.map((id) => {
          const info = games.find((g) => g.id === id);
          const active = id === game;
          const accent = GAME_THEME[id].accent;
          return (
            <button
              key={id}
              role="tab"
              aria-selected={active}
              title={info?.name}
              onClick={() => setGame(id)}
              style={{
                "--g": accent,
                ...(active
                  ? {
                      background: `color-mix(in oklab, ${accent} 16%, transparent)`,
                      boxShadow: `inset 0 0 0 1px color-mix(in oklab, ${accent} 55%, transparent)`,
                    }
                  : {}),
              } as CSSProperties}
              className={cn(
                "flex h-7 items-center gap-2 rounded-md px-2.5 text-xs font-medium transition-colors cursor-pointer",
                active ? "text-text" : "text-muted hover:text-text hover:bg-panel-2",
              )}
            >
              <GameIcon game={id} size={18} className={active ? "" : "opacity-60"} />
              {SHORT[id]}
            </button>
          );
        })}
      </div>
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
    </header>
  );
}

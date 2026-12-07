import { useEffect } from "react";
import type { GameId } from "../types";

/** Per-game accent: the whole app takes the colour of the game you're modding. */
export const GAME_THEME: Record<GameId, { accent: string; accent2: string; onAccent: string }> = {
  zzz: { accent: "#f2d21b", accent2: "#ffe45c", onAccent: "#1a1500" },
  hsr: { accent: "#9b8cff", accent2: "#c0b6ff", onAccent: "#120f2a" },
  genshin: { accent: "#4cc7e6", accent2: "#8fe0f2", onAccent: "#052029" },
  endfield: { accent: "#c8ec4e", accent2: "#dcf68a", onAccent: "#151c00" },
};

/** Game banner/icon assets (public/games/<id>.webp). Fallback is drawn by <GameIcon>. */
export const GAME_ICON: Record<GameId, string> = {
  zzz: "/games/zzz.webp",
  hsr: "/games/hsr.webp",
  genshin: "/games/genshin.webp",
  endfield: "/games/endfield.webp",
};

export function applyGameTheme(game: GameId | null) {
  const t = GAME_THEME[game ?? "hsr"];
  const s = document.documentElement.style;
  s.setProperty("--color-accent", t.accent);
  s.setProperty("--color-accent-2", t.accent2);
  s.setProperty("--color-on-accent", t.onAccent);
}

export function useGameTheme(game: GameId | null) {
  useEffect(() => applyGameTheme(game), [game]);
}

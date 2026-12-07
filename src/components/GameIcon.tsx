// Game icon: public art when present, otherwise a chamfered accent tile with a short glyph.
import { useState } from "react";
import { cn } from "../lib/utils";
import { GAME_ICON, GAME_THEME } from "../lib/theme";
import type { GameId } from "../types";

const GLYPH: Record<GameId, string> = { zzz: "Z", hsr: "SR", genshin: "G", endfield: "E" };

export default function GameIcon({
  game,
  size = 24,
  className,
}: {
  game: GameId;
  size?: number;
  className?: string;
}) {
  const [failedGame, setFailedGame] = useState<GameId | null>(null);
  const failed = failedGame === game;
  const t = GAME_THEME[game];

  if (failed) {
    return (
      <span
        role="img"
        aria-label={game}
        title={game}
        style={{
          width: size,
          height: size,
          background: `linear-gradient(135deg, ${t.accent}, ${t.accent2})`,
          color: t.onAccent,
          fontSize: Math.max(9, Math.round(size * (GLYPH[game].length > 1 ? 0.34 : 0.46))),
        }}
        className={cn("chamfer inline-grid shrink-0 select-none place-items-center font-display font-bold leading-none", className)}
      >
        {GLYPH[game]}
      </span>
    );
  }

  return (
    <img
      src={GAME_ICON[game]}
      alt={game}
      width={size}
      height={size}
      draggable={false}
      onError={() => setFailedGame(game)}
      style={{ width: size, height: size }}
      className={cn("shrink-0 rounded-md object-cover", className)}
    />
  );
}

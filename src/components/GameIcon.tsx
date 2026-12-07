// Game icon: public art when present, otherwise a rounded accent tile with a short glyph.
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
        className={cn("rounded-lg inline-grid shrink-0 select-none place-items-center font-display font-bold leading-none", className)}
      >
        {GLYPH[game]}
      </span>
    );
  }

  // App Store art carries a watermark along the bottom edge: anchor to the top and zoom past it.
  return (
    <span
      style={{ width: size, height: size, borderRadius: Math.max(6, Math.round(size * 0.22)) }}
      className={cn("inline-block shrink-0 overflow-hidden bg-panel-2 align-middle", className)}
    >
      <img
        src={GAME_ICON[game]}
        alt={game}
        width={size}
        height={size}
        draggable={false}
        onError={() => setFailedGame(game)}
        style={{ width: "100%", height: "100%", objectPosition: "top", transform: "scale(1.14)", transformOrigin: "50% 0%" }}
        className="block object-cover"
      />
    </span>
  );
}

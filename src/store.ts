import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { GameId } from "./types";

interface AppStore {
  game: GameId | null;
  setGame: (g: GameId | null) => void;
  /** Library: show mods grouped by character instead of a flat grid */
  libraryView: "grid" | "characters";
  setLibraryView: (v: "grid" | "characters") => void;
}

export const useApp = create<AppStore>()(
  persist(
    (set) => ({
      game: null,
      setGame: (game) => set({ game }),
      libraryView: "grid",
      setLibraryView: (libraryView) => set({ libraryView }),
    }),
    { name: "gachamods-app" },
  ),
);

/** Current game; pages under /g/* can assume it is set. */
export function useGame(): GameId {
  const g = useApp((s) => s.game);
  return g ?? "zzz";
}

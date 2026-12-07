import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { GameId } from "./types";

interface AppStore {
  game: GameId | null;
  setGame: (g: GameId | null) => void;
  /** Library: show mods grouped by character instead of a flat grid */
  libraryView: "grid" | "characters";
  setLibraryView: (v: "grid" | "characters") => void;
  /** ModDetail gallery grid thumbnail size */
  galleryThumb: "s" | "m" | "l";
  setGalleryThumb: (v: "s" | "m" | "l") => void;
}

export const useApp = create<AppStore>()(
  persist(
    (set) => ({
      game: null,
      setGame: (game) => set({ game }),
      libraryView: "grid",
      setLibraryView: (libraryView) => set({ libraryView }),
      galleryThumb: "m",
      setGalleryThumb: (galleryThumb) => set({ galleryThumb }),
    }),
    { name: "gachamods-app" },
  ),
);

/** Current game; pages under /g/* can assume it is set. */
export function useGame(): GameId {
  const g = useApp((s) => s.game);
  return g ?? "zzz";
}

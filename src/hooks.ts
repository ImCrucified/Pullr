// Shared react-query hooks. Query keys:
//   ["games"], ["mods", game], ["conflicts", game, "by-char", map], ["profiles", game], ["downloads"],
//   ["gb-list", game, page, sort, categoryId, search], ["gb-characters", game], ["gb-detail", gbId], ["updates", game]
import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "./api";
import { useAllCharacters } from "./lib/characters";
import type { GameId, InstalledMod, Portrait } from "./types";

export const useGames = () => useQuery({ queryKey: ["games"], queryFn: api.listGames });
/** A failed list_mods (no mods folder, importer off...) is treated as "no installed mods". */
export const useMods = (game: GameId) =>
  useQuery({ queryKey: ["mods", game], queryFn: () => api.listMods(game).catch(() => [] as InstalledMod[]) });

/**
 * Whether installing / launching is possible. Restrictions apply only to those actions; browsing
 * characters and the store always works. Invoke failure = unknown -> `status` is null (no banner).
 */
export const useGameStatus = (game: GameId) => {
  const q = useQuery({
    queryKey: ["game-status", game],
    queryFn: () => api.gameStatus(game).catch(() => null),
    staleTime: 10_000,
  });
  const status = q.data ?? null;
  return {
    status,
    isLoading: q.isLoading,
    canInstall: status ? status.canInstall : true,
    canLaunch: status ? status.canLaunch : true,
    /** show the "mods folder not found" banner */
    blocked: !!status && (!status.canInstall || !status.canLaunch),
  };
};

/**
 * Conflicts for `game`, scanned with the modId -> character map so the backend groups mods of the
 * same character. Every place that counts conflicts must use this hook, otherwise the numbers
 * disagree with the Conflicts page. The scan waits for mods + GameBanana characters to load.
 */
export const useConflicts = (game: GameId) => {
  const { byKey, byModId, isLoading, gbError } = useAllCharacters(game);
  // GameBanana characters failed: fall back to scanning without the map (old rules).
  const charMap = useMemo(() => {
    if (gbError) return undefined;
    const r: Record<string, string> = {};
    for (const [modId, key] of byModId) {
      const e = byKey.get(key);
      if (e) r[modId] = e.name;
    }
    return r;
  }, [byKey, byModId, gbError]);
  return useQuery({
    queryKey: ["conflicts", game, "by-char", charMap],
    queryFn: () => api.scanConflicts(game, charMap).catch(() => []),
    enabled: !isLoading,
  });
};
export const useProfiles = (game: GameId) =>
  useQuery({ queryKey: ["profiles", game], queryFn: () => api.listProfiles(game) });
export const useDownloads = () => useQuery({ queryKey: ["downloads"], queryFn: api.listDownloads, staleTime: Infinity });
export const useGbCharacters = (game: GameId) =>
  useQuery({ queryKey: ["gb-characters", game], queryFn: () => api.gbCharacters(game), staleTime: 900_000, refetchOnMount: "always" });
export const useGbDetail = (gbId: number) =>
  useQuery({ queryKey: ["gb-detail", gbId], queryFn: () => api.gbModDetail(gbId), staleTime: 300_000 });
const portraitsLsKey = (game: GameId) => `pullr.portraits.${game}`;
function readPortraits(game: GameId): Portrait[] | undefined {
  try {
    const raw = localStorage.getItem(portraitsLsKey(game));
    if (!raw) return undefined;
    const v = JSON.parse(raw) as { t: number; d: Portrait[] };
    return Array.isArray(v.d) && v.d.length ? v.d : undefined;
  } catch {
    return undefined;
  }
}
function writePortraits(game: GameId, d: Portrait[]) {
  try {
    if (d.length) localStorage.setItem(portraitsLsKey(game), JSON.stringify({ t: Date.now(), d }));
  } catch { /* quota / unavailable */ }
}

export const usePortraits = (game: GameId) =>
  useQuery({
    queryKey: ["portraits", game],
    queryFn: async () => {
      const fresh = await api.characterPortraits(game).catch(() => [] as Portrait[]);
      if (fresh.length) {
        writePortraits(game, fresh);
        return fresh;
      }
      return readPortraits(game) ?? fresh;
    },
    initialData: () => readPortraits(game),
    // stored data is shown instantly but always refreshed in the background
    initialDataUpdatedAt: 0,
    placeholderData: (prev) => prev,
    staleTime: 86_400_000,
  });

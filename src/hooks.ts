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
export const usePortraits = (game: GameId) =>
  useQuery({
    queryKey: ["portraits", game],
    queryFn: () => api.characterPortraits(game).catch(() => [] as Portrait[]),
    staleTime: 86_400_000,
  });

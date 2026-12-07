// Shared react-query hooks. Query keys:
//   ["games"], ["mods", game], ["conflicts", game], ["profiles", game], ["downloads"],
//   ["gb-list", game, page, sort, categoryId, search], ["gb-characters", game], ["gb-detail", gbId], ["updates", game]
import { useQuery } from "@tanstack/react-query";
import { api } from "./api";
import type { GameId } from "./types";

export const useGames = () => useQuery({ queryKey: ["games"], queryFn: api.listGames });
export const useMods = (game: GameId) => useQuery({ queryKey: ["mods", game], queryFn: () => api.listMods(game) });
export const useConflicts = (game: GameId) =>
  useQuery({ queryKey: ["conflicts", game], queryFn: () => api.scanConflicts(game) });
export const useProfiles = (game: GameId) =>
  useQuery({ queryKey: ["profiles", game], queryFn: () => api.listProfiles(game) });
export const useDownloads = () => useQuery({ queryKey: ["downloads"], queryFn: api.listDownloads, staleTime: Infinity });
export const useGbCharacters = (game: GameId) =>
  useQuery({ queryKey: ["gb-characters", game], queryFn: () => api.gbCharacters(game), staleTime: 3_600_000 });
export const useGbDetail = (gbId: number) =>
  useQuery({ queryKey: ["gb-detail", gbId], queryFn: () => api.gbModDetail(gbId), staleTime: 300_000 });

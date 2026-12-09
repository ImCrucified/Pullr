// Author links: installed mods from before author ids were saved only know the GameBanana mod id.
import { useCallback } from "react";
import { useNavigate } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import type { InstalledMod } from "../types";

/** Whether the author of an installed mod can be opened (known id, or a GameBanana mod to look it up). */
export const canOpenAuthor = (m: InstalledMod) => !!m.author && (m.authorId !== null || m.gbId !== null);

export function useOpenAuthor(onError?: (e: unknown) => void) {
  const navigate = useNavigate();
  const qc = useQueryClient();
  return useCallback(
    async (m: Pick<InstalledMod, "authorId" | "gbId">) => {
      try {
        let id = m.authorId;
        if (!id && m.gbId !== null) {
          const gbId = m.gbId;
          const d = await qc.fetchQuery({ queryKey: ["gb-detail", gbId], queryFn: () => api.gbModDetail(gbId), staleTime: 300_000 });
          id = d.summary.authorId;
        }
        if (id) navigate(`/authors/${id}`);
        else onError?.("Автор мода на GameBanana не найден");
      } catch (e) {
        onError?.(e);
      }
    },
    [navigate, qc, onError],
  );
}

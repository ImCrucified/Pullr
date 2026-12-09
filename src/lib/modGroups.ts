// Several files of one GameBanana mod are installed as separate folders ("Mod — Blue", "Mod — Red").
// The UI shows them as one mod with variants, like Deadlock Mod Manager.
import { useCallback } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import { useApp } from "../store";
import type { GameId, InstalledMod } from "../types";

export interface ModGroup {
  key: string;
  gbId: number | null;
  /** newest install first */
  mods: InstalledMod[];
  /** the file shown on the card: an enabled one, else the newest */
  primary: InstalledMod;
  enabled: InstalledMod[];
  hasUpdate: boolean;
}

const newestFirst = (a: InstalledMod, b: InstalledMod) => (b.installedAt ?? 0) - (a.installedAt ?? 0);

/** Groups by GameBanana id; local mods stay single. Order follows the first file of each group. */
export function groupMods(mods: InstalledMod[]): ModGroup[] {
  const order: string[] = [];
  const byKey = new Map<string, InstalledMod[]>();
  for (const m of mods) {
    const key = m.gbId !== null ? `gb:${m.gbId}` : `id:${m.id}`;
    const list = byKey.get(key);
    if (list) list.push(m);
    else {
      byKey.set(key, [m]);
      order.push(key);
    }
  }
  return order.map((key) => {
    const list = [...byKey.get(key)!].sort(newestFirst);
    const enabled = list.filter((m) => m.enabled);
    return {
      key,
      gbId: list[0].gbId,
      mods: list,
      primary: enabled[0] ?? list[0],
      enabled,
      hasUpdate: list.some((m) => m.hasUpdate),
    };
  });
}

/** The mod as the card shows it: on if any file is on, update if any file has one. */
export function groupCardMod(g: ModGroup): InstalledMod {
  const keys = keysTarget(g);
  return { ...g.primary, enabled: g.enabled.length > 0, hasUpdate: g.hasUpdate, keyCount: keys.keyCount };
}

/** File whose key bindings the card's key button opens. */
export function keysTarget(g: ModGroup): InstalledMod {
  return g.enabled.find((m) => m.keyCount > 0) ?? g.mods.find((m) => m.keyCount > 0) ?? g.primary;
}

const stripDisabled = (folder: string) => folder.replace(/^disabled[_ -]?/i, "");

/** Short name of one file of the mod: GameBanana file name, else the folder suffix after « — ». */
export function variantLabel(m: InstalledMod, gbFileNames?: Map<number, string>): string {
  const file = m.gbFileName ?? (m.gbFileId !== null ? gbFileNames?.get(m.gbFileId) : undefined);
  if (file) {
    const stem = file.replace(/\.(zip|7z|rar)$/i, "").replace(/_[0-9a-f]{5}$/i, "").replace(/[_\-\s]+$/, "");
    if (stem) return stem;
  }
  const folder = stripDisabled(m.folder);
  const i = folder.lastIndexOf(" — ");
  return i > 0 ? folder.slice(i + 3) : folder;
}

/**
 * variantLabel plus the folder when another installed folder came from the same file: one archive
 * can hold several mod folders, and they all carry its file name.
 */
export function distinctLabel(m: InstalledMod, others: Iterable<InstalledMod>, gbFileNames?: Map<number, string>): string {
  const label = variantLabel(m, gbFileNames);
  if (m.gbFileId === null) return label;
  for (const o of others) {
    if (o.id !== m.id && o.gbId === m.gbId && o.gbFileId === m.gbFileId) return `${label} · ${stripDisabled(m.folder)}`;
  }
  return label;
}

/** Turns the whole mod on or off. Off remembers which files were on; on restores them (or the newest file). */
export function useGroupToggle(game: GameId) {
  const qc = useQueryClient();
  const remember = useApp((s) => s.rememberVariants);
  return useCallback(
    async (g: ModGroup, enabled: boolean) => {
      const memKey = `${game}:${g.key}`;
      let ids: string[];
      if (enabled) {
        const saved = useApp.getState().activeVariants[memKey] ?? [];
        const present = saved.filter((id) => g.mods.some((m) => m.id === id));
        ids = present.length > 0 ? present : [g.primary.id];
      } else {
        ids = g.enabled.map((m) => m.id);
        if (g.mods.length > 1) remember(memKey, ids);
      }
      const prev = qc.getQueryData<InstalledMod[]>(["mods", game]);
      if (prev) {
        const set = new Set(ids);
        qc.setQueryData<InstalledMod[]>(["mods", game], prev.map((m) => (set.has(m.id) ? { ...m, enabled } : m)));
      }
      try {
        for (const id of ids) await api.setModEnabled(game, id, enabled);
      } catch (e) {
        if (prev) qc.setQueryData<InstalledMod[]>(["mods", game], prev);
        throw e;
      } finally {
        await Promise.all([
          qc.invalidateQueries({ queryKey: ["mods", game] }),
          qc.invalidateQueries({ queryKey: ["conflicts", game] }),
          qc.invalidateQueries({ queryKey: ["games"] }),
        ]);
      }
    },
    [game, qc, remember],
  );
}

/** Mods (not folders) of a list: files of one GameBanana mod count once; on if any file is on. */
export function countMods(mods: InstalledMod[]): { total: number; enabled: number; updates: number } {
  const all = new Set<string>();
  const on = new Set<string>();
  const upd = new Set<string>();
  for (const m of mods) {
    const key = m.gbId !== null ? `gb:${m.gbId}` : `id:${m.id}`;
    all.add(key);
    if (m.enabled) on.add(key);
    if (m.hasUpdate) upd.add(key);
  }
  return { total: all.size, enabled: on.size, updates: upd.size };
}

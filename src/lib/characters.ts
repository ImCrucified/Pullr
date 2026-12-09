// Matching installed mods to GameBanana characters (shared by Library and Characters pages).
import { useMemo } from "react";
import { useGbCharacters, useMods, usePortraits } from "../hooks";
import type { GameId, GbCharacter, InstalledMod } from "../types";
import { canonName, isJunkName, mergeCharacters } from "./charMerge";

export { normName, portraitFor, searchKeys, type CharEntry } from "./charMerge";

/** Sentinels stored in mod.character: explicitly not bound to a character. */
export const CHAR_NONE = "__none";
export const CHAR_OTHER = "__other";
export const OTHER_LABEL = "Другое / UI";
/** True for the "none" / "other" markers (legacy raw sentinels included). */
export const isUnassigned = (c: string | null | undefined) =>
  c === CHAR_NONE || c === CHAR_OTHER || c?.trim() === OTHER_LABEL;
/** Picker value -> value saved via set_mod_character (null clears, "other" is stored readable). */
export function characterToStore(v: string | null | undefined): string | null {
  const t = (v ?? "").trim();
  if (!t || t === CHAR_NONE) return null;
  return t === CHAR_OTHER ? OTHER_LABEL : t;
}
/** Stored mod.character -> picker value. */
export function characterToPicker(c: string | null | undefined): string {
  const t = (c ?? "").trim();
  if (!t || t === CHAR_NONE) return CHAR_NONE;
  return t === OTHER_LABEL ? CHAR_OTHER : t;
}
/** Human label of a stored mod.character value (null when empty / "none"). */
export function characterLabel(c: string | null | undefined): string | null {
  if (!c || c === CHAR_NONE) return null;
  return c === CHAR_OTHER ? OTHER_LABEL : c;
}

/** Lowercase, no spaces/punctuation. */
export function norm(s: string): string {
  return s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
}

export function matches(modCharacter: string, characterName: string): boolean {
  const a = norm(modCharacter);
  const b = norm(characterName);
  if (!a || !b) return false;
  // Short names (e.g. "Ye") only match exactly, otherwise containment either way.
  if (Math.min(a.length, b.length) < 4) return a === b;
  return a === b || a.includes(b) || b.includes(a);
}

/** Split "Miyabi_Hair_Mod_V1.4", "CyreneBodyA", "Blue-Purple Cyrene" into lowercase words. */
function words(s: string): string[] {
  return s
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter((w) => w.length >= 3);
}

/**
 * Pick the character a mod belongs to. Explicit `mod.character` wins; otherwise look for the
 * character's name (or one distinctive word of it, e.g. "Miyabi" of "Hoshimi Miyabi") among the
 * words of the mod name/folder. Longest matching name wins.
 */
export function assignCharacter(mod: InstalledMod, chars: GbCharacter[]): GbCharacter | null {
  if (isUnassigned(mod.character)) return null;
  if (mod.character) {
    const want = canonName(mod.character);
    const exact = chars.find((c) => norm(c.name) === norm(want));
    if (exact) return exact;
    const loose = chars.filter((c) => matches(want, c.name));
    if (loose.length) return loose.sort((a, b) => b.name.length - a.name.length)[0];
  }
  // A GameBanana mod belongs to the character of its GB category ("UI", "Other" ... mean none).
  // A character name in its title ("Sticker Icon (Severian...)") is not a reason to bind it.
  if (mod.gbId != null) return null;
  const modWords = new Set([...words(mod.name), ...words(mod.folder)]);
  let best: GbCharacter | null = null;
  for (const c of chars) {
    const cw = words(c.name);
    if (!cw.length) continue;
    const hit = cw.every((w) => modWords.has(w)) || cw.some((w) => w.length >= 5 && modWords.has(w));
    if (hit && (!best || c.name.length > best.name.length)) best = c;
  }
  return best;
}

/** Live union of GB characters, characters of installed mods and portrait names. */
export function useAllCharacters(game: GameId) {
  const gbQ = useGbCharacters(game);
  const modsQ = useMods(game);
  const portQ = usePortraits(game);
  const gb = gbQ.data;
  const mods = modsQ.data;
  const portraits = portQ.data;

  return useMemo(() => {
    const gbList = (gb ?? []).filter((c) => !isJunkName(c.name));
    const modChars = [];
    for (const m of mods ?? []) {
      if (isUnassigned(m.character)) continue;
      const c = gbList.length ? assignCharacter(m, gbList) : null;
      const raw = m.character?.trim();
      const name = c?.name ?? (raw ? canonName(raw) : undefined);
      // junk (e.g. CJK "weapons & panels" category) -> the mod goes to "Другое / UI"
      if (!name || isJunkName(name, true)) continue;
      modChars.push({
        id: m.id, name, categoryId: c?.categoryId ?? null, iconUrl: c?.iconUrl ?? null,
        itemCount: c?.itemCount ?? 0, enabled: m.enabled,
        group: m.gbId !== null ? `gb:${m.gbId}` : m.id,
      });
    }
    const merged = mergeCharacters(gbList, modChars, portraits);
    return {
      list: merged.list, byKey: merged.byKey, byModId: merged.byModId,
      isLoading: gbQ.isLoading || modsQ.isLoading, gbError: gbQ.isError,
    };
  }, [gb, mods, portraits, gbQ.isLoading, modsQ.isLoading, gbQ.isError]);
}

/** modId -> detected character (name + portrait). */
export function useModCharacters(game: GameId, mods: InstalledMod[]) {
  const { byKey, byModId } = useAllCharacters(game);
  return useMemo(() => {
    const names = new Map<string, string | null>();
    const icons = new Map<string, string | null>();
    const hiRes = new Map<string, boolean>();
    for (const m of mods) {
      const e = byKey.get(byModId.get(m.id) ?? "");
      names.set(m.id, e?.name ?? characterLabel(m.character));
      icons.set(m.id, e?.iconUrl ?? null);
      hiRes.set(m.id, e?.hiRes ?? false);
    }
    return { names, icons, hiRes };
  }, [mods, byKey, byModId]);
}

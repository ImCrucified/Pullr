// Pure helpers for matching / merging character names. No React, no Tauri: easy to test by hand
// (see scripts/check-characters.mjs notes in the final report).

export interface CharEntry {
  key: string;
  name: string;
  categoryId: number | null;
  iconUrl: string | null;
  hiRes: boolean;
  itemCount: number;
  installed: number;
  enabled: number;
}

/** Mirror of the backend Portrait (keys are normName). */
export interface PortraitLike {
  key: string;
  name: string;
  url: string;
  aliases: string[];
}

/** key/alias -> url lookup (first wins). */
export function portraitMap(list: PortraitLike[] | undefined): Record<string, string> | undefined {
  if (!list) return undefined;
  const map: Record<string, string> = {};
  for (const p of list) {
    for (const k of [p.key, ...p.aliases]) if (k && !(k in map)) map[k] = p.url;
  }
  return map;
}

export interface GbCharLike {
  categoryId: number;
  name: string;
  iconUrl: string | null;
  itemCount: number;
}

/** A mod whose character was already resolved to a display name (GB category or free text). */
export interface ModCharLike {
  id: string;
  name: string;
  categoryId: number | null;
  iconUrl: string | null;
  itemCount: number;
  enabled: boolean;
  /** files of one GameBanana mod share a group and count as one mod */
  group?: string;
}

/** Lowercase a-z0-9 only (matches backend portrait keys). */
export function normName(s: string): string {
  return s.toLowerCase().replace(/[^a-z0-9]/g, "");
}

/** Lowercase letters/digits of any script. */
export function normAny(s: string): string {
  return s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
}

export const hasLatin = (s: string) => /[A-Za-z]/.test(s);
const hasCyrillic = (s: string) => /[Ѐ-ӿ]/.test(s);

/** Words of a name: lowercase latin/digit tokens ("Soldier 0 - Anby" -> soldier, 0, anby). */
export function nameTokens(s: string): string[] {
  return s
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean);
}

/**
 * Russian / nickname spellings -> canonical latin name. Keys are normAny() of the spelling.
 * Used when a mod/user types e.g. "Элли", and for searching on the Characters page.
 */
export const NAME_ALIASES: Record<string, string> = {
  элли: "Ellen Joe",
  эллен: "Ellen Joe",
  элленджо: "Ellen Joe",
  эллиджо: "Ellen Joe",
  энби: "Anby Demara",
  мияби: "Hoshimi Miyabi",
  николь: "Nicole Demara",
  белл: "Belle",
  вайз: "Wise",
  лайтер: "Lighter",
  зхуфу: "Zhu Yuan",
  чжуюань: "Zhu Yuan",
  бёрнис: "Burnice",
  дженни: "Jane Doe",
  джейн: "Jane Doe",
};

/** Canonical latin display name for known aliases, otherwise the name itself. */
export function canonName(name: string): string {
  return NAME_ALIASES[normAny(name)] ?? name;
}

/** Normalized queries a search text should match (the text itself plus known alias targets). */
export function searchKeys(q: string): string[] {
  const n = normAny(q);
  if (!n) return [];
  const out = [n];
  for (const [alias, target] of Object.entries(NAME_ALIASES)) {
    if (alias.startsWith(n)) out.push(normAny(target));
  }
  return out;
}

/** Visible character names must have Latin letters (Cyrillic is allowed only for user-typed names). */
export function isJunkName(name: string, allowCyrillic = false): boolean {
  if (hasLatin(name)) return false;
  return !(allowCyrillic && hasCyrillic(name));
}

/**
 * Same character? Equal normalized names, or a one-word name that is a part of exactly a
 * "Given Family" two-word name ("Anby" ~ "Anby Demara", "Miyabi" ~ "Hoshimi Miyabi").
 * Names with digits / extra words ("Soldier 0 - Anby") are different characters.
 * This is the pairwise test; mergeCharacters also requires the match to be unique.
 */
export function sameCharacter(a: string, b: string): boolean {
  const ka = normName(a) || normAny(a);
  const kb = normName(b) || normAny(b);
  if (!ka || !kb) return false;
  if (ka === kb) return true;
  const ta = nameTokens(a);
  const tb = nameTokens(b);
  const [short, long] = ta.length <= tb.length ? [ta, tb] : [tb, ta];
  return (
    short.length === 1 &&
    short[0].length >= 4 &&
    long.length === 2 &&
    !long.some((t) => /\d/.test(t)) &&
    long.includes(short[0])
  );
}

export interface PortraitCtx {
  /** first word (normName) -> how many characters of this game start with it */
  firstWordCount?: Map<string, number>;
}

/**
 * Best portrait for a character. Tries: full normName, name without parentheses, first word (only
 * when unique among this game's characters), a unique prefix/suffix portrait key, known aliases.
 * Falls back to the (small) GameBanana icon.
 */
export function portraitFor(
  name: string,
  gbIcon: string | null | undefined,
  portraits: Record<string, string> | undefined,
  ctx: PortraitCtx = {},
): { src: string | null; hiRes: boolean } {
  const hit = (src: string | undefined) => (src ? { src, hiRes: true } : null);
  if (portraits) {
    const k = normName(name);
    if (k) {
      const full = hit(portraits[k]);
      if (full) return full;
      const stripped = normName(name.replace(/\(.*?\)|\[.*?\]/g, ""));
      if (stripped && stripped !== k) {
        const r = hit(portraits[stripped]);
        if (r) return r;
      }
      const toks = nameTokens(name);
      const fw = toks[0] ?? "";
      if (toks.length > 1 && fw.length >= 4 && (ctx.firstWordCount?.get(fw) ?? 0) === 1) {
        const r = hit(portraits[fw]);
        if (r) return r;
      }
      // one-word name vs "givenfamily" portrait key (prefix or suffix), digit-free, unique by URL
      if (k.length >= 4 && toks.length === 1) {
        const urls = new Set<string>();
        for (const [pk, url] of Object.entries(portraits)) {
          if (pk !== k && !/\d/.test(pk) && (pk.startsWith(k) || pk.endsWith(k))) urls.add(url);
        }
        if (urls.size === 1) return { src: [...urls][0], hiRes: true };
      }
      // portrait key that is the first word of a longer GB name ("ellen" for "Ellen Joe")
      for (const w of toks) {
        if (w.length >= 5) {
          const r = hit(portraits[w]);
          if (r) return r;
        }
      }
    }
    const canon = canonName(name);
    if (canon !== name) {
      const r = hit(portraits[normName(canon)]);
      if (r) return r;
    }
  }
  return { src: gbIcon ?? null, hiRes: false };
}

/**
 * Merge GameBanana categories, characters of installed mods and portrait-only names into one
 * list. `redirect` maps every raw entry key to its final key (used to remap mods).
 */
export function mergeCharacters(
  gb: GbCharLike[],
  mods: ModCharLike[],
  portraitList: PortraitLike[] | undefined,
): { list: CharEntry[]; byKey: Map<string, CharEntry>; byModId: Map<string, string> } {
  const portraits = portraitMap(portraitList);
  const names: string[] = [];
  const raw = new Map<string, CharEntry>(); // by raw key
  const rawKeyOf = (n: string) => normName(n) || normAny(n);

  // pass 1: distinct names
  const allNames = [...gb.map((c) => c.name), ...mods.map((m) => m.name)];
  for (const n of allNames) names.push(n);
  const firstWordCount = new Map<string, number>();
  const seenKeys = new Set<string>();
  for (const n of names) {
    const k = rawKeyOf(n);
    if (!k || seenKeys.has(k)) continue;
    seenKeys.add(k);
    const fw = nameTokens(n)[0];
    if (fw) firstWordCount.set(fw, (firstWordCount.get(fw) ?? 0) + 1);
  }
  const ctx: PortraitCtx = { firstWordCount };

  const add = (name: string, categoryId: number | null, icon: string | null, itemCount: number): CharEntry | undefined => {
    const key = rawKeyOf(name);
    if (!key) return undefined;
    const ex = raw.get(key);
    if (ex) {
      if (ex.categoryId === null && categoryId !== null) {
        ex.categoryId = categoryId;
        ex.itemCount = itemCount;
        ex.name = name;
      }
      return ex;
    }
    const p = portraitFor(name, icon, portraits, ctx);
    const e: CharEntry = { key, name, categoryId, iconUrl: p.src, hiRes: p.hiRes, itemCount, installed: 0, enabled: 0 };
    raw.set(key, e);
    return e;
  };

  for (const c of gb) add(c.name, c.categoryId, c.iconUrl, c.itemCount);
  const rawByMod = new Map<string, string>();
  const counted = new Set<string>();
  const countedOn = new Set<string>();
  for (const m of mods) {
    const e = add(m.name, m.categoryId, m.iconUrl, m.itemCount);
    if (!e) continue;
    rawByMod.set(m.id, e.key);
    const g = `${e.key}|${m.group ?? m.id}`;
    if (!counted.has(g)) { counted.add(g); e.installed += 1; }
    if (m.enabled && !countedOn.has(g)) { countedOn.add(g); e.enabled += 1; }
  }

  // portrait-only characters: one per distinct URL, skipped when an entry already shows it
  if (portraitList) {
    const shown = new Set([...raw.values()].filter((e) => e.hiRes && e.iconUrl).map((e) => e.iconUrl!));
    const seenUrls = new Set<string>();
    for (const p of portraitList) {
      const { url } = p;
      if (shown.has(url) || seenUrls.has(url)) continue;
      const keys = [p.key, ...p.aliases].filter(Boolean);
      const covered = keys.some((k) => {
        if (raw.has(k)) return true;
        if (/\d/.test(k)) return false;
        return [...raw.values()].some((e) => {
          const t = nameTokens(e.name);
          return t.length === 1 && t[0].length >= 4 && (k.startsWith(t[0]) || k.endsWith(t[0]));
        });
      });
      if (covered) continue;
      seenUrls.add(url);
      const key = p.key || keys[0];
      if (!key || raw.has(key)) continue;
      raw.set(key, {
        key, name: p.name || key.charAt(0).toUpperCase() + key.slice(1), categoryId: null,
        iconUrl: url, hiRes: true, itemCount: 0, installed: 0, enabled: 0,
      });
    }
  }

  // merge one-word entries into the unique two-word entry they belong to
  const redirect = new Map<string, string>();
  const entriesArr = [...raw.values()];
  for (const s of entriesArr) {
    if (nameTokens(s.name).length !== 1) continue;
    const cands = entriesArr.filter((t) => t !== s && nameTokens(t.name).length === 2 && sameCharacter(s.name, t.name));
    if (cands.length !== 1) continue;
    const t = cands[0];
    redirect.set(s.key, t.key);
    t.installed += s.installed;
    t.enabled += s.enabled;
    const sBusier = s.itemCount > t.itemCount;
    if (t.categoryId === null && s.categoryId !== null) {
      // only the short name is a GB category: take its id (and keep the fuller display name)
      t.categoryId = s.categoryId;
      t.itemCount = s.itemCount;
    } else if (t.categoryId !== null && s.categoryId !== null) {
      // both are GB categories: keep the busier one's id/name, counts are summed
      if (sBusier) { t.categoryId = s.categoryId; t.name = s.name; }
      t.itemCount += s.itemCount;
    }
    if (!t.hiRes && s.hiRes) { t.iconUrl = s.iconUrl; t.hiRes = true; }
    else if (!t.iconUrl && s.iconUrl) { t.iconUrl = s.iconUrl; t.hiRes = s.hiRes; }
    raw.delete(s.key);
  }

  const byModId = new Map<string, string>();
  for (const [id, k] of rawByMod) byModId.set(id, redirect.get(k) ?? k);
  const list = [...raw.values()].sort((a, b) => a.name.localeCompare(b.name, "ru"));
  return { list, byKey: raw, byModId };
}

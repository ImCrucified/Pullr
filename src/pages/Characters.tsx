// Персонажи — библиотека модов, сгруппированная по персонажам.
import { useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { AlertTriangle, ExternalLink, Search } from "lucide-react";
import { api } from "../api";
import { useConflicts, useGbCharacters, useMods } from "../hooks";
import { useGame } from "../store";
import { Badge, Button, Card, Empty, Input, PageHeader, Spinner, Switch } from "../components/ui";
import { cn, errorText, fileUrl, GAME_META } from "../lib/utils";
import type { GbCharacter, InstalledMod } from "../types";

interface Group {
  key: string;
  name: string;
  icon: string | null;
  categoryId: number | null;
  itemCount: number;
  mods: InstalledMod[];
}

/** Нормализация для сравнения имён: нижний регистр, без пробелов и пунктуации. */
function norm(s: string): string {
  return s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
}

function matches(modCharacter: string, characterName: string): boolean {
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
 * character's name (or its first word, for names like "Hoshimi Miyabi" / "Miyabi") among the
 * words of the mod name/folder. Longest matching name wins to avoid "Ye" vs "Yelan" style clashes.
 */
function assignCharacter(mod: InstalledMod, chars: GbCharacter[]): GbCharacter | null {
  if (mod.character) {
    const exact = chars.find((c) => norm(c.name) === norm(mod.character!));
    if (exact) return exact;
    const loose = chars.filter((c) => matches(mod.character!, c.name));
    if (loose.length) return loose.sort((a, b) => b.name.length - a.name.length)[0];
  }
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

export default function Characters() {
  const game = useGame();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const charsQ = useGbCharacters(game);
  const modsQ = useMods(game);
  const conflictsQ = useConflicts(game);

  const [search, setSearch] = useState("");
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const mods = modsQ.data ?? [];

  const conflicted = useMemo(() => {
    const s = new Set<string>();
    for (const c of conflictsQ.data ?? []) {
      if (c.ignored) continue;
      for (const id of c.mods) s.add(id);
    }
    return s;
  }, [conflictsQ.data]);

  const groups = useMemo<Group[]>(() => {
    const list: Group[] = [];
    const used = new Set<string>();
    const gbChars = charsQ.data ?? [];

    if (gbChars.length > 0) {
      const byCat = new Map<number, InstalledMod[]>();
      for (const m of mods) {
        const c = assignCharacter(m, gbChars);
        if (!c) continue;
        used.add(m.id);
        byCat.set(c.categoryId, [...(byCat.get(c.categoryId) ?? []), m]);
      }
      for (const c of gbChars) {
        const ms = byCat.get(c.categoryId) ?? [];
        list.push({
          key: `gb:${c.categoryId}`,
          name: c.name,
          icon: c.iconUrl,
          categoryId: c.categoryId,
          itemCount: c.itemCount,
          mods: ms,
        });
      }
    } else {
      // Оффлайн / нет списка GB — группируем установленные моды по mod.character.
      const byChar = new Map<string, InstalledMod[]>();
      for (const m of mods) {
        if (!m.character) continue;
        const arr = byChar.get(m.character) ?? [];
        arr.push(m);
        byChar.set(m.character, arr);
      }
      for (const [name, ms] of byChar) {
        for (const m of ms) used.add(m.id);
        list.push({ key: `char:${name}`, name, icon: null, categoryId: null, itemCount: 0, mods: ms });
      }
    }

    const other = mods.filter((m) => !used.has(m.id));
    if (other.length > 0) {
      list.push({ key: "other", name: "Другое / UI", icon: null, categoryId: null, itemCount: 0, mods: other });
    }

    list.sort((a, b) => {
      const ai = a.mods.length > 0 ? 0 : 1;
      const bi = b.mods.length > 0 ? 0 : 1;
      if (ai !== bi) return ai - bi;
      return a.name.localeCompare(b.name, "ru");
    });
    return list;
  }, [charsQ.data, mods]);

  const q = norm(search.trim());
  const visible = useMemo(
    () => (q ? groups.filter((g) => norm(g.name).includes(q)) : groups),
    [groups, q],
  );
  const selected = useMemo(
    () => (selectedKey ? groups.find((g) => g.key === selectedKey) ?? null : null),
    [groups, selectedKey],
  );

  async function toggle(mod: InstalledMod, enabled: boolean) {
    setErr(null);
    setBusyId(mod.id);
    try {
      await api.setModEnabled(game, mod.id, enabled);
      await Promise.all([
        qc.invalidateQueries({ queryKey: ["mods", game] }),
        qc.invalidateQueries({ queryKey: ["conflicts", game] }),
        qc.invalidateQueries({ queryKey: ["games"] }),
      ]);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusyId(null);
    }
  }

  const enabledCount = selected ? selected.mods.filter((m) => m.enabled).length : 0;

  return (
    <div>
      <PageHeader title="Персонажи" subtitle="Моды по персонажам" />

      <div className="mb-4 flex flex-wrap items-center gap-3">
        <Input
          icon={<Search />}
          placeholder="Поиск персонажа…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          className="w-full sm:w-64"
        />
      </div>

      {err && (
        <div className="mb-4 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>
      )}

      {modsQ.isLoading ? (
        <div className="flex justify-center py-20"><Spinner /></div>
      ) : modsQ.isError ? (
        <div className="rounded-lg border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
          {errorText(modsQ.error)}
        </div>
      ) : (
        <div className="flex flex-col items-start gap-4 lg:flex-row">
          <div className="min-w-0 flex-1">
            {charsQ.isError && (
              <div className="mb-3 rounded-lg border border-warn/40 bg-warn/10 px-3 py-2 text-xs text-warn">
                Не удалось получить список персонажей с GameBanana — показаны только установленные моды.
              </div>
            )}
            {visible.length === 0 ? (
              <Empty
                icon={<Search />}
                title={mods.length === 0 ? "Модов пока нет" : "Персонажи не найдены"}
                hint={
                  mods.length === 0
                    ? "Установите моды — они появятся здесь, сгруппированные по персонажам."
                    : "Попробуйте изменить запрос."
                }
              />
            ) : (
              <div className="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-4">
                {visible.map((g) => {
                  const hasEnabledConflict = g.mods.some((m) => m.enabled && conflicted.has(m.id));
                  const installed = g.mods.length;
                  return (
                    <button
                      key={g.key}
                      type="button"
                      onClick={() => setSelectedKey(selectedKey === g.key ? null : g.key)}
                      className={cn(
                        "flex flex-col items-center gap-2 rounded-xl border bg-panel p-3 text-center transition-colors cursor-pointer",
                        selectedKey === g.key ? "border-accent" : "border-line hover:border-accent/60",
                        hasEnabledConflict && "ring-1 ring-warn/60",
                      )}
                    >
                      {g.icon ? (
                        <img src={g.icon} alt="" loading="lazy" className="size-20 rounded-xl object-cover bg-panel-2" />
                      ) : (
                        <div
                          className={cn(
                            "grid size-20 place-items-center rounded-xl bg-gradient-to-br text-2xl font-bold text-white/70",
                            GAME_META[game].gradient,
                          )}
                        >
                          {(g.name || "?").trim().charAt(0).toUpperCase()}
                        </div>
                      )}
                      <div className="w-full truncate text-sm font-medium" title={g.name}>{g.name}</div>
                      <div className="text-xs text-muted">
                        Установлено: {installed}
                        {g.categoryId !== null && <> · На GB: {g.itemCount}</>}
                      </div>
                      {hasEnabledConflict && <Badge tone="warn">Конфликт</Badge>}
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {selected && (
            <aside className="w-full shrink-0 lg:w-80">
              <Card className="p-4">
                <div className="flex items-center gap-3">
                  {selected.icon ? (
                    <img src={selected.icon} alt="" className="size-12 rounded-xl object-cover bg-panel-2" />
                  ) : (
                    <div
                      className={cn(
                        "grid size-12 place-items-center rounded-xl bg-gradient-to-br text-lg font-bold text-white/70",
                        GAME_META[game].gradient,
                      )}
                    >
                      {(selected.name || "?").trim().charAt(0).toUpperCase()}
                    </div>
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-semibold" title={selected.name}>{selected.name}</div>
                    <div className="text-xs text-muted">
                      Установлено: {selected.mods.length}
                      {selected.categoryId !== null && <> · На GB: {selected.itemCount}</>}
                    </div>
                  </div>
                  <button
                    type="button"
                    aria-label="Закрыть"
                    onClick={() => setSelectedKey(null)}
                    className="text-muted hover:text-text cursor-pointer"
                  >
                    ✕
                  </button>
                </div>

                {enabledCount >= 2 && (
                  <div className="mt-3 flex items-start gap-2 rounded-lg border border-warn/40 bg-warn/10 p-2.5 text-xs text-warn">
                    <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                    <span>Включено несколько модов на одного персонажа — они могут конфликтовать</span>
                  </div>
                )}

                <div className="mt-3 space-y-2">
                  {selected.mods.length === 0 ? (
                    <div className="py-4 text-center text-sm text-muted">Модов не установлено.</div>
                  ) : (
                    selected.mods.map((m) => (
                      <div
                        key={m.id}
                        className="flex items-center gap-2 rounded-lg border border-line bg-panel-2/60 p-2"
                      >
                        {fileUrl(m.preview) ?? m.thumbnailUrl ? (
                          <img
                            src={fileUrl(m.preview) ?? m.thumbnailUrl ?? undefined}
                            alt=""
                            loading="lazy"
                            className={cn(
                              "size-9 shrink-0 rounded object-cover bg-bg",
                              !m.enabled && "opacity-60 grayscale",
                            )}
                          />
                        ) : (
                          <div className="grid size-9 shrink-0 place-items-center rounded bg-bg text-xs font-bold text-muted">
                            {(m.name || "?").trim().charAt(0).toUpperCase()}
                          </div>
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-xs font-medium" title={m.name}>{m.name}</div>
                          {m.enabled && conflicted.has(m.id) && (
                            <Badge tone="danger" className="mt-0.5">Конфликт</Badge>
                          )}
                        </div>
                        <Switch
                          checked={m.enabled}
                          disabled={busyId === m.id}
                          onChange={(v) => void toggle(m, v)}
                        />
                      </div>
                    ))
                  )}
                </div>

                {selected.categoryId !== null && (
                  <Button
                    className="mt-3 w-full"
                    onClick={() => navigate(`/store?category=${selected.categoryId}`)}
                  >
                    <ExternalLink className="size-4" /> Найти ещё на GameBanana
                  </Button>
                )}
              </Card>
            </aside>
          )}
        </div>
      )}
    </div>
  );
}

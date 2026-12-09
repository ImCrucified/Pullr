// Клавиши мода: список биндов из .ini, смена клавиши и выключение отдельных биндов.
import { Fragment, useEffect, useMemo, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Keyboard, Pencil } from "lucide-react";
import { api } from "../api";
import { Button, Modal, Spinner } from "./ui";
import { cn, errorText } from "../lib/utils";
import type { GameId, InstalledMod, KeySite } from "../types";

const CODE_TO_VK: Record<string, string> = {
  Enter: "vk_return", NumpadEnter: "vk_return", Escape: "vk_escape", Tab: "vk_tab", Space: "vk_space",
  Backspace: "vk_back", Delete: "vk_delete", Insert: "vk_insert", Home: "vk_home", End: "vk_end",
  PageUp: "vk_prior", PageDown: "vk_next", CapsLock: "vk_capital", Pause: "vk_pause", ScrollLock: "vk_scroll",
  PrintScreen: "vk_snapshot", ContextMenu: "vk_apps", NumLock: "vk_numlock",
  Semicolon: "vk_oem_1", Slash: "vk_oem_2", Backquote: "vk_oem_3", BracketLeft: "vk_oem_4", Backslash: "vk_oem_5",
  BracketRight: "vk_oem_6", Quote: "vk_oem_7", Equal: "vk_oem_plus", Minus: "vk_oem_minus", Comma: "vk_oem_comma",
  Period: "vk_oem_period", IntlBackslash: "vk_oem_102",
  NumpadAdd: "vk_add", NumpadSubtract: "vk_subtract", NumpadMultiply: "vk_multiply", NumpadDivide: "vk_divide",
  NumpadDecimal: "vk_decimal",
};

/**
 * Map a KeyboardEvent to a 3DMigoto key string, e.g. "ctrl alt vk_f5" / "no_modifiers x".
 * Uses the physical key (`code`), so the keyboard layout and Shift do not change the result.
 */
export function keyEventToMigoto(e: KeyboardEvent): string | null {
  const c = e.code;
  if (/^(Control|Alt|Shift|Meta|OS)(Left|Right)?$/.test(c) || ["Control", "Alt", "Shift", "Meta"].includes(e.key)) return null;
  let name: string | null = null;
  if (/^Key[A-Z]$/.test(c)) name = c.slice(3).toLowerCase();
  else if (/^Digit\d$/.test(c)) name = c.slice(5);
  else if (/^F([1-9]|1\d|2[0-4])$/.test(c)) name = `vk_${c.toLowerCase()}`;
  else if (c.startsWith("Arrow")) name = `vk_${c.slice(5).toLowerCase()}`;
  else if (/^Numpad\d$/.test(c)) name = `vk_numpad${c.slice(6)}`;
  else name = CODE_TO_VK[c] ?? null;
  if (!name) return null;
  const mods = [e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift"].filter(Boolean) as string[];
  return mods.length ? `${mods.join(" ")} ${name}` : `no_modifiers ${name}`;
}

const PUNCT_KEY: Record<string, string> = {
  ";": "oem_1", "/": "oem_2", "`": "oem_3", "[": "oem_4", "\\": "oem_5", "]": "oem_6",
  "'": "oem_7", "=": "oem_plus", "-": "oem_minus", ",": "oem_comma", ".": "oem_period",
};
const MODS = ["ctrl", "alt", "shift"];
const MOD_ALIAS: Record<string, string> = {
  control: "ctrl", lcontrol: "ctrl", rcontrol: "ctrl", menu: "alt", lmenu: "alt", rmenu: "alt", lshift: "shift", rshift: "shift",
};

/** 3DMigoto takes key names with and without the VK_ prefix: "F1" == "VK_F1". */
function canonKey(token: string): string {
  const name = token.startsWith("vk_") ? token.slice(3) : token;
  return PUNCT_KEY[name] ?? MOD_ALIAS[name] ?? name;
}

/** Mirror of the backend's `KeyBind`: modifiers that must be held, ones that must not, the key. */
interface Bind { held: Set<string>; excluded: Set<string>; key: string }

function parseBind(raw: string): Bind {
  const held = new Set<string>();
  const excluded = new Set<string>();
  const keys: string[] = [];
  for (const t of raw.toLowerCase().split(/\s+/).filter(Boolean)) {
    if (t === "no_modifiers") MODS.forEach((m) => excluded.add(m));
    else if (t.startsWith("no_")) { const m = canonKey(t.slice(3)); if (MODS.includes(m)) excluded.add(m); }
    else { const k = canonKey(t); if (MODS.includes(k)) held.add(k); else keys.push(k); }
  }
  // "no_ctrl ctrl x" can never fire as written: read it as "ctrl x"
  for (const m of held) excluded.delete(m);
  return { held, excluded, key: keys.join(" ") };
}

/**
 * Can one key press fire both bindings? Modifiers a binding does not mention are not checked by
 * 3DMigoto: "1" fires on Ctrl+1 too, "no_ctrl 1" does not. Same rule as the backend.
 */
export function keysOverlap(a: string, b: string): boolean {
  const x = parseBind(a);
  const y = parseBind(b);
  if (x.key !== y.key || (x.held.size === 0 && !x.key)) return false;
  const fires = (bind: Bind, chord: Set<string>) =>
    [...bind.held].every((m) => chord.has(m)) && ![...bind.excluded].some((m) => chord.has(m));
  return [x.held, y.held].some((chord) => fires(x, chord) && fires(y, chord));
}

const VK_NAMES: Record<string, string> = {
  return: "Enter", escape: "Esc", tab: "Tab", space: "Space", back: "Backspace", delete: "Del", insert: "Ins",
  home: "Home", end: "End", prior: "PgUp", next: "PgDn", up: "↑", down: "↓", left: "←", right: "→",
  oem_1: ";", oem_2: "/", oem_3: "`", oem_4: "[", oem_5: "\\", oem_6: "]", oem_7: "'",
  oem_plus: "=", oem_minus: "-", oem_comma: ",", oem_period: ".", add: "Num +", subtract: "Num −",
  multiply: "Num *", divide: "Num /", decimal: "Num .", lbutton: "ЛКМ", rbutton: "ПКМ", mbutton: "СКМ",
  lshift: "Left Shift", rshift: "Right Shift", lcontrol: "Left Ctrl", rcontrol: "Right Ctrl", lmenu: "Left Alt", rmenu: "Right Alt",
  capital: "Caps Lock", pause: "Pause", scroll: "Scroll Lock", snapshot: "PrtSc", apps: "Menu", numlock: "Num Lock",
  oem_102: "\\", xbutton1: "Мышь 4", xbutton2: "Мышь 5",
};

/** "no_modifiers ctrl VK_F5" -> ["Ctrl", "F5"]. */
function keyCaps(raw: string): string[] {
  return raw
    .split(/\s+/)
    .filter((t) => t && !/^no_/i.test(t))
    .map((t) => {
      const l = t.toLowerCase();
      if (l === "ctrl" || l === "alt" || l === "shift") return l[0].toUpperCase() + l.slice(1);
      const vk = l.startsWith("vk_") ? l.slice(3) : null;
      if (vk !== null) {
        if (VK_NAMES[vk]) return VK_NAMES[vk];
        if (/^f\d+$/.test(vk)) return vk.toUpperCase();
        if (vk.startsWith("numpad")) return `Num ${vk.slice(6)}`;
        return vk.toUpperCase();
      }
      if (l.startsWith("xb_")) return `Геймпад ${t.slice(3)}`;
      return t.length === 1 ? t.toUpperCase() : t;
    });
}

function Keys({ raw, muted }: { raw: string; muted?: boolean }) {
  const caps = keyCaps(raw);
  if (!caps.length) return <span className="text-xs text-muted">не задана</span>;
  return (
    <span className="inline-flex flex-wrap items-center gap-1">
      {caps.map((c, i) => (
        <Fragment key={i}>
          {i > 0 && <span className="text-[11px] text-muted">+</span>}
          <kbd
            className={cn(
              "min-w-7 rounded-md border border-b-2 px-1.5 py-0.5 text-center font-mono text-[12px] font-semibold",
              muted ? "border-line bg-panel-2/50 text-muted line-through" : "border-line bg-panel-2 text-text",
            )}
          >
            {c}
          </kbd>
        </Fragment>
      ))}
    </span>
  );
}

/** "KeySwapOutfit" -> "Outfit", "Key.4" -> "4"; a bare "Key" falls back to the variable name. */
function sectionLabel(s: KeySite): string {
  const clean = (x: string) =>
    x.replace(/^[._\s-]+/, "").replace(/[_.-]+/g, " ").replace(/([a-z])([A-Z])/g, "$1 $2").replace(/\s+/g, " ").trim();
  let name = clean(s.section.replace(/^key/i, ""));
  const noSwap = clean(name.replace(/^swap/i, ""));
  if (noSwap) name = noSwap;
  if ((!name || /^\d+$/.test(name)) && s.variable) name = clean(s.variable.replace(/^swap/i, "")) || name;
  name = name || s.section;
  return name.charAt(0).toUpperCase() + name.slice(1);
}

const plural = (n: number, one: string, few: string, many: string) => {
  const m10 = n % 10, m100 = n % 100;
  return m10 === 1 && m100 !== 11 ? one : m10 >= 2 && m10 <= 4 && (m100 < 12 || m100 > 14) ? few : many;
};

/** What pressing the key does, in words: "переключает 10 вариантов", "пока зажата"... */
function actionText(s: KeySite): string | null {
  const parts: string[] = [];
  const a = s.action ?? "activate";
  if (a === "cycle") {
    parts.push(s.states && s.states > 1 ? `переключает ${s.states} ${plural(s.states, "вариант", "варианта", "вариантов")} по кругу` : "переключает вариант");
  } else if (a === "toggle") parts.push("включает / выключает");
  else if (a === "hold") parts.push("работает, пока зажата");
  if (s.field === "back") parts.push("назад по списку");
  if (s.conditional) parts.push("когда персонаж на экране");
  return parts.length ? parts.join(" · ") : null;
}

const siteId = (s: KeySite) => `${s.iniPath}:${s.line}`;

function Switch({ on, disabled, onChange, label }: { on: boolean; disabled?: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={() => onChange(!on)}
      className={cn(
        "relative h-6 w-11 shrink-0 rounded-full border transition-colors cursor-pointer disabled:opacity-50",
        on ? "border-accent bg-accent" : "border-line bg-panel-2",
      )}
    >
      <span className={cn("absolute top-0.5 size-4.5 rounded-full shadow transition-all", on ? "left-[22px] bg-on-accent" : "left-0.5 bg-white/80")} />
    </button>
  );
}

export default function RebindModal({
  game, mod, siblings, onClose,
}: { game: GameId; mod: InstalledMod | null; siblings: InstalledMod[]; onClose: () => void }) {
  const qc = useQueryClient();
  const sitesQ = useQuery({
    queryKey: ["key-sites", game, mod?.id],
    queryFn: () => api.conflictKeySites(game, mod!.id),
    enabled: !!mod,
  });
  /** Row being rebound and the captured value (null while waiting for a key press). */
  const [editing, setEditing] = useState<{ id: string; value: string | null } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [warn, setWarn] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => { setEditing(null); setWarn(null); setErr(null); }, [mod?.id]);

  const capturing = editing !== null && editing.value === null;
  useEffect(() => {
    if (!capturing) return;
    const h = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") { setEditing(null); return; }
      const v = keyEventToMigoto(e);
      if (v) setEditing((cur) => (cur ? { ...cur, value: v } : cur));
    };
    window.addEventListener("keydown", h, true);
    return () => window.removeEventListener("keydown", h, true);
  }, [capturing]);

  // Warn if another enabled mod (same character for character pages) already uses the new key.
  const newValue = editing?.value ?? null;
  useEffect(() => {
    setWarn(null);
    if (!newValue || !mod) return;
    let dead = false;
    const own = (sitesQ.data ?? []).filter((x) => siteId(x) !== editing?.id && !x.disabled && keysOverlap(x.raw, newValue));
    const others = siblings.filter((m) => m.id !== mod.id && m.enabled && m.keyCount > 0);
    Promise.all(others.map((m) => api.conflictKeySites(game, m.id).then((s) => [m, s] as const).catch(() => [m, [] as KeySite[]] as const)))
      .then((res) => {
        if (dead) return;
        const hit = res.filter(([, s]) => s.some((x) => !x.disabled && keysOverlap(x.raw, newValue))).map(([m]) => m.name);
        const where = [
          ...(own.length ? [`в этом же моде (${own.map(sectionLabel).join(", ")})`] : []),
          ...hit,
        ];
        if (where.length) setWarn(`Эта клавиша уже занята: ${where.join("; ")}. Нажатие сработает в обоих местах.`);
      });
    return () => { dead = true; };
  }, [newValue, mod, siblings, game, sitesQ.data, editing?.id]);

  async function run(id: string, action: () => Promise<void>) {
    setBusy(id);
    setErr(null);
    try {
      await action();
      await qc.invalidateQueries({ queryKey: ["key-sites", game] });
      await qc.invalidateQueries({ queryKey: ["conflicts", game] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  const save = (s: KeySite) =>
    newValue && run(siteId(s), async () => {
      await api.rebindKey(game, mod!.id, s.iniPath, s.line, newValue);
      setEditing(null);
    });
  const toggle = (s: KeySite, enabled: boolean) =>
    run(siteId(s), () => api.setKeyEnabled(game, mod!.id, s.iniPath, s.line, enabled));

  const sites = useMemo(() => sitesQ.data ?? [], [sitesQ.data]);
  const multiFile = new Set(sites.map((s) => s.iniPath)).size > 1;

  return (
    <Modal
      open={!!mod}
      onClose={() => !capturing && onClose()}
      wide
      title={mod ? `Клавиши: ${mod.name}` : "Клавиши"}
      footer={<Button variant="ghost" onClick={onClose} disabled={busy !== null}>Готово</Button>}
    >
      {sitesQ.isLoading ? (
        <div className="flex justify-center py-6"><Spinner /></div>
      ) : sitesQ.isError ? (
        <div className="text-sm text-danger">{errorText(sitesQ.error)}</div>
      ) : sites.length === 0 ? (
        <div className="flex flex-col items-center gap-2 py-6 text-sm text-muted">
          <Keyboard className="size-6" /> В этом моде нет клавиш.
        </div>
      ) : (
        <div className="space-y-3">
          <p className="text-xs text-muted">
            Выключенная клавиша просто перестаёт работать, остальное в моде остаётся как есть. Изменения подхватятся
            после перезагрузки модов в игре (F10) или перезапуска.
          </p>
          <div className="space-y-2">
            {sites.map((s) => {
              const id = siteId(s);
              const isEditing = editing?.id === id;
              return (
                <div
                  key={id}
                  className={cn(
                    "rounded-xl border p-3 transition-colors",
                    isEditing ? "border-accent bg-accent/10" : "border-line bg-panel-2/60",
                  )}
                >
                  <div className="flex items-center gap-3">
                    <div className="min-w-0 flex-1">
                      <div className={cn("truncate text-sm font-semibold", s.disabled && "text-muted")} title={`[${s.section}] ${s.field} — ${s.iniPath}:${s.line}`}>
                        {sectionLabel(s)}
                      </div>
                      <div className="truncate text-[11px] text-muted">
                        {s.disabled ? "выключена" : actionText(s) ?? "срабатывает при нажатии"}
                        {multiFile && <span title={s.iniPath}> · {s.iniPath}</span>}
                      </div>
                    </div>
                    {isEditing ? (
                      editing.value ? (
                        <Keys raw={editing.value} />
                      ) : (
                        <span className="animate-pulse text-xs text-accent">Нажмите клавишу… Esc — отмена</span>
                      )
                    ) : (
                      <Keys raw={s.raw} muted={s.disabled} />
                    )}
                    {isEditing ? (
                      <div className="flex items-center gap-1.5">
                        <Button size="sm" variant="ghost" onClick={() => setEditing(null)} disabled={busy === id}>Отмена</Button>
                        <Button size="sm" variant="primary" onClick={() => void save(s)} loading={busy === id} disabled={!editing.value}>
                          Сохранить
                        </Button>
                      </div>
                    ) : (
                      <div className="flex items-center gap-2">
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() => { setErr(null); setEditing({ id, value: null }); }}
                          disabled={busy !== null || capturing}
                          title="Назначить другую клавишу"
                        >
                          <Pencil className="size-3.5" /> Изменить
                        </Button>
                        <Switch
                          on={!s.disabled}
                          disabled={busy !== null || capturing}
                          onChange={(v) => void toggle(s, v)}
                          label={s.disabled ? "Включить клавишу" : "Выключить клавишу"}
                        />
                      </div>
                    )}
                  </div>
                  {isEditing && warn && (
                    <div className="mt-2 rounded-lg border border-warn/40 bg-warn/10 p-2 text-xs text-warn">{warn}</div>
                  )}
                </div>
              );
            })}
          </div>
          {err && <div className="text-sm text-danger break-words">{err}</div>}
        </div>
      )}
    </Modal>
  );
}

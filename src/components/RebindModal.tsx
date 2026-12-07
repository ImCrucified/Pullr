// Перебинд клавиши мода: выбираем место в .ini, нажимаем новую клавишу.
import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import { Button, Modal, Spinner } from "./ui";
import { cn, errorText } from "../lib/utils";
import type { GameId, InstalledMod, KeySite } from "../types";

/** Map a KeyboardEvent to a 3DMigoto key string, e.g. "ctrl alt vk_f5" / "no_modifiers x". */
export function keyEventToMigoto(e: KeyboardEvent): string | null {
  const k = e.key;
  if (["Control", "Alt", "Shift", "Meta"].includes(k)) return null;
  let name: string | null = null;
  if (/^F([1-9]|1\d|2[0-4])$/.test(k)) name = `vk_${k.toLowerCase()}`;
  else if (k.startsWith("Arrow")) name = `vk_${k.slice(5).toLowerCase()}`;
  else if (e.code.startsWith("Numpad")) {
    const c = e.code.slice(6);
    const map: Record<string, string> = { Add: "add", Subtract: "subtract", Multiply: "multiply", Divide: "divide", Decimal: "decimal" };
    name = `vk_numpad${map[c] ?? c.toLowerCase()}`;
  } else if (/^[a-z0-9]$/i.test(k)) name = k.toLowerCase();
  else if (/^Key[A-Z]$/.test(e.code)) name = e.code.slice(3).toLowerCase();
  else if (/^Digit\d$/.test(e.code)) name = e.code.slice(5);
  else {
    const map: Record<string, string> = {
      Enter: "vk_return", Escape: "vk_escape", Tab: "vk_tab", " ": "vk_space", Backspace: "vk_back",
      Delete: "vk_delete", Insert: "vk_insert", Home: "vk_home", End: "vk_end", PageUp: "vk_prior", PageDown: "vk_next",
    };
    name = map[k] ?? null;
  }
  if (!name) return null;
  const mods = [e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift"].filter(Boolean) as string[];
  return mods.length ? `${mods.join(" ")} ${name}` : `no_modifiers ${name}`;
}

const normKey = (s: string) => s.toLowerCase().replace(/no_modifiers/g, "").replace(/\s+/g, " ").trim();

export default function RebindModal({
  game, mod, siblings, onClose,
}: { game: GameId; mod: InstalledMod | null; siblings: InstalledMod[]; onClose: () => void }) {
  const qc = useQueryClient();
  const sitesQ = useQuery({
    queryKey: ["key-sites", game, mod?.id],
    queryFn: () => api.conflictKeySites(game, mod!.id),
    enabled: !!mod,
  });
  const [site, setSite] = useState<KeySite | null>(null);
  const [capturing, setCapturing] = useState(false);
  const [value, setValue] = useState<string | null>(null);
  const [warn, setWarn] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => { setSite(null); setValue(null); setWarn(null); setErr(null); setCapturing(false); }, [mod?.id]);

  useEffect(() => {
    if (!capturing) return;
    const h = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") { setCapturing(false); return; }
      const v = keyEventToMigoto(e);
      if (!v) return;
      setValue(v);
      setCapturing(false);
    };
    window.addEventListener("keydown", h, true);
    return () => window.removeEventListener("keydown", h, true);
  }, [capturing]);

  // warn if another enabled mod of the same character already uses this key
  useEffect(() => {
    setWarn(null);
    if (!value || !mod) return;
    let dead = false;
    const others = siblings.filter((m) => m.id !== mod.id && m.enabled);
    Promise.all(others.map((m) => api.conflictKeySites(game, m.id).then((s) => [m, s] as const).catch(() => [m, [] as KeySite[]] as const)))
      .then((res) => {
        if (dead) return;
        const hit = res.filter(([, s]) => s.some((x) => normKey(x.normalized || x.raw) === normKey(value)));
        if (hit.length) setWarn(`Эта клавиша уже используется: ${hit.map(([m]) => m.name).join(", ")}`);
      });
    return () => { dead = true; };
  }, [value, mod, siblings, game]);

  async function apply() {
    if (!mod || !site || !value) return;
    setBusy(true);
    setErr(null);
    try {
      await api.rebindKey(game, mod.id, site.iniPath, site.line, value);
      await qc.invalidateQueries({ queryKey: ["conflicts", game] });
      await qc.invalidateQueries({ queryKey: ["key-sites", game] });
      onClose();
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      open={!!mod}
      onClose={onClose}
      title={mod ? `Перебиндить: ${mod.name}` : "Перебиндить"}
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={busy}>Отмена</Button>
          <Button variant="primary" onClick={() => void apply()} loading={busy} disabled={!site || !value}>Применить</Button>
        </>
      }
    >
      {sitesQ.isLoading ? (
        <div className="flex justify-center py-6"><Spinner /></div>
      ) : sitesQ.isError ? (
        <div className="text-sm text-danger">{errorText(sitesQ.error)}</div>
      ) : (sitesQ.data ?? []).length === 0 ? (
        <div className="text-sm text-muted">В этом моде не найдено клавиш для перебинда.</div>
      ) : (
        <div className="space-y-3">
          <div className="text-xs text-muted">Выберите клавишу мода:</div>
          <div className="space-y-1.5">
            {sitesQ.data!.map((s) => (
              <button
                key={`${s.iniPath}:${s.line}`}
                type="button"
                onClick={() => setSite(s)}
                className={cn(
                  "w-full rounded-lg border p-2 text-left text-xs cursor-pointer",
                  site === s ? "border-accent bg-accent/10" : "border-line bg-panel-2/60 hover:border-accent/60",
                )}
              >
                <div className="font-medium break-all">[{s.section}] {s.field} = {s.raw}</div>
                <div className="text-muted break-all">{s.iniPath}:{s.line}</div>
              </button>
            ))}
          </div>
          <div className="flex items-center gap-2">
            <Button size="sm" onClick={() => setCapturing(true)} disabled={!site}>
              {capturing ? "Нажмите клавишу… (Esc — отмена)" : "Захватить клавишу"}
            </Button>
            {value && <code className="rounded bg-panel-2 px-2 py-1 text-xs">{value}</code>}
          </div>
          {warn && <div className="rounded-lg border border-warn/40 bg-warn/10 p-2 text-xs text-warn">{warn}</div>}
          {err && <div className="text-sm text-danger break-words">{err}</div>}
        </div>
      )}
    </Modal>
  );
}

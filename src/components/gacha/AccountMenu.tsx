// Account switcher for the pull history: pick the shown account, rename / delete it, and choose
// which account new data (sync / import) is saved to.
import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, Pencil, Plus, Trash2, UserRound } from "lucide-react";
import { cn, timeAgo } from "../../lib/utils";
import type { GachaAccount } from "../../types";

export const accountName = (a: GachaAccount) => a.label || `UID ${a.uid}`;

export default function AccountMenu({
  accounts, active, target, onSelect, onTarget, onRename, onDelete, onCreate,
}: {
  accounts: GachaAccount[];
  active: GachaAccount | null;
  /** null = save to the account whose uid comes with the data */
  target: string | null;
  onSelect: (uid: string) => void;
  onTarget: (uid: string | null) => void;
  onRename: (a: GachaAccount) => void;
  onDelete: (a: GachaAccount) => void;
  onCreate: () => void;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const h = (e: MouseEvent) => { if (!root.current?.contains(e.target as Node)) setOpen(false); };
    const k = (e: KeyboardEvent) => { if (e.key === "Escape") setOpen(false); };
    document.addEventListener("mousedown", h);
    document.addEventListener("keydown", k);
    return () => { document.removeEventListener("mousedown", h); document.removeEventListener("keydown", k); };
  }, [open]);

  const targetAcc = accounts.find((a) => a.uid === target) ?? null;

  return (
    <div ref={root} className="relative">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex h-10 min-w-56 items-center gap-2.5 rounded-lg border border-line bg-panel px-3 text-left text-sm hover:border-accent/60 cursor-pointer"
      >
        <UserRound className="size-4 shrink-0 text-accent" />
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium leading-tight">{active ? accountName(active) : "Нет аккаунтов"}</span>
          {active?.label && <span className="block truncate text-[11px] leading-tight text-muted">UID {active.uid}</span>}
        </span>
        <ChevronDown className="size-4 shrink-0 text-muted" />
      </button>

      {open && (
        <div className="absolute left-0 top-full z-40 mt-1.5 w-80 overflow-hidden rounded-xl border border-line bg-panel shadow-[0_16px_40px_-12px_rgb(0_0_0/0.7)]">
          <div className="px-3 pb-1 pt-3 text-[10.5px] font-semibold uppercase tracking-[0.12em] text-muted/70">Показывать</div>
          <div className="max-h-64 overflow-auto px-1.5 pb-1.5">
            {accounts.length === 0 && <div className="px-2 py-3 text-xs text-muted">Аккаунтов пока нет</div>}
            {accounts.map((a) => (
              <div key={a.uid} className={cn("group flex items-center gap-2 rounded-lg px-2 py-1.5", a.uid === active?.uid ? "bg-panel-2" : "hover:bg-panel-2/60")}>
                <button
                  type="button"
                  className="flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer"
                  onClick={() => { onSelect(a.uid); setOpen(false); }}
                >
                  <Check className={cn("size-3.5 shrink-0 text-accent", a.uid !== active?.uid && "invisible")} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm">{accountName(a)}</span>
                    <span className="block truncate text-[11px] text-muted">
                      {a.label ? `UID ${a.uid} · ` : ""}{a.total} круток · {a.lastSync ? `обновлено ${timeAgo(a.lastSync)}` : "не обновлялся"}
                    </span>
                  </span>
                </button>
                <button type="button" title="Переименовать" aria-label="Переименовать" onClick={() => { onRename(a); setOpen(false); }}
                  className="rounded-md p-1.5 text-muted opacity-0 hover:bg-line hover:text-text group-hover:opacity-100 cursor-pointer">
                  <Pencil className="size-3.5" />
                </button>
                <button type="button" title="Удалить" aria-label="Удалить" onClick={() => { onDelete(a); setOpen(false); }}
                  className="rounded-md p-1.5 text-muted opacity-0 hover:bg-danger/15 hover:text-danger group-hover:opacity-100 cursor-pointer">
                  <Trash2 className="size-3.5" />
                </button>
              </div>
            ))}
          </div>

          <div className="border-t border-line px-3 pb-1 pt-3 text-[10.5px] font-semibold uppercase tracking-[0.12em] text-muted/70">
            Сохранять новые данные в
          </div>
          <div className="px-1.5 pb-1.5">
            <TargetRow checked={target === null} onClick={() => onTarget(null)} title="Аккаунт из данных" hint="По UID из истории — по умолчанию" />
            {accounts.map((a) => (
              <TargetRow key={a.uid} checked={target === a.uid} onClick={() => onTarget(a.uid)} title={accountName(a)} hint={a.label ? `UID ${a.uid}` : undefined} />
            ))}
            <button
              type="button"
              onClick={() => { onCreate(); setOpen(false); }}
              className="mt-0.5 flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-sm text-accent-2 hover:bg-panel-2 cursor-pointer"
            >
              <Plus className="size-3.5" /> Добавить аккаунт…
            </button>
          </div>
          {targetAcc && (
            <div className="border-t border-line bg-panel-2/50 px-3 py-2 text-[11px] text-muted">
              Новые крутки будут записаны в «{accountName(targetAcc)}», даже если UID в данных другой.
            </div>
          )}
        </div>
      )}
    </div>
  );
}

function TargetRow({ checked, onClick, title, hint }: { checked: boolean; onClick: () => void; title: string; hint?: string }) {
  return (
    <button type="button" onClick={onClick} className="flex w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left hover:bg-panel-2 cursor-pointer">
      <span className={cn("grid size-3.5 shrink-0 place-items-center rounded-full border", checked ? "border-accent" : "border-line")}>
        {checked && <span className="size-1.5 rounded-full bg-accent" />}
      </span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm">{title}</span>
        {hint && <span className="block truncate text-[11px] text-muted">{hint}</span>}
      </span>
    </button>
  );
}

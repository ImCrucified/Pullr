// Shared UI primitives. Pages should compose these instead of inventing new styles.
import { Check, ChevronDown, Loader2, Search, Users } from "lucide-react";
import { createPortal } from "react-dom";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ButtonHTMLAttributes, type InputHTMLAttributes, type ReactNode } from "react";
import { cn } from "../lib/utils";
import { normAny, searchKeys } from "../lib/charMerge";

type Variant = "primary" | "secondary" | "ghost" | "danger";

export function Button({
  variant = "secondary", size = "md", className, loading, children, ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant; size?: "sm" | "md"; loading?: boolean }) {
  return (
    <button
      {...rest}
      disabled={rest.disabled || loading}
      className={cn(
        "inline-flex items-center justify-center gap-2 rounded-lg font-medium transition-colors disabled:opacity-50 disabled:pointer-events-none cursor-pointer",
        size === "sm" ? "h-8 px-3 text-xs" : "h-9 px-4 text-sm",
        variant === "primary" && "bg-accent text-on-accent font-semibold hover:bg-accent-2",
        variant === "secondary" && "bg-panel-2 border border-line text-text hover:bg-line",
        variant === "ghost" && "text-muted hover:text-text hover:bg-panel-2",
        variant === "danger" && "bg-danger/15 text-danger border border-danger/30 hover:bg-danger/25",
        className,
      )}
    >
      {loading && <Loader2 className="size-4 animate-spin" />}
      {children}
    </button>
  );
}

export function Input({ className, icon, ...rest }: InputHTMLAttributes<HTMLInputElement> & { icon?: ReactNode }) {
  return (
    <div className={cn("relative flex items-center", className)}>
      {icon && <span className="absolute left-3 text-muted [&>svg]:size-4">{icon}</span>}
      <input
        {...rest}
        className={cn(
          "h-9 w-full rounded-lg bg-panel border border-line px-3 text-sm text-text placeholder:text-muted outline-none focus:border-accent",
          icon && "pl-9",
        )}
      />
    </div>
  );
}

export function Switch({ checked, onChange, disabled }: { checked: boolean; onChange: (v: boolean) => void; disabled?: boolean }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={(e) => { e.stopPropagation(); onChange(!checked); }}
      className={cn(
        "relative h-5 w-9 rounded-full transition-colors cursor-pointer disabled:opacity-50",
        checked ? "bg-accent" : "bg-line",
      )}
    >
      <span className={cn("absolute top-0.5 size-4 rounded-full transition-all", checked ? "left-[18px] bg-on-accent" : "left-0.5 bg-white")} />
    </button>
  );
}

export function Badge({ children, tone = "default", className, overlay }: { children: ReactNode; tone?: "default" | "accent" | "ok" | "warn" | "danger"; className?: string; /** solid backing for badges placed over images */ overlay?: boolean }) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium",
        tone === "default" && "bg-panel-2 text-muted border border-line",
        tone === "accent" && "bg-accent/12 text-accent",
        tone === "ok" && "bg-ok/15 text-ok",
        tone === "warn" && "bg-warn/15 text-warn",
        tone === "danger" && "bg-danger/15 text-danger",
        overlay && "bg-bg/85 backdrop-blur-sm border border-white/10 shadow-sm",
        overlay && tone === "danger" && "bg-danger text-white border-danger",
        overlay && tone === "warn" && "bg-warn text-bg border-warn",
        overlay && tone === "ok" && "bg-ok text-bg border-ok",
        className,
      )}
    >
      {children}
    </span>
  );
}

export function Card({ children, className, onClick }: { children: ReactNode; className?: string; onClick?: () => void }) {
  return (
    <div
      onClick={onClick}
      className={cn("rounded-xl bg-panel border border-line overflow-hidden", onClick && "lift cursor-pointer hover:border-accent/50 hover:bg-panel-2", className)}
    >
      {children}
    </div>
  );
}

export function Spinner({ className }: { className?: string }) {
  return <Loader2 className={cn("size-5 animate-spin text-muted", className)} />;
}

export function Empty({ icon, title, hint, action }: { icon?: ReactNode; title: string; hint?: string; action?: ReactNode }) {
  return (
    <div className="flex min-h-[calc(100vh-17rem)] flex-col items-center justify-center gap-2 py-10 text-center">
      {icon && (
        <div className="mb-3 grid size-16 place-items-center rounded-2xl bg-panel-2 text-muted [&>svg]:size-7">
          {icon}
        </div>
      )}
      <div className="text-base font-semibold">{title}</div>
      {hint && <div className="max-w-md text-sm text-muted">{hint}</div>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

/** Pullr mark: a "P" whose bowl is a pull-arrow, in a chamfered accent tile. */
export function PullrLogo({ size = 36, className }: { size?: number; className?: string }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 40 40"
      role="img"
      aria-label="Pullr"
      className={cn("shrink-0", className)}
    >
      <defs>
        <linearGradient id="pullr-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="var(--color-accent-2)" />
          <stop offset="1" stopColor="var(--color-accent)" />
        </linearGradient>
      </defs>
      <path d="M9 0H40V31L31 40H0V9Z" fill="url(#pullr-g)" />
      <path d="M13 31V9h9.5a6.5 6.5 0 0 1 0 13H13" fill="none" stroke="var(--color-on-accent)" strokeWidth="4.2" strokeLinejoin="miter" />
      <path d="M21 26.5h8L25 31h-4z" fill="var(--color-on-accent)" />
    </svg>
  );
}

export function PageHeader({ title, subtitle, actions }: { title: string; subtitle?: string; actions?: ReactNode }) {
  return (
    <div className="mb-6 flex items-end justify-between gap-4">
      <div>
        <h1 className="text-2xl font-semibold leading-tight tracking-tight">{title}</h1>
        {subtitle && <p className="mt-1 text-sm text-muted">{subtitle}</p>}
      </div>
      {actions && <div className="flex items-center gap-2">{actions}</div>}
    </div>
  );
}

export function Tabs<T extends string>({ value, onChange, items }: { value: T; onChange: (v: T) => void; items: { value: T; label: ReactNode; count?: number }[] }) {
  return (
    <div className="flex gap-1 rounded-lg bg-panel border border-line p-1 w-fit">
      {items.map((it) => (
        <button
          key={it.value}
          onClick={() => onChange(it.value)}
          className={cn(
            "px-3 h-7 rounded-md text-xs font-medium flex items-center gap-1.5 cursor-pointer",
            value === it.value ? "bg-panel-2 text-text shadow-[inset_0_-2px_0_var(--color-accent)]" : "text-muted hover:text-text",
          )}
        >
          {it.label}
          {it.count !== undefined && <span className="text-[10px] text-muted">({it.count})</span>}
        </button>
      ))}
    </div>
  );
}

export function Select<T extends string | number>({ value, onChange, options, className }: { value: T; onChange: (v: T) => void; options: { value: T; label: string; disabled?: boolean }[]; className?: string }) {
  return (
    <select
      value={String(value)}
      onChange={(e) => {
        const o = options.find((o) => String(o.value) === e.target.value);
        if (o) onChange(o.value);
      }}
      className={cn("h-9 rounded-lg bg-panel border border-line px-3 text-sm text-text outline-none focus:border-accent cursor-pointer", className)}
    >
      {options.map((o) => (
        <option key={String(o.value)} value={String(o.value)} disabled={o.disabled}>{o.label}</option>
      ))}
    </select>
  );
}

/** Rounded accent checkbox; the real input stays for keyboard and screen readers. */
export function Checkbox({ checked, onChange, disabled, className }: { checked: boolean; onChange: (checked: boolean) => void; disabled?: boolean; className?: string }) {
  return (
    <span className={cn("relative inline-grid size-5 shrink-0 place-items-center", className)}>
      <input
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
        className="peer absolute inset-0 m-0 cursor-pointer appearance-none rounded-md border-[1.5px] border-muted/50 bg-panel-2 transition-colors hover:border-accent/70 checked:border-accent checked:bg-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent disabled:cursor-not-allowed disabled:opacity-50"
      />
      <Check
        strokeWidth={3.5}
        className="pointer-events-none relative size-3.5 scale-50 text-bg opacity-0 transition-all duration-150 peer-checked:scale-100 peer-checked:opacity-100"
      />
    </span>
  );
}

/** Centered modal dialog. */
/** Open modals, last = topmost: Esc closes only the dialog on top. */
const modalStack: symbol[] = [];

export function Modal({ open, onClose, title, children, footer, wide }: { open: boolean; onClose: () => void; title: string; children: ReactNode; footer?: ReactNode; wide?: boolean }) {
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  // a text selection dragged out of the dialog must not close it: only a click that starts on the backdrop does
  const downOnBackdrop = useRef(false);
  useEffect(() => {
    if (!open) return;
    const id = Symbol("modal");
    modalStack.push(id);
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || modalStack[modalStack.length - 1] !== id) return;
      e.preventDefault();
      closeRef.current();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      modalStack.splice(modalStack.indexOf(id), 1);
    };
  }, [open]);
  if (!open) return null;
  // Portal: inside a scrolled / animated page "fixed" would be centred on the whole content, off-screen.
  return createPortal(
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
      onMouseDown={(e) => { downOnBackdrop.current = e.target === e.currentTarget; }}
      onClick={(e) => { if (downOnBackdrop.current && e.target === e.currentTarget) onClose(); }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className={cn("w-full rounded-2xl bg-panel border border-line shadow-[0_24px_48px_-16px_rgb(0_0_0/0.7)]", wide ? "max-w-3xl" : "max-w-lg")}
      >
        <div className="px-5 py-4 border-b border-line text-[15px] font-semibold">{title}</div>
        <div className={cn("p-5 overflow-auto", wide ? "max-h-[70vh]" : "max-h-[60vh]")}>{children}</div>
        {footer && <div className="px-5 py-3 border-t border-line flex justify-end gap-2">{footer}</div>}
      </div>
    </div>,
    document.body,
  );
}

/** Character portrait. hiRes -> full-size cover; GB icon (small) -> natural size on a tinted tile, never upscaled. */
export function CharAvatar({ name, src, hiRes, size, className }: { name: string; src?: string | null; hiRes: boolean; size: number; className?: string }) {
  const [failed, setFailed] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const imgRef = useRef<HTMLImageElement>(null);
  // reset on src change, then re-check: a cached image may already be complete (its load event is not re-fired)
  useLayoutEffect(() => {
    setFailed(false);
    const img = imgRef.current;
    setLoaded(!!img && img.complete && img.naturalWidth > 0);
  }, [src]);
  // fail-safe: never keep the image invisible forever
  useEffect(() => {
    if (loaded || failed || !src) return;
    const t = setTimeout(() => setLoaded(true), 4000);
    return () => clearTimeout(t);
  }, [src, loaded, failed]);
  const radius = size >= 48 ? "rounded-xl" : "rounded-md";
  const box = { width: size, height: size };
  const tint = "bg-[color-mix(in_oklab,var(--color-accent)_14%,var(--color-panel-2))]";
  const initial = (
    <div
      style={box}
      className={cn("grid shrink-0 place-items-center font-display font-bold text-accent/70", tint, radius, className)}
    >
      <span style={{ fontSize: Math.max(10, size * 0.4) }}>{(name || "?").trim().charAt(0).toUpperCase()}</span>
    </div>
  );
  if (!src || failed) return initial;
  const fade = cn("transition-opacity duration-300", loaded ? "opacity-100" : "opacity-0");
  return (
    <div style={box} className={cn("relative grid shrink-0 place-items-center overflow-hidden", tint, radius, className)}>
      {!loaded && <div aria-hidden className={cn("shimmer absolute inset-0", radius)} />}
      <img ref={imgRef} src={src} alt="" decoding="async" onLoad={() => setLoaded(true)} onError={() => setFailed(true)}
        style={hiRes ? box : { maxWidth: Math.min(64, size), maxHeight: Math.min(64, size) }}
        className={cn(hiRes ? "object-cover object-top" : "object-contain", fade, radius)} />
    </div>
  );
}

export interface PickerChar { key: string | number; name: string; iconUrl: string | null; hiRes: boolean; count?: number }

/** Searchable character dropdown. value = key of the selected character, or null for "all". */
export function CharacterPicker<K extends string | number>({
  value, onChange, options, allLabel = "Все персонажи", extra, className, onCustom, fallbackLabel, placeholder,
}: {
  value: K | null;
  onChange: (v: K | null) => void;
  options: (PickerChar & { key: K })[];
  /** label of the "everything" row (value null); null hides the row */
  allLabel?: string | null;
  /** extra rows after the list (e.g. "Без персонажа") */
  extra?: { key: K; name: string }[];
  className?: string;
  /** when set, typing a name that is not in the list offers a «Использовать "<text>"» row */
  onCustom?: (text: string) => void;
  /** label for a value that is in neither options nor extra (e.g. a typed custom name) */
  fallbackLabel?: string;
  /** button text when value is null and there is no "all" row */
  placeholder?: string;
}) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [hi, setHi] = useState(0);
  const [pos, setPos] = useState<{ left: number; width: number; top?: number; bottom?: number } | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  // The popup is portalled (position: fixed) so scrollable modal bodies never clip it.
  useLayoutEffect(() => {
    if (!open || !root.current) return;
    const place = () => {
      const r = root.current!.getBoundingClientRect();
      const width = Math.max(r.width, 288);
      const left = Math.min(r.left, window.innerWidth - width - 8);
      const below = window.innerHeight - r.bottom;
      if (below < 340 && r.top > below) setPos({ left, width, bottom: window.innerHeight - r.top + 4 });
      else setPos({ left, width, top: r.bottom + 4 });
    };
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const h = (e: MouseEvent) => {
      const t = e.target as Node;
      if (!root.current?.contains(t) && !pop.current?.contains(t)) setOpen(false);
    };
    document.addEventListener("mousedown", h);
    return () => document.removeEventListener("mousedown", h);
  }, [open]);

  const CUSTOM = "__custom__";
  const rows = useMemo(() => {
    const t = q.trim().toLowerCase();
    const keys = searchKeys(q);
    const hit = (name: string) => !t || name.toLowerCase().includes(t) || keys.some((k) => normAny(name).includes(k));
    const filtered = options.filter((o) => hit(o.name));
    const ex = (extra ?? []).filter((e) => hit(e.name));
    const custom =
      onCustom && t && !options.some((o) => o.name.toLowerCase() === t)
        ? [{ key: CUSTOM as unknown as K | null, name: `Использовать «${q.trim()}»`, iconUrl: null, hiRes: false, count: undefined as number | undefined, all: false, custom: true }]
        : [];
    return [
      ...(allLabel && (!t || allLabel.toLowerCase().includes(t)) ? [{ key: null as K | null, name: allLabel, iconUrl: null, hiRes: false, count: undefined as number | undefined, all: true, custom: false }] : []),
      ...ex.map((e) => ({ key: e.key as K | null, name: e.name, iconUrl: null, hiRes: false, count: undefined as number | undefined, all: true, custom: false })),
      ...filtered.map((o) => ({ ...o, key: o.key as K | null, all: false, custom: false })),
      ...custom,
    ];
  }, [options, extra, q, allLabel, onCustom]);

  useEffect(() => setHi(0), [q, open]);
  useEffect(() => {
    listRef.current?.querySelector<HTMLElement>(`[data-i="${hi}"]`)?.scrollIntoView({ block: "nearest" });
  }, [hi]);

  const cur = value === null ? null : options.find((o) => o.key === value) ?? null;
  const curExtra = value === null ? null : (extra ?? []).find((e) => e.key === value) ?? null;
  const label = cur?.name ?? curExtra?.name ?? (value !== null ? fallbackLabel ?? String(value) : allLabel ?? placeholder ?? "Выберите…");
  const pickRow = (r: (typeof rows)[number]) => {
    if (r.custom) onCustom?.(q.trim());
    else onChange(r.key);
    setOpen(false);
    setQ("");
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") { e.preventDefault(); setHi((i) => Math.min(rows.length - 1, i + 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setHi((i) => Math.max(0, i - 1)); }
    else if (e.key === "Enter") { e.preventDefault(); if (rows[hi]) pickRow(rows[hi]); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); setOpen(false); }
  };

  return (
    <div ref={root} className={cn("relative", className)}>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex h-9 w-full min-w-44 items-center gap-2 rounded-lg bg-panel border border-line px-2.5 text-sm text-text hover:border-accent/60 focus:border-accent outline-none cursor-pointer"
      >
        {cur ? <CharAvatar name={cur.name} src={cur.iconUrl} hiRes={cur.hiRes} size={24} /> : <Users className="size-4 text-muted" />}
        <span className="min-w-0 flex-1 truncate text-left">{label}</span>
        <ChevronDown className="size-4 text-muted" />
      </button>
      {open && pos && createPortal(
        <div
          ref={pop}
          style={{ position: "fixed", left: pos.left, width: pos.width, top: pos.top, bottom: pos.bottom }}
          className="z-[70] max-w-[92vw] overflow-hidden rounded-xl border border-line bg-panel shadow-2xl"
          onKeyDown={onKey}
        >
          <div className="relative border-b border-line p-2">
            <Search className="absolute left-4 top-1/2 size-4 -translate-y-1/2 text-muted" />
            <input
              autoFocus
              value={q}
              onChange={(e) => setQ(e.target.value)}
              placeholder="Поиск персонажа…"
              className="h-8 w-full rounded-md bg-panel-2 border border-line pl-8 pr-2 text-sm outline-none focus:border-accent placeholder:text-muted"
            />
          </div>
          <div ref={listRef} className="max-h-72 overflow-auto p-1">
            {rows.length === 0 && <div className="px-3 py-4 text-center text-xs text-muted">Ничего не найдено</div>}
            {rows.map((r, i) => (
              <button
                key={String(r.key)}
                type="button"
                data-i={i}
                onMouseEnter={() => setHi(i)}
                onClick={() => pickRow(r)}
                className={cn("flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-sm cursor-pointer", i === hi && "bg-panel-2", r.custom && "text-accent-2")}
              >
                {r.all || r.custom
                  ? <span className="grid size-6 place-items-center text-muted"><Users className="size-4" /></span>
                  : <CharAvatar name={r.name} src={r.iconUrl} hiRes={r.hiRes} size={24} />}
                <span className="min-w-0 flex-1 truncate">{r.name}</span>
                {r.count !== undefined && <span className="text-xs text-muted">{r.count}</span>}
                {!r.custom && r.key === value && <Check className="size-3.5 text-accent" />}
              </button>
            ))}
          </div>
        </div>,
        document.body,
      )}
    </div>
  );
}

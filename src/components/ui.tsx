// Shared UI primitives. Pages should compose these instead of inventing new styles.
import { Loader2 } from "lucide-react";
import type { ButtonHTMLAttributes, InputHTMLAttributes, ReactNode } from "react";
import { cn } from "../lib/utils";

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
        variant === "primary" && "bg-accent text-white hover:bg-accent-2",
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
      <span className={cn("absolute top-0.5 size-4 rounded-full bg-white transition-all", checked ? "left-[18px]" : "left-0.5")} />
    </button>
  );
}

export function Badge({ children, tone = "default", className, overlay }: { children: ReactNode; tone?: "default" | "accent" | "ok" | "warn" | "danger"; className?: string; /** solid backing for badges placed over images */ overlay?: boolean }) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium",
        tone === "default" && "bg-panel-2 text-muted border border-line",
        tone === "accent" && "bg-accent/20 text-accent-2",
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
      className={cn("rounded-xl bg-panel border border-line overflow-hidden", onClick && "cursor-pointer hover:border-accent/60 transition-colors", className)}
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
    <div className="flex flex-col items-center justify-center gap-2 py-16 text-center">
      {icon && <div className="text-muted [&>svg]:size-10 mb-2">{icon}</div>}
      <div className="text-base font-medium">{title}</div>
      {hint && <div className="text-sm text-muted max-w-md">{hint}</div>}
      {action && <div className="mt-3">{action}</div>}
    </div>
  );
}

export function PageHeader({ title, subtitle, actions }: { title: string; subtitle?: string; actions?: ReactNode }) {
  return (
    <div className="flex items-end justify-between gap-4 mb-5">
      <div>
        <h1 className="text-2xl font-bold">{title}</h1>
        {subtitle && <p className="text-sm text-muted mt-0.5">{subtitle}</p>}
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
            value === it.value ? "bg-panel-2 text-text" : "text-muted hover:text-text",
          )}
        >
          {it.label}
          {it.count !== undefined && <span className="text-[10px] text-muted">({it.count})</span>}
        </button>
      ))}
    </div>
  );
}

export function Select<T extends string | number>({ value, onChange, options, className }: { value: T; onChange: (v: T) => void; options: { value: T; label: string }[]; className?: string }) {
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
        <option key={String(o.value)} value={String(o.value)}>{o.label}</option>
      ))}
    </select>
  );
}

/** Centered modal dialog. */
export function Modal({ open, onClose, title, children, footer }: { open: boolean; onClose: () => void; title: string; children: ReactNode; footer?: ReactNode }) {
  if (!open) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm" onClick={onClose}>
      <div className="w-full max-w-lg rounded-2xl bg-panel border border-line shadow-2xl" onClick={(e) => e.stopPropagation()}>
        <div className="px-5 py-4 border-b border-line font-semibold">{title}</div>
        <div className="p-5 max-h-[60vh] overflow-auto">{children}</div>
        {footer && <div className="px-5 py-3 border-t border-line flex justify-end gap-2">{footer}</div>}
      </div>
    </div>
  );
}

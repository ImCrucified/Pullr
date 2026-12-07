import { NavLink, useNavigate } from "react-router-dom";
import { AlertTriangle, Download, Gamepad2, LayoutDashboard, Layers, Library, Settings, Store, Users } from "lucide-react";
import type { ReactNode } from "react";
import { cn, GAME_META } from "../lib/utils";
import { useConflicts, useDownloads, useMods } from "../hooks";
import { useGame } from "../store";

function Item({ to, icon, label, badge, tone }: { to: string; icon: ReactNode; label: string; badge?: number; tone?: "accent" | "danger" }) {
  return (
    <NavLink
      to={to}
      end={to === "/store" ? false : undefined}
      className={({ isActive }) =>
        cn(
          "flex items-center gap-3 rounded-lg px-3 h-9 text-sm transition-colors [&>svg]:size-4",
          isActive ? "bg-accent/15 text-text border border-accent/30" : "text-muted hover:text-text hover:bg-panel-2",
        )
      }
    >
      {icon}
      <span className="flex-1">{label}</span>
      {!!badge && (
        <span className={cn("text-[10px] rounded-md px-1.5 py-0.5 font-semibold", tone === "danger" ? "bg-danger/20 text-danger" : "bg-accent/25 text-accent-2")}>
          {badge}
        </span>
      )}
    </NavLink>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="space-y-1">
      <div className="px-3 pt-4 pb-1 text-[11px] uppercase tracking-wider text-muted/70">{title}</div>
      {children}
    </div>
  );
}

export default function Sidebar() {
  const game = useGame();
  const navigate = useNavigate();
  const mods = useMods(game).data ?? [];
  const conflicts = (useConflicts(game).data ?? []).filter((c) => !c.ignored);
  const active = (useDownloads().data ?? []).filter((d) => d.status !== "done" && d.status !== "error");

  return (
    <aside className="w-60 shrink-0 bg-panel/60 border-r border-line flex flex-col">
      <button onClick={() => navigate("/")} className="flex items-center gap-3 px-4 h-16 border-b border-line cursor-pointer text-left">
        <div className="size-9 rounded-xl grid place-items-center font-black text-bg" style={{ background: GAME_META[game].accent }}>
          G
        </div>
        <div>
          <div className="font-bold leading-tight">GachaMods</div>
          <div className="text-[11px] text-muted">v0.1 · XXMI + GameBanana</div>
        </div>
      </button>
      <nav className="flex-1 overflow-auto px-3 pb-4">
        <Section title="Общее">
          <Item to="/dashboard" icon={<LayoutDashboard />} label="Главная" />
          <Item to="/downloads" icon={<Download />} label="Загрузки" badge={active.length} />
          <Item to="/settings" icon={<Settings />} label="Настройки" />
        </Section>
        <Section title="Моды">
          <Item to="/library" icon={<Library />} label="Библиотека" badge={mods.length} />
          <Item to="/characters" icon={<Users />} label="Персонажи" />
          <Item to="/store" icon={<Store />} label="Магазин" />
          <Item to="/conflicts" icon={<AlertTriangle />} label="Конфликты" badge={conflicts.length} tone="danger" />
          <Item to="/profiles" icon={<Layers />} label="Профили" />
        </Section>
      </nav>
      <button onClick={() => navigate("/")} className="m-3 flex items-center gap-2 rounded-lg border border-line px-3 h-9 text-sm text-muted hover:text-text cursor-pointer">
        <Gamepad2 className="size-4" /> Сменить игру
      </button>
    </aside>
  );
}

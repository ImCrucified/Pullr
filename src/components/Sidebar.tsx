import { NavLink, useNavigate } from "react-router-dom";
import { AlertTriangle, Download, LayoutDashboard, LayoutGrid, Layers, Library, Settings, Users } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "../lib/utils";
import { useConflicts, useDownloads, useMods } from "../hooks";
import { useGame } from "../store";

/** Chamfer mirrored for a right-hand sidebar: cuts top-right and bottom-left. */
const MIRRORED_CHAMFER = "polygon(0 0, calc(100% - 10px) 0, 100% 10px, 100% 100%, 10px 100%, 0 calc(100% - 10px))";

function Item({ to, icon, label, badge, tone }: { to: string; icon: ReactNode; label: string; badge?: number; tone?: "danger" }) {
  return (
    <NavLink
      to={to}
      className={({ isActive }) =>
        cn(
          "group relative flex items-center gap-3 px-3 h-9 text-[13.5px] transition-colors [&_svg]:size-[17px]",
          isActive
            ? "text-text [&_svg]:text-accent"
            : "rounded-md text-muted hover:text-text hover:bg-panel-2",
        )
      }
    >
      {({ isActive }) => (
        <>
          {isActive && (
            <>
              <span className="absolute inset-0 bg-accent/12" style={{ clipPath: MIRRORED_CHAMFER }} />
              <span className="absolute right-0 top-1.5 bottom-1.5 w-[3px] bg-accent" />
            </>
          )}
          <span className="relative flex flex-1 items-center gap-3">
            {icon}
            <span className="flex-1">{label}</span>
          </span>
          {!!badge && (
            <span
              className={cn(
                "relative min-w-5 px-1.5 text-center text-[11px] font-semibold tabular-nums rounded",
                tone === "danger" ? "bg-danger/20 text-danger" : "bg-panel-2 text-muted group-hover:text-text",
              )}
            >
              {badge}
            </span>
          )}
        </>
      )}
    </NavLink>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="space-y-0.5">
      <div className="px-3 pt-5 pb-1.5 text-xs text-muted/70">{title}</div>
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
    <aside className="w-60 shrink-0 border-l border-line bg-panel/50 flex flex-col">
      <button onClick={() => navigate("/")} className="flex items-center gap-3 px-4 h-16 border-b border-line cursor-pointer text-left" title="Выбрать игру">
        <div className="chamfer size-9 grid place-items-center bg-accent font-display font-bold text-on-accent">G</div>
        <div>
          <div className="font-display text-[15px] font-semibold leading-tight">Pullr</div>
          <div className="text-[11px] text-muted">версия 0.1</div>
        </div>
      </button>
      <nav className="flex-1 overflow-auto px-3 pb-4">
        <Section title="Моды">
          <Item to="/dashboard" icon={<LayoutDashboard />} label="Главная" />
          <Item to="/library" icon={<Library />} label="Библиотека" badge={mods.length} />
          <Item to="/characters" icon={<Users />} label="Персонажи" />
          <Item to="/store" icon={<LayoutGrid />} label="Каталог" />
        </Section>
        <Section title="Порядок">
          <Item to="/conflicts" icon={<AlertTriangle />} label="Конфликты" badge={conflicts.length} tone="danger" />
          <Item to="/profiles" icon={<Layers />} label="Профили" />
          <Item to="/downloads" icon={<Download />} label="Загрузки" badge={active.length} />
        </Section>
      </nav>
      <div className="border-t border-line p-3">
        <Item to="/settings" icon={<Settings />} label="Настройки" />
      </div>
    </aside>
  );
}

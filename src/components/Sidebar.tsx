import { NavLink, useNavigate } from "react-router-dom";
import { AlertTriangle, ChevronsUpDown, Download, LayoutDashboard, LayoutGrid, Layers, Library, Settings, Sparkles, Users } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "../lib/utils";
import { useConflicts, useDownloads, useGames, useMods } from "../hooks";
import { GAME_META } from "../lib/utils";
import { PullrLogo } from "./ui";
import GameIcon from "./GameIcon";
import { useGame } from "../store";
import { countMods } from "../lib/modGroups";
import { APP_VERSION } from "../lib/version";

function Item({ to, icon, label, badge, tone }: { to: string; icon: ReactNode; label: string; badge?: number; tone?: "danger" }) {
  return (
    <NavLink
      to={to}
      className={({ isActive }) =>
        cn(
          "group relative flex items-center gap-3 px-3 h-10 text-[13.5px] transition-colors [&_svg]:size-[17px]",
          isActive
            ? "text-text [&_svg]:text-accent"
            : "rounded-lg text-muted hover:text-text hover:bg-panel-2",
        )
      }
    >
      {({ isActive }) => (
        <>
          {isActive && (
            <>
              <span className="absolute inset-0 rounded-lg bg-gradient-to-l from-transparent to-accent/15" />
              <span className="absolute left-0 top-2 bottom-2 w-[3px] rounded-full bg-accent shadow-[0_0_10px_var(--color-accent)]" />
            </>
          )}
          <span className="relative flex flex-1 items-center gap-3">
            {icon}
            <span className="flex-1">{label}</span>
          </span>
          {!!badge && (
            <span
              className={cn(
                "relative min-w-5 px-1.5 py-px text-center text-[11px] font-semibold tabular-nums rounded-md",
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
    <div className="space-y-1">
      <div className="px-3 pt-6 pb-1.5 text-[10.5px] font-semibold uppercase tracking-[0.14em] text-muted/60">{title}</div>
      {children}
    </div>
  );
}

export default function Sidebar() {
  const game = useGame();
  const navigate = useNavigate();
  const info = (useGames().data ?? []).find((g) => g.id === game);
  const mods = useMods(game).data ?? [];
  const modCount = countMods(mods);
  const conflicts = (useConflicts(game).data ?? []).filter((c) => !c.ignored);
  const active = (useDownloads().data ?? []).filter((d) => d.status !== "done" && d.status !== "error");

  return (
    <aside className="w-60 shrink-0 border-l border-line bg-panel/50 flex flex-col">
      <button onClick={() => navigate("/")} className="flex items-center gap-3 px-4 h-16 border-b border-line cursor-pointer text-left" title="Выбрать игру">
        <PullrLogo size={34} />
        <div className="flex items-baseline gap-2">
          <span className="font-display text-[16px] font-semibold leading-tight">Pullr</span>
          <span className="text-[10px] text-muted/70">v{APP_VERSION}</span>
        </div>
      </button>
      <button
        onClick={() => navigate("/")}
        title="Сменить игру"
        className="group relative mx-3 mt-3 flex items-center gap-3 overflow-hidden rounded-xl border border-accent/25 bg-gradient-to-br from-accent/15 to-transparent p-3 text-left cursor-pointer transition-colors hover:border-accent/60"
      >
        <GameIcon game={game} size={40} className="shadow-md shadow-black/40" />
        <div className="min-w-0 flex-1">
          <div className="truncate text-[13px] font-semibold leading-tight">{info?.shortName ?? GAME_META[game].label}</div>
          <div className="mt-0.5 text-[11px] text-muted tabular-nums">
            <span className="text-accent-2">{modCount.enabled}</span> из {modCount.total} модов вкл.
          </div>
        </div>
        <ChevronsUpDown className="size-4 shrink-0 text-muted transition-colors group-hover:text-text" />
      </button>
      <nav className="flex-1 overflow-auto px-3 pb-4">
        <Section title="Моды">
          <Item to="/dashboard" icon={<LayoutDashboard />} label="Главная" />
          <Item to="/library" icon={<Library />} label="Библиотека" badge={modCount.total} />
          <Item to="/characters" icon={<Users />} label="Персонажи" />
          <Item to="/store" icon={<LayoutGrid />} label="Каталог" />
        </Section>
        <Section title="Порядок">
          <Item to="/conflicts" icon={<AlertTriangle />} label="Конфликты" badge={conflicts.length} tone="danger" />
          <Item to="/profiles" icon={<Layers />} label="Профили" />
          <Item to="/downloads" icon={<Download />} label="Загрузки" badge={active.length} />
        </Section>
        <Section title="Игра">
          <Item to="/gacha" icon={<Sparkles />} label="История круток" />
        </Section>
      </nav>
      <div className="border-t border-line p-3">
        <Item to="/settings" icon={<Settings />} label="Настройки" />
      </div>
    </aside>
  );
}

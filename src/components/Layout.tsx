import { useEffect } from "react";
import { Outlet, useLocation, useNavigate } from "react-router-dom";
import { AlertTriangle } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import Sidebar from "./Sidebar";
import TopBar from "./TopBar";
import LaunchDock from "./LaunchDock";
import { events } from "../api";
import { useGameStatus } from "../hooks";
import { useApp, useGame } from "../store";
import { Button } from "./ui";
import type { DownloadTask } from "../types";

/** Slim non-blocking notice: only installing / launching depend on the mods folder. */
function StatusBanner() {
  const game = useGame();
  const { status, blocked } = useGameStatus(game);
  const navigate = useNavigate();
  const { pathname } = useLocation();
  if (!blocked || pathname.startsWith("/settings")) return null;
  return (
    <div
      className="flex items-center gap-3 border-b border-warn/30 bg-warn/10 px-7 py-1.5 text-xs text-warn"
      title={status?.message ?? undefined}
    >
      <AlertTriangle className="size-4 shrink-0" />
      <span className="min-w-0 flex-1 truncate">Папка модов не найдена — установка и запуск недоступны</span>
      <Button size="sm" variant="secondary" className="h-6 px-2.5" onClick={() => navigate("/settings")}>Настройки</Button>
    </div>
  );
}

export default function Layout() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const setGame = useApp((s) => s.setGame);
  const { pathname } = useLocation();

  useEffect(() => {
    const subs = [
      events.onModsChanged((game) => {
        qc.invalidateQueries({ queryKey: ["mods", game] });
        qc.invalidateQueries({ queryKey: ["conflicts", game] });
        qc.invalidateQueries({ queryKey: ["profiles", game] });
        qc.invalidateQueries({ queryKey: ["games"] });
        qc.invalidateQueries({ queryKey: ["game-status", game] });
      }),
      events.onDownloadProgress((t) => {
        qc.setQueryData<DownloadTask[]>(["downloads"], (old = []) => {
          const i = old.findIndex((x) => x.id === t.id);
          if (i === -1) return [t, ...old];
          const copy = [...old];
          copy[i] = t;
          return copy;
        });
        if (t.status === "done") {
          qc.invalidateQueries({ queryKey: ["mods", t.game] });
          qc.invalidateQueries({ queryKey: ["conflicts", t.game] });
          qc.invalidateQueries({ queryKey: ["games"] });
        }
      }),
      events.onDeepLink(({ game, gbId }) => {
        setGame(game);
        navigate(`/store/${gbId}`);
      }),
    ];
    return () => { subs.forEach((p) => p.then((un) => un())); };
  }, [qc, navigate, setGame]);

  return (
    <div className="flex h-full">
      <div className="relative flex-1 flex flex-col min-w-0">
        <TopBar />
        <StatusBanner />
        {/* bottom padding = dock height (~64px) + its offset (24px) + breathing room */}
        <main className="flex-1 overflow-auto px-7 pt-6 pb-32">
          <div key={pathname} className="page-enter">
            <Outlet />
          </div>
        </main>
        <LaunchDock />
      </div>
      <Sidebar />
    </div>
  );
}

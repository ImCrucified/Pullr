import { useEffect } from "react";
import { Outlet, useNavigate } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import Sidebar from "./Sidebar";
import TopBar from "./TopBar";
import { events } from "../api";
import { useApp } from "../store";
import type { DownloadTask } from "../types";

export default function Layout() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const setGame = useApp((s) => s.setGame);

  useEffect(() => {
    const subs = [
      events.onModsChanged((game) => {
        qc.invalidateQueries({ queryKey: ["mods", game] });
        qc.invalidateQueries({ queryKey: ["conflicts", game] });
        qc.invalidateQueries({ queryKey: ["games"] });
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
      <Sidebar />
      <div className="flex-1 flex flex-col min-w-0">
        <TopBar />
        <main className="flex-1 overflow-auto px-7 py-6">
          <Outlet />
        </main>
      </div>
    </div>
  );
}

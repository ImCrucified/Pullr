import { useEffect } from "react";
import { Navigate, Route, Routes, useNavigate } from "react-router-dom";
import { api, events } from "./api";
import Layout from "./components/Layout";
import GameSelect from "./pages/GameSelect";
import Dashboard from "./pages/Dashboard";
import Store from "./pages/Store";
import ModDetail from "./pages/ModDetail";
import Library from "./pages/Library";
import Characters from "./pages/Characters";
import CharacterDetail from "./pages/CharacterDetail";
import Conflicts from "./pages/Conflicts";
import Downloads from "./pages/Downloads";
import Profiles from "./pages/Profiles";
import Settings from "./pages/Settings";
import Gacha from "./pages/Gacha";
import Author from "./pages/Author";
import { useApp } from "./store";
import { useGameTheme } from "./lib/theme";
import type { GameId } from "./types";

export default function App() {
  const game = useApp((s) => s.game);
  const setGame = useApp((s) => s.setGame);
  const navigate = useNavigate();
  useGameTheme(game);

  // pullr:// links work on any page, including game selection and a cold start
  useEffect(() => {
    const open = (link: { game: GameId; gbId: number } | null) => {
      if (!link) return;
      setGame(link.game);
      navigate(`/store/${link.gbId}`);
    };
    void api.takeDeepLink().then(open).catch(() => undefined);
    const sub = events.onDeepLink(() => {
      void api.takeDeepLink().then(open).catch(() => undefined);
    });
    return () => { void sub.then((un) => un()); };
  }, [navigate, setGame]);
  return (
    <Routes>
      <Route path="/" element={<GameSelect />} />
      <Route element={game ? <Layout /> : <Navigate to="/" replace />}>
        <Route path="/dashboard" element={<Dashboard />} />
        <Route path="/store" element={<Store />} />
        <Route path="/store/:gbId" element={<ModDetail />} />
        <Route path="/library" element={<Library />} />
        <Route path="/characters" element={<Characters />} />
        <Route path="/characters/:key" element={<CharacterDetail />} />
        <Route path="/authors/:memberId" element={<Author />} />
        <Route path="/catalog" element={<Navigate to="/store" replace />} />
        <Route path="/conflicts" element={<Conflicts />} />
        <Route path="/downloads" element={<Downloads />} />
        <Route path="/profiles" element={<Profiles />} />
        <Route path="/gacha" element={<Gacha />} />
        <Route path="/settings" element={<Settings />} />
      </Route>
      <Route path="*" element={<Navigate to="/" replace />} />
    </Routes>
  );
}

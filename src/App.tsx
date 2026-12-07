import { Navigate, Route, Routes } from "react-router-dom";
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
import { useApp } from "./store";
import { useGameTheme } from "./lib/theme";

export default function App() {
  const game = useApp((s) => s.game);
  useGameTheme(game);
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

// Настройки — папки модов, XXMI Launcher и параметры магазина.
import { useState, type ReactNode } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, Info } from "lucide-react";
import { api } from "../api";
import { useGames } from "../hooks";
import { Badge, Button, Card, Input, PageHeader, Spinner, Switch } from "../components/ui";
import { cn, errorText } from "../lib/utils";
import type { GameId, GameInfo, Settings as SettingsType } from "../types";

function Section({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <Card className="p-5">
      <div className="mb-4">
        <h2 className="text-base font-semibold">{title}</h2>
        {hint && <p className="mt-0.5 text-xs text-muted">{hint}</p>}
      </div>
      {children}
    </Card>
  );
}

export default function Settings() {
  const qc = useQueryClient();
  const settingsQ = useQuery({ queryKey: ["settings"], queryFn: api.getSettings });
  const gamesQ = useGames();

  const [draft, setDraft] = useState<SettingsType | null>(null);
  const [xxmiDraft, setXxmiDraft] = useState<string | null>(null);
  const [busyDir, setBusyDir] = useState<GameId | null>(null);
  const [saving, setSaving] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const settings = draft ?? settingsQ.data ?? null;
  const games = gamesQ.data ?? [];
  const xxmiFound = gamesQ.data?.[0]?.xxmiFound ?? false;

  async function persist(next: SettingsType) {
    setDraft(next);
    setErr(null);
    setSaving(true);
    try {
      await api.saveSettings(next);
      await Promise.all([
        qc.invalidateQueries({ queryKey: ["settings"] }),
        qc.invalidateQueries({ queryKey: ["games"] }),
      ]);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setSaving(false);
    }
  }

  async function chooseModsDir(game: GameInfo) {
    setErr(null);
    try {
      const picked = await open({ directory: true, title: `Папка модов для ${game.name}` });
      const path = Array.isArray(picked) ? picked[0] : picked;
      if (!path) return;
      setBusyDir(game.id);
      await api.setModsDir(game.id, path);
      await qc.invalidateQueries({ queryKey: ["games"] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusyDir(null);
    }
  }

  async function resetModsDir(id: GameId) {
    setErr(null);
    setBusyDir(id);
    try {
      await api.setModsDir(id, null);
      await qc.invalidateQueries({ queryKey: ["games"] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusyDir(null);
    }
  }

  async function openModsDir(id: GameId) {
    setErr(null);
    try {
      await api.openModFolder(id, null);
    } catch (e) {
      setErr(errorText(e));
    }
  }

  async function chooseXxmiPath() {
    if (!settings) return;
    setErr(null);
    try {
      const picked = await open({ directory: true, title: "Папка XXMI Launcher" });
      const path = Array.isArray(picked) ? picked[0] : picked;
      if (!path) return;
      setXxmiDraft(null);
      await persist({ ...settings, xxmiPath: path });
    } catch (e) {
      setErr(errorText(e));
    }
  }

  function commitXxmiPath() {
    if (!settings) return;
    const value = (xxmiDraft ?? settings.xxmiPath ?? "").trim();
    setXxmiDraft(null);
    if ((settings.xxmiPath ?? "") === value) return;
    void persist({ ...settings, xxmiPath: value || null });
  }

  if (settingsQ.isLoading) {
    return <div className="flex justify-center py-20"><Spinner /></div>;
  }

  if (settingsQ.isError) {
    return (
      <div>
        <PageHeader title="Настройки" />
        <div className="rounded-lg border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
          {errorText(settingsQ.error)}
        </div>
      </div>
    );
  }

  if (!settings) {
    return <div className="flex justify-center py-20"><Spinner /></div>;
  }

  return (
    <div className="max-w-4xl">
      <PageHeader
        title="Настройки"
        subtitle="Папки модов, XXMI Launcher и параметры магазина"
        actions={saving ? <span className="text-xs text-muted">Сохранение…</span> : undefined}
      />

      {err && (
        <div className="mb-4 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>
      )}

      <div className="space-y-5">
        <Section
          title="Папки модов"
          hint="Каталог с папками установленных модов. По умолчанию берётся из XXMI Launcher."
        >
          {gamesQ.isLoading ? (
            <div className="flex justify-center py-8"><Spinner /></div>
          ) : gamesQ.isError ? (
            <div className="rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">
              {errorText(gamesQ.error)}
            </div>
          ) : games.length === 0 ? (
            <div className="py-4 text-sm text-muted">Игры не найдены.</div>
          ) : (
            <div className="divide-y divide-line">
              {games.map((game) => (
                <div
                  key={game.id}
                  className="flex flex-col gap-3 py-3 first:pt-0 last:pb-0 sm:flex-row sm:items-center"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-medium">{game.name}</span>
                      <Badge>{game.importer}</Badge>
                    </div>
                    <div
                      className={cn(
                        "mt-1 truncate font-mono text-xs",
                        game.modsDir ? "text-muted" : "text-danger/80",
                      )}
                      title={game.modsDir ?? undefined}
                    >
                      {game.modsDir ?? "не найдена"}
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    <Button
                      size="sm"
                      loading={busyDir === game.id}
                      onClick={() => void chooseModsDir(game)}
                    >
                      Выбрать…
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={busyDir === game.id || !game.modsDir}
                      onClick={() => void resetModsDir(game.id)}
                    >
                      Сбросить
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={!game.modsDir}
                      onClick={() => void openModsDir(game.id)}
                    >
                      <FolderOpen className="size-3.5" /> Открыть
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </Section>

        <Section
          title="XXMI Launcher"
          hint="Если лаунчер установлен в нестандартное место, укажите его папку."
        >
          <div className="flex flex-col gap-2 sm:flex-row sm:items-start">
            <div className="min-w-0 flex-1">
              <Input
                value={xxmiDraft ?? settings.xxmiPath ?? ""}
                onChange={(e) => setXxmiDraft(e.target.value)}
                onBlur={commitXxmiPath}
                onKeyDown={(e) => {
                  if (e.key === "Enter") e.currentTarget.blur();
                }}
                placeholder="%APPDATA%\XXMI Launcher (авто)"
                className="w-full"
              />
              <div className={cn("mt-1.5 text-xs", xxmiFound ? "text-ok" : "text-warn")}>
                {xxmiFound
                  ? "XXMI Launcher найден"
                  : "XXMI Launcher не найден — укажите папку лаунчера"}
              </div>
            </div>
            <Button onClick={() => void chooseXxmiPath()}>Выбрать…</Button>
          </div>
        </Section>

        <Section title="Магазин" hint="Параметры списка модов с GameBanana.">
          <div className="divide-y divide-line">
            <div className="flex items-center justify-between gap-4 py-3 first:pt-0">
              <div>
                <div className="text-sm font-medium">Не размывать 18+ моды</div>
                <div className="mt-0.5 text-xs text-muted">По умолчанию превью 18+ модов размыты — их можно открыть кликом</div>
              </div>
              <Switch
                checked={settings.showNsfw}
                onChange={(v) => void persist({ ...settings, showNsfw: v })}
              />
            </div>
            <div className="flex items-center justify-between gap-4 py-3 last:pb-0">
              <div>
                <div className="text-sm font-medium">Автоматически проверять обновления</div>
                <div className="mt-0.5 text-xs text-muted">Проверять новые версии модов при запуске</div>
              </div>
              <Switch
                checked={settings.autoCheckUpdates}
                onChange={(v) => void persist({ ...settings, autoCheckUpdates: v })}
              />
            </div>
          </div>
        </Section>

        <Section title="О программе">
          <div className="space-y-3 text-sm">
            <div className="flex items-center justify-between gap-3">
              <span className="text-muted">Версия</span>
              <span className="font-mono">0.1.0</span>
            </div>
            <div className="flex items-start gap-2 rounded-lg border border-line bg-panel-2/50 p-3 text-muted">
              <Info className="mt-0.5 size-4 shrink-0 text-accent-2" />
              <span>
                Ссылки{" "}
                <code className="rounded bg-bg px-1 py-0.5 font-mono text-xs text-text">gachamods://</code>{" "}
                открываются в приложении — установка мода в один клик.
              </span>
            </div>
          </div>
        </Section>
      </div>
    </div>
  );
}

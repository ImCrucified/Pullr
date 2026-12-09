// Настройки — папки модов, XXMI Launcher и параметры каталога.
import { useState, type ReactNode } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { Copy, FolderOpen, Gamepad2, Info, Library, Play, Rocket, Sparkles, type LucideIcon } from "lucide-react";
import { api } from "../api";
import { useGames } from "../hooks";
import { Badge, Button, Card, Input, PageHeader, Select, Spinner, Switch } from "../components/ui";
import GameIcon from "../components/GameIcon";
import { cn, errorText } from "../lib/utils";
import type { GameId, GameInfo, LaunchConfig, Settings as SettingsType } from "../types";
import { APP_VERSION } from "../lib/version";

function LaunchCard({
  game,
  settings,
  persist,
}: {
  game: GameInfo;
  settings: SettingsType;
  persist: (next: SettingsType) => Promise<void>;
}) {
  const qc = useQueryClient();
  const infoQ = useQuery({ queryKey: ["launch-info", game.id], queryFn: () => api.detectLaunch(game.id) });
  const info = infoQ.data;
  const cfg: LaunchConfig = settings.launch?.[game.id] ?? { source: "xxmi" };
  const [appIdDraft, setAppIdDraft] = useState<string | null>(null);
  const [exeDraft, setExeDraft] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<{ tone: "ok" | "danger"; text: string } | null>(null);
  const [manualId, setManualId] = useState(false);
  const steamFound = info ? (info.steamFound ?? info.steam != null) : true;
  const hasManualId = cfg.steamAppId != null;
  // Steam features are usable when Steam found the game, or an App ID was entered by hand
  const steamUsable = steamFound || hasManualId;
  const showAppId = steamFound || manualId || hasManualId;

  async function update(patch: Partial<LaunchConfig>) {
    await persist({ ...settings, launch: { ...(settings.launch ?? {}), [game.id]: { ...cfg, ...patch } } });
    await qc.invalidateQueries({ queryKey: ["launch-info", game.id] });
  }

  function commitAppId() {
    const raw = (appIdDraft ?? "").trim();
    setAppIdDraft(null);
    const n = raw ? Number(raw) : null;
    if (n !== null && (!Number.isInteger(n) || n <= 0)) {
      setMsg({ tone: "danger", text: "Steam App ID должен быть положительным числом" });
      return;
    }
    if ((cfg.steamAppId ?? null) === n) return;
    void update({ steamAppId: n });
  }

  function commitExe() {
    const raw = (exeDraft ?? "").trim();
    setExeDraft(null);
    if ((cfg.gameExe ?? "") === raw) return;
    void update({ gameExe: raw || null });
  }

  async function pickExe() {
    try {
      const picked = await open({ title: `Исполняемый файл ${game.name}`, filters: [{ name: "Программа", extensions: ["exe"] }] });
      const path = Array.isArray(picked) ? picked[0] : picked;
      if (path) {
        setExeDraft(null);
        await update({ gameExe: path });
      }
    } catch (e) {
      setMsg({ tone: "danger", text: errorText(e) });
    }
  }

  async function setOption(enabled: boolean) {
    setBusy(true);
    setMsg(null);
    try {
      await api.setSteamXxmiOption(game.id, enabled);
      setMsg({ tone: "ok", text: enabled ? "Параметр прописан в Steam" : "Параметр убран из Steam" });
      await qc.invalidateQueries({ queryKey: ["launch-info", game.id] });
    } catch (e) {
      setMsg({ tone: "danger", text: errorText(e) });
    } finally {
      setBusy(false);
    }
  }

  async function copyOption() {
    try {
      await navigator.clipboard.writeText(info?.recommendedLaunchOptions ?? "");
      setMsg({ tone: "ok", text: "Параметр скопирован" });
    } catch (e) {
      setMsg({ tone: "danger", text: errorText(e) });
    }
  }

  return (
    <div className="rounded-xl border border-line bg-panel-2/40 p-4">
      <div className="flex flex-wrap items-center gap-3">
        <GameIcon game={game.id} size={28} />
        <span className="min-w-0 flex-1 text-sm font-medium">{game.name}</span>
        <Select<"xxmi" | "steam">
          value={cfg.source}
          onChange={(v) => void update({ source: v })}
          options={[
            { value: "xxmi", label: "XXMI Launcher" },
            { value: "steam", label: steamUsable ? "Steam" : "Steam (не найден)", disabled: !steamUsable },
          ]}
        />
      </div>

      {infoQ.isLoading ? (
        <div className="py-4"><Spinner /></div>
      ) : infoQ.isError ? (
        <div className="mt-3 text-xs text-danger">{errorText(infoQ.error)}</div>
      ) : info ? (
        <div className="mt-3 space-y-1 rounded-lg border border-line bg-panel-2/50 p-3 text-xs">
          <div className="flex gap-2">
            <span className="w-40 shrink-0 text-muted">Steam</span>
            <span className={steamFound ? "text-ok" : "text-muted"}>
              {steamFound
                ? `найден${info.steam ? `, App ID ${info.steam.appId}` : ""}`
                : "Не найдено в Steam"}
            </span>
          </div>
          {info.steam && (
            <div className="flex gap-2">
              <span className="w-40 shrink-0 text-muted">Папка игры</span>
              <span className="min-w-0 truncate font-mono" title={info.steam.installDir}>{info.steam.installDir}</span>
            </div>
          )}
          <div className="flex gap-2">
            <span className="w-40 shrink-0 text-muted">Исполняемый файл</span>
            <span className="min-w-0 truncate font-mono" title={info.gameExe ?? undefined}>{info.gameExe ?? "не найден"}</span>
          </div>
          <div className="flex gap-2">
            <span className="w-40 shrink-0 text-muted">Steam запущен</span>
            <span className={info.steamRunning ? "text-warn" : "text-text"}>{info.steamRunning ? "да" : "нет"}</span>
          </div>
          <div className="flex gap-2">
            <span className="w-40 shrink-0 text-muted">Параметры запуска</span>
            <span className="min-w-0 break-all font-mono">{info.launchOptions || "—"}</span>
          </div>
          {steamFound && info.steamAccount && (
            <div className="flex gap-2">
              <span className="w-40 shrink-0 text-muted">Аккаунт Steam</span>
              <span className="min-w-0 truncate" title={info.steamAccount}>{info.steamAccount}</span>
            </div>
          )}
          <div className="flex gap-2">
            <span className="w-40 shrink-0 text-muted">Параметр XXMI</span>
            <span className={info.xxmiOptionRegistered ? "text-ok" : "text-muted"}>
              {info.xxmiOptionRegistered ? "прописан" : "не прописан"}
            </span>
          </div>
        </div>
      ) : null}

      <div className="mt-3 grid gap-3 sm:grid-cols-2">
        {showAppId ? (
        <label className="block text-xs text-muted">
          Steam App ID
          <Input
            value={appIdDraft ?? (cfg.steamAppId != null ? String(cfg.steamAppId) : "")}
            onChange={(e) => setAppIdDraft(e.target.value)}
            onBlur={commitAppId}
            onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }}
            placeholder={info?.steam ? String(info.steam.appId) + " (авто)" : "авто"}
            className="mt-1 w-full"
          />
        </label>
        ) : (
          <div className="flex items-center text-xs">
            <button type="button" onClick={() => setManualId(true)} className="text-accent-2 underline-offset-2 hover:underline cursor-pointer">
              Указать App ID вручную
            </button>
          </div>
        )}
        <div className="text-xs text-muted">
          Исполняемый файл игры
          <div className="mt-1 flex gap-2">
            <Input
              value={exeDraft ?? cfg.gameExe ?? ""}
              onChange={(e) => setExeDraft(e.target.value)}
              onBlur={commitExe}
              onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }}
              placeholder="авто"
              className="min-w-0 flex-1"
            />
            <Button onClick={() => void pickExe()}>Выбрать…</Button>
          </div>
        </div>
      </div>

      {steamUsable && (
        <>
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <Button size="sm" loading={busy} onClick={() => void setOption(true)}>Прописать параметр XXMI в Steam</Button>
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => void setOption(false)}>Убрать</Button>
            <Button size="sm" variant="secondary" disabled={!info} onClick={() => void copyOption()}>
              <Copy className="size-3.5" /> Скопировать параметр
            </Button>
          </div>
          <div className="mt-2 flex items-start gap-2 text-xs text-warn">
            <Info className="mt-0.5 size-3.5 shrink-0" />
            <span>Перед изменением параметров полностью закройте Steam — иначе он перезапишет файл настроек.</span>
          </div>
        </>
      )}
      {msg && <div className={cn("mt-2 text-xs", msg.tone === "ok" ? "text-ok" : "text-danger")}>{msg.text}</div>}
    </div>
  );
}

function Section({ title, hint, icon: Icon, children }: { title: string; hint?: string; icon: LucideIcon; children: ReactNode }) {
  return (
    <Card className="p-5">
      <div className="mb-4 flex items-start gap-3">
        <div className="grid size-9 shrink-0 place-items-center rounded-lg text-accent [background:color-mix(in_oklab,var(--color-accent)_14%,transparent)]">
          <Icon className="size-[18px]" />
        </div>
        <div className="min-w-0">
          <h2 className="font-display text-[15px] font-semibold leading-tight">{title}</h2>
          {hint && <p className="mt-1 text-xs text-muted">{hint}</p>}
        </div>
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
    } catch (e) {
      setErr(errorText(e));
    } finally {
      // The draft only bridges the save: afterwards the saved settings are the truth again,
      // otherwise a later save would send stale fields (e.g. a mods folder changed meanwhile).
      await Promise.all([
        qc.invalidateQueries({ queryKey: ["settings"] }),
        qc.invalidateQueries({ queryKey: ["games"] }),
        qc.invalidateQueries({ queryKey: ["game-status"] }),
        qc.invalidateQueries({ queryKey: ["mods"] }),
      ]);
      setDraft(null);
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
      await Promise.all([
        qc.invalidateQueries({ queryKey: ["settings"] }),
        qc.invalidateQueries({ queryKey: ["games"] }),
        qc.invalidateQueries({ queryKey: ["game-status"] }),
        qc.invalidateQueries({ queryKey: ["mods"] }),
      ]);
      setDraft(null);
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
      await Promise.all([
        qc.invalidateQueries({ queryKey: ["settings"] }),
        qc.invalidateQueries({ queryKey: ["games"] }),
        qc.invalidateQueries({ queryKey: ["game-status"] }),
        qc.invalidateQueries({ queryKey: ["mods"] }),
      ]);
      setDraft(null);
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
    <div className="max-w-6xl">
      <PageHeader
        title="Настройки"
        subtitle="Папки модов, XXMI Launcher и параметры каталога"
        actions={saving ? <span className="text-xs text-muted">Сохранение…</span> : undefined}
      />

      {err && (
        <div className="mb-4 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>
      )}

      <div className="grid items-start gap-5 xl:grid-cols-2">
      <div className="min-w-0 space-y-5">
        <Section
          icon={FolderOpen}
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
                  className="flex flex-col gap-2.5 py-3.5 first:pt-0 last:pb-0"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-medium">{game.name}</span>
                      <Badge>{game.importer}</Badge>
                    </div>
                    <div
                      className={cn(
                        "mt-1.5 truncate rounded-md border border-line bg-bg/50 px-2 py-1.5 font-mono text-xs",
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

        <Section icon={Gamepad2} title="Игры" hint="Какие игры показывать при выборе и в верхней панели.">
          <div className="divide-y divide-line">
            {games.map((game) => {
              const visible = settings.visibleGames?.length ? settings.visibleGames : games.map((g) => g.id);
              const on = visible.includes(game.id);
              return (
                <div key={game.id} className="flex h-12 items-center gap-3 first:pt-0">
                  <GameIcon game={game.id} size={28} />
                  <span className="flex-1 text-sm font-medium">{game.name}</span>
                  <Switch
                    checked={on}
                    disabled={on && visible.length <= 1}
                    onChange={(v) => {
                      const next = v ? [...visible, game.id] : visible.filter((id) => id !== game.id);
                      void persist({ ...settings, visibleGames: games.map((g) => g.id).filter((id) => next.includes(id)) });
                    }}
                  />
                </div>
              );
            })}
          </div>
        </Section>

        <Section
          icon={Rocket}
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
      </div>

      <div className="min-w-0 space-y-5">
        <Section icon={Library} title="Каталог" hint="Параметры списка модов с GameBanana.">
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

        <Section icon={Sparkles} title="О программе">
          <div className="space-y-3 text-sm">
            <div className="flex items-center justify-between gap-3">
              <span className="text-muted">Версия</span>
              <span className="font-mono">{APP_VERSION}</span>
            </div>
            <div className="flex items-start gap-2 rounded-lg border border-line bg-panel-2/50 p-3 text-muted">
              <Info className="mt-0.5 size-4 shrink-0 text-accent-2" />
              <span>
                Ссылки{" "}
                <code className="rounded bg-bg px-1 py-0.5 font-mono text-xs text-text">pullr://</code>{" "}
                открываются в приложении — установка мода в один клик.
              </span>
            </div>
          </div>
        </Section>
      </div>
      </div>

      <div className="mt-5">
        <Section icon={Play} title="Запуск" hint="Как запускать игру с модами: через XXMI Launcher или через Steam.">
          <div className="grid gap-4 xl:grid-cols-2">
            {games.map((game) => (
              <LaunchCard key={game.id} game={game} settings={settings} persist={persist} />
            ))}
          </div>
        </Section>
      </div>
    </div>
  );
}

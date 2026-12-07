// Библиотека — установленные моды текущей игры.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Download, ExternalLink, FolderOpen, RefreshCw, Search, Trash2, Upload, X,
} from "lucide-react";
import { api } from "../api";
import { useConflicts, useMods } from "../hooks";
import { useGame } from "../store";
import { Badge, Button, Card, Empty, Input, Modal, PageHeader, Select, Spinner, Switch, Tabs } from "../components/ui";
import { cn, errorText, fileUrl, formatBytes, GAME_META, timeAgo } from "../lib/utils";
import type { GameId, ImportCandidate, InstalledMod } from "../types";

type TabKey = "all" | "enabled" | "disabled" | "updates" | "conflicts";
const NO_CHARACTER = "__none";

function IconBtn({
  title, onClick, danger, children,
}: { title: string; onClick: () => void; danger?: boolean; children: ReactNode }) {
  return (
    <button
      type="button"
      title={title}
      aria-label={title}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
      className={cn(
        "grid size-7 shrink-0 place-items-center rounded-md border border-line bg-bg/70 text-muted transition-colors cursor-pointer",
        danger ? "hover:border-danger/50 hover:text-danger" : "hover:border-accent hover:text-text",
      )}
    >
      {children}
    </button>
  );
}

function ModPreview({ mod, game }: { mod: InstalledMod; game: GameId }) {
  const img = fileUrl(mod.preview) ?? mod.thumbnailUrl ?? undefined;
  return (
    <div className="relative aspect-[16/10] overflow-hidden">
      <div
        className={cn(
          "absolute inset-0 flex items-center justify-center bg-gradient-to-br text-3xl font-bold text-white/60",
          GAME_META[game].gradient,
        )}
      >
        {(mod.name || "?").trim().charAt(0).toUpperCase()}
      </div>
      {img && (
        <img
          src={img}
          alt={mod.name}
          loading="lazy"
          onError={(e) => {
            e.currentTarget.style.display = "none";
          }}
          className={cn("absolute inset-0 size-full object-cover", !mod.enabled && "opacity-60 grayscale")}
        />
      )}
    </div>
  );
}

function ImportModal({ game, open, onClose }: { game: GameId; open: boolean; onClose: () => void }) {
  const qc = useQueryClient();
  const [scanning, setScanning] = useState(false);
  const [cands, setCands] = useState<ImportCandidate[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [linking, setLinking] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setScanning(true);
    setErr(null);
    setCands([]);
    api
      .importScan(game)
      .then((list) => setCands(list))
      .catch((e) => setErr(errorText(e)))
      .finally(() => setScanning(false));
  }, [open, game]);

  async function link(cand: ImportCandidate, gbId: number) {
    setLinking(cand.modId);
    setErr(null);
    try {
      await api.linkMod(game, cand.modId, gbId);
      setCands((l) => l.filter((x) => x.modId !== cand.modId));
      await qc.invalidateQueries({ queryKey: ["mods", game] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setLinking(null);
    }
  }

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Импорт / привязка"
      footer={<Button variant="ghost" onClick={onClose} disabled={linking !== null}>Закрыть</Button>}
    >
      <p className="mb-3 text-sm text-muted">
        Найденные папки модов без привязки к GameBanana. Привяжите мод, чтобы получать обновления.
      </p>
      {err && (
        <div className="mb-3 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>
      )}
      {scanning ? (
        <div className="flex flex-col items-center gap-3 py-10">
          <Spinner />
          <div className="text-sm text-muted">Сканирование папки модов…</div>
        </div>
      ) : cands.length === 0 ? (
        <Empty icon={<FolderOpen />} title="Нечего импортировать" hint="Все моды уже привязаны или папка пуста." />
      ) : (
        <div className="space-y-3">
          {cands.map((c) => {
            const linked = c.linkedGbId;
            return (
              <div key={c.modId} className="rounded-xl border border-line bg-panel-2/60 p-3">
                <div className="flex items-center gap-2">
                  <FolderOpen className="size-4 shrink-0 text-muted" />
                  <span className="min-w-0 flex-1 truncate text-sm font-medium" title={c.folder}>{c.folder}</span>
                  {linked !== null ? (
                    <Button
                      size="sm"
                      variant="primary"
                      loading={linking === c.modId}
                      disabled={linking !== null}
                      onClick={() => void link(c, linked)}
                    >
                      Привязать
                    </Button>
                  ) : (
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={linking !== null}
                      onClick={() => setCands((l) => l.filter((x) => x.modId !== c.modId))}
                    >
                      Пропустить
                    </Button>
                  )}
                </div>
                {linked === null && c.suggestions.length > 0 && (
                  <div className="mt-2 space-y-2">
                    {c.suggestions.slice(0, 5).map((s) => (
                      <div key={s.id} className="flex items-center gap-2 rounded-lg border border-line bg-bg/60 p-2">
                        {s.thumbnail ? (
                          <img src={s.thumbnail} alt="" loading="lazy" className="size-9 shrink-0 rounded object-cover" />
                        ) : (
                          <div className="grid size-9 shrink-0 place-items-center rounded bg-panel-2 text-muted">
                            <FolderOpen className="size-4" />
                          </div>
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-xs font-medium">{s.name}</div>
                          <div className="truncate text-[11px] text-muted">{s.author ?? "Автор неизвестен"}</div>
                        </div>
                        <Button
                          size="sm"
                          variant="primary"
                          loading={linking === c.modId}
                          disabled={linking !== null}
                          onClick={() => void link(c, s.id)}
                        >
                          Это он
                        </Button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </Modal>
  );
}

export default function Library() {
  const game = useGame();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const modsQ = useMods(game);
  const conflictsQ = useConflicts(game);

  const [search, setSearch] = useState("");
  const [tab, setTab] = useState<TabKey>("all");
  const [character, setCharacter] = useState<string>("all");
  const [detail, setDetail] = useState<InstalledMod | null>(null);
  const [charDraft, setCharDraft] = useState("");
  const [toDelete, setToDelete] = useState<InstalledMod | null>(null);
  const [importOpen, setImportOpen] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [pageBusy, setPageBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const mods = modsQ.data ?? [];

  const conflictedIds = useMemo(() => {
    const s = new Set<string>();
    for (const c of conflictsQ.data ?? []) {
      if (c.ignored) continue;
      for (const id of c.mods) s.add(id);
    }
    return s;
  }, [conflictsQ.data]);

  const counts = useMemo(
    () => ({
      all: mods.length,
      enabled: mods.filter((m) => m.enabled).length,
      disabled: mods.filter((m) => !m.enabled).length,
      updates: mods.filter((m) => m.hasUpdate).length,
      conflicts: mods.filter((m) => conflictedIds.has(m.id)).length,
    }),
    [mods, conflictedIds],
  );

  const characterOptions = useMemo(() => {
    const names = new Set<string>();
    for (const m of mods) if (m.character) names.add(m.character);
    const sorted = [...names].sort((a, b) => a.localeCompare(b, "ru"));
    return [
      { value: "all", label: "Все персонажи" },
      ...sorted.map((c) => ({ value: c, label: c })),
      { value: NO_CHARACTER, label: "Без персонажа" },
    ];
  }, [mods]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return mods.filter((m) => {
      if (tab === "enabled" && !m.enabled) return false;
      if (tab === "disabled" && m.enabled) return false;
      if (tab === "updates" && !m.hasUpdate) return false;
      if (tab === "conflicts" && !conflictedIds.has(m.id)) return false;
      if (character === NO_CHARACTER && m.character) return false;
      if (character !== "all" && character !== NO_CHARACTER && m.character !== character) return false;
      if (q && !m.name.toLowerCase().includes(q) && !(m.character ?? "").toLowerCase().includes(q)) return false;
      return true;
    });
  }, [mods, tab, character, search, conflictedIds]);

  async function invalidateAll() {
    await Promise.all([
      qc.invalidateQueries({ queryKey: ["mods", game] }),
      qc.invalidateQueries({ queryKey: ["conflicts", game] }),
      qc.invalidateQueries({ queryKey: ["games"] }),
    ]);
  }

  async function toggle(mod: InstalledMod, enabled: boolean) {
    setErr(null);
    const prev = qc.getQueryData<InstalledMod[]>(["mods", game]);
    if (prev) {
      qc.setQueryData<InstalledMod[]>(
        ["mods", game],
        prev.map((m) => (m.id === mod.id ? { ...m, enabled } : m)),
      );
    }
    try {
      await api.setModEnabled(game, mod.id, enabled);
      await invalidateAll();
    } catch (e) {
      if (prev) qc.setQueryData<InstalledMod[]>(["mods", game], prev);
      setErr(errorText(e));
    }
  }

  async function checkUpdates() {
    setErr(null);
    setPageBusy(true);
    try {
      const found = await api.checkUpdates(game);
      await qc.invalidateQueries({ queryKey: ["mods", game] });
      setNotice(`Найдено обновлений: ${found.length}`);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setPageBusy(false);
    }
  }

  async function installFromFile() {
    setErr(null);
    try {
      const picked = await open({ filters: [{ name: "Архив", extensions: ["zip", "7z", "rar"] }] });
      const path = Array.isArray(picked) ? picked[0] : picked;
      if (!path) return;
      setPageBusy(true);
      await api.installLocalArchive(game, path);
      await qc.invalidateQueries({ queryKey: ["mods", game] });
      await qc.invalidateQueries({ queryKey: ["games"] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setPageBusy(false);
    }
  }

  async function runUpdate(mod: InstalledMod) {
    setErr(null);
    setBusyId(mod.id);
    try {
      await api.updateMod(game, mod.id);
      navigate("/downloads");
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusyId(null);
    }
  }

  async function doDelete() {
    if (!toDelete) return;
    setErr(null);
    setBusyId(toDelete.id);
    try {
      await api.deleteMod(game, toDelete.id);
      setToDelete(null);
      setDetail(null);
      await qc.invalidateQueries({ queryKey: ["mods", game] });
      await qc.invalidateQueries({ queryKey: ["games"] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusyId(null);
    }
  }

  async function saveCharacter() {
    if (!detail) return;
    setErr(null);
    const value = charDraft.trim();
    try {
      await api.setModCharacter(game, detail.id, value || null);
      setDetail({ ...detail, character: value || null });
      await qc.invalidateQueries({ queryKey: ["mods", game] });
    } catch (e) {
      setErr(errorText(e));
    }
  }

  function openDetail(m: InstalledMod) {
    setDetail(m);
    setCharDraft(m.character ?? "");
  }

  return (
    <div>
      <PageHeader
        title="Библиотека"
        subtitle={`${counts.all} модов · ${counts.enabled} включено`}
        actions={
          <>
            <Button
              variant="ghost"
              title="Открыть папку"
              aria-label="Открыть папку"
              onClick={() => void api.openModFolder(game, null).catch((e) => setErr(errorText(e)))}
            >
              <FolderOpen className="size-4" />
            </Button>
            <Button onClick={() => setImportOpen(true)}>
              Импорт / привязка
            </Button>
            <Button loading={pageBusy} onClick={() => void checkUpdates()}>
              <RefreshCw className="size-4" /> Проверить обновления
            </Button>
            <Button variant="primary" loading={pageBusy} onClick={() => void installFromFile()}>
              <Upload className="size-4" /> Установить из файла
            </Button>
          </>
        }
      />

      <div className="mb-4 flex flex-wrap items-center gap-3">
        <Input
          icon={<Search />}
          placeholder="Поиск модов…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          className="w-full sm:w-64"
        />
        <Tabs<TabKey>
          value={tab}
          onChange={setTab}
          items={[
            { value: "all", label: "Все", count: counts.all },
            { value: "enabled", label: "Включённые", count: counts.enabled },
            { value: "disabled", label: "Выключенные", count: counts.disabled },
            { value: "updates", label: "С обновлениями", count: counts.updates },
            { value: "conflicts", label: "С конфликтами", count: counts.conflicts },
          ]}
        />
        <Select value={character} onChange={setCharacter} options={characterOptions} className="max-w-56" />
      </div>

      {err && (
        <div className="mb-4 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>
      )}
      {notice && (
        <div className="mb-4 flex items-center justify-between gap-3 rounded-lg border border-ok/30 bg-ok/10 px-3 py-2 text-sm text-ok">
          <span>{notice}</span>
          <button
            type="button"
            aria-label="Скрыть"
            onClick={() => setNotice(null)}
            className="text-ok/70 hover:text-ok cursor-pointer"
          >
            <X className="size-4" />
          </button>
        </div>
      )}

      {modsQ.isLoading ? (
        <div className="flex justify-center py-20"><Spinner /></div>
      ) : modsQ.isError ? (
        <div className="rounded-lg border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
          {errorText(modsQ.error)}
        </div>
      ) : mods.length === 0 ? (
        <Empty
          icon={<FolderOpen />}
          title="Модов пока нет"
          hint="Установите мод из архива или импортируйте существующие папки."
          action={
            <Button variant="primary" onClick={() => setImportOpen(true)}>
              Импорт / привязка
            </Button>
          }
        />
      ) : filtered.length === 0 ? (
        <Empty icon={<Search />} title="Ничего не найдено" hint="Попробуйте изменить поиск или фильтры." />
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-4">
          {filtered.map((m) => (
            <Card key={m.id} onClick={() => openDetail(m)} className="flex flex-col">
              <div className="relative">
                <ModPreview mod={m} game={game} />
                <div className="absolute top-2 right-2 z-10 flex flex-col items-end gap-1">
                  {m.hasUpdate && <Badge overlay tone="warn">Обновление</Badge>}
                  {conflictedIds.has(m.id) && <Badge overlay tone="danger">Конфликт</Badge>}
                  {m.gbId !== null && <Badge overlay tone="accent">GameBanana</Badge>}
                </div>
              </div>
              <div className="flex flex-1 flex-col gap-1.5 p-3">
                <div className="truncate text-sm font-semibold" title={m.name}>{m.name}</div>
                <div className="truncate text-xs text-muted">
                  {m.character ?? "Без персонажа"}
                  {m.author ? ` · ${m.author}` : ""}
                </div>
                <div className="mt-auto flex items-center gap-2 pt-1">
                  <Switch checked={m.enabled} onChange={(v) => void toggle(m, v)} />
                  <div className="ml-auto flex items-center gap-1.5">
                    <IconBtn title="Открыть папку" onClick={() => void api.openModFolder(game, m.id).catch((e) => setErr(errorText(e)))}>
                      <FolderOpen className="size-3.5" />
                    </IconBtn>
                    {m.hasUpdate && (
                      <IconBtn title="Обновить" onClick={() => void runUpdate(m)}>
                        <Download className={cn("size-3.5", busyId === m.id && "animate-pulse")} />
                      </IconBtn>
                    )}
                    <IconBtn title="Удалить" danger onClick={() => setToDelete(m)}>
                      <Trash2 className="size-3.5" />
                    </IconBtn>
                  </div>
                </div>
              </div>
            </Card>
          ))}
        </div>
      )}

      <Modal
        open={detail !== null}
        onClose={() => setDetail(null)}
        title={detail?.name ?? ""}
        footer={
          <>
            <Button variant="ghost" onClick={() => setDetail(null)}>Закрыть</Button>
            <Button variant="primary" onClick={() => void saveCharacter()}>Сохранить</Button>
          </>
        }
      >
        {detail && (
          <div className="space-y-4">
            <div className="flex gap-4">
              <div className="w-32 shrink-0 overflow-hidden rounded-lg border border-line">
                <ModPreview mod={detail} game={game} />
              </div>
              <div className="flex min-w-0 flex-1 flex-col gap-1.5 text-sm">
                <div className="flex items-center gap-2 flex-wrap">
                  <Badge tone={detail.enabled ? "ok" : "default"}>
                    {detail.enabled ? "Включён" : "Выключен"}
                  </Badge>
                  {detail.hasUpdate && <Badge overlay tone="warn">Обновление</Badge>}
                  {conflictedIds.has(detail.id) && <Badge overlay tone="danger">Конфликт</Badge>}
                </div>
                <div className="truncate text-muted">{detail.author ?? "Автор неизвестен"}</div>
                <div className="text-xs text-muted">Установлен {timeAgo(detail.installedAt)}</div>
              </div>
            </div>

            <div className="space-y-2 text-sm">
              <div>
                <div className="text-[11px] uppercase tracking-wide text-muted">Папка</div>
                <div className="mt-0.5 break-all font-medium">{detail.folder}</div>
              </div>
              <div>
                <div className="text-[11px] uppercase tracking-wide text-muted">Путь</div>
                <div className="mt-0.5 break-all text-xs text-muted">{detail.path}</div>
              </div>
              <div className="flex flex-wrap gap-x-6 gap-y-1 pt-1 text-xs text-muted">
                <span>Размер: <b className="text-text">{formatBytes(detail.sizeBytes)}</b></span>
                <span>INI-файлов: <b className="text-text">{detail.iniCount}</b></span>
              </div>
            </div>

            <div>
              <div className="mb-1.5 text-[11px] uppercase tracking-wide text-muted">Персонаж</div>
              <div className="flex gap-2">
                <Input
                  placeholder="Например: Элли"
                  value={charDraft}
                  onChange={(e) => setCharDraft(e.target.value)}
                />
              </div>
            </div>

            {detail.gbId !== null && (
              <Button onClick={() => navigate(`/store/${detail.gbId}`)}>
                <ExternalLink className="size-4" /> Открыть на GameBanana
              </Button>
            )}
          </div>
        )}
      </Modal>

      <Modal
        open={toDelete !== null}
        onClose={() => setToDelete(null)}
        title="Удалить мод"
        footer={
          <>
            <Button variant="ghost" onClick={() => setToDelete(null)}>Отмена</Button>
            <Button variant="danger" loading={busyId === toDelete?.id} onClick={() => void doDelete()}>
              Удалить
            </Button>
          </>
        }
      >
        <p className="text-sm">Мод будет перемещён в корзину.</p>
        {toDelete && <p className="mt-2 text-sm font-medium break-all">{toDelete.name}</p>}
      </Modal>

      <ImportModal game={game} open={importOpen} onClose={() => setImportOpen(false)} />
    </div>
  );
}

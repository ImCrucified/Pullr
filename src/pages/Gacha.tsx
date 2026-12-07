// История круток: per-game pull history with several accounts, pity counters and UIGF import/export.
import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Download, FolderSearch, Link2, RefreshCw, Sparkles, Upload } from "lucide-react";
import { api, events } from "../api";
import { useGame } from "../store";
import { Button, Empty, Input, Modal, PageHeader, Spinner, Tabs } from "../components/ui";
import AccountMenu, { accountName } from "../components/gacha/AccountMenu";
import BannerPanel from "../components/gacha/BannerPanel";
import { errorText } from "../lib/utils";
import type { GachaAccount, GachaProgress, GameId } from "../types";

const HISTORY_NAME: Record<GameId, string> = {
  genshin: "историю молитв",
  hsr: "историю прыжков",
  zzz: "историю поиска сигналов",
  endfield: "историю поиска",
};

type Notice = { tone: "ok" | "danger"; text: string } | null;

/** Banners hidden from the tabs for now (records are still synced and kept). */
const HIDDEN_BANNERS: Partial<Record<GameId, string[]>> = {
  endfield: ["weapon"], // Arsenal
};

export default function Gacha() {
  const game = useGame();
  const qc = useQueryClient();
  const isEndfield = game === "endfield";

  const accountsQ = useQuery({ queryKey: ["gacha-accounts", game], queryFn: () => api.gachaAccounts(game) });
  const accounts = accountsQ.data ?? [];
  const active = accounts.find((a) => a.isDefault) ?? accounts[0] ?? null;
  const statsQ = useQuery({
    queryKey: ["gacha-stats", game, active?.uid],
    queryFn: () => api.gachaStats(game, active!.uid),
    enabled: !!active,
  });
  const stats = statsQ.data;

  const [banner, setBanner] = useState<string | null>(null);
  const [target, setTarget] = useState<string | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [progress, setProgress] = useState<GachaProgress | null>(null);
  const [notice, setNotice] = useState<Notice>(null);
  const [busy, setBusy] = useState(false);

  const [pasteOpen, setPasteOpen] = useState(false);
  const [pasteUrl, setPasteUrl] = useState("");
  const [renameTarget, setRenameTarget] = useState<GachaAccount | null>(null);
  const [renameText, setRenameText] = useState("");
  const [deleteTarget, setDeleteTarget] = useState<GachaAccount | null>(null);
  const [createOpen, setCreateOpen] = useState(false);
  const [newUid, setNewUid] = useState("");
  const [newLabel, setNewLabel] = useState("");
  const [folderOpen, setFolderOpen] = useState(false);
  const [modalErr, setModalErr] = useState<string | null>(null);

  // reset per-game state
  useEffect(() => { setBanner(null); setTarget(null); setNotice(null); }, [game]);
  // a deleted target account falls back to "from data"
  useEffect(() => {
    if (target && accountsQ.data && !accountsQ.data.some((a) => a.uid === target)) setTarget(null);
  }, [accountsQ.data, target]);

  useEffect(() => {
    const un = events.onGachaProgress((p) => { if (p.game === game) setProgress(p); });
    return () => { un.then((f) => f()); };
  }, [game]);

  const refresh = () =>
    Promise.all([
      qc.invalidateQueries({ queryKey: ["gacha-accounts", game] }),
      qc.invalidateQueries({ queryKey: ["gacha-stats", game] }),
      qc.invalidateQueries({ queryKey: ["gacha-records", game] }),
    ]);

  async function sync(url: string | null) {
    if (syncing) return;
    setSyncing(true);
    setProgress(null);
    setNotice(null);
    try {
      const r = await api.gachaSync(game, url, target);
      const parts = [r.added > 0 ? `Добавлено новых круток: ${r.added}. Всего в аккаунте: ${r.total}.` : `Новых круток нет. Всего в аккаунте: ${r.total}.`];
      if (r.skipped.length) parts.push(`Пропущены баннеры: ${r.skipped.join(", ")}.`);
      setNotice({ tone: "ok", text: parts.join(" ") });
      setPasteOpen(false);
      setPasteUrl("");
      await refresh();
    } catch (e) {
      const text = errorText(e);
      if (url) setModalErr(text);
      else setNotice({ tone: "danger", text });
    } finally {
      setSyncing(false);
      setProgress(null);
    }
  }

  async function importFile() {
    setNotice(null);
    try {
      const picked = await open({ filters: [{ name: "JSON", extensions: ["json"] }] });
      const path = Array.isArray(picked) ? picked[0] : picked;
      if (!path) return;
      setBusy(true);
      const res = await api.gachaImport(game, path, target);
      const added = res.reduce((n, r) => n + r.added, 0);
      const total = res.reduce((n, r) => n + r.total, 0);
      setNotice({
        tone: "ok",
        text: res.length === 0
          ? "В файле нет данных для импорта."
          : `Импортировано: ${added} новых из ${total} записей (аккаунтов: ${res.length}).`,
      });
      await refresh();
      await qc.invalidateQueries({ queryKey: ["gacha-accounts"] });
    } catch (e) {
      setNotice({ tone: "danger", text: errorText(e) });
    } finally {
      setBusy(false);
    }
  }

  async function exportFile() {
    if (!active) return;
    setNotice(null);
    try {
      const prefix = isEndfield ? "pullr-endfield" : `uigf-${game}`;
      const path = await save({
        defaultPath: `${prefix}-${active.uid}.json`,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!path) return;
      setBusy(true);
      const n = await api.gachaExport(game, active.uid, path);
      setNotice({ tone: "ok", text: `Экспортировано записей: ${n}.` });
    } catch (e) {
      setNotice({ tone: "danger", text: errorText(e) });
    } finally {
      setBusy(false);
    }
  }

  async function selectAccount(uid: string) {
    await api.gachaSetActive(game, uid).catch(() => {});
    setBanner(null);
    await qc.invalidateQueries({ queryKey: ["gacha-accounts", game] });
  }

  async function doRename() {
    if (!renameTarget) return;
    try {
      await api.gachaRenameAccount(game, renameTarget.uid, renameText.trim() || null);
      setRenameTarget(null);
      await qc.invalidateQueries({ queryKey: ["gacha-accounts", game] });
    } catch (e) {
      setModalErr(errorText(e));
    }
  }

  async function doDelete() {
    if (!deleteTarget) return;
    setBusy(true);
    try {
      await api.gachaDeleteAccount(game, deleteTarget.uid);
      setDeleteTarget(null);
      await refresh();
    } catch (e) {
      setModalErr(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function doCreate() {
    const uid = newUid.trim();
    if (!uid) return;
    try {
      await api.gachaCreateAccount(game, uid, newLabel.trim() || null);
      setTarget(uid);
      setCreateOpen(false);
      setNewUid("");
      setNewLabel("");
      await qc.invalidateQueries({ queryKey: ["gacha-accounts", game] });
    } catch (e) {
      setModalErr(errorText(e));
    }
  }

  const banners = (stats?.banners ?? []).filter((b) => !HIDDEN_BANNERS[game]?.includes(b.key));
  const current = banners.find((b) => b.key === banner) ?? banners[0] ?? null;
  const targetAcc = accounts.find((a) => a.uid === target) ?? null;

  const actions = (
    <>
      {!isEndfield && (
        <Button variant="ghost" size="sm" onClick={() => { setModalErr(null); setFolderOpen(true); }} title="Где искать ссылку">
          <FolderSearch className="size-4" /> Папка игры
        </Button>
      )}
      <Button variant="secondary" size="sm" onClick={() => void importFile()} disabled={busy || syncing}>
        <Upload className="size-4" /> Импорт {isEndfield ? "" : "UIGF"}
      </Button>
      <Button variant="secondary" size="sm" onClick={() => void exportFile()} disabled={!active || busy || syncing}>
        <Download className="size-4" /> Экспорт {isEndfield ? "" : "UIGF"}
      </Button>
    </>
  );

  return (
    <div>
      <PageHeader
        title="История круток"
        subtitle="Гаранты, выпавшие предметы и статистика. Ссылка берётся из кэша игры и нигде не сохраняется"
        actions={actions}
      />

      <div className="mb-5 flex flex-wrap items-center gap-2">
        <AccountMenu
          accounts={accounts}
          active={active}
          target={target}
          onSelect={(uid) => void selectAccount(uid)}
          onTarget={setTarget}
          onRename={(a) => { setModalErr(null); setRenameText(a.label ?? ""); setRenameTarget(a); }}
          onDelete={(a) => { setModalErr(null); setDeleteTarget(a); }}
          onCreate={() => { setModalErr(null); setCreateOpen(true); }}
        />
        <div className="ml-auto flex items-center gap-2">
          {targetAcc && <span className="text-xs text-muted">Сохранение в «{accountName(targetAcc)}»</span>}
          <Button variant="secondary" onClick={() => { setModalErr(null); setPasteOpen(true); }} disabled={syncing}>
            <Link2 className="size-4" /> Вставить ссылку
          </Button>
          <Button variant="primary" onClick={() => void sync(null)} loading={syncing && !pasteOpen}>
            {!(syncing && !pasteOpen) && <RefreshCw className="size-4" />} Обновить из игры
          </Button>
        </div>
      </div>

      {syncing && (
        <div className="mb-4 overflow-hidden rounded-xl border border-line bg-panel">
          <div className="flex items-center gap-3 px-4 py-2.5 text-sm">
            <Spinner className="size-4 text-accent" />
            <span className="min-w-0 flex-1 truncate">
              {progress ? <>Загружается «{progress.bannerName}» — получено {progress.fetched}</> : "Проверка ссылки…"}
            </span>
          </div>
          <div className="h-0.5 w-full overflow-hidden bg-panel-2">
            <div className="shimmer h-full w-full" />
          </div>
        </div>
      )}

      {notice && (
        <div
          className={
            notice.tone === "ok"
              ? "mb-4 rounded-lg border border-ok/30 bg-ok/10 px-4 py-2.5 text-sm text-ok"
              : "mb-4 rounded-lg border border-danger/40 bg-danger/10 px-4 py-2.5 text-sm text-danger"
          }
        >
          {notice.text}
        </div>
      )}

      {accountsQ.isLoading || (active && statsQ.isLoading) ? (
        <div className="flex justify-center py-20"><Spinner /></div>
      ) : statsQ.isError ? (
        <div className="rounded-lg border border-danger/40 bg-danger/10 p-4 text-sm text-danger">{errorText(statsQ.error)}</div>
      ) : !active || !stats || banners.length === 0 ? (
        <Empty
          icon={<Sparkles />}
          title={active ? "В этом аккаунте пока нет круток" : "История круток пуста"}
          hint={`Откройте ${HISTORY_NAME[game]} в игре, затем нажмите «Обновить из игры». Можно также вставить ссылку вручную или импортировать файл ${isEndfield ? "экспорта" : "UIGF"}.${isEndfield ? " В Endfield игра показывает только последние 90 дней — обновляйте историю регулярно." : ""}`}
          action={
            <Button variant="primary" onClick={() => void sync(null)} loading={syncing}>
              {!syncing && <RefreshCw className="size-4" />} Обновить из игры
            </Button>
          }
        />
      ) : (
        <>
          <div className="mb-4 flex flex-wrap items-center gap-3">
            <Tabs
              value={current?.key ?? ""}
              onChange={setBanner}
              items={banners.map((b) => ({ value: b.key, label: b.name, count: b.total }))}
            />
            <span className="ml-auto text-xs text-muted tabular-nums">Всего круток: {banners.reduce((n, b) => n + b.total, 0)}</span>
          </div>
          {current && active && <BannerPanel key={`${active.uid}-${current.key}`} game={game} uid={active.uid} stats={stats} banner={current} />}
          <p className="mt-4 text-[11px] text-muted/80">
            Время — по серверу игры. Пороги мягкого гаранта приблизительные. 50/50 и 75/25 определяются автоматически: по стандартному пулу игры, по тому, что выпадало вам в стандартном баннере, и по лимитированному предмету каждого баннера (после проигрыша выпадает он, а из разных персонажей одного баннера лимитированный — самый новый). В Endfield лимитированный предмет каждого баннера берётся из общей таблицы баннеров; проигрыш не даёт гаранта, но лимитированный гарантирован к 120-й крутке баннера (в Арсенале — к 80-й, а все счётчики Арсенала свои у каждого баннера).
          </p>
        </>
      )}

      <Modal
        open={pasteOpen}
        onClose={() => { if (!syncing) setPasteOpen(false); }}
        title="Вставить ссылку на историю"
        footer={
          <>
            <Button variant="ghost" onClick={() => setPasteOpen(false)} disabled={syncing}>Отмена</Button>
            <Button variant="primary" loading={syncing} disabled={!pasteUrl.trim()} onClick={() => { setModalErr(null); void sync(pasteUrl.trim()); }}>
              Загрузить
            </Button>
          </>
        }
      >
        <p className="mb-3 text-sm text-muted">
          {isEndfield
            ? "Ссылка со страницы истории поиска (ef-webview…, с параметром u8_token)."
            : "Ссылка со страницы истории круток с параметром authkey (например, полученная скриптом)."}{" "}
          Она используется только для запроса к официальному серверу игры и не сохраняется.
        </p>
        <textarea
          value={pasteUrl}
          onChange={(e) => setPasteUrl(e.target.value)}
          rows={4}
          placeholder="https://…"
          className="w-full resize-none rounded-lg border border-line bg-panel-2 p-3 font-mono text-xs text-text outline-none focus:border-accent placeholder:text-muted"
        />
        {syncing && progress && <div className="mt-2 text-xs text-muted">«{progress.bannerName}» — получено {progress.fetched}</div>}
        {modalErr && <div className="mt-3 rounded-lg border border-danger/40 bg-danger/10 p-2.5 text-sm text-danger">{modalErr}</div>}
      </Modal>

      <Modal
        open={!!renameTarget}
        onClose={() => setRenameTarget(null)}
        title="Название аккаунта"
        footer={
          <>
            <Button variant="ghost" onClick={() => setRenameTarget(null)}>Отмена</Button>
            <Button variant="primary" onClick={() => void doRename()}>Сохранить</Button>
          </>
        }
      >
        <div className="mb-2 text-xs text-muted">UID {renameTarget?.uid}. Оставьте пустым, чтобы показывать UID.</div>
        <Input autoFocus value={renameText} onChange={(e) => setRenameText(e.target.value)} placeholder="Например: Основной"
          onKeyDown={(e) => { if (e.key === "Enter") void doRename(); }} />
        {modalErr && <div className="mt-3 text-sm text-danger">{modalErr}</div>}
      </Modal>

      <Modal
        open={!!deleteTarget}
        onClose={() => { if (!busy) setDeleteTarget(null); }}
        title="Удалить аккаунт?"
        footer={
          <>
            <Button variant="ghost" onClick={() => setDeleteTarget(null)} disabled={busy}>Отмена</Button>
            <Button variant="danger" loading={busy} onClick={() => void doDelete()}>Удалить</Button>
          </>
        }
      >
        <p className="text-sm">
          Аккаунт «{deleteTarget && accountName(deleteTarget)}» и все его записи ({deleteTarget?.total ?? 0}) будут удалены без возможности восстановления.
        </p>
        <p className="mt-2 text-sm text-muted">
          Игра хранит историю ограниченное время, поэтому старые крутки потом не получится загрузить заново. Сначала сделайте экспорт, если он нужен.
        </p>
        {modalErr && <div className="mt-3 text-sm text-danger">{modalErr}</div>}
      </Modal>

      <Modal
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        title="Добавить аккаунт"
        footer={
          <>
            <Button variant="ghost" onClick={() => setCreateOpen(false)}>Отмена</Button>
            <Button variant="primary" disabled={!newUid.trim()} onClick={() => void doCreate()}>Добавить</Button>
          </>
        }
      >
        <p className="mb-3 text-sm text-muted">
          Новые данные (обновление и импорт) будут сохраняться в этот аккаунт, пока вы не выберете другой в меню аккаунтов.
        </p>
        <div className="space-y-3">
          <Input autoFocus value={newUid} onChange={(e) => setNewUid(e.target.value)} placeholder="UID или идентификатор" />
          <Input value={newLabel} onChange={(e) => setNewLabel(e.target.value)} placeholder="Название (необязательно)"
            onKeyDown={(e) => { if (e.key === "Enter") void doCreate(); }} />
        </div>
        {modalErr && <div className="mt-3 text-sm text-danger">{modalErr}</div>}
      </Modal>

      {folderOpen && <GameFolderModal game={game} onClose={() => setFolderOpen(false)} />}
    </div>
  );
}

/** Where the link is searched: discovery status + a user-chosen game folder. */
function GameFolderModal({ game, onClose }: { game: GameId; onClose: () => void }) {
  const qc = useQueryClient();
  const dirQ = useQuery({ queryKey: ["gacha-dir", game], queryFn: () => api.gachaGetGameDir(game) });
  const infoQ = useQuery({ queryKey: ["gacha-discover", game], queryFn: () => api.gachaDiscover(game), staleTime: 0 });
  const [err, setErr] = useState<string | null>(null);

  async function setDir(path: string | null) {
    setErr(null);
    try {
      await api.gachaSetGameDir(game, path);
      await qc.invalidateQueries({ queryKey: ["gacha-dir", game] });
      await qc.invalidateQueries({ queryKey: ["gacha-discover", game] });
    } catch (e) {
      setErr(errorText(e));
    }
  }

  async function pick() {
    const picked = await open({ directory: true });
    const path = Array.isArray(picked) ? picked[0] : picked;
    if (path) await setDir(path);
  }

  const info = infoQ.data;
  return (
    <Modal open onClose={onClose} title="Поиск ссылки на историю" footer={<Button variant="ghost" onClick={onClose}>Закрыть</Button>}>
      <div className="space-y-4 text-sm">
        <div>
          <div className="mb-1 text-xs text-muted">Состояние</div>
          {infoQ.isLoading ? (
            <Spinner className="size-4" />
          ) : info ? (
            <div className={info.found ? "text-ok" : "text-warn"}>
              {info.message}
              {info.host && <span className="text-muted"> ({info.host})</span>}
            </div>
          ) : null}
          {info?.source && <div className="mt-1 break-all text-xs text-muted">{info.source}</div>}
        </div>
        <div>
          <div className="mb-1 text-xs text-muted">Папка игры вручную</div>
          <div className="break-all">{dirQ.data ?? <span className="text-muted">не задана — определяется по журналу игры, Steam и XXMI</span>}</div>
          <div className="mt-2 flex gap-2">
            <Button size="sm" variant="secondary" onClick={() => void pick()}>Выбрать папку…</Button>
            {dirQ.data && <Button size="sm" variant="ghost" onClick={() => void setDir(null)}>Сбросить</Button>}
            <Button size="sm" variant="ghost" onClick={() => void infoQ.refetch()}>Проверить снова</Button>
          </div>
        </div>
        {err && <div className="text-danger">{err}</div>}
      </div>
    </Modal>
  );
}

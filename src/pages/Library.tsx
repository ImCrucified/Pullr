// Библиотека — установленные моды текущей игры.
import { useEffect, useMemo, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Check, ChevronDown, ExternalLink, Layers, Link2, FolderOpen, RefreshCw, Search, Upload, X,
} from "lucide-react";
import { api } from "../api";
import { useConflicts, useGameStatus, useMods } from "../hooks";
import { useGame } from "../store";
import { Badge, Button, CharacterPicker, Empty, Input, Modal, PageHeader, Spinner, Tabs } from "../components/ui";
import { AutoImage } from "../components/RemoteImage";
import ModCard, { ModPreview } from "../components/ModCard";
import ModPlaceholder from "../components/ModPlaceholder";
import RebindModal from "../components/RebindModal";
import RabbitFxBanner from "../components/RabbitFxBanner";
import ModVariantsModal from "../components/ModVariantsModal";
import { distinctLabel, groupCardMod, groupMods, keysTarget, useGroupToggle, variantLabel, type ModGroup } from "../lib/modGroups";
import { canOpenAuthor, useOpenAuthor } from "../lib/authors";
import { cn, errorText, fileUrl, formatBytes, parseGbId, timeAgo } from "../lib/utils";
import type { AutoLinkReport, GameId, GbModSummary, InstalledMod } from "../types";
import { CHAR_NONE, CHAR_OTHER, OTHER_LABEL, characterToPicker, characterToStore, useAllCharacters, useModCharacters } from "../lib/characters";

type TabKey = "all" | "enabled" | "disabled" | "updates" | "conflicts";
const NO_CHARACTER = "__none";

type Cand = AutoLinkReport["suggestions"][number]["candidates"][number];
type AutoRow =
  | { kind: "auto"; mod: InstalledMod; name: string }
  | { kind: "suggest"; mod: InstalledMod; cands: Cand[] }
  | { kind: "none"; mod: InstalledMod };

function ModThumb({ mod }: { mod: InstalledMod }) {
  const img = fileUrl(mod.preview) ?? mod.thumbnailUrl ?? undefined;
  return img ? (
    <AutoImage src={img} className="size-12 shrink-0 rounded-lg" />
  ) : (
    <div className="relative size-12 shrink-0 overflow-hidden rounded-lg"><ModPlaceholder name={mod.name} /></div>
  );
}

function CandThumb({ url, className }: { url: string | null; className?: string }) {
  return url ? (
    <AutoImage src={url} className={cn("shrink-0 rounded-lg", className)} />
  ) : (
    <div className={cn("shrink-0 rounded-lg bg-panel-2", className)} />
  );
}

/** Match score as a percentage badge: green >= 85, yellow 60-84, gray below. */
function ScoreBadge({ score }: { score: number | undefined }) {
  if (score === undefined || score === null) return null;
  const pct = Math.round(Math.max(0, Math.min(1, score)) * 100);
  const tone = pct >= 85 ? "ok" : pct >= 60 ? "warn" : "default";
  return <Badge tone={tone} className="shrink-0 tabular-nums" >{pct}%</Badge>;
}

const WEAK_SCORE = 0.6;

function CandRow({ cand, small, busy, disabled, onLink }: { cand: Cand; small?: boolean; busy?: boolean; disabled: boolean; onLink: () => void }) {
  return (
    <div className={cn("flex items-center gap-2 rounded-lg border border-line", small ? "bg-bg/40 p-1.5" : "gap-3 bg-bg/60 p-2")}>
      <CandThumb url={cand.thumbnailUrl} className={small ? "size-8" : "size-12"} />
      <div className="min-w-0 flex-1">
        <div className={cn("truncate font-medium", small ? "text-xs" : "text-sm")} title={cand.name}>{cand.name}</div>
        <div className={cn("truncate text-muted", small ? "text-[11px]" : "text-xs")}>
          {[cand.author ?? "Автор неизвестен", cand.categoryName].filter(Boolean).join(" · ")}
        </div>
      </div>
      <ScoreBadge score={cand.score} />
      <Button size={small ? "sm" : "md"} variant={small ? "secondary" : "primary"} loading={busy} disabled={disabled} onClick={onLink}>
        Привязать
      </Button>
    </div>
  );
}

function ManualSearch({ game, disabled, linking, onLink }: { game: GameId; disabled: boolean; linking: boolean; onLink: (gbId: number) => void }) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [busy, setBusy] = useState(false);
  const [res, setRes] = useState<GbModSummary[] | null>(null);
  const [err, setErr] = useState<string | null>(null);

  async function run() {
    const text = q.trim();
    if (!text) return;
    setBusy(true);
    setErr(null);
    try {
      const page = await api.gbListMods(game, 1, "popular", null, text);
      setRes(page.records.slice(0, 6));
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  if (!open) {
    return (
      <button type="button" onClick={() => setOpen(true)} className="mt-1.5 inline-flex items-center gap-1 text-xs text-muted hover:text-text cursor-pointer">
        <Search className="size-3.5" /> Искать вручную
      </button>
    );
  }
  return (
    <div className="mt-2">
      <div className="flex items-center gap-2">
        <Input
          autoFocus
          icon={<Search />}
          className="flex-1"
          placeholder="Искать вручную: название мода…"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter") void run(); }}
        />
        <Button loading={busy} disabled={!q.trim()} onClick={() => void run()}>Найти</Button>
      </div>
      {err && <div className="mt-1.5 text-xs text-danger break-words">{err}</div>}
      {res && res.length === 0 && <div className="mt-1.5 text-xs text-muted">Ничего не найдено</div>}
      {res && res.length > 0 && (
        <div className="mt-1.5 space-y-1.5">
          {res.map((m) => (
            <CandRow
              key={m.id}
              small
              cand={{ gbId: m.id, name: m.name, author: m.author ?? null, thumbnailUrl: m.thumbnail ?? null, categoryName: m.categoryName ?? null }}
              busy={linking}
              disabled={disabled}
              onLink={() => onLink(m.id)}
            />
          ))}
        </div>
      )}
    </div>
  );
}

function AutoLinkModal({ game, open, onClose, mods }: { game: GameId; open: boolean; onClose: () => void; mods: InstalledMod[] }) {
  const qc = useQueryClient();
  const [loading, setLoading] = useState(false);
  const [report, setReport] = useState<AutoLinkReport | null>(null);
  const [unlinked, setUnlinked] = useState<InstalledMod[]>([]);
  const [done, setDone] = useState<Set<string>>(new Set()); // linked manually in this session
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [urls, setUrls] = useState<Record<string, string>>({});
  const [err, setErr] = useState<string | null>(null);
  const [linking, setLinking] = useState<string | null>(null);
  const modsRef = useRef(mods);
  modsRef.current = mods;

  useEffect(() => {
    if (!open) return;
    setLoading(true);
    setErr(null);
    setReport(null);
    setDone(new Set());
    setExpanded(new Set());
    setUrls({});
    setUnlinked(modsRef.current.filter((m) => m.gbId === null));
    api
      .autoLink(game, true)
      .then((r) => setReport(r))
      .catch((e) => setErr(errorText(e)))
      .finally(() => {
        setLoading(false);
        void qc.invalidateQueries({ queryKey: ["mods", game] });
      });
  }, [open, game, qc]);

  const rows = useMemo<AutoRow[]>(() => {
    if (!report) return [];
    const byId = new Map(unlinked.map((m) => [m.id, m]));
    const find = (id: string) => byId.get(id) ?? modsRef.current.find((m) => m.id === id);
    const out: AutoRow[] = [];
    const seen = new Set<string>();
    for (const l of report.linked) {
      const mod = find(l.modId);
      if (mod) { out.push({ kind: "auto", mod, name: l.name }); seen.add(mod.id); }
    }
    for (const s of report.suggestions) {
      const mod = find(s.modId);
      if (!mod || seen.has(mod.id) || s.candidates.length === 0) continue;
      const cands = [...s.candidates].sort((a, b) => (b.score ?? 1) - (a.score ?? 1));
      out.push({ kind: "suggest", mod, cands });
      seen.add(mod.id);
    }
    for (const m of unlinked) if (!seen.has(m.id)) out.push({ kind: "none", mod: m });
    return out;
  }, [report, unlinked]);

  async function link(modId: string, gbId: number) {
    setLinking(modId);
    setErr(null);
    try {
      await api.linkMod(game, modId, gbId);
      setDone((d) => new Set(d).add(modId));
      await qc.invalidateQueries({ queryKey: ["mods", game] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setLinking(null);
    }
  }

  async function linkByUrl(modId: string) {
    const id = parseGbId(urls[modId] ?? "");
    if (id === null) { setErr("Не удалось распознать ссылку на GameBanana"); return; }
    await link(modId, id);
  }

  const toggleExpanded = (id: string) =>
    setExpanded((e) => { const n = new Set(e); if (n.has(id)) n.delete(id); else n.add(id); return n; });

  const autoCount = rows.filter((r) => r.kind === "auto").length;
  const pending = rows.filter((r) => r.kind !== "auto" && !done.has(r.mod.id)).length;

  const pasteField = (modId: string) => (
    <div className="flex items-center gap-2">
      <Input
        className="flex-1"
        placeholder="Вставьте ссылку: https://gamebanana.com/mods/…"
        value={urls[modId] ?? ""}
        onChange={(e) => setUrls((u) => ({ ...u, [modId]: e.target.value }))}
        onKeyDown={(e) => { if (e.key === "Enter") void linkByUrl(modId); }}
      />
      <Button loading={linking === modId} disabled={linking !== null || !(urls[modId] ?? "").trim()} onClick={() => void linkByUrl(modId)}>
        Привязать
      </Button>
    </div>
  );

  const candList = (r: Extract<AutoRow, { kind: "suggest" }>, list: Cand[]) => (
    <div className="mt-1.5 space-y-1.5">
      {list.map((c) => (
        <CandRow key={c.gbId} small cand={c} busy={linking === r.mod.id} disabled={linking !== null} onLink={() => void link(r.mod.id, c.gbId)} />
      ))}
    </div>
  );

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Найти на GameBanana"
      wide
      footer={<Button variant="primary" onClick={onClose} disabled={linking !== null}>Готово</Button>}
    >
      {err && <div className="mb-3 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>}
      {loading ? (
        <div className="flex flex-col items-center gap-3 py-12">
          <Spinner className="size-7" />
          <div className="text-sm font-medium">Ищем совпадения…</div>
          <div className="text-xs text-muted">Сравниваем {unlinked.length} модов без привязки с GameBanana</div>
        </div>
      ) : report ? (
        rows.length === 0 ? (
          <Empty icon={<Link2 />} title="Все моды уже привязаны" hint="Непривязанных модов не осталось." />
        ) : (
          <div className="space-y-2.5">
            <div className="text-xs text-muted">
              Привязано автоматически: {autoCount} · требуют внимания: {pending}
            </div>
            {rows.map((r) => {
              const open2 = expanded.has(r.mod.id);
              const weak = r.kind === "suggest" && (r.cands[0].score ?? 1) < WEAK_SCORE;
              return (
                <div key={r.mod.id} className="grid grid-cols-1 gap-3 rounded-xl border border-line bg-panel-2/60 p-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)]">
                  <div className="flex min-w-0 items-center gap-3">
                    <ModThumb mod={r.mod} />
                    <div className="min-w-0">
                      <div className="truncate text-sm font-medium" title={r.mod.folder}>{r.mod.folder}</div>
                      <div className="truncate text-xs text-muted">{r.mod.name !== r.mod.folder ? r.mod.name : "Локальный мод"}</div>
                    </div>
                  </div>
                  <div className="min-w-0">
                    {r.kind === "auto" ? (
                      <div className="flex items-center gap-2">
                        <Badge tone="ok"><Check className="size-3" /> Привязано автоматически</Badge>
                        <span className="min-w-0 flex-1 truncate text-sm" title={r.name}>{r.name}</span>
                      </div>
                    ) : done.has(r.mod.id) ? (
                      <Badge tone="ok"><Check className="size-3" /> Привязано</Badge>
                    ) : r.kind === "suggest" && !weak ? (
                      <div>
                        <CandRow cand={r.cands[0]} busy={linking === r.mod.id} disabled={linking !== null} onLink={() => void link(r.mod.id, r.cands[0].gbId)} />
                        {r.cands.length > 1 && (
                          <>
                            <button
                              type="button"
                              onClick={() => toggleExpanded(r.mod.id)}
                              className="mt-1.5 inline-flex items-center gap-1 text-xs text-muted hover:text-text cursor-pointer"
                            >
                              <ChevronDown className={cn("size-3.5 transition-transform", open2 && "rotate-180")} />
                              Другие варианты ({r.cands.length - 1})
                            </button>
                            {open2 && candList(r, r.cands.slice(1))}
                          </>
                        )}
                        <ManualSearch game={game} disabled={linking !== null} linking={linking === r.mod.id} onLink={(id) => void link(r.mod.id, id)} />
                      </div>
                    ) : r.kind === "suggest" ? (
                      <div>
                        <div className="mb-1.5 text-xs font-medium text-warn">Не найдено точное совпадение</div>
                        <button
                          type="button"
                          onClick={() => toggleExpanded(r.mod.id)}
                          className="inline-flex items-center gap-1 text-xs text-muted hover:text-text cursor-pointer"
                        >
                          <ChevronDown className={cn("size-3.5 transition-transform", open2 && "rotate-180")} />
                          Возможные варианты ({r.cands.length})
                        </button>
                        {open2 && candList(r, r.cands)}
                        <div className="mt-2">{pasteField(r.mod.id)}</div>
                        <ManualSearch game={game} disabled={linking !== null} linking={linking === r.mod.id} onLink={(id) => void link(r.mod.id, id)} />
                      </div>
                    ) : (
                      <div>
                        <div className="mb-1.5 text-xs font-medium text-muted">Не найдено</div>
                        {pasteField(r.mod.id)}
                        <ManualSearch game={game} disabled={linking !== null} linking={linking === r.mod.id} onLink={(id) => void link(r.mod.id, id)} />
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )
      ) : null}
    </Modal>
  );
}

export default function Library() {
  const game = useGame();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const modsQ = useMods(game);
  const conflictsQ = useConflicts(game);
  const { status: gameStatus, canInstall } = useGameStatus(game);

  const [search, setSearch] = useState("");
  const [tab, setTab] = useState<TabKey>("all");
  const [character, setCharacter] = useState<string>("all");
  const [detail, setDetail] = useState<InstalledMod | null>(null);
  const [charDraft, setCharDraft] = useState("");
  /** files to delete: one file, or every file of a mod */
  const [toDelete, setToDelete] = useState<InstalledMod[] | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [variantsKey, setVariantsKey] = useState<string | null>(null);
  const [groupBusy, setGroupBusy] = useState<string | null>(null);
  const [keysOf, setKeysOf] = useState<InstalledMod | null>(null);
  const [autoLinkOpen, setAutoLinkOpen] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [pageBusy, setPageBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const mods = useMemo(() => modsQ.data ?? [], [modsQ.data]);
  const { names: charMap, icons: charIcons, hiRes: charHiRes } = useModCharacters(game, mods);
  const allChars = useAllCharacters(game);
  const charOf = (m: InstalledMod) => charMap.get(m.id) ?? null;
  const groups = useMemo(() => groupMods(mods), [mods]);
  const groupOf = (m: InstalledMod) => groups.find((g) => g.mods.some((x) => x.id === m.id)) ?? null;
  const toggleGroup = useGroupToggle(game);
  const openAuthor = useOpenAuthor((e) => setErr(errorText(e)));

  const conflictedIds = useMemo(() => {
    const s = new Set<string>();
    for (const c of conflictsQ.data ?? []) {
      if (c.ignored) continue;
      for (const id of c.mods) s.add(id);
    }
    return s;
  }, [conflictsQ.data]);

  const groupConflicted = (g: ModGroup) => g.mods.some((m) => conflictedIds.has(m.id));
  // counted per mod: several files of one GameBanana mod are one entry
  const counts = useMemo(
    () => ({
      all: groups.length,
      enabled: groups.filter((g) => g.enabled.length > 0).length,
      disabled: groups.filter((g) => g.enabled.length === 0).length,
      updates: groups.filter((g) => g.hasUpdate).length,
      conflicts: groups.filter((g) => g.mods.some((m) => conflictedIds.has(m.id))).length,
    }),
    [groups, conflictedIds],
  );

  const characterOptions = useMemo(
    () =>
      allChars.list
        .filter((c) => c.installed > 0)
        .map((c) => ({ key: c.name, name: c.name, iconUrl: c.iconUrl, hiRes: c.hiRes, count: c.installed })),
    [allChars.list],
  );

  // every character of the game (not only those with installed mods) for the mod detail picker
  const pickerOptions = useMemo(
    () => allChars.list.map((c) => ({ key: c.name, name: c.name, iconUrl: c.iconUrl, hiRes: c.hiRes, count: c.installed || undefined })),
    [allChars.list],
  );

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    const charOk = (m: InstalledMod) => {
      const ch = charMap.get(m.id) ?? null;
      if (character === NO_CHARACTER) return !ch;
      return character === "all" || ch === character;
    };
    const textOk = (m: InstalledMod) => {
      const ch = charMap.get(m.id) ?? "";
      return [m.name, ch, m.author ?? "", variantLabel(m)].some((t) => t.toLowerCase().includes(q));
    };
    return groups.filter((g) => {
      if (tab === "enabled" && g.enabled.length === 0) return false;
      if (tab === "disabled" && g.enabled.length > 0) return false;
      if (tab === "updates" && !g.hasUpdate) return false;
      if (tab === "conflicts" && !g.mods.some((m) => conflictedIds.has(m.id))) return false;
      if (!g.mods.some(charOk)) return false;
      if (q && !g.mods.some(textOk)) return false;
      return true;
    });
  }, [groups, tab, character, search, conflictedIds, charMap]);
  const variantsGroup = variantsKey ? groups.find((g) => g.key === variantsKey) ?? null : null;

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

  async function toggleWhole(g: ModGroup, enabled: boolean) {
    setErr(null);
    setGroupBusy(g.key);
    try {
      await toggleGroup(g, enabled);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setGroupBusy(null);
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

  /** Updates every file of the mod that has a newer upload. */
  async function runGroupUpdate(g: ModGroup) {
    setErr(null);
    setGroupBusy(g.key);
    try {
      // folders unpacked from one file are updated together by one task
      const files = new Set<number>();
      for (const m of g.mods.filter((x) => x.hasUpdate)) {
        if (m.gbFileId !== null) {
          if (files.has(m.gbFileId)) continue;
          files.add(m.gbFileId);
        }
        await api.updateMod(game, m.id);
      }
      navigate("/downloads");
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setGroupBusy(null);
    }
  }

  async function doDelete() {
    if (!toDelete) return;
    setErr(null);
    setDeleting(true);
    try {
      for (const m of toDelete) await api.deleteMod(game, m.id);
      if (detail && toDelete.some((m) => m.id === detail.id)) setDetail(null);
      setToDelete(null);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setDeleting(false);
      await qc.invalidateQueries({ queryKey: ["mods", game] });
      await qc.invalidateQueries({ queryKey: ["games"] });
    }
  }

  async function saveCharacter() {
    if (!detail) return;
    setErr(null);
    const value = characterToStore(charDraft);
    // other files of the same mod that showed the same character follow it
    const old = charOf(detail);
    const g = groupOf(detail);
    const targets = g ? g.mods.filter((m) => m.id === detail.id || charOf(m) === old) : [detail];
    try {
      for (const m of targets) await api.setModCharacter(game, m.id, value);
      setDetail({ ...detail, character: value });
      await qc.invalidateQueries({ queryKey: ["mods", game] });
    } catch (e) {
      setErr(errorText(e));
    }
  }

  function openDetail(m: InstalledMod) {
    setDetail(m);
    setCharDraft(m.character ? characterToPicker(m.character) : (charOf(m) ?? ""));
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
              title="Открыть папку модов в проводнике"
              onClick={() => void api.openModFolder(game, null).catch((e) => setErr(errorText(e)))}
            >
              <FolderOpen className="size-4" /> Открыть папку
            </Button>
            <Button onClick={() => setAutoLinkOpen(true)}>
              <Link2 className="size-4" /> Найти на GameBanana
            </Button>
            <Button loading={pageBusy} onClick={() => void checkUpdates()}>
              <RefreshCw className="size-4" /> Проверить обновления
            </Button>
            <span title={canInstall ? undefined : gameStatus?.message ?? "Папка модов не найдена — установка недоступна"}>
              <Button variant="primary" loading={pageBusy} disabled={!canInstall} onClick={() => void installFromFile()}>
                <Upload className="size-4" /> Установить из файла
              </Button>
            </span>
          </>
        }
      />

      <RabbitFxBanner game={game} modsVersion={modsQ.dataUpdatedAt} />

      <div className="mb-4 flex flex-wrap items-center gap-3">
        <Input
          icon={<Search />}
          placeholder="Мод, персонаж или автор…"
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
        <CharacterPicker<string>
          value={character === "all" ? null : character}
          onChange={(v) => setCharacter(v ?? "all")}
          options={characterOptions}
          extra={[{ key: NO_CHARACTER, name: "Без персонажа" }]}
          className="max-w-56"
        />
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
          hint="Установите мод из архива или привяжите существующие папки к GameBanana."
          action={
            <Button variant="primary" onClick={() => setAutoLinkOpen(true)}>
              <Link2 className="size-4" /> Найти на GameBanana
            </Button>
          }
        />
      ) : filtered.length === 0 ? (
        <Empty icon={<Search />} title="Ничего не найдено" hint="Попробуйте изменить поиск или фильтры." />
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-4">
          {filtered.map((g) => {
            const m = g.primary;
            return (
              <ModCard
                key={g.key}
                mod={groupCardMod(g)}
                charName={charOf(m)}
                charIcon={charIcons.get(m.id) ?? null}
                charHiRes={charHiRes.get(m.id)}
                conflicted={groupConflicted(g)}
                updating={groupBusy === g.key || g.mods.some((x) => busyId === x.id)}
                busy={groupBusy === g.key}
                variants={{ total: g.mods.length, active: g.enabled.length, onOpen: () => setVariantsKey(g.key) }}
                onOpen={() => openDetail(m)}
                onToggle={(v) => void toggleWhole(g, v)}
                onOpenFolder={() => void api.openModFolder(game, m.id).catch((e) => setErr(errorText(e)))}
                onKeys={() => setKeysOf(keysTarget(g))}
                onUpdate={() => void runGroupUpdate(g)}
                onDelete={() => setToDelete(g.mods)}
                onAuthor={canOpenAuthor(m) ? () => void openAuthor(m) : undefined}
              />
            );
          })}
        </div>
      )}

      <ModVariantsModal
        group={variantsGroup}
        onClose={() => setVariantsKey(null)}
        conflictedIds={conflictedIds}
        busyId={busyId}
        onToggle={(m, v) => void toggle(m, v)}
        onKeys={(m) => setKeysOf(m)}
        onOpenFolder={(m) => void api.openModFolder(game, m.id).catch((e) => setErr(errorText(e)))}
        onUpdate={(m) => void runUpdate(m)}
        onDelete={(m) => setToDelete([m])}
      />

      <RebindModal
        game={game}
        mod={keysOf}
        siblings={keysOf && charOf(keysOf) ? mods.filter((m) => charOf(m) === charOf(keysOf)) : mods}
        onClose={() => setKeysOf(null)}
      />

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
                <ModPreview mod={detail} charName={charOf(detail)} charIcon={charIcons.get(detail.id) ?? null} charHiRes={charHiRes.get(detail.id)} />
              </div>
              <div className="flex min-w-0 flex-1 flex-col gap-1.5 text-sm">
                <div className="flex items-center gap-2 flex-wrap">
                  <Badge tone={detail.enabled ? "ok" : "default"}>
                    {detail.enabled ? "Включён" : "Выключен"}
                  </Badge>
                  {detail.hasUpdate && <Badge overlay tone="warn">Обновление</Badge>}
                  {conflictedIds.has(detail.id) && <Badge overlay tone="danger">Конфликт</Badge>}
                </div>
                {canOpenAuthor(detail) ? (
                  <button
                    type="button"
                    title="Все моды автора"
                    onClick={() => void openAuthor(detail)}
                    className="w-fit max-w-full truncate text-left text-muted hover:text-accent-2 hover:underline cursor-pointer"
                  >
                    {detail.author}
                  </button>
                ) : (
                  <div className="truncate text-muted">{detail.author ?? "Автор неизвестен"}</div>
                )}
                <div className="text-xs text-muted">Установлен {timeAgo(detail.installedAt)}</div>
              </div>
            </div>

            <div className="space-y-2 text-sm">
              <div>
                <div className="text-xs text-muted">Папка</div>
                <div className="mt-0.5 break-all font-medium">{detail.folder}</div>
              </div>
              <div>
                <div className="text-xs text-muted">Путь</div>
                <div className="mt-0.5 break-all text-xs text-muted">{detail.path}</div>
              </div>
              <div className="flex flex-wrap gap-x-6 gap-y-1 pt-1 text-xs text-muted">
                <span>Размер: <b className="text-text">{formatBytes(detail.sizeBytes)}</b></span>
                <span>INI-файлов: <b className="text-text">{detail.iniCount}</b></span>
              </div>
            </div>

            <div>
              <div className="mb-1.5 text-xs text-muted">Персонаж</div>
              <CharacterPicker<string>
                value={charDraft || CHAR_NONE}
                onChange={(v) => setCharDraft(v ?? CHAR_NONE)}
                onCustom={(text) => setCharDraft(text)}
                options={pickerOptions}
                allLabel={null}
                extra={[
                  { key: CHAR_NONE, name: "Без персонажа" },
                  { key: CHAR_OTHER, name: OTHER_LABEL },
                ]}
                fallbackLabel={charDraft}
              />
            </div>

            <div className="flex flex-wrap gap-2">
              {detail.gbId !== null && (
                <Button onClick={() => navigate(`/store/${detail.gbId}`)}>
                  <ExternalLink className="size-4" /> Страница мода
                </Button>
              )}
              {(groupOf(detail)?.mods.length ?? 1) > 1 && (
                <Button onClick={() => { const g = groupOf(detail); setDetail(null); if (g) setVariantsKey(g.key); }}>
                  <Layers className="size-4" /> Файлы мода ({groupOf(detail)?.mods.length})
                </Button>
              )}
            </div>
          </div>
        )}
      </Modal>

      <Modal
        open={toDelete !== null}
        onClose={() => { if (!deleting) setToDelete(null); }}
        title={toDelete && toDelete.length > 1 ? "Удалить мод со всеми файлами" : "Удалить мод"}
        footer={
          <>
            <Button variant="ghost" disabled={deleting} onClick={() => setToDelete(null)}>Отмена</Button>
            <Button variant="danger" loading={deleting} onClick={() => void doDelete()}>
              Удалить
            </Button>
          </>
        }
      >
        <p className="text-sm">
          {toDelete && toDelete.length > 1 ? `Все файлы мода (${toDelete.length}) будут перемещены в корзину.` : "Мод будет перемещён в корзину."}
        </p>
        {toDelete && toDelete.length > 0 && (
          <p className="mt-2 text-sm font-medium break-all">
            {toDelete[0].name}
            {toDelete.length === 1 && (groupOf(toDelete[0])?.mods.length ?? 1) > 1 && (
              <span className="text-muted"> — {distinctLabel(toDelete[0], mods)}</span>
            )}
          </p>
        )}
      </Modal>

      <AutoLinkModal game={game} open={autoLinkOpen} onClose={() => setAutoLinkOpen(false)} mods={mods} />
    </div>
  );
}

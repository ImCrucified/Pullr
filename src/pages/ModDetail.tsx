import { useMemo, useState, type ReactNode } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ArrowLeft, CalendarClock, Check, Download, ExternalLink,
  FileText, Heart, Images, Tag, User, type LucideIcon,
} from "lucide-react";
import { api } from "../api";
import { useGameStatus, useGbDetail, useMods } from "../hooks";
import { useApp, useGame } from "../store";
import { Badge, Button, Checkbox, Empty, Modal, Spinner, Tabs } from "../components/ui";
import { cn, errorText, formatBytes, formatNumber, GAME_META, timeAgo } from "../lib/utils";
import type { GbFile } from "../types";
import NsfwImage from "../components/NsfwImage";
import { openDescriptionLink, sanitizeGbHtml } from "../lib/safeHtml";
import Lightbox from "../components/Lightbox";

const THUMB_PX = { s: 130, m: 220, l: 340 } as const;

type Tab = "desc" | "gallery" | "files" | "changes";

function InfoCard({ label, icon: Icon, children }: { label: string; icon: LucideIcon; children: ReactNode }) {
  return (
    <div className="flex h-[68px] items-center gap-3 rounded-xl border border-line bg-panel px-3.5 min-w-0">
      <div className="grid size-9 shrink-0 place-items-center rounded-lg text-accent [background:color-mix(in_oklab,var(--color-accent)_14%,transparent)]">
        <Icon className="size-[18px]" />
      </div>
      <div className="min-w-0">
        <div className="text-[11px] text-muted">{label}</div>
        <div className="mt-0.5 flex items-center gap-2 text-sm font-semibold min-w-0">{children}</div>
      </div>
    </div>
  );
}

/** GameBanana description: sanitized HTML, links open in the browser. */
function GbHtml({ html }: { html: string }) {
  const safe = useMemo(() => sanitizeGbHtml(html), [html]);
  return (
    <div
      className="gb-html text-sm leading-relaxed break-words"
      onClick={openDescriptionLink}
      dangerouslySetInnerHTML={{ __html: safe }}
    />
  );
}

function FileMeta({ f }: { f: GbFile }) {
  const chip = "inline-flex items-center gap-1 rounded-md border border-line bg-bg/50 px-1.5 py-0.5 text-[11px] text-muted";
  return (
    <div className="mt-2 flex flex-wrap items-center gap-1.5">
      <span className={chip}>{formatBytes(f.size)}</span>
      <span className={chip}>{timeAgo(f.dateAdded)}</span>
      <span className={chip}><Download className="size-3" />{formatNumber(f.downloadCount)}</span>
    </div>
  );
}

function FileList({
  files,
  onInstall,
  installingId,
  blocked,
}: {
  files: GbFile[];
  onInstall: (fileId: number) => void;
  installingId: number | null;
  /** tooltip text when installing is unavailable, else null */
  blocked: string | null;
}) {
  if (files.length === 0) return <Empty icon={<FileText />} title="Файлов нет" />;
  return (
    <div className="space-y-2">
      {files.map((f) => (
        <div
          key={f.id}
          className="flex flex-col sm:flex-row sm:items-center gap-3 rounded-xl bg-panel-2/60 border border-line p-3"
        >
          <div className="min-w-0 flex-1">
            <div className="font-semibold text-sm break-all">{f.filename}</div>
            {f.description && <div className="text-xs text-muted mt-1 break-words">{f.description}</div>}
            <FileMeta f={f} />
          </div>
          <span title={blocked ?? undefined}>
            <Button
              size="sm"
              variant="primary"
              onClick={() => onInstall(f.id)}
              loading={installingId === f.id}
              disabled={installingId !== null || blocked !== null}
            >
              Установить
            </Button>
          </span>
        </div>
      ))}
    </div>
  );
}

function FilePicker({
  files, selected, onToggle, onAll, disabled,
}: { files: GbFile[]; selected: Set<number>; onToggle: (id: number) => void; onAll: () => void; disabled: boolean }) {
  return (
    <div className="space-y-2">
      <button type="button" onClick={onAll} disabled={disabled} className="text-xs text-accent-2 hover:underline cursor-pointer disabled:opacity-50">
        {selected.size === files.length ? "Снять выбор" : "Выбрать все"}
      </button>
      {files.map((f) => (
        <label
          key={f.id}
          className={cn(
            "flex items-start gap-3 rounded-xl border p-3 cursor-pointer transition-colors",
            selected.has(f.id) ? "border-accent bg-accent/10" : "border-line bg-panel-2/60 hover:border-accent/60",
          )}
        >
          <Checkbox checked={selected.has(f.id)} disabled={disabled} onChange={() => onToggle(f.id)} className="mt-0.5" />
          <div className="min-w-0 flex-1">
            <div className="font-semibold text-sm break-all">{f.filename}</div>
            {f.description && <div className="text-xs text-muted mt-1 break-words whitespace-pre-line">{f.description}</div>}
            <FileMeta f={f} />
          </div>
        </label>
      ))}
    </div>
  );
}

export default function ModDetail() {
  const { gbId } = useParams();
  const id = Number(gbId);
  const valid = Number.isFinite(id) && id > 0;
  const navigate = useNavigate();
  const game = useGame();
  const qc = useQueryClient();

  const detail = useGbDetail(valid ? id : 0);
  const mods = useMods(game);
  const { status, canInstall } = useGameStatus(game);
  const blockedTip = canInstall ? null : status?.message ?? "Папка модов не найдена — установка недоступна";
  const thumb = useApp((st) => st.galleryThumb);
  const setThumb = useApp((st) => st.setGalleryThumb);

  const [tab, setTab] = useState<Tab>("desc");
  const [fileModal, setFileModal] = useState(false);
  const [galleryIndex, setGalleryIndex] = useState<number | null>(null);
  const [installingId, setInstallingId] = useState<number | null>(null);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [batchBusy, setBatchBusy] = useState(false);
  const [batchErr, setBatchErr] = useState<string | null>(null);
  const [started, setStarted] = useState(false);

  const install = useMutation({
    mutationFn: (fileId: number) => api.installMod(game, id, fileId),
    onMutate: (fileId) => setInstallingId(fileId),
    onSuccess: () => {
      setStarted(true);
      setFileModal(false);
      qc.invalidateQueries({ queryKey: ["downloads"] });
    },
    onSettled: () => setInstallingId(null),
  });

  const installSelected = async () => {
    setBatchBusy(true);
    setBatchErr(null);
    try {
      // Queue every selected file before closing the dialog.
      for (const fid of selected) await api.installMod(game, id, fid);
      await qc.invalidateQueries({ queryKey: ["downloads"] });
      setFileModal(false);
      navigate("/downloads");
    } catch (e) {
      setBatchErr(errorText(e));
    } finally {
      setBatchBusy(false);
    }
  };

  const backButton = (
    <Button variant="ghost" onClick={() => navigate(-1)}>
      <ArrowLeft className="size-4" /> Назад
    </Button>
  );

  if (!valid) {
    return (
      <div>
        {backButton}
        <div className="mt-4 rounded-lg border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
          Некорректный идентификатор мода.
        </div>
      </div>
    );
  }

  if (detail.isLoading) {
    return (
      <div>
        {backButton}
        <div className="flex justify-center py-20"><Spinner /></div>
      </div>
    );
  }

  if (detail.isError || !detail.data) {
    return (
      <div>
        {backButton}
        <div className="mt-4 rounded-lg border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
          {errorText(detail.error ?? "Не удалось загрузить мод")}
        </div>
      </div>
    );
  }

  const d = detail.data;
  const s = d.summary;
  const hero = d.images[0] || s.thumbnail || null;
  const installed = (mods.data ?? []).some((m) => m.gbId === id);

  const handleInstall = () => {
    if (d.files.length === 1) install.mutate(d.files[0].id);
    else if (d.files.length > 1) {
      setSelected(new Set());
      setBatchErr(null);
      setFileModal(true);
    }
  };

  return (
    <div>
      <div className="mb-3">{backButton}</div>

      <div className="relative h-64 rounded-2xl overflow-hidden border border-line">
        {hero ? (
          <NsfwImage src={hero} nsfw={s.nsfw} revealKey={s.id} alt={s.name} className="absolute inset-0" />
        ) : (
          <div className={`absolute inset-0 bg-gradient-to-br ${GAME_META[game].gradient}`} />
        )}
        <div className="absolute inset-0 bg-gradient-to-t from-bg via-bg/75 to-bg/10" />
        <div className="absolute inset-0 bg-[radial-gradient(500px_200px_at_0%_100%,color-mix(in_oklab,var(--color-accent)_20%,transparent),transparent_70%)]" />
        <div className="absolute inset-x-0 bottom-0 p-6">
          <div className="flex items-center gap-2 flex-wrap">
            {s.categoryName && <Badge tone="accent">{s.categoryName}</Badge>}
            {installed && <Badge tone="ok">Установлен</Badge>}
            {s.nsfw && <Badge tone="danger">18+</Badge>}
          </div>
          <h1 className="font-display text-3xl font-semibold leading-tight mt-2 break-words">{s.name}</h1>
          <div className="text-sm text-muted mt-1">{s.author ? `Автор: ${s.author}` : "Автор неизвестен"}</div>
        </div>
      </div>

      <div className="grid grid-cols-2 lg:grid-cols-4 gap-3 mt-4">
        <InfoCard label="Персонаж / категория" icon={Tag}>
          <span className="truncate">{s.categoryName ?? "—"}</span>
        </InfoCard>
        <InfoCard label="Автор" icon={User}>
          {s.authorAvatar && <img src={s.authorAvatar} alt="" className="size-5 rounded-full object-cover shrink-0" />}
          {s.authorId ? (
            <button
              type="button"
              title="Все моды автора"
              onClick={() => navigate(`/authors/${s.authorId}`)}
              className="truncate hover:text-accent-2 hover:underline cursor-pointer"
            >
              {s.author ?? "—"}
            </button>
          ) : (
            <span className="truncate">{s.author ?? "—"}</span>
          )}
        </InfoCard>
        <InfoCard label="Загрузки" icon={Download}>
          <span>{formatNumber(s.downloads)}</span>
        </InfoCard>
        <InfoCard label="Лайки" icon={Heart}>
          <span>{formatNumber(s.likes)}</span>
        </InfoCard>
      </div>

      <div className="flex flex-wrap items-center gap-2 mt-3">
        <span className="flex items-center gap-1 text-xs text-muted">
          <CalendarClock className="size-3.5" /> Добавлен {timeAgo(s.dateAdded)}
        </span>
        <span className="text-xs text-muted">·</span>
        <span className="text-xs text-muted">Обновлён {timeAgo(s.dateModified)}</span>
      </div>

      {d.tags.length > 0 && (
        <div className="flex flex-wrap gap-1.5 mt-3">
          {d.tags.map((t) => <Badge key={t}>{t}</Badge>)}
        </div>
      )}

      <div className="flex flex-wrap items-center gap-2 mt-4">
        <span title={blockedTip ?? undefined}>
          <Button
            variant="primary"
            onClick={handleInstall}
            loading={installingId !== null}
            disabled={d.files.length === 0 || !canInstall}
          >
            <Download className="size-4" />
            {installed ? "Переустановить" : "Установить"}
          </Button>
        </span>
        <Button variant="secondary" onClick={() => void openUrl(s.url)}>
          <ExternalLink className="size-4" /> Открыть на GameBanana
        </Button>
        {started && (
          <span className="flex items-center gap-1.5 text-sm text-ok">
            <Check className="size-4" /> Добавлено в загрузки ·
            <Link to="/downloads" className="underline hover:text-accent-2">Открыть</Link>
          </span>
        )}
      </div>
      {install.error && (
        <div className="mt-3 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">
          {errorText(install.error)}
        </div>
      )}

      <div className="mt-5">
        <Tabs<Tab>
          value={tab}
          onChange={setTab}
          items={[
            { value: "desc", label: "Описание" },
            { value: "gallery", label: "Галерея", count: d.images.length },
            { value: "files", label: "Файлы", count: d.files.length },
            { value: "changes", label: "Изменения" },
          ]}
        />
        <div className="mt-3 rounded-xl bg-panel border border-line p-5">
          {tab === "desc" &&
            (d.descriptionHtml ? (
              <GbHtml html={d.descriptionHtml} />
            ) : (
              <Empty icon={<FileText />} title="Описание отсутствует" />
            ))}

          {tab === "gallery" &&
            (d.images.length > 0 ? (
              <div>
                <div className="mb-3 flex items-center justify-end gap-2 text-xs text-muted">
                  Размер миниатюр
                  <div className="flex gap-0.5 rounded-lg border border-line bg-panel-2 p-0.5">
                    {(["s", "m", "l"] as const).map((k) => (
                      <button
                        key={k}
                        type="button"
                        onClick={() => setThumb(k)}
                        aria-pressed={thumb === k}
                        className={cn(
                          "h-6 w-8 rounded-md text-xs font-medium cursor-pointer",
                          thumb === k ? "bg-accent text-on-accent" : "text-muted hover:text-text",
                        )}
                      >
                        {k.toUpperCase()}
                      </button>
                    ))}
                  </div>
                </div>
                <div
                  className="grid gap-3"
                  style={{ gridTemplateColumns: `repeat(auto-fill, minmax(${THUMB_PX[thumb]}px, 1fr))` }}
                >
                  {d.images.map((src, i) => (
                    <div
                      key={`${src}-${i}`}
                      role="button"
                      onClick={() => setGalleryIndex(i)}
                      className="relative aspect-video overflow-hidden rounded-lg border border-line hover:border-accent transition-colors cursor-pointer"
                    >
                      <NsfwImage src={src} nsfw={s.nsfw} revealKey={s.id} alt={`Изображение ${i + 1}`} className="absolute inset-0" />
                    </div>
                  ))}
                </div>
              </div>
            ) : (
              <Empty icon={<Images />} title="Галерея пуста" />
            ))}

          {tab === "files" && (
            <FileList files={d.files} onInstall={(fid) => install.mutate(fid)} installingId={installingId} blocked={blockedTip} />
          )}

          {tab === "changes" &&
            (d.changelog.length > 0 ? (
              <ul className="space-y-2 text-sm">
                {d.changelog.map((c, i) => (
                  <li key={i} className="rounded-lg bg-panel-2 p-3 whitespace-pre-wrap break-words">{c}</li>
                ))}
              </ul>
            ) : (
              <Empty icon={<FileText />} title="Изменений нет" />
            ))}
        </div>
      </div>

      <Modal
        open={fileModal}
        onClose={() => !batchBusy && setFileModal(false)}
        title="Выберите файлы"
        footer={
          <>
            <Button variant="ghost" onClick={() => setFileModal(false)} disabled={batchBusy}>
              Закрыть
            </Button>
            <Button variant="primary" onClick={() => void installSelected()} loading={batchBusy} disabled={selected.size === 0 || !canInstall} title={blockedTip ?? undefined}>
              Установить выбранные ({selected.size})
            </Button>
          </>
        }
      >
        <FilePicker
          files={d.files}
          selected={selected}
          disabled={batchBusy}
          onToggle={(fid) =>
            setSelected((prev) => {
              const n = new Set(prev);
              if (n.has(fid)) n.delete(fid); else n.add(fid);
              return n;
            })
          }
          onAll={() =>
            setSelected((prev) => (prev.size === d.files.length ? new Set() : new Set(d.files.map((f) => f.id))))
          }
        />
        {batchErr && <div className="mt-3 text-sm text-danger break-words">{batchErr}</div>}
      </Modal>

      {galleryIndex !== null && d.images[galleryIndex] && (
        <Lightbox images={d.images} index={galleryIndex} onIndex={setGalleryIndex} onClose={() => setGalleryIndex(null)} />
      )}
    </div>
  );
}

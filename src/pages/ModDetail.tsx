import { useState, type ReactNode } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ArrowLeft, CalendarClock, Check, ChevronLeft, ChevronRight, Download, ExternalLink,
  FileText, Heart, Images, User,
} from "lucide-react";
import { api } from "../api";
import { useGbDetail, useMods } from "../hooks";
import { useGame } from "../store";
import { Badge, Button, Empty, Modal, Spinner, Tabs } from "../components/ui";
import { errorText, formatBytes, formatNumber, GAME_META, timeAgo } from "../lib/utils";
import type { GbFile } from "../types";
import NsfwImage from "../components/NsfwImage";

type Tab = "desc" | "gallery" | "files" | "changes";

function InfoCard({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="rounded-xl bg-panel border border-line p-3 min-w-0">
      <div className="text-[11px] uppercase tracking-wide text-muted">{label}</div>
      <div className="mt-1 flex items-center gap-2 text-sm font-medium min-w-0">{children}</div>
    </div>
  );
}

function FileList({
  files,
  onInstall,
  installingId,
}: {
  files: GbFile[];
  onInstall: (fileId: number) => void;
  installingId: number | null;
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
            <div className="font-medium text-sm break-all">{f.filename}</div>
            {f.description && <div className="text-xs text-muted mt-0.5 break-words">{f.description}</div>}
            <div className="text-xs text-muted mt-1 flex flex-wrap items-center gap-3">
              <span>{formatBytes(f.size)}</span>
              <span>{timeAgo(f.dateAdded)}</span>
              <span className="flex items-center gap-1">
                <Download className="size-3.5" />{formatNumber(f.downloadCount)}
              </span>
            </div>
          </div>
          <Button
            size="sm"
            variant="primary"
            onClick={() => onInstall(f.id)}
            loading={installingId === f.id}
            disabled={installingId !== null}
          >
            Установить
          </Button>
        </div>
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

  const [tab, setTab] = useState<Tab>("desc");
  const [fileModal, setFileModal] = useState(false);
  const [galleryIndex, setGalleryIndex] = useState<number | null>(null);
  const [installingId, setInstallingId] = useState<number | null>(null);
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
    else if (d.files.length > 1) setFileModal(true);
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
        <div className="absolute inset-0 bg-gradient-to-t from-bg via-bg/70 to-transparent" />
        <div className="absolute inset-x-0 bottom-0 p-6">
          <div className="flex items-center gap-2 flex-wrap">
            {s.categoryName && <Badge tone="accent">{s.categoryName}</Badge>}
            {installed && <Badge tone="ok">Установлен</Badge>}
            {s.nsfw && <Badge tone="danger">18+</Badge>}
          </div>
          <h1 className="text-3xl font-bold mt-2 break-words">{s.name}</h1>
          <div className="text-sm text-muted mt-1">{s.author ? `by ${s.author}` : "Автор неизвестен"}</div>
        </div>
      </div>

      <div className="grid grid-cols-2 lg:grid-cols-4 gap-3 mt-4">
        <InfoCard label="Персонаж / категория">
          <span className="truncate">{s.categoryName ?? "—"}</span>
        </InfoCard>
        <InfoCard label="Автор">
          {s.authorAvatar ? (
            <img src={s.authorAvatar} alt="" className="size-6 rounded-full object-cover shrink-0" />
          ) : (
            <User className="size-4 text-muted shrink-0" />
          )}
          <span className="truncate">{s.author ?? "—"}</span>
        </InfoCard>
        <InfoCard label="Загрузки">
          <Download className="size-4 text-muted shrink-0" />
          <span>{formatNumber(s.downloads)}</span>
        </InfoCard>
        <InfoCard label="Лайки">
          <Heart className="size-4 text-muted shrink-0" />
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
        <Button
          variant="primary"
          onClick={handleInstall}
          loading={installingId !== null}
          disabled={d.files.length === 0}
        >
          <Download className="size-4" />
          {installed ? "Переустановить" : "Установить"}
        </Button>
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
        <div className="mt-3 rounded-xl bg-panel border border-line p-4">
          {tab === "desc" &&
            (d.descriptionHtml ? (
              <div
                className="gb-html text-sm leading-relaxed break-words"
                dangerouslySetInnerHTML={{ __html: d.descriptionHtml }}
              />
            ) : (
              <Empty icon={<FileText />} title="Описание отсутствует" />
            ))}

          {tab === "gallery" &&
            (d.images.length > 0 ? (
              <div className="grid grid-cols-2 md:grid-cols-3 gap-3">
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
            ) : (
              <Empty icon={<Images />} title="Галерея пуста" />
            ))}

          {tab === "files" && (
            <FileList files={d.files} onInstall={(fid) => install.mutate(fid)} installingId={installingId} />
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
        onClose={() => setFileModal(false)}
        title="Выберите файл"
        footer={
          <Button variant="ghost" onClick={() => setFileModal(false)} disabled={installingId !== null}>
            Закрыть
          </Button>
        }
      >
        <FileList files={d.files} onInstall={(fid) => install.mutate(fid)} installingId={installingId} />
      </Modal>

      <Modal
        open={galleryIndex !== null}
        onClose={() => setGalleryIndex(null)}
        title="Галерея"
      >
        {galleryIndex !== null && d.images[galleryIndex] && (
          <div className="space-y-3">
            <img
              src={d.images[galleryIndex]}
              alt={`Изображение ${galleryIndex + 1}`}
              className="w-full rounded-lg"
            />
            {d.images.length > 1 && (
              <div className="flex items-center justify-between gap-2">
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setGalleryIndex((galleryIndex - 1 + d.images.length) % d.images.length)}
                >
                  <ChevronLeft className="size-4" /> Назад
                </Button>
                <span className="text-xs text-muted">{galleryIndex + 1} / {d.images.length}</span>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setGalleryIndex((galleryIndex + 1) % d.images.length)}
                >
                  Далее <ChevronRight className="size-4" />
                </Button>
              </div>
            )}
          </div>
        )}
      </Modal>
    </div>
  );
}

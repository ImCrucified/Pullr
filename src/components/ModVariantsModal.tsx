// Files of one GameBanana mod: each one can be turned on separately.
import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { Download, ExternalLink, FolderOpen, Keyboard, Trash2 } from "lucide-react";
import { api } from "../api";
import { Badge, Button, Modal, Switch } from "./ui";
import { ModPreview } from "./ModCard";
import { cn, formatBytes, timeAgo } from "../lib/utils";
import { distinctLabel, variantLabel, type ModGroup } from "../lib/modGroups";
import type { InstalledMod } from "../types";

function RowBtn({ title, onClick, danger, children }: { title: string; onClick: () => void; danger?: boolean; children: React.ReactNode }) {
  return (
    <button
      type="button"
      title={title}
      aria-label={title}
      onClick={onClick}
      className={cn(
        "grid size-8 shrink-0 place-items-center rounded-lg border border-line bg-bg/60 text-muted transition-colors cursor-pointer",
        danger ? "hover:border-danger/60 hover:bg-danger/10 hover:text-danger" : "hover:border-accent hover:text-text",
      )}
    >
      {children}
    </button>
  );
}

export default function ModVariantsModal({
  group, onClose, conflictedIds, busyId, onToggle, onKeys, onOpenFolder, onUpdate, onDelete,
}: {
  group: ModGroup | null;
  onClose: () => void;
  conflictedIds: Set<string>;
  busyId: string | null;
  onToggle: (m: InstalledMod, enabled: boolean) => void;
  onKeys?: (m: InstalledMod) => void;
  onOpenFolder: (m: InstalledMod) => void;
  onUpdate?: (m: InstalledMod) => void;
  onDelete?: (m: InstalledMod) => void;
}) {
  const navigate = useNavigate();
  const gbId = group?.gbId ?? null;
  // Older installs only know the file id: take the names from GameBanana.
  const needNames = !!group && group.mods.some((m) => !m.gbFileName && m.gbFileId !== null);
  // two installs of the same file (an older and a newer upload) need GameBanana dates to tell apart
  const sameLabels = !!group && new Set(group.mods.map((m) => variantLabel(m))).size < group.mods.length;
  const detail = useQuery({
    queryKey: ["gb-detail", gbId],
    queryFn: () => api.gbModDetail(gbId!),
    enabled: gbId !== null && (needNames || sameLabels),
    staleTime: 300_000,
  });
  const files = useMemo(() => {
    const names = new Map<number, string>();
    const descs = new Map<number, string>();
    const dates = new Map<number, number>();
    for (const f of detail.data?.files ?? []) {
      names.set(f.id, f.filename);
      dates.set(f.id, f.dateAdded);
      if (f.description) descs.set(f.id, f.description);
    }
    return { names, descs, dates };
  }, [detail.data]);
  const uploadOf = (m: InstalledMod) => (m.gbFileId !== null ? files.dates.get(m.gbFileId) : undefined);
  /** another install of the same file has a newer upload */
  const isOlder = (m: InstalledMod) => {
    const mine = uploadOf(m);
    if (mine === undefined || !group) return false;
    const label = variantLabel(m, files.names);
    return group.mods.some((o) => o.id !== m.id && variantLabel(o, files.names) === label && (uploadOf(o) ?? 0) > mine);
  };

  const active = group?.enabled.length ?? 0;

  return (
    <Modal
      open={group !== null}
      onClose={onClose}
      title={group ? `${group.primary.name} — файлы` : ""}
      wide
      footer={
        <>
          {gbId !== null && (
            <Button variant="ghost" className="mr-auto" onClick={() => { onClose(); navigate(`/store/${gbId}`); }}>
              <ExternalLink className="size-4" /> Страница мода
            </Button>
          )}
          <Button variant="primary" onClick={onClose}>Готово</Button>
        </>
      }
    >
      {group && (
        <div className="space-y-2">
          <div className="mb-3 flex flex-wrap items-center justify-between gap-2 text-xs text-muted">
            <span>Файлов: {group.mods.length} · включено: {active}</span>
            {active > 1 && <span className="text-warn">Несколько включённых файлов одного мода могут конфликтовать</span>}
          </div>
          {group.mods.map((m) => {
            const desc = m.gbFileId !== null ? files.descs.get(m.gbFileId) : undefined;
            return (
              <div
                key={m.id}
                className={cn(
                  "flex items-center gap-3 rounded-xl border p-2.5 transition-colors",
                  m.enabled ? "border-accent/40 bg-accent/5" : "border-line bg-panel-2/50",
                )}
              >
                <div className="w-24 shrink-0 overflow-hidden rounded-lg border border-line">
                  <ModPreview mod={m} />
                </div>
                <div className="min-w-0 flex-1">
                  <div className="flex min-w-0 items-center gap-2">
                    <span className="truncate text-sm font-semibold" title={m.folder}>{distinctLabel(m, group?.mods ?? [], files.names)}</span>
                    {isOlder(m) && (
                      <span title="Установлена и более новая загрузка этого файла: старую можно удалить">
                        <Badge>Старая версия</Badge>
                      </span>
                    )}
                    {m.hasUpdate && <Badge tone="warn">Обновление</Badge>}
                    {conflictedIds.has(m.id) && <Badge tone="danger">Конфликт</Badge>}
                  </div>
                  {desc && <div className="mt-0.5 line-clamp-1 text-xs text-muted" title={desc}>{desc}</div>}
                  <div className="mt-0.5 truncate text-[11px] text-muted">
                    {formatBytes(m.sizeBytes)}
                    {uploadOf(m) !== undefined && <> · загружен на GameBanana {timeAgo(uploadOf(m))}</>}
                    {" "}· установлен {timeAgo(m.installedAt)}
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  {onKeys && m.keyCount > 0 && (
                    <RowBtn title={`Клавиши (${m.keyCount})`} onClick={() => onKeys(m)}><Keyboard className="size-4" /></RowBtn>
                  )}
                  <RowBtn title="Открыть папку" onClick={() => onOpenFolder(m)}><FolderOpen className="size-4" /></RowBtn>
                  {m.hasUpdate && onUpdate && (
                    <RowBtn title="Обновить" onClick={() => onUpdate(m)}>
                      <Download className={cn("size-4", busyId === m.id && "animate-pulse")} />
                    </RowBtn>
                  )}
                  {onDelete && (
                    <RowBtn title="Удалить файл" danger onClick={() => onDelete(m)}><Trash2 className="size-4" /></RowBtn>
                  )}
                  <span className="ml-1.5" title={m.enabled ? "Выключить" : "Включить"}>
                    <Switch checked={m.enabled} disabled={busyId === m.id} onChange={(v) => onToggle(m, v)} />
                  </span>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </Modal>
  );
}

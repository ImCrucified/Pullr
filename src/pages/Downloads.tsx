import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { Download, Library, Trash2 } from "lucide-react";
import { api } from "../api";
import { useDownloads } from "../hooks";
import { Badge, Button, Card, Empty, PageHeader, Spinner } from "../components/ui";
import { errorText, formatBytes } from "../lib/utils";
import type { DownloadStatus, DownloadTask } from "../types";

const STATUS: Record<DownloadStatus, { label: string; tone: "default" | "accent" | "ok" | "warn" | "danger" }> = {
  queued: { label: "В очереди", tone: "default" },
  downloading: { label: "Скачивание", tone: "accent" },
  extracting: { label: "Распаковка", tone: "warn" },
  installing: { label: "Установка", tone: "accent" },
  done: { label: "Готово", tone: "ok" },
  error: { label: "Ошибка", tone: "danger" },
};

function DownloadRow({ task, onOpenLibrary }: { task: DownloadTask; onOpenLibrary: () => void }) {
  const st = STATUS[task.status];
  const pct = Math.max(0, Math.min(100, Math.round(task.progress * 100)));

  return (
    <Card className="p-3 flex items-center gap-4">
      <div className="size-16 shrink-0 rounded-lg overflow-hidden bg-panel-2 flex items-center justify-center">
        {task.thumbnail ? (
          <img src={task.thumbnail} alt={task.name} className="size-full object-cover" />
        ) : (
          <Download className="size-6 text-muted" />
        )}
      </div>

      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <div className="font-medium text-sm truncate flex-1" title={task.name}>{task.name}</div>
          <Badge tone={st.tone}>{st.label}</Badge>
        </div>

        {task.status === "error" ? (
          <div className="text-xs text-danger mt-1 break-words">
            {task.error ?? "Не удалось скачать мод"}
          </div>
        ) : (
          <div className="mt-2">
            <div className="h-1.5 rounded-full bg-line overflow-hidden">
              <div
                className="h-full bg-accent transition-all"
                style={{ width: `${pct}%` }}
              />
            </div>
            <div className="mt-1 flex justify-between gap-3 text-[11px] text-muted">
              <span>{formatBytes(task.bytesDone)} / {formatBytes(task.bytesTotal)}</span>
              <span>{pct}%</span>
            </div>
          </div>
        )}
      </div>

      {task.status === "done" && (
        <Button size="sm" variant="secondary" onClick={onOpenLibrary}>
          <Library className="size-4" /> В библиотеку
        </Button>
      )}
    </Card>
  );
}

export default function Downloads() {
  const downloads = useDownloads();
  const qc = useQueryClient();
  const navigate = useNavigate();

  const clear = useMutation({
    mutationFn: api.clearDownloads,
    onSuccess: () => qc.invalidateQueries({ queryKey: ["downloads"] }),
  });

  const tasks = downloads.data ?? [];
  const hasDone = tasks.some((t) => t.status === "done");

  return (
    <div>
      <PageHeader
        title="Загрузки"
        subtitle="Очередь установки модов"
        actions={
          <Button
            variant="secondary"
            onClick={() => clear.mutate()}
            loading={clear.isPending}
            disabled={!hasDone}
          >
            <Trash2 className="size-4" /> Очистить завершённые
          </Button>
        }
      />

      {clear.error && (
        <div className="mb-3 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">
          {errorText(clear.error)}
        </div>
      )}

      {downloads.isLoading ? (
        <div className="flex justify-center py-20"><Spinner /></div>
      ) : downloads.isError ? (
        <div className="rounded-lg border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
          {errorText(downloads.error)}
        </div>
      ) : tasks.length === 0 ? (
        <Empty
          icon={<Download />}
          title="Загрузок пока нет"
          hint="Установите мод из каталога — он появится здесь."
          action={
            <Button variant="primary" onClick={() => navigate("/store")}>
              Открыть каталог
            </Button>
          }
        />
      ) : (
        <div className="space-y-2">
          {tasks.map((t) => (
            <DownloadRow key={t.id} task={t} onOpenLibrary={() => navigate("/library")} />
          ))}
        </div>
      )}
    </div>
  );
}

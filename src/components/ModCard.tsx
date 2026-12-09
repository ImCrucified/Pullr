// Карточка установленного мода — общая для Библиотеки и страницы персонажа.
import { Download, FolderOpen, Keyboard, Layers, Power, Trash2 } from "lucide-react";
import type { ReactNode } from "react";
import { Badge, CharAvatar } from "./ui";
import { AutoImage, isRemoteUrl } from "./RemoteImage";
import ModPlaceholder from "./ModPlaceholder";
import { cn, fileUrl } from "../lib/utils";
import type { InstalledMod } from "../types";

export function ModPreview({
  mod, charName, charIcon, charHiRes, className,
}: { mod: InstalledMod; charName?: string | null; charIcon?: string | null; charHiRes?: boolean; className?: string }) {
  const img = fileUrl(mod.preview) ?? mod.thumbnailUrl ?? undefined;
  return (
    <div className={cn("relative aspect-[16/10] overflow-hidden bg-panel-2", className)}>
      <ModPlaceholder name={mod.name} charName={charName} charIcon={charIcon} charHiRes={charHiRes} />
      {img && (isRemoteUrl(img) ? (
        <AutoImage quiet src={img} className="absolute inset-0 bg-transparent" imgClassName={cn("transition-[filter]", !mod.enabled && "grayscale brightness-[0.55]")} />
      ) : (
        <img
          src={img}
          alt={mod.name}
          loading="lazy"
          decoding="async"
          onError={(e) => { e.currentTarget.style.display = "none"; }}
          className={cn("absolute inset-0 size-full object-cover transition-[filter]", !mod.enabled && "grayscale brightness-[0.55]")}
        />
      ))}
      {!mod.enabled && !img && <div className="absolute inset-0 bg-bg/50 backdrop-grayscale" />}
    </div>
  );
}

function IconBtn({ title, onClick, danger, children }: { title: string; onClick: () => void; danger?: boolean; children: ReactNode }) {
  return (
    <button
      type="button"
      title={title}
      aria-label={title}
      onClick={(e) => { e.stopPropagation(); onClick(); }}
      className={cn(
        "grid size-8 shrink-0 place-items-center rounded-lg border border-line bg-bg/60 text-muted transition-colors cursor-pointer",
        danger ? "hover:border-danger/60 hover:bg-danger/10 hover:text-danger" : "hover:border-accent hover:text-text",
      )}
    >
      {children}
    </button>
  );
}

export default function ModCard({
  mod, charName, charIcon, charHiRes, conflicted, updating, busy, variants,
  onOpen, onToggle, onOpenFolder, onKeys, onUpdate, onDelete, onAuthor,
}: {
  mod: InstalledMod;
  charName?: string | null;
  charIcon?: string | null;
  charHiRes?: boolean;
  conflicted?: boolean;
  updating?: boolean;
  busy?: boolean;
  onOpen?: () => void;
  onToggle: (enabled: boolean) => void;
  onOpenFolder?: () => void;
  /** Opens the key bindings of the mod; the button shows only for mods that have them. */
  onKeys?: () => void;
  onUpdate?: () => void;
  onDelete?: () => void;
  /** Several files of one GameBanana mod: the button opens the file list. */
  variants?: { total: number; active: number; onOpen: () => void };
  /** Makes the author name a link to the author page. */
  onAuthor?: () => void;
}) {
  return (
    <div
      onClick={onOpen}
      className={cn(
        "group flex flex-col overflow-hidden rounded-xl border bg-panel transition-all duration-200",
        onOpen && "cursor-pointer",
        mod.enabled ? "border-line hover:border-accent/60" : "border-line/70 hover:border-line",
        "hover:-translate-y-0.5 hover:shadow-[0_10px_28px_-14px_color-mix(in_oklab,var(--color-accent)_55%,transparent)]",
      )}
    >
      <div className="relative">
        <ModPreview mod={mod} charName={charName} charIcon={charIcon} charHiRes={charHiRes} />
        <div className="absolute top-2 right-2 z-10 flex flex-col items-end gap-1">
          {mod.hasUpdate && <Badge overlay tone="warn">Обновление</Badge>}
          {conflicted && <Badge overlay tone="danger">Конфликт</Badge>}
          {mod.gbId !== null && <Badge overlay tone="accent">GameBanana</Badge>}
        </div>
        {!mod.enabled && (
          <span className="absolute bottom-2 left-2 z-10 inline-flex items-center gap-1 rounded-md border border-white/10 bg-bg/85 px-2 py-0.5 text-[11px] font-medium text-muted backdrop-blur-sm">
            <Power className="size-3" /> Выключен
          </span>
        )}
      </div>
      <div className="flex flex-1 flex-col gap-2 p-3">
        <div className="min-w-0">
          <div className={cn("truncate text-sm font-semibold", !mod.enabled && "text-text/70")} title={mod.name}>{mod.name}</div>
          <div className="mt-1 flex min-w-0 items-center gap-1.5 text-xs text-muted">
            {charName ? (
              <>
                <CharAvatar name={charName} src={charIcon} hiRes={!!charHiRes} size={18} />
                <span className="truncate text-text/80">{charName}</span>
              </>
            ) : (
              <span className="truncate">Без персонажа</span>
            )}
            {mod.author && (onAuthor ? (
              <button
                type="button"
                title="Все моды автора"
                onClick={(e) => { e.stopPropagation(); onAuthor(); }}
                className="min-w-0 truncate before:mr-1.5 before:content-['·'] hover:text-accent-2 cursor-pointer"
              >
                <span className="hover:underline">{mod.author}</span>
              </button>
            ) : (
              <span className="truncate before:mr-1.5 before:content-['·']">{mod.author}</span>
            ))}
          </div>
        </div>
        <div className="mt-auto flex items-center gap-2 border-t border-line/70 pt-2.5">
          <button
            type="button"
            role="switch"
            aria-checked={mod.enabled}
            aria-label={mod.enabled ? "Выключить мод" : "Включить мод"}
            disabled={busy}
            onClick={(e) => { e.stopPropagation(); onToggle(!mod.enabled); }}
            className={cn(
              "relative h-6 w-11 shrink-0 rounded-full border transition-colors cursor-pointer disabled:opacity-50",
              mod.enabled ? "border-accent bg-accent" : "border-line bg-panel-2",
            )}
          >
            <span className={cn("absolute top-0.5 size-4.5 rounded-full shadow transition-all", mod.enabled ? "left-[22px] bg-on-accent" : "left-0.5 bg-white/80")} />
          </button>
          <span className={cn("text-xs font-medium", mod.enabled ? "text-text" : "text-muted")}>{mod.enabled ? "Включён" : "Выключен"}</span>
          <div className="ml-auto flex items-center gap-1.5">
            {variants && variants.total > 1 && (
              <button
                type="button"
                title={`Файлов: ${variants.total} (включено: ${variants.active})`}
                aria-label={`Файлы мода: ${variants.total}`}
                onClick={(e) => { e.stopPropagation(); variants.onOpen(); }}
                className={cn(
                  "flex h-8 shrink-0 items-center gap-1 rounded-lg border px-2 text-xs font-semibold tabular-nums transition-colors cursor-pointer",
                  variants.active > 1
                    ? "border-accent/60 bg-accent/12 text-accent hover:border-accent"
                    : "border-line bg-bg/60 text-muted hover:border-accent hover:text-text",
                )}
              >
                <Layers className="size-4" />
                {variants.total}
              </button>
            )}
            {onKeys && mod.keyCount > 0 && (
              <IconBtn title={`Клавиши мода (${mod.keyCount})`} onClick={onKeys}><Keyboard className="size-4" /></IconBtn>
            )}
            {onOpenFolder && (
              <IconBtn title="Открыть папку мода" onClick={onOpenFolder}><FolderOpen className="size-4" /></IconBtn>
            )}
            {mod.hasUpdate && onUpdate && (
              <IconBtn title="Обновить" onClick={onUpdate}><Download className={cn("size-4", updating && "animate-pulse")} /></IconBtn>
            )}
            {onDelete && (
              <IconBtn title="Удалить" danger onClick={onDelete}><Trash2 className="size-4" /></IconBtn>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

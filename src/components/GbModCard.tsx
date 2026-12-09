import { Download, Heart, ImageOff } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { Badge, CharAvatar } from "./ui";
import { cn, formatNumber, timeAgo } from "../lib/utils";
import type { GbModSummary } from "../types";
import type { CharEntry } from "../lib/characters";
import NsfwImage from "./NsfwImage";

export default function GbModCard({
  mod, installed, char, onOpen, authorLink = true,
}: {
  mod: GbModSummary;
  installed: boolean;
  char: CharEntry | null;
  onOpen: () => void;
  /** author name opens the author page (off on the author page itself) */
  authorLink?: boolean;
}) {
  const navigate = useNavigate();
  const authorId = authorLink ? mod.authorId : null;
  return (
    <div
      onClick={onOpen}
      className={cn(
        "group flex cursor-pointer flex-col overflow-hidden rounded-xl border border-line bg-panel transition-all duration-200",
        "hover:border-accent/50 hover:bg-panel-2",
      )}
    >
      <div className="relative aspect-[16/10] bg-panel-2">
        {mod.thumbnail ? (
          <NsfwImage src={mod.thumbnail} nsfw={mod.nsfw} revealKey={mod.id} alt={mod.name} className="absolute inset-0" />
        ) : (
          <div className="absolute inset-0 flex items-center justify-center text-muted">
            <ImageOff className="size-8" />
          </div>
        )}
        <div className="pointer-events-none absolute inset-x-0 bottom-0 h-1/3 bg-gradient-to-t from-black/45 to-transparent opacity-0 transition-opacity group-hover:opacity-100" />
        <div className="absolute top-2 right-2 z-10 flex flex-col items-end gap-1">
          {installed && <Badge overlay tone="ok">Установлен</Badge>}
          {mod.nsfw && <Badge overlay tone="danger">18+</Badge>}
        </div>
        <button
          type="button"
          title="Открыть мод"
          aria-label="Открыть мод"
          onClick={(e) => {
            e.stopPropagation();
            onOpen();
          }}
          className="absolute bottom-2 right-2 z-10 grid size-9 translate-y-1 place-items-center rounded-full border border-white/15 bg-bg/80 text-text opacity-0 shadow-lg backdrop-blur-sm transition-all duration-200 hover:scale-105 hover:border-accent hover:bg-accent hover:text-on-accent group-hover:translate-y-0 group-hover:opacity-100 focus-visible:translate-y-0 focus-visible:opacity-100 cursor-pointer"
        >
          <Download className="size-4" />
        </button>
      </div>
      <div className="flex min-w-0 flex-1 flex-col gap-1.5 p-3">
        <div className="truncate text-sm font-semibold" title={mod.name}>{mod.name}</div>
        <div className="flex min-w-0 items-center gap-1.5 text-xs text-muted">
          {char ? (
            <>
              <CharAvatar name={char.name} src={char.iconUrl} hiRes={char.hiRes} size={18} />
              <span className="truncate text-text/85">{char.name}</span>
            </>
          ) : (
            mod.categoryName && <span className="truncate text-text/85">{mod.categoryName}</span>
          )}
          {authorId ? (
            <button
              type="button"
              title="Все моды автора"
              onClick={(e) => { e.stopPropagation(); navigate(`/authors/${authorId}`); }}
              className="min-w-0 truncate before:mr-1.5 before:content-['·'] first:before:hidden hover:text-accent-2 cursor-pointer"
            >
              <span className="hover:underline">{mod.author ?? "Автор неизвестен"}</span>
            </button>
          ) : (
            <span className="truncate before:mr-1.5 before:content-['·'] first:before:hidden">{mod.author ?? "Автор неизвестен"}</span>
          )}
        </div>
        <div className="mt-auto flex items-center gap-3 border-t border-line/70 pt-2 text-[11px] text-muted tabular-nums">
          <span className="flex items-center gap-1" title="Скачиваний"><Download className="size-3.5" />{formatNumber(mod.downloads)}</span>
          <span className="flex items-center gap-1" title="Лайков"><Heart className="size-3.5" />{formatNumber(mod.likes)}</span>
          <span className="ml-auto">{timeAgo(mod.dateModified)}</span>
        </div>
      </div>
    </div>
  );
}

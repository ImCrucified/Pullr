import { useSyncExternalStore } from "react";
import { useQuery } from "@tanstack/react-query";
import { EyeOff } from "lucide-react";
import { api } from "../api";
import { cn } from "../lib/utils";

/** Mods the user already revealed this session stay revealed across pages and instances. */
const revealed = new Set<string>();
const listeners = new Set<() => void>();
function reveal(key: string) {
  revealed.add(key);
  listeners.forEach((l) => l());
}
function useRevealed(key: string): boolean {
  return useSyncExternalStore(
    (cb) => { listeners.add(cb); return () => { listeners.delete(cb); }; },
    () => revealed.has(key),
  );
}

export function useShowNsfw(): boolean {
  const { data } = useQuery({ queryKey: ["settings"], queryFn: api.getSettings, staleTime: 60_000 });
  return data?.showNsfw ?? false;
}

/**
 * GameBanana image that is blurred when the mod is 18+ and the user hasn't enabled
 * "show without blur". Click on the overlay reveals it (only this image key).
 * The wrapper must be positioned by the caller via className (e.g. "absolute inset-0").
 */
export default function NsfwImage({
  src, nsfw, revealKey, alt = "", className, imgClassName, compact,
}: {
  src: string | null | undefined;
  nsfw: boolean;
  /** usually the GameBanana mod id; images with the same key reveal together */
  revealKey: string | number;
  alt?: string;
  className?: string;
  imgClassName?: string;
  /** smaller overlay text for tiny thumbnails */
  compact?: boolean;
}) {
  const showNsfw = useShowNsfw();
  const key = String(revealKey);
  const open = useRevealed(key);
  const blurred = nsfw && !showNsfw && !open;

  if (!src) return null;
  return (
    <div className={cn("relative overflow-hidden", className)}>
      <img
        src={src}
        alt={alt}
        loading="lazy"
        draggable={false}
        className={cn("size-full object-cover transition-[filter,transform] duration-300", blurred && "blur-2xl scale-110", imgClassName)}
      />
      {blurred && (
        <div
          role="button"
          tabIndex={0}
          onKeyDown={(e) => { if (e.key === "Enter") { e.stopPropagation(); reveal(key); } }}
          onClick={(e) => {
            e.stopPropagation();
            e.preventDefault();
            reveal(key);
          }}
          className="absolute inset-0 flex flex-col items-center justify-center gap-1.5 bg-black/30 text-white cursor-pointer"
          title="Показать изображение"
        >
          <EyeOff className={compact ? "size-4" : "size-6"} />
          {!compact && (
            <>
              <span className="text-sm font-semibold">18+</span>
              <span className="text-[11px] text-white/70">Нажмите, чтобы показать</span>
            </>
          )}
        </div>
      )}
    </div>
  );
}

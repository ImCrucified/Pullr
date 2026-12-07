import { useSyncExternalStore } from "react";
import { useQuery } from "@tanstack/react-query";
import { Eye, EyeOff } from "lucide-react";
import { api } from "../api";
import { cn } from "../lib/utils";
import RemoteImage from "./RemoteImage";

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
      <RemoteImage
        src={src}
        alt={alt}
        imgClassName={cn(blurred && "blur-2xl scale-110", imgClassName)}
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
          className="group/nsfw absolute inset-0 flex flex-col items-center justify-center gap-2 bg-[linear-gradient(160deg,color-mix(in_oklab,var(--color-accent)_16%,rgba(8,9,20,0.55)),rgba(8,9,20,0.72))] text-white cursor-pointer backdrop-blur-sm"
          title="Показать изображение"
        >
          <EyeOff className={cn("text-white/80", compact ? "size-4" : "size-6")} />
          {!compact && (
            <span className="inline-flex items-center gap-1.5 rounded-full border border-white/20 bg-black/40 px-3 py-1 text-[11px] font-semibold backdrop-blur-md transition-colors group-hover/nsfw:border-accent group-hover/nsfw:bg-accent group-hover/nsfw:text-on-accent">
              <Eye className="size-3" /> 18+ · показать
            </span>
          )}
        </div>
      )}
    </div>
  );
}

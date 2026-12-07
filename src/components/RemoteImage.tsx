import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ImageOff } from "lucide-react";
import { cn } from "../lib/utils";

const MAX_RETRIES = 2;
/** never keep an image invisible longer than this: show whatever the browser has */
const FAILSAFE_MS = 4000;

export function isRemoteUrl(src: string | null | undefined): src is string {
  return !!src && /^https?:\/\//i.test(src);
}

function withRetry(src: string, attempt: number): string {
  if (attempt === 0) return src;
  return src + (src.includes("?") ? "&" : "?") + `_r=${attempt}`;
}

/** http(s) -> RemoteImage (shimmer/retry); local / asset:// URLs -> plain <img> that fills the parent. */
export function AutoImage(props: React.ComponentProps<typeof RemoteImage>) {
  const { src, alt = "", className, imgClassName, draggable = false } = props;
  if (isRemoteUrl(src) || !src) return <RemoteImage {...props} />;
  return (
    <div className={cn("relative size-full overflow-hidden bg-panel-2", className)}>
      <img src={src} alt={alt} decoding="async" draggable={draggable}
        onError={(e) => { e.currentTarget.style.display = "none"; }}
        className={cn("size-full object-cover", imgClassName)} />
    </div>
  );
}

/**
 * Remote (GameBanana) image: shimmer while loading, fade-in, retry with backoff on error,
 * neutral fallback after the retries are exhausted. Fills its positioned parent by default.
 * Only for http(s) URLs; local / asset:// URLs are rendered with a plain <img>.
 */
export default function RemoteImage({
  src, alt = "", className, imgClassName, iconClassName, draggable = false, quiet = false,
}: {
  src: string | null | undefined;
  alt?: string;
  /** wrapper classes (defaults to filling the parent) */
  className?: string;
  imgClassName?: string;
  iconClassName?: string;
  draggable?: boolean;
  /** no shimmer / fallback icon: the parent shows its own placeholder underneath */
  quiet?: boolean;
}) {
  const [attempt, setAttempt] = useState(0);
  const [loaded, setLoaded] = useState(false);
  const [failed, setFailed] = useState(false);
  const imgRef = useRef<HTMLImageElement>(null);
  const retryTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const check = useCallback(() => {
    const img = imgRef.current;
    if (img && img.complete && img.naturalWidth > 0) setLoaded(true);
  }, []);

  // src changed: reset (React keeps the same <img>, so state must be re-derived from the element)
  useLayoutEffect(() => {
    setAttempt(0);
    setFailed(false);
    setLoaded(false);
    check();
    return () => clearTimeout(retryTimer.current);
  }, [src, check]);

  // each retry swaps the src of the same element: re-check cache state too
  useLayoutEffect(() => { check(); }, [attempt, check]);

  // fail-safe: after a while show the image regardless (opacity 0 must never be permanent)
  useEffect(() => {
    if (loaded || failed) return;
    const t = setTimeout(() => setLoaded(true), FAILSAFE_MS);
    return () => clearTimeout(t);
  }, [src, attempt, loaded, failed]);

  const placeholder = (
    <div className="absolute inset-0 grid place-items-center text-muted"><ImageOff className={cn("size-7", iconClassName)} /></div>
  );

  if (!src) {
    if (quiet) return null;
    return <div className={cn("relative size-full overflow-hidden bg-panel-2", className)}>{placeholder}</div>;
  }

  return (
    <div className={cn("relative size-full overflow-hidden bg-panel-2", className)}>
      {!quiet && !loaded && !failed && <div aria-hidden className="shimmer absolute inset-0 opacity-90 [background-image:linear-gradient(100deg,color-mix(in_oklab,var(--color-accent)_6%,var(--color-panel-2))_30%,color-mix(in_oklab,var(--color-accent)_18%,var(--color-panel-2))_50%,color-mix(in_oklab,var(--color-accent)_6%,var(--color-panel-2))_70%)]" />}
      {failed ? (quiet ? null : placeholder) : (
        <img
          ref={imgRef}
          key={attempt}
          src={withRetry(src, attempt)}
          alt={alt}
          decoding="async"
          draggable={draggable}
          onLoad={() => setLoaded(true)}
          onError={() => {
            if (attempt < MAX_RETRIES) {
              retryTimer.current = setTimeout(() => setAttempt((a) => a + 1), 700 * (attempt + 1) ** 2);
            } else {
              setFailed(true);
            }
          }}
          className={cn("size-full object-cover transition-[opacity,filter,transform] duration-300", loaded ? "opacity-100" : "opacity-0", imgClassName)}
        />
      )}
    </div>
  );
}

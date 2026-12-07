// Fullscreen-capable image viewer: zoom (buttons / wheel / double-click), drag to pan, arrows to navigate.
import { useCallback, useEffect, useRef, useState } from "react";
import { ChevronLeft, ChevronRight, Maximize, Minimize, Minus, Plus, ScanSearch, X } from "lucide-react";
import { cn } from "../lib/utils";

const MAX_ZOOM = 8;
const clampZoom = (z: number) => Math.min(MAX_ZOOM, Math.max(1, z));

function ToolBtn({ title, onClick, children, disabled }: { title: string; onClick: () => void; children: React.ReactNode; disabled?: boolean }) {
  return (
    <button
      type="button"
      title={title}
      aria-label={title}
      disabled={disabled}
      onClick={(e) => { e.stopPropagation(); onClick(); }}
      className="grid size-9 place-items-center rounded-lg bg-white/10 text-white transition-colors hover:bg-white/20 disabled:opacity-40 cursor-pointer"
    >
      {children}
    </button>
  );
}

export default function Lightbox({
  images, index, onIndex, onClose, label = "Изображение",
}: { images: string[]; index: number; onIndex: (i: number) => void; onClose: () => void; label?: string }) {
  const box = useRef<HTMLDivElement>(null);
  const img = useRef<HTMLImageElement>(null);
  const [zoom, setZoom] = useState(1); // 1 = fit to window
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [dragging, setDragging] = useState(false);
  const [full, setFull] = useState(false);
  const drag = useRef<{ x: number; y: number; px: number; py: number; moved: boolean } | null>(null);
  const n = images.length;

  const reset = useCallback(() => { setZoom(1); setPan({ x: 0, y: 0 }); }, []);
  const go = useCallback((d: number) => { reset(); onIndex((index + d + n) % n); }, [index, n, onIndex, reset]);
  const setZ = useCallback((fn: (z: number) => number) => {
    setZoom((z) => {
      const nz = clampZoom(fn(z));
      if (nz <= 1.001) setPan({ x: 0, y: 0 });
      return nz;
    });
  }, []);

  const toggleFull = useCallback(() => {
    const el = box.current;
    if (!el) return;
    if (document.fullscreenElement) void document.exitFullscreen();
    else void el.requestFullscreen?.().catch(() => undefined);
  }, []);

  // 100% = natural pixel size
  const toggleActual = useCallback(() => {
    const el = img.current;
    if (!el) return;
    setZoom((z) => {
      if (z > 1.001) { setPan({ x: 0, y: 0 }); return 1; }
      const ratio = el.naturalWidth && el.offsetWidth ? el.naturalWidth / el.offsetWidth : 2;
      return clampZoom(Math.max(1.5, ratio));
    });
  }, []);

  useEffect(() => {
    const onFs = () => setFull(document.fullscreenElement === box.current);
    document.addEventListener("fullscreenchange", onFs);
    return () => {
      document.removeEventListener("fullscreenchange", onFs);
      if (document.fullscreenElement) void document.exitFullscreen();
    };
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") { if (!document.fullscreenElement) onClose(); }
      else if (e.key === "ArrowLeft" && n > 1) go(-1);
      else if (e.key === "ArrowRight" && n > 1) go(1);
      else if (e.key === "+" || e.key === "=") setZ((z) => z * 1.25);
      else if (e.key === "-" || e.key === "_") setZ((z) => z / 1.25);
      else if (e.key === "0") reset();
      else if (e.key === "f" || e.key === "F") toggleFull();
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [go, n, onClose, reset, setZ, toggleFull]);

  // non-passive wheel listener so the page behind never scrolls
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      setZ((z) => z * Math.exp(-e.deltaY * 0.0015));
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [setZ]);

  const onPointerDown = (e: React.PointerEvent) => {
    if (zoom <= 1.001) return;
    drag.current = { x: e.clientX, y: e.clientY, px: pan.x, py: pan.y, moved: false };
    setDragging(true);
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const dx = e.clientX - d.x, dy = e.clientY - d.y;
    if (Math.abs(dx) + Math.abs(dy) > 3) d.moved = true;
    setPan({ x: d.px + dx, y: d.py + dy });
  };
  const onPointerUp = () => { drag.current = null; setDragging(false); };

  return (
    <div
      ref={box}
      className="fixed inset-0 z-[80] flex select-none items-center justify-center bg-black/90"
      onClick={() => onClose()}
    >
      <div className="absolute inset-x-0 top-0 z-10 flex items-center justify-between gap-3 bg-gradient-to-b from-black/70 to-transparent p-3">
        <div className="rounded-lg bg-white/10 px-3 py-1.5 text-sm tabular-nums text-white">{index + 1} / {n}</div>
        <div className="flex items-center gap-1.5">
          <ToolBtn title="Уменьшить (−)" onClick={() => setZ((z) => z / 1.25)} disabled={zoom <= 1.001}><Minus className="size-4" /></ToolBtn>
          <span className="w-12 text-center text-xs tabular-nums text-white/80">{Math.round(zoom * 100)}%</span>
          <ToolBtn title="Увеличить (+)" onClick={() => setZ((z) => z * 1.25)} disabled={zoom >= MAX_ZOOM}><Plus className="size-4" /></ToolBtn>
          <ToolBtn title="По размеру окна (0)" onClick={reset} disabled={zoom <= 1.001 && pan.x === 0 && pan.y === 0}><ScanSearch className="size-4" /></ToolBtn>
          <ToolBtn title={full ? "Выйти из полноэкранного режима (Esc)" : "На весь экран (F)"} onClick={toggleFull}>
            {full ? <Minimize className="size-4" /> : <Maximize className="size-4" />}
          </ToolBtn>
          <ToolBtn title="Закрыть (Esc)" onClick={onClose}><X className="size-4" /></ToolBtn>
        </div>
      </div>

      {n > 1 && (
        <>
          <button type="button" aria-label="Предыдущее" onClick={(e) => { e.stopPropagation(); go(-1); }}
            className="absolute left-3 top-1/2 z-10 grid size-11 -translate-y-1/2 place-items-center rounded-full bg-white/10 text-white hover:bg-white/20 cursor-pointer">
            <ChevronLeft className="size-6" />
          </button>
          <button type="button" aria-label="Следующее" onClick={(e) => { e.stopPropagation(); go(1); }}
            className="absolute right-3 top-1/2 z-10 grid size-11 -translate-y-1/2 place-items-center rounded-full bg-white/10 text-white hover:bg-white/20 cursor-pointer">
            <ChevronRight className="size-6" />
          </button>
        </>
      )}

      <div
        className={cn("flex size-full items-center justify-center overflow-hidden p-14", zoom > 1.001 ? (dragging ? "cursor-grabbing" : "cursor-grab") : "cursor-zoom-in")}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onClick={(e) => {
          e.stopPropagation();
          if (drag.current?.moved) return;
          if (e.target === e.currentTarget) onClose();
        }}
        onDoubleClick={(e) => { e.stopPropagation(); toggleActual(); }}
      >
        <img
          ref={img}
          key={images[index]}
          src={images[index]}
          alt={`${label} ${index + 1}`}
          draggable={false}
          style={{ transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`, transition: dragging ? "none" : "transform 120ms ease-out" }}
          className="max-h-full max-w-full object-contain will-change-transform"
        />
      </div>
    </div>
  );
}

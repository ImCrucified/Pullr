import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { GameId } from "../types";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

/** Local absolute path -> URL usable in <img src>. */
export function fileUrl(path: string | null | undefined): string | undefined {
  return path ? convertFileSrc(path) : undefined;
}

export function formatNumber(n: number): string {
  if (n >= 1_000_000) return (n / 1_000_000).toFixed(1).replace(/\.0$/, "") + "M";
  if (n >= 1_000) return (n / 1_000).toFixed(1).replace(/\.0$/, "") + "K";
  return String(n);
}

export function formatBytes(b: number): string {
  if (b < 1024) return `${b} Б`;
  if (b < 1024 ** 2) return `${(b / 1024).toFixed(0)} КБ`;
  if (b < 1024 ** 3) return `${(b / 1024 ** 2).toFixed(1)} МБ`;
  return `${(b / 1024 ** 3).toFixed(2)} ГБ`;
}

/** Unix seconds -> "3 дня назад" */
export function timeAgo(ts: number | null | undefined): string {
  if (!ts) return "—";
  const rtf = new Intl.RelativeTimeFormat("ru", { numeric: "auto" });
  const diff = ts - Date.now() / 1000;
  const units: [Intl.RelativeTimeFormatUnit, number][] = [
    ["year", 31536000], ["month", 2592000], ["week", 604800], ["day", 86400], ["hour", 3600], ["minute", 60],
  ];
  for (const [u, s] of units) if (Math.abs(diff) >= s) return rtf.format(Math.round(diff / s), u);
  return "только что";
}

export const GAME_META: Record<GameId, { accent: string; gradient: string; label: string }> = {
  zzz: { accent: "#f2d21b", gradient: "from-yellow-400/20 to-transparent", label: "Zenless Zone Zero" },
  hsr: { accent: "#9b8cff", gradient: "from-violet-400/20 to-transparent", label: "Honkai: Star Rail" },
  genshin: { accent: "#4cc7e6", gradient: "from-sky-400/20 to-transparent", label: "Genshin Impact" },
  endfield: { accent: "#c8ec4e", gradient: "from-lime-300/18 to-transparent", label: "Arknights: Endfield" },
};

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}

/** GameBanana link ("https://gamebanana.com/mods/123456") or bare id -> numeric id. */
export function parseGbId(input: string): number | null {
  const t = input.trim();
  const m = t.match(/gamebanana\.com\/[a-z-]+\/(\d+)/i) ?? t.match(/^(\d{3,})$/);
  const n = m ? Number(m[1]) : NaN;
  return Number.isFinite(n) && n > 0 ? n : null;
}

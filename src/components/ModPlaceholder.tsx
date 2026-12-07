// Заглушка превью мода: тонированный акцентом градиент + диагональный узор + иконка по типу.
import { Layers, Puzzle } from "lucide-react";
import { CharAvatar } from "./ui";
import { cn } from "../lib/utils";
import { isUnassigned } from "../lib/characters";

export function modInitials(name: string): string {
  return (name || "?").replace(/[^\p{L}\p{N} ]/gu, " ").trim().split(/\s+/).slice(0, 2).map((w) => w[0]).join("").toUpperCase() || "?";
}

export default function ModPlaceholder({
  name, charName, charIcon, charHiRes, className,
}: {
  name: string;
  charName?: string | null;
  charIcon?: string | null;
  charHiRes?: boolean;
  className?: string;
}) {
  // "Другое / UI" and unassigned mods carry a pseudo-name, not a real character: show an icon.
  const realChar = !!charName && !isUnassigned(charName);
  const isUi = /\b(ui|hud|menu|interface|icon|font|loading)\b/i.test(name);
  const Icon = isUi ? Puzzle : Layers;
  return (
    <div
      aria-hidden
      className={cn(
        "absolute inset-0 grid place-items-center overflow-hidden",
        "bg-[linear-gradient(135deg,color-mix(in_oklab,var(--color-accent)_22%,var(--color-panel-2)),color-mix(in_oklab,var(--color-accent)_5%,var(--color-panel)))]",
        className,
      )}
    >
      <div
        className="absolute inset-0 opacity-[0.07]"
        style={{ backgroundImage: "repeating-linear-gradient(45deg, var(--color-accent) 0 1px, transparent 1px 11px)" }}
      />
      {realChar ? (
        <CharAvatar name={charName!} src={charIcon} hiRes={!!charHiRes} size={72} className="relative shadow-lg ring-2 ring-accent/40" />
      ) : (
        <div className="relative grid size-14 place-items-center rounded-2xl border border-accent/30 bg-accent/10 text-accent">
          <Icon className="size-7" strokeWidth={1.6} />
        </div>
      )}
      <span className="absolute bottom-1.5 left-2 font-display text-[10px] font-semibold tracking-wide text-accent/60">{modInitials(name)}</span>
    </div>
  );
}

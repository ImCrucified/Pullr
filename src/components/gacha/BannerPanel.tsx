// One banner of the pull history: pity counters, totals, top-rarity drops, recent pulls.
import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { Badge, Button, Card, Spinner, Tabs } from "../ui";
import { cn } from "../../lib/utils";
import type { FiftyFifty, GachaBannerStats, GachaStats, GameId } from "../../types";

/** "2024-05-01 18:03:11" -> "01.05.2024 18:03" (server-local time, shown as is). */
export function formatPullTime(t: string | null | undefined, withTime = true): string {
  if (!t) return "—";
  const m = t.match(/^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})/);
  if (!m) return t;
  return withTime ? `${m[3]}.${m[2]}.${m[1]} ${m[4]}:${m[5]}` : `${m[3]}.${m[2]}.${m[1]}`;
}

/** Rarity text colour: top = gold, mid = violet, rest muted. */
export function rankClass(rank: number, stats: Pick<GachaStats, "topRank" | "midRank">) {
  return rank >= stats.topRank ? "text-warn" : rank >= stats.midRank ? "text-violet-300" : "text-muted";
}

function rankLabel(rank: number, game: GameId) {
  if (game === "zzz") return rank >= 4 ? "S" : rank === 3 ? "A" : "B";
  return `${rank}★`;
}

/** Pity at which a top item dropped: early = lucky (green), past soft pity = warn. */
function pityTone(pity: number, b: GachaBannerStats) {
  if (pity <= Math.round(b.softPity * 0.7)) return "bg-ok/15 text-ok";
  if (pity < b.softPity) return "bg-panel-2 text-text";
  return "bg-warn/15 text-warn";
}

function ffLabel(ff: FiftyFifty, odds: string): { text: string; tone: "ok" | "danger" | "default" } {
  if (ff === "won") return { text: `${odds} выигран`, tone: "ok" };
  if (ff === "lost") return { text: `${odds} проигран`, tone: "danger" };
  return { text: "Гарант", tone: "default" };
}

/** "17 поставок" when pulls come in supplies, else "до 37 круток". */
function left_(pulls: number, supply: number | null): string {
  const n = Math.max(0, pulls);
  if (!supply) return `до ${n} ${plural(n, "крутки", "круток", "круток")}`;
  const s = Math.ceil(n / supply);
  return `${s} ${plural(s, "поставка", "поставки", "поставок")}`;
}

function plural(n: number, one: string, few: string, many: string): string {
  const m10 = n % 10;
  const m100 = n % 100;
  if (m10 === 1 && m100 !== 11) return one;
  if (m10 >= 2 && m10 <= 4 && (m100 < 12 || m100 > 14)) return few;
  return many;
}

function PityBar({ value, max, soft, className }: { value: number; max: number; soft?: number; className?: string }) {
  const pct = Math.min(100, (value / Math.max(1, max)) * 100);
  const hot = soft !== undefined && value >= soft;
  return (
    <div className={cn("relative h-2 overflow-hidden rounded-full bg-panel-2", className)}>
      <div
        className={cn("h-full rounded-full transition-[width] duration-500", hot ? "bg-warn" : "bg-accent")}
        style={{ width: `${pct}%` }}
      />
      {soft !== undefined && soft < max && (
        <div className="absolute inset-y-0 w-px bg-text/30" style={{ left: `${(soft / max) * 100}%` }} title={`Мягкий гарант ≈ ${soft}`} />
      )}
    </div>
  );
}

function Stat({ label, value, hint }: { label: string; value: React.ReactNode; hint?: string }) {
  return (
    <div title={hint}>
      <div className="text-[11px] text-muted">{label}</div>
      <div className="mt-0.5 text-[15px] font-semibold tabular-nums">{value}</div>
    </div>
  );
}

type Filter = "all" | "mid" | "top";
const PAGE = 50;

export default function BannerPanel({ game, uid, stats, banner }: { game: GameId; uid: string; stats: GachaStats; banner: GachaBannerStats }) {
  const [filter, setFilter] = useState<Filter>("all");
  const [shown, setShown] = useState(PAGE);
  const recordsQ = useQuery({
    queryKey: ["gacha-records", game, uid, banner.key],
    queryFn: () => api.gachaBannerRecords(game, uid, banner.key),
  });
  const rows = useMemo(() => {
    const all = recordsQ.data ?? [];
    if (filter === "top") return all.filter((r) => r.rank >= stats.topRank);
    if (filter === "mid") return all.filter((r) => r.rank >= stats.midRank);
    return all;
  }, [recordsQ.data, filter, stats.topRank, stats.midRank]);

  const rate = (n: number) => (banner.total ? `${((n / banner.total) * 100).toFixed(1)}%` : "—");
  const left = Math.max(0, banner.hardPity - banner.pityTop);
  const odds = banner.odds ?? "50/50";

  return (
    <div className="space-y-4">
      <div className="grid gap-4 lg:grid-cols-5">
        <div className="space-y-4 lg:col-span-2">
          <Card className="p-5">
            <div className="flex items-baseline justify-between gap-3">
              <div className="text-[12px] text-muted">С последнего {stats.topLabel}</div>
              <div className="text-[11px] text-muted tabular-nums">гарант {stats.topLabel} на {banner.hardPity}</div>
            </div>
            <div className="mt-1 flex items-baseline gap-2">
              <span className="font-display text-4xl font-semibold tabular-nums">{banner.pityTop}</span>
              <span className="text-sm text-muted tabular-nums">/ {banner.hardPity}</span>
              <span className="ml-auto text-xs text-muted">ещё до {left} круток</span>
            </div>
            <PityBar className="mt-3" value={banner.pityTop} max={banner.hardPity} soft={banner.softPity} />
            <div className="mt-5 flex items-baseline justify-between">
              <div className="text-[12px] text-muted">С последнего {stats.midLabel} и выше</div>
              <div className="text-sm font-semibold tabular-nums">
                {banner.pityMid} <span className="font-normal text-muted">/ {banner.midHardPity}</span>
              </div>
            </div>
            <PityBar className="mt-2 h-1.5" value={Math.min(banner.pityMid, banner.midHardPity)} max={banner.midHardPity} />
            {banner.featured && (
              <div className="mt-5 border-t border-line/60 pt-4">
                <div className="flex items-baseline justify-between gap-3">
                  <div className="min-w-0 text-[12px] text-muted">
                    Гарант лимитированного {stats.topLabel} на {banner.featured.cap}
                    {banner.featured.poolName && (
                      <span className="block truncate text-text" title={banner.featured.poolName}>
                        «{banner.featured.poolName}»
                      </span>
                    )}
                  </div>
                  <div className="shrink-0 text-sm font-semibold tabular-nums">
                    {banner.featured.obtained ? (
                      <span className="text-ok">получен</span>
                    ) : (
                      <>
                        {Math.min(banner.featured.pulls, banner.featured.cap)}{" "}
                        <span className="font-normal text-muted">/ {banner.featured.cap}</span>
                      </>
                    )}
                  </div>
                </div>
                {!banner.featured.obtained && (
                  <PityBar className="mt-2 h-1.5" value={banner.featured.pulls} max={banner.featured.cap} />
                )}
                <div className="mt-1.5 text-[11px] text-muted">
                  {banner.featured.obtained
                    ? "Лимитированный предмет этого баннера уже получен"
                    : `Ещё ${left_(banner.featured.cap - banner.featured.pulls, banner.featured.supply)}. Счётчик не переносится на другие баннеры и обнуляется с новым баннером`}
                </div>
                {banner.featured.milestones.length > 0 && (
                  <ul className="mt-3 space-y-1.5">
                    {banner.featured.milestones.map((m) => {
                      const done = banner.featured!.pulls >= m.at;
                      return (
                        <li key={m.at} className="flex items-baseline justify-between gap-3 text-[12px]">
                          <span className="min-w-0 truncate text-muted" title={m.label}>{m.label}</span>
                          <span className={cn("shrink-0 tabular-nums", done ? "text-ok" : "text-text")}>
                            {done ? "получено" : `ещё ${left_(m.at - banner.featured!.pulls, banner.featured!.supply)}`}
                          </span>
                        </li>
                      );
                    })}
                  </ul>
                )}
              </div>
            )}
            {banner.hasFiftyFifty && (
              <div className="mt-4">
                {banner.guaranteed ? (
                  <Badge tone="accent">Следующий {stats.topLabel} — гарантированно из баннера</Badge>
                ) : (
                  <Badge>Следующий {stats.topLabel} — {odds}</Badge>
                )}
              </div>
            )}
          </Card>

          <Card className="grid grid-cols-3 gap-4 p-5">
            <Stat label="Всего круток" value={banner.total} />
            <Stat label={stats.topLabel} value={<span className="text-warn">{banner.topCount}</span>} hint={`Доля: ${rate(banner.topCount)}`} />
            <Stat label={stats.midLabel} value={<span className="text-violet-300">{banner.midCount}</span>} hint={`Доля: ${rate(banner.midCount)}`} />
            <Stat label={`В среднем круток до ${stats.topLabel}`} value={banner.avgTopPity !== null ? banner.avgTopPity.toFixed(1) : "—"} />
            {banner.hasFiftyFifty && (
              <Stat
                label={odds}
                value={<><span className="text-ok">{banner.won}</span> <span className="text-muted">/</span> <span className="text-danger">{banner.lost}</span></>}
                hint="Выигрыши / проигрыши. Определяется автоматически по стандартному пулу и лимитированному предмету каждого баннера"
              />
            )}
            {banner.free > 0 && <Stat label="Бесплатные" value={banner.free} hint="Не учитываются в гаранте" />}
            <div className="col-span-3 text-[11px] text-muted">
              {formatPullTime(banner.firstTime, false)} — {formatPullTime(banner.lastTime, false)}
            </div>
          </Card>
        </div>

        <Card className="flex flex-col lg:col-span-3">
          <div className="flex items-center justify-between border-b border-line px-5 py-3">
            <div className="text-sm font-semibold">Выпавшие {stats.topLabel}</div>
            <span className="text-xs text-muted tabular-nums">{banner.topDrops.length}</span>
          </div>
          {banner.topDrops.length === 0 ? (
            <div className="grid flex-1 place-items-center px-5 py-10 text-sm text-muted">Пока ни одного {stats.topLabel}</div>
          ) : (
            <ul className="max-h-[22rem] flex-1 divide-y divide-line/60 overflow-auto">
              {banner.topDrops.map((d) => (
                <li key={d.id} className="flex items-center gap-3 px-5 py-2.5">
                  <span
                    className={cn("w-11 shrink-0 rounded-md py-0.5 text-center text-xs font-semibold tabular-nums", pityTone(d.pity, banner))}
                    title="На какой крутке выпал"
                  >
                    {d.pity}
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-sm font-medium text-warn">{d.name}</div>
                    <div className="text-[11px] text-muted">{formatPullTime(d.time)}</div>
                  </div>
                  {d.fiftyFifty && (
                    <Badge tone={ffLabel(d.fiftyFifty, odds).tone} className="shrink-0">{ffLabel(d.fiftyFifty, odds).text}</Badge>
                  )}
                  <div className="hidden w-24 sm:block">
                    <PityBar value={d.pity} max={banner.hardPity} soft={banner.softPity} className="h-1.5" />
                  </div>
                </li>
              ))}
            </ul>
          )}
        </Card>
      </div>

      <Card>
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-line px-5 py-3">
          <div className="text-sm font-semibold">Крутки</div>
          <Tabs<Filter>
            value={filter}
            onChange={(v) => { setFilter(v); setShown(PAGE); }}
            items={[
              { value: "all", label: "Все" },
              { value: "mid", label: `${stats.midLabel}+` },
              { value: "top", label: stats.topLabel },
            ]}
          />
        </div>
        {recordsQ.isLoading ? (
          <div className="flex justify-center py-10"><Spinner /></div>
        ) : (
          <>
            <table className="w-full text-sm">
              <thead>
                <tr className="text-left text-[11px] text-muted">
                  <th className="w-16 px-5 py-2 font-medium">№</th>
                  <th className="px-2 py-2 font-medium">Название</th>
                  <th className="hidden px-2 py-2 font-medium md:table-cell">Тип</th>
                  <th className="w-16 px-2 py-2 font-medium">Ранг</th>
                  <th className="w-20 px-2 py-2 font-medium" title="Крутка, на которой выпал предмет">Гарант</th>
                  <th className="w-36 px-5 py-2 text-right font-medium">Дата</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line/50">
                {rows.slice(0, shown).map((r) => (
                  <tr key={r.id} className={cn(r.rank >= stats.topRank && "bg-warn/[0.04]")}>
                    <td className="px-5 py-1.5 text-xs text-muted tabular-nums">{r.free ? "—" : r.number}</td>
                    <td className={cn("px-2 py-1.5", rankClass(r.rank, stats), r.rank >= stats.midRank && "font-medium")}>
                      {r.name}
                      {r.free && <span className="ml-2 text-[11px] text-muted">бесплатно</span>}
                    </td>
                    <td className="hidden px-2 py-1.5 text-xs text-muted md:table-cell">{r.itemType ?? ""}</td>
                    <td className={cn("px-2 py-1.5 text-xs tabular-nums", rankClass(r.rank, stats))}>{rankLabel(r.rank, game)}</td>
                    <td className="px-2 py-1.5 text-xs tabular-nums text-muted">{r.pity || ""}</td>
                    <td className="whitespace-nowrap px-5 py-1.5 text-right text-xs text-muted tabular-nums">{formatPullTime(r.time)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {rows.length === 0 && <div className="py-8 text-center text-sm text-muted">Нет записей</div>}
            {rows.length > shown && (
              <div className="flex justify-center border-t border-line p-3">
                <Button size="sm" variant="ghost" onClick={() => setShown((n) => n + PAGE * 2)}>
                  Показать ещё ({rows.length - shown})
                </Button>
              </div>
            )}
          </>
        )}
      </Card>
    </div>
  );
}

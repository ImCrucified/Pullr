// Плашка RabbitFX для библиотеки ZZZ: не установлен / установлен дважды / моды в старом формате.
import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { AlertTriangle, Check, Download, Sparkles, Wand2 } from "lucide-react";
import { api } from "../api";
import { Button } from "./ui";
import { cn, errorText } from "../lib/utils";
import type { GameId, GbFile, RabbitFxFixReport } from "../types";

/** "ZZMI RabbitFX - Glow FX + Censor Remover" on GameBanana. */
const RABBITFX_GB_ID = 531649;

/** The library itself among the mod's files: "Main file", otherwise the newest non-tool/demo file. */
function mainFile(files: GbFile[]): GbFile | null {
  const main = files.find((f) => /main/i.test(f.description ?? ""));
  if (main) return main;
  const lib = files.filter((f) => !/fixer|demo|showcase|test/i.test(`${f.filename} ${f.description ?? ""}`));
  return [...lib].sort((a, b) => b.dateAdded - a.dateAdded)[0] ?? null;
}

const list = (names: string[], max = 3) =>
  names.length <= max ? names.join(", ") : `${names.slice(0, max).join(", ")} и ещё ${names.length - max}`;

export default function RabbitFxBanner({ game, modsVersion }: { game: GameId; modsVersion: number }) {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const statusQ = useQuery({
    queryKey: ["rabbitfx", game, modsVersion],
    queryFn: () => api.rabbitfxStatus(game),
    enabled: game === "zzz",
    staleTime: 30_000,
  });
  const [busy, setBusy] = useState<"install" | "fix" | null>(null);
  const [installed, setInstalled] = useState(false);
  const [report, setReport] = useState<RabbitFxFixReport | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const s = statusQ.data;
  if (!s?.supported) return null;
  const missing = s.cores.length === 0 && s.dependents.length > 0;
  const duplicated = s.cores.length > 1;
  const outdated = s.outdated.length > 0;
  if (!missing && !duplicated && !outdated && !report) return null;

  async function install() {
    setBusy("install");
    setErr(null);
    try {
      const detail = await api.gbModDetail(RABBITFX_GB_ID);
      const file = mainFile(detail.files);
      if (!file) throw new Error("На GameBanana не найден основной файл RabbitFX");
      await api.installMod(game, RABBITFX_GB_ID, file.id);
      setInstalled(true);
      void qc.invalidateQueries({ queryKey: ["downloads"] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  async function fix() {
    setBusy("fix");
    setErr(null);
    try {
      setReport(await api.rabbitfxFix(game));
      await qc.invalidateQueries({ queryKey: ["rabbitfx", game] });
      await qc.invalidateQueries({ queryKey: ["mods", game] });
      await qc.invalidateQueries({ queryKey: ["conflicts", game] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  const problem = missing || duplicated || outdated;
  return (
    <div
      className={cn(
        "mb-4 rounded-xl border p-4",
        duplicated ? "border-danger/40 bg-danger/10" : problem ? "border-warn/40 bg-warn/10" : "border-ok/40 bg-ok/10",
      )}
    >
      <div className="flex items-start gap-3">
        <div
          className={cn(
            "grid size-9 shrink-0 place-items-center rounded-lg",
            duplicated ? "bg-danger/15 text-danger" : problem ? "bg-warn/15 text-warn" : "bg-ok/15 text-ok",
          )}
        >
          {problem ? <AlertTriangle className="size-5" /> : <Check className="size-5" />}
        </div>
        <div className="min-w-0 flex-1 space-y-1.5 text-sm">
          <div className="font-semibold">{problem ? "Моды с RabbitFX могут не работать" : "RabbitFX в порядке"}</div>
          {missing && (
            <p>
              {list(s.dependents)} {s.dependents.length === 1 ? "использует" : "используют"} RabbitFX, но сам RabbitFX
              не установлен: свечение и эффекты в {s.dependents.length === 1 ? "этом моде" : "этих модах"} не работают.
            </p>
          )}
          {duplicated && (
            <p>
              Установлено несколько копий RabbitFX ({list(s.cores, 5)}). Из-за этого игра может вылетать: оставьте
              включённой только одну.
            </p>
          )}
          {outdated && (
            <p>
              {list(s.outdated)} {s.outdated.length === 1 ? "написан" : "написаны"} под старую версию RabbitFX и без фикса
              не работают. Фикс делает то же, что официальный RabbitFX Fixer, и сохраняет оригиналы рядом
              (DISABLED_RABBITFXBACKUP_*.ini).
            </p>
          )}
          {report && (
            <p className={cn(report.skipped.length ? "text-warn" : "text-ok")}>
              {report.lines > 0
                ? `Исправлено строк: ${report.lines} в ${report.files} файлах (${list(report.mods)}).`
                : "Исправлять нечего: все моды уже в новом формате."}
              {report.skipped.length > 0 && ` Не удалось исправить: ${list(report.skipped)}.`}
              {" "}Изменения подхватятся после перезагрузки модов в игре (F10).
            </p>
          )}
          {installed && (
            <p className="flex flex-wrap items-center gap-1 text-ok">
              <Check className="size-4" /> RabbitFX добавлен в загрузки и установится сам.
              <button type="button" className="underline hover:text-accent-2 cursor-pointer" onClick={() => navigate("/downloads")}>
                Открыть загрузки
              </button>
            </p>
          )}
          {err && <p className="text-danger break-words">{err}</p>}
          <div className="flex flex-wrap gap-2 pt-1">
            {outdated && (
              <Button size="sm" variant="primary" loading={busy === "fix"} disabled={busy !== null} onClick={() => void fix()}>
                <Wand2 className="size-4" /> Исправить моды
              </Button>
            )}
            {missing && !installed && (
              <Button
                size="sm"
                variant={outdated ? "secondary" : "primary"}
                loading={busy === "install"}
                disabled={busy !== null}
                onClick={() => void install()}
              >
                <Download className="size-4" /> Установить RabbitFX
              </Button>
            )}
            <Button size="sm" variant="ghost" onClick={() => navigate(`/store/${RABBITFX_GB_ID}`)}>
              <Sparkles className="size-4" /> RabbitFX на GameBanana
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}

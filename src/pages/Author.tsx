// Страница автора: профиль с GameBanana, его установленные моды и все его моды для текущей игры.
import { useMemo, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowLeft, ExternalLink, UserRound } from "lucide-react";
import { api } from "../api";
import { useMods } from "../hooks";
import { useGame } from "../store";
import { Button, CharAvatar, Empty, Select, Spinner } from "../components/ui";
import ModCard from "../components/ModCard";
import GbModCard from "../components/GbModCard";
import ModVariantsModal from "../components/ModVariantsModal";
import { errorText, formatNumber, GAME_META } from "../lib/utils";
import { groupCardMod, groupMods, useGroupToggle, type ModGroup } from "../lib/modGroups";
import { useAllCharacters, useModCharacters, type CharEntry } from "../lib/characters";
import type { GbSort, InstalledMod } from "../types";

const SORTS: { value: GbSort; label: string }[] = [
  { value: "new", label: "Новые" },
  { value: "updated", label: "Обновлённые" },
  { value: "popular", label: "Популярные (скачивания)" },
  { value: "likes", label: "По лайкам" },
];

function Chip({ children }: { children: React.ReactNode }) {
  return <span className="rounded-full border border-line bg-bg/60 px-3 py-1 text-xs font-medium">{children}</span>;
}

export default function Author() {
  const { memberId } = useParams();
  const id = Number(memberId);
  const valid = Number.isInteger(id) && id > 0;
  const game = useGame();
  const navigate = useNavigate();
  const [sort, setSort] = useState<GbSort>("new");
  const [err, setErr] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [groupBusy, setGroupBusy] = useState<string | null>(null);
  const [variantsKey, setVariantsKey] = useState<string | null>(null);

  const member = useQuery({
    queryKey: ["gb-member", id],
    queryFn: () => api.gbMember(id),
    enabled: valid,
    staleTime: 3_600_000,
  });
  const list = useInfiniteQuery({
    queryKey: ["gb-list", game, sort, "author", id],
    queryFn: ({ pageParam }) => api.gbListMods(game, pageParam, sort, null, null, id),
    initialPageParam: 1,
    getNextPageParam: (last) => (!last.isComplete && last.records.length > 0 ? last.page + 1 : undefined),
    enabled: valid,
  });
  const modsQ = useMods(game);
  const mods = useMemo(() => modsQ.data ?? [], [modsQ.data]);
  const characters = useAllCharacters(game);
  const toggleGroup = useGroupToggle(game);

  // installs from before author ids were saved match by name
  const name = member.data?.name.toLowerCase() ?? null;
  const mine = useMemo(
    () => mods.filter((m) => m.authorId === id || (m.authorId === null && !!name && m.author?.toLowerCase() === name)),
    [mods, id, name],
  );
  const groups = useMemo(() => groupMods(mine), [mine]);
  const variantsGroup = variantsKey ? groups.find((g) => g.key === variantsKey) ?? null : null;
  const { names: charNames, icons: charIcons, hiRes: charHiRes } = useModCharacters(game, mine);

  const records = useMemo(() => (list.data?.pages ?? []).flatMap((p) => p.records), [list.data]);
  const total = list.data?.pages[0]?.total ?? null;
  const installedIds = useMemo(() => new Set(mods.map((m) => m.gbId).filter((x): x is number => x !== null)), [mods]);
  const charByCategory = useMemo(() => {
    const m = new Map<number, CharEntry>();
    for (const c of characters.list) if (c.categoryId !== null) m.set(c.categoryId, c);
    return m;
  }, [characters.list]);

  async function toggleWhole(g: ModGroup, enabled: boolean) {
    setErr(null);
    setGroupBusy(g.key);
    try {
      await toggleGroup(g, enabled);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setGroupBusy(null);
    }
  }

  async function toggleOne(m: InstalledMod, enabled: boolean) {
    setErr(null);
    setBusyId(m.id);
    try {
      await toggleGroup({ key: m.id, gbId: m.gbId, mods: [m], primary: m, enabled: m.enabled ? [m] : [], hasUpdate: m.hasUpdate }, enabled);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusyId(null);
    }
  }

  const openFolder = (m: InstalledMod) => void api.openModFolder(game, m.id).catch((e) => setErr(errorText(e)));

  const back = (
    <Button variant="ghost" onClick={() => navigate(-1)}>
      <ArrowLeft className="size-4" /> Назад
    </Button>
  );

  if (!valid) return <div><div className="mb-3">{back}</div><Empty icon={<UserRound />} title="Автор не найден" /></div>;

  const m = member.data;
  const joined = m?.joinDate ? new Date(m.joinDate * 1000).getFullYear() : null;

  return (
    <div>
      <div className="mb-3">{back}</div>

      <div className="relative overflow-hidden rounded-2xl border border-line bg-panel">
        {m?.banner && (
          <img src={m.banner} alt="" aria-hidden className="absolute inset-0 size-full scale-110 object-cover opacity-25 blur-md" />
        )}
        <div className="absolute inset-0 bg-[radial-gradient(640px_240px_at_0%_0%,color-mix(in_oklab,var(--color-accent)_22%,transparent),transparent_70%)]" />
        <div className="relative flex flex-wrap items-center gap-6 p-6">
          <div className="relative rounded-full ring-2 ring-accent/60 ring-offset-4 ring-offset-panel">
            <CharAvatar name={m?.name ?? "?"} src={m?.avatar} hiRes size={96} className="!rounded-full" />
            {m?.online && (
              <span title="В сети" className="absolute right-1 bottom-1 size-4 rounded-full border-2 border-panel bg-ok" />
            )}
          </div>
          <div className="min-w-0 flex-1">
            {member.isLoading ? (
              <Spinner />
            ) : member.isError ? (
              <div className="text-sm text-danger">{errorText(member.error)}</div>
            ) : (
              <>
                <h1 className="font-display text-3xl font-semibold leading-tight break-words">{m?.name}</h1>
                {m?.title && <div className="mt-1 text-sm text-muted">{m.title}</div>}
              </>
            )}
            <div className="mt-3 flex flex-wrap items-center gap-2">
              {total !== null && <Chip>Модов для {GAME_META[game].label}: <b className="ml-1 text-accent-2">{formatNumber(total)}</b></Chip>}
              <Chip>Установлено у вас: <b className="ml-1 text-accent-2">{groups.length}</b></Chip>
              {m && m.subscribers > 0 && <Chip>Подписчиков: <b className="ml-1 text-accent-2">{formatNumber(m.subscribers)}</b></Chip>}
              {joined && <Chip>На GameBanana с {joined}</Chip>}
            </div>
          </div>
          <Button variant="primary" onClick={() => void openUrl(m?.profileUrl ?? `https://gamebanana.com/members/${id}`)}>
            <ExternalLink className="size-4" /> Профиль на GameBanana
          </Button>
        </div>
      </div>

      {err && <div className="mt-4 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>}

      {groups.length > 0 && (
        <>
          <h2 className="mt-6 mb-3 font-display text-base font-semibold">Установлено у вас</h2>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-4">
            {groups.map((g) => {
              const p = g.primary;
              return (
                <ModCard
                  key={g.key}
                  mod={groupCardMod(g)}
                  charName={charNames.get(p.id) ?? null}
                  charIcon={charIcons.get(p.id) ?? null}
                  charHiRes={charHiRes.get(p.id)}
                  busy={groupBusy === g.key}
                  variants={{ total: g.mods.length, active: g.enabled.length, onOpen: () => setVariantsKey(g.key) }}
                  onOpen={p.gbId !== null ? () => navigate(`/store/${p.gbId}`) : undefined}
                  onToggle={(v) => void toggleWhole(g, v)}
                  onOpenFolder={() => openFolder(p)}
                />
              );
            })}
          </div>
        </>
      )}

      <div className="mt-8 mb-3 flex flex-wrap items-center justify-between gap-3">
        <h2 className="font-display text-base font-semibold">Моды автора на GameBanana</h2>
        <Select value={sort} onChange={setSort} options={SORTS} />
      </div>
      {list.isLoading ? (
        <div className="flex justify-center py-12"><Spinner /></div>
      ) : list.isError ? (
        <div className="rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{errorText(list.error)}</div>
      ) : records.length === 0 ? (
        <Empty icon={<UserRound />} title="Модов для этой игры нет" hint={`У автора нет модов для ${GAME_META[game].label} на GameBanana.`} />
      ) : (
        <>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-4">
            {records.map((r) => (
              <GbModCard
                key={r.id}
                mod={r}
                installed={installedIds.has(r.id)}
                char={r.categoryId !== null ? charByCategory.get(r.categoryId) ?? null : null}
                onOpen={() => navigate(`/store/${r.id}`)}
                authorLink={false}
              />
            ))}
          </div>
          {list.hasNextPage && (
            <div className="mt-6 flex justify-center">
              <Button onClick={() => void list.fetchNextPage()} loading={list.isFetchingNextPage}>Показать ещё</Button>
            </div>
          )}
        </>
      )}

      <ModVariantsModal
        group={variantsGroup}
        onClose={() => setVariantsKey(null)}
        conflictedIds={new Set()}
        busyId={busyId}
        onToggle={(mod, v) => void toggleOne(mod, v)}
        onOpenFolder={openFolder}
      />
    </div>
  );
}

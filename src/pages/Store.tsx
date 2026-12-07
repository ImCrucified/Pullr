import { useEffect, useMemo, useState } from "react";
import { useInfiniteQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Download, Eye, Heart, ImageOff, Link as LinkIcon, Plus, Search, Store as StoreIcon } from "lucide-react";
import { api } from "../api";
import { useGames, useMods } from "../hooks";
import { useAllCharacters } from "../lib/characters";
import { useGame } from "../store";
import { Badge, Button, Card, Empty, Input, CharacterPicker, Modal, PageHeader, Select, Spinner } from "../components/ui";
import { errorText, formatNumber, GAME_META, timeAgo } from "../lib/utils";
import type { GbModSummary, GbSort } from "../types";
import NsfwImage from "../components/NsfwImage";

const SORTS: { value: GbSort; label: string }[] = [
  { value: "new", label: "Новые" },
  { value: "updated", label: "Обновлённые" },
  { value: "popular", label: "Популярные" },
  { value: "likes", label: "По лайкам" },
];

function StoreCard({ mod, installed, onOpen }: { mod: GbModSummary; installed: boolean; onOpen: () => void }) {
  return (
    <Card onClick={onOpen} className="flex flex-col">
      <div className="relative aspect-[16/10] bg-panel-2">
        {mod.thumbnail ? (
          <NsfwImage src={mod.thumbnail} nsfw={mod.nsfw} revealKey={mod.id} alt={mod.name} className="absolute inset-0" />
        ) : (
          <div className="absolute inset-0 flex items-center justify-center text-muted">
            <ImageOff className="size-8" />
          </div>
        )}
        <div className="absolute top-2 right-2 z-10 flex flex-col items-end gap-1">
          {installed && <Badge overlay tone="ok">Установлен</Badge>}
          {mod.nsfw && <Badge overlay tone="danger">18+</Badge>}
        </div>
        <button
          type="button"
          title="Открыть мод"
          onClick={(e) => {
            e.stopPropagation();
            onOpen();
          }}
          className="absolute bottom-2 right-2 grid size-8 place-items-center rounded-full bg-bg/85 border border-line text-text hover:bg-accent hover:border-accent transition-colors cursor-pointer"
        >
          <Download className="size-4" />
        </button>
      </div>
      <div className="p-3 flex flex-col gap-1.5 flex-1 min-w-0">
        {mod.categoryName && <Badge className="self-start max-w-full truncate">{mod.categoryName}</Badge>}
        <div className="font-semibold text-sm truncate" title={mod.name}>{mod.name}</div>
        <div className="text-xs text-muted truncate">{mod.author ? `by ${mod.author}` : "Автор неизвестен"}</div>
        <div className="mt-auto pt-1 flex items-center gap-3 text-xs text-muted">
          <span className="flex items-center gap-1"><Heart className="size-3.5" />{formatNumber(mod.likes)}</span>
          <span className="flex items-center gap-1"><Eye className="size-3.5" />{formatNumber(mod.views)}</span>
          <span className="ml-auto">{timeAgo(mod.dateModified)}</span>
        </div>
      </div>
    </Card>
  );
}

export default function Store() {
  const game = useGame();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const [searchParams] = useSearchParams();

  const games = useGames();
  const characters = useAllCharacters(game);
  const mods = useMods(game);

  const [searchInput, setSearchInput] = useState("");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<GbSort>("new");
  const [characterId, setCharacterId] = useState(0);
  const [linkOpen, setLinkOpen] = useState(false);
  const [linkUrl, setLinkUrl] = useState("");

  const categoryParam = searchParams.get("category");
  useEffect(() => {
    const n = Number(categoryParam);
    setCharacterId(Number.isFinite(n) && n > 0 ? n : 0);
  }, [categoryParam]);

  useEffect(() => {
    const t = setTimeout(() => setSearch(searchInput.trim()), 400);
    return () => clearTimeout(t);
  }, [searchInput]);

  const list = useInfiniteQuery({
    queryKey: ["gb-list", game, sort, characterId, search],
    queryFn: ({ pageParam }) => api.gbListMods(game, pageParam, sort, characterId || null, search || null),
    initialPageParam: 1,
    getNextPageParam: (last) => (!last.isComplete && last.records.length > 0 ? last.page + 1 : undefined),
  });

  const link = useMutation({
    mutationFn: (url: string) => api.installFromUrl(game, url),
    onSuccess: (gbId) => {
      setLinkOpen(false);
      setLinkUrl("");
      qc.invalidateQueries({ queryKey: ["downloads"] });
      navigate(`/store/${gbId}`);
    },
  });

  const records = useMemo(() => (list.data?.pages ?? []).flatMap((p) => p.records), [list.data]);
  const installedIds = useMemo(
    () => new Set((mods.data ?? []).map((m) => m.gbId).filter((x): x is number => x != null)),
    [mods.data],
  );

  const gameName = games.data?.find((g) => g.id === game)?.name ?? GAME_META[game].label;

  const characterOptions = useMemo(
    () =>
      characters.list
        .filter((c) => c.categoryId !== null)
        .map((c) => ({ key: c.categoryId as number, name: c.name, iconUrl: c.iconUrl, hiRes: c.hiRes, count: c.itemCount })),
    [characters.list],
  );

  const submitLink = () => {
    const url = linkUrl.trim();
    if (!url) return;
    link.mutate(url);
  };

  return (
    <div>
      <PageHeader
        title="Каталог"
        subtitle={`Моды с GameBanana для ${gameName}`}
        actions={
          <Button variant="primary" onClick={() => setLinkOpen(true)}>
            <Plus className="size-4" /> Добавить по ссылке
          </Button>
        }
      />

      <div className="flex flex-wrap items-center gap-2 mb-4">
        <Input
          icon={<Search />}
          placeholder="Поиск модов…"
          value={searchInput}
          onChange={(e) => setSearchInput(e.target.value)}
          className="w-full sm:w-64"
        />
        <CharacterPicker<number> value={characterId || null} onChange={(v) => setCharacterId(v ?? 0)} options={characterOptions} />
        <Select value={sort} onChange={setSort} options={SORTS} />
      </div>

      {list.isLoading ? (
        <div className="flex justify-center py-20"><Spinner /></div>
      ) : list.isError ? (
        <div className="rounded-lg border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
          {errorText(list.error)}
        </div>
      ) : records.length === 0 ? (
        <Empty
          icon={<StoreIcon />}
          title="Моды не найдены"
          hint="Попробуйте изменить запрос или фильтры."
        />
      ) : (
        <>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-4">
            {records.map((m) => (
              <StoreCard
                key={m.id}
                mod={m}
                installed={installedIds.has(m.id)}
                onOpen={() => navigate(`/store/${m.id}`)}
              />
            ))}
          </div>
          {list.hasNextPage && (
            <div className="flex justify-center mt-6">
              <Button onClick={() => list.fetchNextPage()} loading={list.isFetchingNextPage}>
                Показать ещё
              </Button>
            </div>
          )}
        </>
      )}

      <Modal
        open={linkOpen}
        onClose={() => {
          if (!link.isPending) {
            setLinkOpen(false);
            link.reset();
          }
        }}
        title="Добавить мод по ссылке"
        footer={
          <>
            <Button
              variant="ghost"
              disabled={link.isPending}
              onClick={() => {
                setLinkOpen(false);
                link.reset();
              }}
            >
              Отмена
            </Button>
            <Button variant="primary" onClick={submitLink} loading={link.isPending} disabled={!linkUrl.trim()}>
              Добавить
            </Button>
          </>
        }
      >
        <div className="space-y-3">
          <p className="text-sm text-muted">
            Вставьте ссылку на мод с GameBanana — например, https://gamebanana.com/mods/123456
          </p>
          <Input
            autoFocus
            icon={<LinkIcon />}
            placeholder="https://gamebanana.com/mods/…"
            value={linkUrl}
            onChange={(e) => setLinkUrl(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submitLink();
            }}
          />
          {link.error && <div className="text-sm text-danger break-words">{errorText(link.error)}</div>}
        </div>
      </Modal>
    </div>
  );
}

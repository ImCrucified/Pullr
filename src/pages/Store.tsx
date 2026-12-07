import { useEffect, useMemo, useState } from "react";
import { useInfiniteQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Link as LinkIcon, Plus, Search, Store as StoreIcon } from "lucide-react";
import { api } from "../api";
import { useGames, useMods } from "../hooks";
import { useAllCharacters, type CharEntry } from "../lib/characters";
import { useGame } from "../store";
import { Button, Empty, Input, CharacterPicker, Modal, PageHeader, Select, Spinner } from "../components/ui";
import { errorText, GAME_META } from "../lib/utils";
import type { GbSort } from "../types";
import GbModCard from "../components/GbModCard";

const SORTS: { value: GbSort; label: string }[] = [
  { value: "relevance", label: "По релевантности" },
  { value: "new", label: "Новые" },
  { value: "updated", label: "Обновлённые" },
  { value: "popular", label: "Популярные (скачивания)" },
  { value: "likes", label: "По лайкам" },
  { value: "views", label: "По просмотрам" },
  { value: "comments", label: "Обсуждаемые" },
];

export default function Store() {
  const game = useGame();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const [searchParams, setSearchParams] = useSearchParams();
  const urlQ = (searchParams.get("q") ?? "").trim();

  const games = useGames();
  const characters = useAllCharacters(game);
  const mods = useMods(game);

  const [searchInput, setSearchInput] = useState(urlQ);
  const [search, setSearch] = useState(urlQ);
  const [sortChoice, setSortChoice] = useState<GbSort | null>(null);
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

  // URL -> state (e.g. a new search from the top bar while already on /store)
  useEffect(() => {
    setSearchInput((prev) => (prev.trim() === urlQ ? prev : urlQ));
    setSearch(urlQ);
  }, [urlQ]);

  // state -> URL (debounced, replace)
  useEffect(() => {
    const value = searchInput.trim();
    if (value === urlQ) return;
    const t = setTimeout(() => {
      setSearchParams(
        (prev) => {
          const next = new URLSearchParams(prev);
          if (value) next.set("q", value);
          else next.delete("q");
          return next;
        },
        { replace: true },
      );
    }, 300);
    return () => clearTimeout(t);
  }, [searchInput, urlQ, setSearchParams]);

  // Relevance is the default while searching; it needs a query, otherwise fall back to "new".
  const sort: GbSort = sortChoice ?? (search ? "relevance" : "new");
  const effectiveSort: GbSort = sort === "relevance" && !search ? "new" : sort;
  const sortOptions = SORTS.map((o) => ({ ...o, disabled: o.value === "relevance" && !search }));

  const list = useInfiniteQuery({
    queryKey: ["gb-list", game, effectiveSort, characterId, search],
    queryFn: ({ pageParam }) => api.gbListMods(game, pageParam, effectiveSort, characterId || null, search || null),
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

  const charByCategory = useMemo(() => {
    const m = new Map<number, CharEntry>();
    for (const c of characters.list) if (c.categoryId !== null) m.set(c.categoryId, c);
    return m;
  }, [characters.list]);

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
        <Select value={effectiveSort} onChange={setSortChoice} options={sortOptions} />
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
              <GbModCard
                key={m.id}
                mod={m}
                installed={installedIds.has(m.id)}
                char={m.categoryId !== null ? charByCategory.get(m.categoryId) ?? null : null}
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

// Профили — наборы включённых модов. Переключение включает и выключает моды.
import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Layers, Pencil, Plus, Trash2 } from "lucide-react";
import { api } from "../api";
import { useProfiles } from "../hooks";
import { useGame } from "../store";
import { Badge, Button, Card, Empty, Input, Modal, PageHeader, Spinner } from "../components/ui";
import { errorText } from "../lib/utils";
import type { Profile } from "../types";

export default function Profiles() {
  const game = useGame();
  const qc = useQueryClient();
  const profilesQ = useProfiles(game);
  const profiles = profilesQ.data ?? [];

  const [createOpen, setCreateOpen] = useState(false);
  const [newName, setNewName] = useState("");
  const [fromCurrent, setFromCurrent] = useState(true);
  const [renameTarget, setRenameTarget] = useState<Profile | null>(null);
  const [renameName, setRenameName] = useState("");
  const [deleteTarget, setDeleteTarget] = useState<Profile | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  function closeCreate() {
    if (creating) return;
    setCreateOpen(false);
    setErr(null);
  }

  async function createProfile() {
    if (creating) return;
    const name = newName.trim();
    if (!name) return;
    setErr(null);
    setCreating(true);
    try {
      await api.createProfile(game, name, fromCurrent);
      setCreateOpen(false);
      setNewName("");
      setFromCurrent(true);
      await qc.invalidateQueries({ queryKey: ["profiles", game] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setCreating(false);
    }
  }

  async function applyProfile(profile: Profile) {
    setErr(null);
    setBusyId(profile.id);
    try {
      await api.switchProfile(game, profile.id);
      await Promise.all([
        qc.invalidateQueries({ queryKey: ["profiles", game] }),
        qc.invalidateQueries({ queryKey: ["mods", game] }),
        qc.invalidateQueries({ queryKey: ["conflicts", game] }),
      ]);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusyId(null);
    }
  }

  function openRename(profile: Profile) {
    setErr(null);
    setRenameName(profile.name);
    setRenameTarget(profile);
  }

  function closeRename() {
    if (renaming) return;
    setRenameTarget(null);
    setErr(null);
  }

  async function renameProfile() {
    if (renaming || !renameTarget) return;
    const name = renameName.trim();
    if (!name) return;
    setErr(null);
    setRenaming(true);
    try {
      await api.renameProfile(game, renameTarget.id, name);
      setRenameTarget(null);
      await qc.invalidateQueries({ queryKey: ["profiles", game] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setRenaming(false);
    }
  }

  function openDelete(profile: Profile) {
    setErr(null);
    setDeleteTarget(profile);
  }

  function closeDelete() {
    if (deleting) return;
    setDeleteTarget(null);
    setErr(null);
  }

  async function deleteProfile() {
    if (deleting || !deleteTarget) return;
    setErr(null);
    setDeleting(true);
    try {
      await api.deleteProfile(game, deleteTarget.id);
      setDeleteTarget(null);
      await qc.invalidateQueries({ queryKey: ["profiles", game] });
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setDeleting(false);
    }
  }

  return (
    <div>
      <PageHeader
        title="Профили"
        subtitle="Наборы включённых модов. Переключение включает и выключает моды"
        actions={
          profiles.length > 0 ? (
            <Button variant="primary" onClick={() => { setErr(null); setCreateOpen(true); }}>
              <Plus className="size-4" /> Новый профиль
            </Button>
          ) : undefined
        }
      />

      {err && !createOpen && !renameTarget && !deleteTarget && (
        <div className="mb-4 rounded-lg border border-danger/40 bg-danger/10 p-3 text-sm text-danger">{err}</div>
      )}

      {profilesQ.isLoading ? (
        <div className="flex justify-center py-20"><Spinner /></div>
      ) : profilesQ.isError ? (
        <div className="rounded-lg border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
          {errorText(profilesQ.error)}
        </div>
      ) : profiles.length === 0 ? (
        <Empty
          icon={<Layers />}
          title="Профилей пока нет"
          hint="Создайте профиль из текущих включённых модов, чтобы быстро переключаться между наборами."
          action={
            <Button variant="primary" onClick={() => { setErr(null); setCreateOpen(true); }}>
              <Plus className="size-4" /> Новый профиль
            </Button>
          }
        />
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-4">
          {profiles.map((profile) => (
            <Card key={profile.id} className="flex flex-col p-4">
              <div className="flex items-start gap-2">
                <div className="min-w-0 flex-1">
                  <div className="truncate font-semibold" title={profile.name}>{profile.name}</div>
                  <div className="mt-0.5 text-xs text-muted">Модов: {profile.enabledMods.length}</div>
                </div>
                {profile.active && <Badge tone="ok">Активный</Badge>}
              </div>

              <div className="mt-4 flex items-center gap-2">
                <Button
                  size="sm"
                  variant={profile.active ? "secondary" : "primary"}
                  disabled={profile.active}
                  loading={busyId === profile.id}
                  onClick={() => void applyProfile(profile)}
                >
                  {profile.active ? "Применён" : "Применить"}
                </Button>
                <div className="ml-auto flex items-center gap-1.5">
                  <Button
                    size="sm"
                    variant="ghost"
                    title="Переименовать"
                    aria-label="Переименовать"
                    onClick={() => openRename(profile)}
                  >
                    <Pencil className="size-3.5" />
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    title="Удалить"
                    aria-label="Удалить"
                    className="text-danger hover:text-danger"
                    onClick={() => openDelete(profile)}
                  >
                    <Trash2 className="size-3.5" />
                  </Button>
                </div>
              </div>
            </Card>
          ))}
        </div>
      )}

      <Modal
        open={createOpen}
        onClose={closeCreate}
        title="Новый профиль"
        footer={
          <>
            <Button variant="ghost" disabled={creating} onClick={closeCreate}>Отмена</Button>
            <Button
              variant="primary"
              loading={creating}
              disabled={!newName.trim()}
              onClick={() => void createProfile()}
            >
              Создать
            </Button>
          </>
        }
      >
        <div className="space-y-4">
          <div>
            <label className="mb-1.5 block text-xs text-muted" htmlFor="profile-name">
              Название
            </label>
            <Input
              id="profile-name"
              autoFocus
              placeholder="Например: Без UI"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void createProfile();
              }}
            />
          </div>
          <label className="flex cursor-pointer items-start gap-2 text-sm">
            <input
              type="checkbox"
              checked={fromCurrent}
              onChange={(e) => setFromCurrent(e.target.checked)}
              className="mt-0.5 size-4 accent-accent-2"
            />
            <span>
              Из текущих включённых модов
              <span className="mt-0.5 block text-xs text-muted">
                Профиль запомнит, какие моды сейчас включены.
              </span>
            </span>
          </label>
          {err && (
            <div className="rounded-lg border border-danger/40 bg-danger/10 p-2.5 text-sm text-danger">{err}</div>
          )}
        </div>
      </Modal>

      <Modal
        open={renameTarget !== null}
        onClose={closeRename}
        title="Переименовать профиль"
        footer={
          <>
            <Button variant="ghost" disabled={renaming} onClick={closeRename}>Отмена</Button>
            <Button
              variant="primary"
              loading={renaming}
              disabled={!renameName.trim()}
              onClick={() => void renameProfile()}
            >
              Сохранить
            </Button>
          </>
        }
      >
        <div className="space-y-3">
          <Input
            autoFocus
            placeholder="Название профиля"
            value={renameName}
            onChange={(e) => setRenameName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void renameProfile();
            }}
          />
          {err && (
            <div className="rounded-lg border border-danger/40 bg-danger/10 p-2.5 text-sm text-danger">{err}</div>
          )}
        </div>
      </Modal>

      <Modal
        open={deleteTarget !== null}
        onClose={closeDelete}
        title="Удалить профиль"
        footer={
          <>
            <Button variant="ghost" disabled={deleting} onClick={closeDelete}>Отмена</Button>
            <Button variant="danger" loading={deleting} onClick={() => void deleteProfile()}>
              Удалить
            </Button>
          </>
        }
      >
        <div className="space-y-3">
          <p className="text-sm">Профиль будет удалён. Моды на диске не изменятся.</p>
          {deleteTarget && (
            <p className="break-all text-sm font-medium">{deleteTarget.name}</p>
          )}
          {err && (
            <div className="rounded-lg border border-danger/40 bg-danger/10 p-2.5 text-sm text-danger">{err}</div>
          )}
        </div>
      </Modal>
    </div>
  );
}

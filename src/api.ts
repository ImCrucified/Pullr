// Typed wrappers over Tauri commands. Pages must use these, never raw invoke().
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  Conflict, DownloadTask, GameId, GameInfo, GbCharacter, GbModDetail, GbPage, GbSort,
  ImportCandidate, InstalledMod, Profile, Settings, UpdateInfo,
} from "./types";

export const api = {
  // games
  listGames: () => invoke<GameInfo[]>("list_games"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  setModsDir: (game: GameId, path: string | null) => invoke<void>("set_mods_dir", { game, path }),
  launchGame: (game: GameId) => invoke<void>("launch_game", { game }),

  // library
  listMods: (game: GameId) => invoke<InstalledMod[]>("list_mods", { game }),
  setModEnabled: (game: GameId, modId: string, enabled: boolean) =>
    invoke<InstalledMod>("set_mod_enabled", { game, modId, enabled }),
  deleteMod: (game: GameId, modId: string) => invoke<void>("delete_mod", { game, modId }),
  setModCharacter: (game: GameId, modId: string, character: string | null) =>
    invoke<void>("set_mod_character", { game, modId, character }),
  openModFolder: (game: GameId, modId: string | null) => invoke<void>("open_mod_folder", { game, modId }),
  importScan: (game: GameId) => invoke<ImportCandidate[]>("import_scan", { game }),
  linkMod: (game: GameId, modId: string, gbId: number) => invoke<void>("link_mod", { game, modId, gbId }),
  installLocalArchive: (game: GameId, path: string) => invoke<string[]>("install_local_archive", { game, path }),

  // profiles
  listProfiles: (game: GameId) => invoke<Profile[]>("list_profiles", { game }),
  createProfile: (game: GameId, name: string, fromCurrent: boolean) =>
    invoke<Profile>("create_profile", { game, name, fromCurrent }),
  switchProfile: (game: GameId, profileId: string) => invoke<Profile>("switch_profile", { game, profileId }),
  renameProfile: (game: GameId, profileId: string, name: string) =>
    invoke<void>("rename_profile", { game, profileId, name }),
  deleteProfile: (game: GameId, profileId: string) => invoke<void>("delete_profile", { game, profileId }),

  // gamebanana
  gbListMods: (game: GameId, page: number, sort: GbSort, categoryId: number | null, search: string | null) =>
    invoke<GbPage>("gb_list_mods", { game, page, sort, categoryId, search }),
  gbCharacters: (game: GameId) => invoke<GbCharacter[]>("gb_characters", { game }),
  gbModDetail: (gbId: number) => invoke<GbModDetail>("gb_mod_detail", { gbId }),

  // install / updates
  installMod: (game: GameId, gbId: number, fileId: number) => invoke<string>("install_mod", { game, gbId, fileId }),
  installFromUrl: (game: GameId, url: string) => invoke<number>("install_from_url", { game, url }),
  listDownloads: () => invoke<DownloadTask[]>("list_downloads"),
  clearDownloads: () => invoke<void>("clear_downloads"),
  checkUpdates: (game: GameId) => invoke<UpdateInfo[]>("check_updates", { game }),
  updateMod: (game: GameId, modId: string) => invoke<string>("update_mod", { game, modId }),

  // conflicts
  scanConflicts: (game: GameId) => invoke<Conflict[]>("scan_conflicts", { game }),
  ignoreConflict: (game: GameId, conflictId: string, ignored: boolean) =>
    invoke<void>("ignore_conflict", { game, conflictId, ignored }),
};

export const events = {
  onDownloadProgress: (cb: (t: DownloadTask) => void): Promise<UnlistenFn> =>
    listen<DownloadTask>("download-progress", (e) => cb(e.payload)),
  onModsChanged: (cb: (game: GameId) => void): Promise<UnlistenFn> =>
    listen<GameId>("mods-changed", (e) => cb(e.payload)),
  /** Deep link resolved to a mod: open its page / file picker. */
  onDeepLink: (cb: (p: { game: GameId; gbId: number; fileId: number | null }) => void): Promise<UnlistenFn> =>
    listen<{ game: GameId; gbId: number; fileId: number | null }>("deep-link", (e) => cb(e.payload)),
};

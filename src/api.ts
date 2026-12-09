// Typed wrappers over Tauri commands. Pages must use these, never raw invoke().
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AutoLinkReport, Conflict, DownloadTask, GachaAccount, GachaDiscoverInfo, GachaImportResult,
  GachaProgress, GachaRecordView, GachaStats, GachaSyncReport, GameId, GameInfo, GbCharacter, GameStatus, GbMember, GbModDetail, GbPage, GbSort,
  ImportCandidate, InstalledMod, KeySite, LaunchInfo, Portrait, Profile, RabbitFxFixReport, RabbitFxStatus, Settings, UpdateInfo,
} from "./types";

export const api = {
  // games
  gameStatus: (game: GameId) => invoke<GameStatus>("game_status", { game }),
  listGames: () => invoke<GameInfo[]>("list_games"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  setModsDir: (game: GameId, path: string | null) => invoke<void>("set_mods_dir", { game, path }),
  launchGame: (game: GameId, modded = true) => invoke<void>("launch_game", { game, modded }),
  detectLaunch: (game: GameId) => invoke<LaunchInfo>("detect_launch", { game }),
  setSteamXxmiOption: (game: GameId, enabled: boolean) => invoke<void>("set_steam_xxmi_option", { game, enabled }),
  setupSteamAndLaunch: (game: GameId) => invoke<void>("setup_steam_and_launch", { game }),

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
  gbListMods: (game: GameId, page: number, sort: GbSort, categoryId: number | null, search: string | null, authorId: number | null = null) =>
    invoke<GbPage>("gb_list_mods", { game, page, sort, categoryId, search, authorId }),
  gbMember: (memberId: number) => invoke<GbMember>("gb_member", { memberId }),
  gbCharacters: (game: GameId) => invoke<GbCharacter[]>("gb_characters", { game }),
  gbModDetail: (gbId: number) => invoke<GbModDetail>("gb_mod_detail", { gbId }),

  // install / updates
  installMod: (game: GameId, gbId: number, fileId: number) => invoke<string>("install_mod", { game, gbId, fileId }),
  installFromUrl: (game: GameId, url: string) => invoke<number>("install_from_url", { game, url }),
  listDownloads: () => invoke<DownloadTask[]>("list_downloads"),
  clearDownloads: () => invoke<void>("clear_downloads"),
  checkUpdates: (game: GameId) => invoke<UpdateInfo[]>("check_updates", { game }),
  updateMod: (game: GameId, modId: string) => invoke<string>("update_mod", { game, modId }),
  /** Deep link the page has not handled yet (cleared on read). */
  takeDeepLink: () => invoke<{ game: GameId; gbId: number; fileId: number | null } | null>("take_deep_link"),

  // conflicts
  scanConflicts: (game: GameId, characters?: Record<string, string>) =>
    invoke<Conflict[]>("scan_conflicts", { game, characters: characters ?? null }),
  conflictKeySites: (game: GameId, modId: string) => invoke<KeySite[]>("conflict_key_sites", { game, modId }),
  rebindKey: (game: GameId, modId: string, iniPath: string, line: number, newValue: string) =>
    invoke<void>("rebind_key", { game, modId, iniPath, line, newValue }),
  rabbitfxStatus: (game: GameId) => invoke<RabbitFxStatus>("rabbitfx_status", { game }),
  rabbitfxFix: (game: GameId) => invoke<RabbitFxFixReport>("rabbitfx_fix", { game }),
  setKeyEnabled: (game: GameId, modId: string, iniPath: string, line: number, enabled: boolean) =>
    invoke<void>("set_key_enabled", { game, modId, iniPath, line, enabled }),
  autoLink: (game: GameId, force: boolean) => invoke<AutoLinkReport>("auto_link", { game, force }),
  characterPortraits: (game: GameId) => invoke<Portrait[]>("character_portraits", { game }),
  ignoreConflict: (game: GameId, conflictId: string, ignored: boolean) =>
    invoke<void>("ignore_conflict", { game, conflictId, ignored }),

  // pull history
  gachaAccounts: (game: GameId) => invoke<GachaAccount[]>("gacha_accounts", { game }),
  gachaSetActive: (game: GameId, uid: string) => invoke<void>("gacha_set_active", { game, uid }),
  gachaRenameAccount: (game: GameId, uid: string, label: string | null) =>
    invoke<void>("gacha_rename_account", { game, uid, label }),
  gachaCreateAccount: (game: GameId, uid: string, label: string | null) =>
    invoke<void>("gacha_create_account", { game, uid, label }),
  gachaDeleteAccount: (game: GameId, uid: string) => invoke<void>("gacha_delete_account", { game, uid }),
  gachaGetGameDir: (game: GameId) => invoke<string | null>("gacha_get_game_dir", { game }),
  gachaSetGameDir: (game: GameId, path: string | null) => invoke<void>("gacha_set_game_dir", { game, path }),
  gachaDiscover: (game: GameId) => invoke<GachaDiscoverInfo>("gacha_discover", { game }),
  /** url = null -> find the link on disk; targetUid = null -> account from the data. */
  gachaSync: (game: GameId, url: string | null, targetUid: string | null) =>
    invoke<GachaSyncReport>("gacha_sync", { game, url, targetUid }),
  gachaStats: (game: GameId, uid: string) => invoke<GachaStats>("gacha_stats", { game, uid }),
  gachaBannerRecords: (game: GameId, uid: string, banner: string) =>
    invoke<GachaRecordView[]>("gacha_banner_records", { game, uid, banner }),
  gachaImport: (game: GameId, path: string, targetUid: string | null) =>
    invoke<GachaImportResult[]>("gacha_import", { game, path, targetUid }),
  gachaExport: (game: GameId, uid: string | null, path: string) => invoke<number>("gacha_export", { game, uid, path }),
};

export const events = {
  onDownloadProgress: (cb: (t: DownloadTask) => void): Promise<UnlistenFn> =>
    listen<DownloadTask>("download-progress", (e) => cb(e.payload)),
  onGachaProgress: (cb: (p: GachaProgress) => void): Promise<UnlistenFn> =>
    listen<GachaProgress>("gacha-progress", (e) => cb(e.payload)),
  onModsChanged: (cb: (game: GameId) => void): Promise<UnlistenFn> =>
    listen<GameId>("mods-changed", (e) => cb(e.payload)),
  /** Deep link resolved to a mod: open its page / file picker. */
  onDeepLink: (cb: (p: { game: GameId; gbId: number; fileId: number | null }) => void): Promise<UnlistenFn> =>
    listen<{ game: GameId; gbId: number; fileId: number | null }>("deep-link", (e) => cb(e.payload)),
};

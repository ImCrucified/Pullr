// Mirror of src-tauri/src/models.rs (camelCase JSON). Keep in sync.

export type GameId = "zzz" | "hsr" | "genshin" | "endfield";

export interface GameInfo {
  id: GameId;
  name: string;
  shortName: string;
  importer: string;
  gbGameId: number;
  modsDir: string | null;
  xxmiFound: boolean;
  importerEnabled: boolean;
  modCount: number;
  enabledCount: number;
}

export interface GameStatus {
  modsDir: string | null;
  modsDirExists: boolean;
  importerEnabled: boolean;
  canInstall: boolean;
  canLaunch: boolean;
  message: string | null;
}

export interface InstalledMod {
  id: string;
  folder: string;
  path: string;
  name: string;
  enabled: boolean;
  character: string | null;
  gbId: number | null;
  gbFileId: number | null;
  author: string | null;
  installedAt: number | null;
  gbDateModified: number | null;
  preview: string | null;
  thumbnailUrl: string | null;
  hasUpdate: boolean;
  iniCount: number;
  sizeBytes: number;
}

export interface GbModSummary {
  id: number;
  name: string;
  author: string | null;
  authorAvatar: string | null;
  thumbnail: string | null;
  categoryId: number | null;
  categoryName: string | null;
  downloads: number;
  likes: number;
  views: number;
  dateAdded: number;
  dateModified: number;
  nsfw: boolean;
  url: string;
}

export interface GbPage {
  records: GbModSummary[];
  total: number;
  page: number;
  perPage: number;
  isComplete: boolean;
}

export interface GbCharacter {
  categoryId: number;
  name: string;
  iconUrl: string | null;
  itemCount: number;
}

export interface GbFile {
  id: number;
  filename: string;
  size: number;
  downloadUrl: string;
  description: string | null;
  dateAdded: number;
  downloadCount: number;
}

export interface GbModDetail {
  summary: GbModSummary;
  descriptionHtml: string;
  images: string[];
  files: GbFile[];
  changelog: string[];
  tags: string[];
}

export type DownloadStatus = "queued" | "downloading" | "extracting" | "installing" | "done" | "error";

export interface DownloadTask {
  id: string;
  game: GameId;
  gbId: number;
  fileId: number;
  name: string;
  thumbnail: string | null;
  status: DownloadStatus;
  progress: number;
  bytesDone: number;
  bytesTotal: number;
  error: string | null;
  installedModIds: string[];
}

export type ConflictKind = "hash" | "keyBinding" | "duplicate";

export interface Conflict {
  id: string;
  kind: ConflictKind;
  severity: "error" | "warning";
  mods: string[];
  details: string[];
  title: string;
  ignored: boolean;
}

export interface Profile {
  id: string;
  game: GameId;
  name: string;
  enabledMods: string[];
  active: boolean;
}

export interface UpdateInfo {
  modId: string;
  gbId: number;
  installedDate: number | null;
  remoteDate: number;
}

export interface ImportCandidate {
  modId: string;
  folder: string;
  linkedGbId: number | null;
  suggestions: GbModSummary[];
}

export interface Settings {
  modsDirs: Record<string, string>;
  xxmiPath: string | null;
  showNsfw: boolean;
  autoCheckUpdates: boolean;
  lastGame: GameId | null;
  launch?: Record<string, LaunchConfig>;
  visibleGames?: GameId[];
}

export interface LaunchConfig {
  source: "xxmi" | "steam";
  steamAppId?: number | null;
  gameExe?: string | null;
}

export interface SteamGame {
  appId: number;
  installDir: string;
  exe: string | null;
}

export interface LaunchInfo {
  steam: SteamGame | null;
  /** absent on older backends: fall back to `steam != null` */
  steamFound?: boolean;
  steamAccount?: string | null;
  steamRunning: boolean;
  launchOptions: string | null;
  xxmiOptionRegistered: boolean;
  gameExe: string | null;
  recommendedLaunchOptions: string;
}

export interface KeySite {
  iniPath: string;
  section: string;
  line: number;
  field: string;
  raw: string;
  normalized: string;
}

export interface AutoLinkReport {
  linked: { modId: string; gbId: number; name: string }[];
  suggestions: {
    modId: string;
    candidates: { gbId: number; name: string; author: string | null; thumbnailUrl: string | null; categoryName: string | null; score?: number }[];
  }[];
}

export type GbSort = "new" | "updated" | "popular" | "likes";

export interface Portrait {
  key: string;
  name: string;
  url: string;
  aliases: string[];
}

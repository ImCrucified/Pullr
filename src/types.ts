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
  /** GameBanana file name (newer installs only). */
  gbFileName: string | null;
  author: string | null;
  /** GameBanana member id of the author, if known. */
  authorId: number | null;
  installedAt: number | null;
  gbDateModified: number | null;
  preview: string | null;
  thumbnailUrl: string | null;
  hasUpdate: boolean;
  iniCount: number;
  /** key / back bindings in the mod's .ini files. */
  keyCount: number;
  sizeBytes: number;
}

export interface GbModSummary {
  id: number;
  name: string;
  author: string | null;
  authorId: number | null;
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
  /** Update of an installed mod (its folder is replaced). */
  replaceModId?: string | null;
}

export interface GbMember {
  id: number;
  name: string;
  title: string | null;
  avatar: string | null;
  banner: string | null;
  profileUrl: string;
  joinDate: number | null;
  subscribers: number;
  online: boolean;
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

export interface RabbitFxStatus {
  supported: boolean;
  cores: string[];
  dependents: string[];
  outdated: string[];
  outdatedLines: number;
}

export interface RabbitFxFixReport {
  files: number;
  lines: number;
  mods: string[];
  skipped: string[];
}

export interface KeySite {
  iniPath: string;
  section: string;
  line: number;
  field: string;
  raw: string;
  normalized: string;
  /** Switched off in Pullr (line commented out). */
  disabled: boolean;
  /** Section `type`: cycle / toggle / hold / activate (null = activate). */
  action: string | null;
  /** First `$variable` the key changes and how many values it cycles through. */
  variable: string | null;
  states: number | null;
  /** Section has a `condition` (usually: only while the character is on screen). */
  conditional: boolean;
}

export interface AutoLinkReport {
  linked: { modId: string; gbId: number; name: string }[];
  suggestions: {
    modId: string;
    candidates: { gbId: number; name: string; author: string | null; thumbnailUrl: string | null; categoryName: string | null; score?: number }[];
  }[];
}

export type GbSort = "new" | "updated" | "popular" | "likes" | "views" | "comments" | "relevance";

export interface Portrait {
  key: string;
  name: string;
  url: string;
  aliases: string[];
}

// ---- Pull history (src-tauri/src/gacha/) ----
export interface GachaAccount {
  game: GameId;
  uid: string;
  label: string | null;
  region: string | null;
  lastSync: number | null;
  isDefault: boolean;
  total: number;
}

export interface GachaDiscoverInfo {
  found: boolean;
  host: string | null;
  source: string | null;
  message: string;
}

export interface GachaSyncReport {
  uid: string;
  added: number;
  total: number;
  skipped: string[];
}

export type FiftyFifty = "won" | "lost" | "guaranteed";

export interface GachaFeaturedProgress {
  poolName: string | null;
  pulls: number;
  cap: number;
  obtained: boolean;
  /** Pulls per supply (Endfield Arsenal: 10). */
  supply: number | null;
  milestones: { label: string; at: number }[];
}

export interface GachaTopDrop {
  id: string;
  name: string;
  itemId: string | null;
  itemType: string | null;
  time: string;
  pity: number;
  fiftyFifty: FiftyFifty | null;
}

export interface GachaBannerStats {
  key: string;
  name: string;
  total: number;
  free: number;
  topCount: number;
  midCount: number;
  pityTop: number;
  pityMid: number;
  hardPity: number;
  softPity: number;
  midHardPity: number;
  avgTopPity: number | null;
  topDrops: GachaTopDrop[];
  hasFiftyFifty: boolean;
  /** "50/50" for character banners, "75/25" for weapon / light cone / W-engine banners. */
  odds: string | null;
  /** Per-banner featured guarantee (Endfield: 120 pulls on one banner, not carried over). */
  featured: GachaFeaturedProgress | null;
  won: number;
  lost: number;
  guaranteed: boolean;
  firstTime: string | null;
  lastTime: string | null;
}

export interface GachaStats {
  topRank: number;
  midRank: number;
  topLabel: string;
  midLabel: string;
  total: number;
  banners: GachaBannerStats[];
}

export interface GachaRecordView {
  id: string;
  name: string;
  itemType: string | null;
  rank: number;
  time: string;
  pity: number;
  free: boolean;
  number: number;
  fiftyFifty: FiftyFifty | null;
}

export interface GachaProgress {
  game: GameId;
  uid: string;
  banner: string;
  bannerName: string;
  fetched: number;
}

export interface GachaImportResult {
  game: GameId;
  uid: string;
  added: number;
  total: number;
}

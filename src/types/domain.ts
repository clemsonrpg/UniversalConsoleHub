export type CapabilityState =
  | 'FULL_SYSTEM_BOOT'
  | 'ORIGINAL_DASHBOARD'
  | 'PARTIAL_DASHBOARD'
  | 'DIRECT_GAME_ONLY'
  | 'EXPERIMENTAL'
  | 'UNSUPPORTED';

export type FeatureKey =
  | 'system_boot'
  | 'original_dashboard'
  | 'direct_game_boot'
  | 'save_management'
  | 'local_trophies'
  | 'online_services';

export type FeatureAvailability =
  | 'available'
  | 'requires_user_files'
  | 'partial'
  | 'experimental'
  | 'planned'
  | 'unsupported';

export type VerificationLevel =
  | 'unverified'
  | 'documented_upstream'
  | 'files_verified'
  | 'runtime_confirmed';

export interface FeatureCapability {
  feature: FeatureKey;
  states: CapabilityState[];
  availability: FeatureAvailability;
  verification: VerificationLevel;
  notes: string;
}

export interface ConsoleCapabilities {
  supportedStates: CapabilityState[];
  features: FeatureCapability[];
}

export interface ConsoleRecord {
  id: string;
  slug: string;
  name: string;
  manufacturer: string;
  generation: number;
  releaseYear: number;
  phaseStatus: string;
  capabilities: ConsoleCapabilities;
  notes: string;
}

export interface EmulatorRecord {
  id: string;
  slug: string;
  name: string;
  consoleId: string;
  consoleSlug: string;
  executablePath: string | null;
  configPath: string | null;
  detectedVersion: string | null;
  integrationPhase: string;
  capabilities: ConsoleCapabilities;
}

export interface LaunchCommand {
  executable: string;
  args: string[];
  workingDir: string | null;
}

export interface EmulatorInstallation {
  emulatorSlug: string;
  executablePath: string;
  rootDir: string;
  detectedVersion: string | null;
  isValid: boolean;
  issues: string[];
}

export interface SystemBootReadiness {
  firmwarePackageValidated: boolean;
  firmwareSha256: string | null;
  systemFilesPresent: boolean;
  commandBuildable: boolean;
  xmbRuntimeConfirmed: boolean;
  generatedCommand: LaunchCommand | null;
  notes: string[];
}

export interface Rpcs3InspectionDto {
  configured: boolean;
  installation: EmulatorInstallation | null;
  readiness: SystemBootReadiness | null;
  diagnostic: string;
}

export interface EmulatorInspectionDto {
  emulatorSlug: string;
  consoleSlug: string;
  configured: boolean;
  installation: EmulatorInstallation | null;
  readiness: SystemBootReadiness | null;
  diagnostic: string;
}

export interface FirmwareRecordDto {
  id: string;
  consoleSlug: string;
  emulatorSlug: string;
  fileRole: string;
  filePath: string;
  fileSizeBytes: number;
  sha256: string;
  validationStatus: string;
  notes: string;
  validatedAt: string;
}

export interface ConsoleDetailsDto {
  console: ConsoleRecord;
  emulator: EmulatorRecord | null;
  firmwareRecords: FirmwareRecordDto[];
  rpcs3Inspection: Rpcs3InspectionDto | null;
}

export interface PlayerProfile {
  id: string;
  userId: string;
  username: string;
  handle: string;
  displayName: string;
  avatarPath: string | null;
  bannerPath: string | null;
  bio: string;
  privacyLevel: 'private' | 'friends' | 'public';
  createdAt: string;
  updatedAt: string;
}

export interface ProfileStatistics {
  gamesRegistered: number;
  gamesStarted: number;
  gamesCompleted: number;
  totalPlaytimeSeconds: number;
  totalTrophies: number;
  unlockedTrophies: number;
  rareTrophies: number;
}

export interface GameRecord {
  id: string;
  consoleId: string;
  consoleSlug: string;
  canonicalKey: string;
  title: string;
  description: string;
  developer: string | null;
  publisher: string | null;
  releaseYear: number | null;
  genre: string | null;
  coverPath: string | null;
  metadataSource: string;
  installState: string;
  associatedEmulatorId: string | null;
  totalPlaytimeSeconds: number;
  lastPlayedAt: string | null;
  completionPercent: number;
  isFavorite: boolean;
  versionCount: number;
}

export type TrophyOrigin = 'official' | 'emulator' | 'local';

export type TrophyCategory =
  | 'bronze'
  | 'silver'
  | 'gold'
  | 'platinum'
  | 'xbox_achievement'
  | 'steam_achievement'
  | 'emulator_achievement'
  | 'hub_local';

export interface AchievementProviderRecord {
  id: string;
  slug: string;
  name: string;
  origin: TrophyOrigin;
  availabilityStatus: string;
  supportsAuth: boolean;
  supportsSync: boolean;
  notes: string;
}

export interface TrophyRecord {
  id: string;
  gameId: string;
  consoleId: string;
  providerId: string;
  externalTrophyId: string;
  name: string;
  description: string;
  iconPath: string | null;
  category: TrophyCategory;
  points?: number;
  rarityPercent: number | null;
  origin: TrophyOrigin;
  isUnlocked: boolean;
  unlockedAt: string | null;
}

export interface ActivityEntryDto {
  id: string;
  eventType: string;
  entityType: string;
  entityId: string;
  summary: string;
  occurredAt: string;
}

export interface BackupReport {
  backupPath: string;
  sizeBytes: number;
  integrityOk: boolean;
  createdAt: string;
}

export interface HubBootstrapDto {
  appName: string;
  version: string;
  phase: number;
  profile: PlayerProfile;
  statistics: ProfileStatistics;
  consoles: ConsoleRecord[];
  emulators: EmulatorRecord[];
  games: GameRecord[];
  achievementProviders: AchievementProviderRecord[];
  trophies: TrophyRecord[];
  firmwareRecords: FirmwareRecordDto[];
  recentActivity: ActivityEntryDto[];
  settings: Record<string, string>;
  rpcs3Inspection: Rpcs3InspectionDto;
  emulatorInspections?: Record<string, EmulatorInspectionDto>;
}

export interface UpdateProfileRequest {
  username: string;
  displayName: string;
  bio: string;
  privacyLevel: 'private' | 'friends' | 'public';
}

export interface RegisterGameRequest {
  consoleSlug: string;
  title: string;
  versionLabel: string;
  region: string;
  serialCode: string | null;
  filePath: string;
  metadataSource: string;
}

// ===== Phase 2 Domain Contracts =====

export type ConsoleEnvironmentMode =
  | 'authentic_system_capable'
  | 'integrated_alternative_only';

export type RuntimeVerificationFeature =
  | 'emulator_launch'
  | 'system_boot'
  | 'original_dashboard'
  | 'game_boot'
  | 'per_game_compatibility'
  | 'session_monitoring'
  | 'hub_return';

export type RuntimeVerificationStatus =
  | 'unverified'
  | 'documented_upstream'
  | 'files_verified'
  | 'runtime_confirmed'
  | 'failed';

export interface RuntimeVerificationRecord {
  id: string;
  consoleId: string;
  consoleSlug: string;
  emulatorId: string;
  emulatorSlug: string;
  gameId: string | null;
  scopeKey: string;
  featureKey: RuntimeVerificationFeature;
  emulatorVersion: string;
  status: RuntimeVerificationStatus;
  evidenceNotes: string;
  verifiedAt: string;
}

export interface ConsoleScanPath {
  id: string;
  consoleId: string;
  consoleSlug: string;
  directoryPath: string;
  recursive: boolean;
  enabled: boolean;
  lastScannedAt: string | null;
  createdAt: string;
}

export interface ConsoleSetting {
  id: string;
  consoleId: string;
  consoleSlug: string;
  key: string;
  value: string;
  updatedAt: string;
}

export interface ConsoleEnvironmentDto {
  console: ConsoleRecord;
  emulator: EmulatorRecord | null;
  environmentMode: ConsoleEnvironmentMode;
  games: GameRecord[];
  scanPaths: ConsoleScanPath[];
  settings: ConsoleSetting[];
  firmwareRecords: FirmwareRecordDto[];
  runtimeVerifications: RuntimeVerificationRecord[];
  rpcs3Inspection: Rpcs3InspectionDto | null;
  emulatorInspection?: EmulatorInspectionDto | null;
}

export type ScanProgressEvent =
  | { event: 'started'; data: { consoleSlug: string; totalDirectories: number } }
  | { event: 'scanningDirectory'; data: { directoryPath: string; filesChecked: number } }
  | {
      event: 'gameDiscovered';
      data: { title: string; serialCode: string | null; filePath: string };
    }
  | {
      event: 'completed';
      data: {
        scannedFiles: number;
        gamesAdded: number;
        versionsAdded: number;
        skippedExisting: number;
      };
    }
  | { event: 'error'; data: { message: string } };

export interface ScanSummaryDto {
  consoleSlug: string;
  scannedDirectories: number;
  scannedFiles: number;
  gamesAdded: number;
  versionsAdded: number;
  skippedExisting: number;
  errors: string[];
}

export interface GameVersionRecord {
  id: string;
  gameId: string;
  versionLabel: string;
  region: string;
  serialCode: string | null;
  filePath: string;
  installState: string;
  createdAt: string;
}

export interface GameSessionRecord {
  id: string;
  profileId: string;
  gameId: string;
  gameTitle: string;
  consoleSlug: string;
  gameVersionId: string | null;
  emulatorId: string;
  startedAt: string;
  lastHeartbeatAt: string;
  endedAt: string | null;
  durationSeconds: number;
  exitStatus: string;
}

export interface GameDetailsDto {
  game: GameRecord;
  versions: GameVersionRecord[];
  sessions: GameSessionRecord[];
}

export interface UpdateGameMetadataRequest {
  gameId: string;
  description: string;
  developer: string | null;
  publisher: string | null;
  releaseYear: number | null;
  genre: string | null;
  completionPercent: number;
}

export interface ConsolePlaytimeStat {
  consoleSlug: string;
  consoleName: string;
  gamesCount: number;
  sessionsCount: number;
  totalPlaytimeSeconds: number;
}

export interface TopGameStat {
  gameId: string;
  title: string;
  consoleSlug: string;
  sessionsCount: number;
  totalPlaytimeSeconds: number;
  completionPercent: number;
  lastPlayedAt: string | null;
}

export interface MonthlyPlaytimeStat {
  month: string;
  sessionsCount: number;
  totalPlaytimeSeconds: number;
}

export interface StatisticsOverview {
  totalPlaytimeSeconds: number;
  totalSessions: number;
  gamesRegistered: number;
  gamesStarted: number;
  gamesCompleted: number;
  completionRatePercent: number;
  byConsole: ConsolePlaytimeStat[];
  topGames: TopGameStat[];
  monthlyPlaytime: MonthlyPlaytimeStat[];
}

export interface BackupFileEntry {
  fileName: string;
  backupPath: string;
  sizeBytes: number;
  modifiedAt: string;
}

export interface BackupInspectionReport {
  backupPath: string;
  sizeBytes: number;
  integrityOk: boolean;
  schemaVersion: number;
  profilesCount: number;
  gamesCount: number;
  inspectedAt: string;
}

export interface LiveRestoreReport {
  sourceBackupPath: string;
  restoredDbPath: string;
  preRestoreSnapshotPath: string;
  integrityOk: boolean;
  schemaVersion: number;
  restoredAt: string;
}

// ===== Phase 3 Domain Contracts (Real Console Profiles & Live PS3 Sessions) =====

export type DataOrigin = 'native_platform' | 'hub_recorded' | 'unavailable';

export interface ProfileField<T> {
  value: T | null;
  origin: DataOrigin;
  notes: string | null;
}

export type AvailabilityStatus = 'available' | 'missing_on_disk';

export type EmulatorStatus = 'unconfigured' | 'available' | 'missing_on_disk';

export type TrophySyncReadiness = 'unavailable' | 'phase4_planned' | 'ready';

export type SyncTrigger =
  | 'manual'
  | 'directory_changed'
  | 'scan_completed'
  | 'emulator_configured'
  | 'pre_launch'
  | 'session_ended';

export interface ConsoleProfileRecord {
  id: string;
  consoleId: string;
  consoleSlug: string;
  emulatorId: string | null;
  emulatorSlug: string | null;
  emulatorStatus: EmulatorStatus;
  detectedEmulatorVersion: string | null;
  detectedFirmwareVersion: string | null;
  emulatorRootDir: string | null;
  nativeSaveCount: number;
  nativeTrophyDirPresent: boolean;
  trophySyncReadiness: TrophySyncReadiness;
  nativeMetadataJson: string;
  syncStatus: 'never_synced' | 'synced' | 'partial' | 'error';
  syncDiagnostics: string;
  lastSyncedAt: string | null;
  updatedAt: string;
}

export interface ConsoleLocalUserRecord {
  id: string;
  consoleId: string;
  consoleSlug: string;
  nativeUserKey: string;
  displayName: string;
  sourcePath: string;
  availabilityStatus: AvailabilityStatus;
  linkedProfileId: string | null;
  firstDetectedAt: string;
  lastSeenAt: string;
}

export interface ConsoleHubProfileStatsDto {
  totalPlaytimeSeconds: number;
  totalSessions: number;
  gamesTotal: number;
  gamesAvailable: number;
  gamesMissingOnDisk: number;
  mostPlayed: TopGameStat[];
  recentlyPlayed: GameRecord[];
}

export interface ConsoleProfileOverviewDto {
  consoleSlug: string;
  consoleName: string;
  environmentMode: ConsoleEnvironmentMode;
  profile: ConsoleProfileRecord | null;
  localUsers: ConsoleLocalUserRecord[];
  emulatorStatus: ProfileField<EmulatorStatus>;
  emulatorVersion: ProfileField<string>;
  firmwareVersion: ProfileField<string>;
  emulatorRootDir: ProfileField<string>;
  nativeSaveCount: ProfileField<number>;
  trophyReadiness: ProfileField<TrophySyncReadiness>;
  hubStats: ConsoleHubProfileStatsDto;
  recentSessions: GameSessionRecord[];
}

export interface ConsoleSyncReport {
  consoleSlug: string;
  trigger: SyncTrigger;
  syncStatus: string;
  emulatorStatus: EmulatorStatus;
  localUsersDetected: number;
  localUsersMarkedMissing: number;
  gamesDiscovered: number;
  versionsAvailable: number;
  versionsMarkedMissing: number;
  coversImported: number;
  diagnostics: string[];
  syncedAt: string;
}

export type ActiveSessionPhase = 'idle' | 'launching' | 'running' | 'exiting';

export type LaunchTarget =
  | { kind: 'system_boot'; consoleSlug: string }
  | {
      kind: 'direct_game_boot';
      consoleSlug: string;
      gameId: string;
      gameVersionId: string | null;
    };

export interface ActiveSessionSnapshot {
  phase: ActiveSessionPhase;
  sessionId: string | null;
  target: LaunchTarget | null;
  consoleSlug: string | null;
  gameId: string | null;
  gameTitle: string | null;
  emulatorSlug: string | null;
  pid: number | null;
  startedAt: string | null;
  lastHeartbeatAt: string | null;
  elapsedSeconds: number;
}

export interface SessionExitedPayload {
  sessionId: string | null;
  consoleSlug: string;
  gameId: string | null;
  gameTitle: string | null;
  emulatorSlug: string;
  exitCode: number | null;
  exitStatus: string;
  durationSeconds: number;
  diagnostic: string;
  endedAt: string;
}

export interface RecordRuntimeVerificationRequest {
  consoleSlug: string;
  emulatorSlug: string;
  gameId: string | null;
  featureKey: RuntimeVerificationFeature;
  emulatorVersion: string;
  status: RuntimeVerificationStatus;
  evidenceNotes: string;
}

// ===== Phase 4 Domain Contracts (Universal Trophy Center & RPCS3 Read-Only Sync) =====

export interface TrophySetSummaryRow {
  id: string;
  consoleSlug: string;
  gameId: string;
  gameTitle: string;
  providerSlug: string;
  externalSetId: string;
  title: string;
  detail: string;
  iconPath: string | null;
  totalCount: number;
  unlockedCount: number;
  bronzeUnlocked: number;
  silverUnlocked: number;
  goldUnlocked: number;
  platinumUnlocked: number;
  supportsPlatinum: boolean;
  completionPercent: number;
  updatedAt: string;
}

export interface DetailedTrophyRow {
  id: string;
  trophySetId: string | null;
  gameId: string;
  gameTitle: string;
  consoleId: string;
  consoleSlug: string;
  providerId: string;
  providerSlug: string;
  externalTrophyId: string;
  name: string;
  description: string;
  iconPath: string | null;
  category: TrophyCategory;
  points?: number;
  rarityPercent: number | null;
  origin: TrophyOrigin;
  isHidden: boolean;
  isUnlocked: boolean;
  unlockedAt: string | null;
  consoleLocalUserName: string | null;
}

export interface TrophyTotalsDto {
  totalSets: number;
  completedSets: number;
  totalTrophies: number;
  unlockedTrophies: number;
  bronzeTotal: number;
  bronzeUnlocked: number;
  silverTotal: number;
  silverUnlocked: number;
  goldTotal: number;
  goldUnlocked: number;
  platinumTotal: number;
  platinumUnlocked: number;
  completionPercent: number;
}

export interface TrophyCenterOverviewDto {
  providers: AchievementProviderRecord[];
  sets: TrophySetSummaryRow[];
  trophies: DetailedTrophyRow[];
  recentUnlocks: DetailedTrophyRow[];
  totals: TrophyTotalsDto;
}

export interface NewlyUnlockedTrophy {
  trophyId: string;
  externalTrophyId: string;
  gameId: string;
  gameTitle: string;
  name: string;
  category: TrophyCategory;
  unlockedAt: string;
  iconPath: string | null;
}

export interface TrophySyncReport {
  consoleSlug: string;
  setsSynced: number;
  trophiesSynced: number;
  unlocksRecorded: number;
  newlyUnlocked: NewlyUnlockedTrophy[];
  iconsCached: number;
  diagnostics: string[];
  syncedAt: string;
}

// ===== Visual Redesign: Extensible Theme Engine, Display Modes & Gamepad Contracts =====

export type DisplayMode = 'desktop' | 'fullscreen';

export type ThemeShellLayout =
  | 'cinema_hud'
  | 'sidebar'
  | 'topbar_blades'
  | 'minimal_dock'
  | 'xmb_crossbar';
export type ThemeLibraryView = 'grid' | 'list';
export type ThemeCardAspect = 'poster' | 'square' | 'wide';
export type ThemeDensity = 'comfortable' | 'compact' | 'tv_large';
export type ThemeFocusStyle = 'ring' | 'glow_bar' | 'bracket' | 'xmb_wave';
export type ThemeSurfaceStyle = 'matte' | 'beveled' | 'flat' | 'layered';
export type ThemePageTransition = 'fade' | 'slide' | 'scale' | 'none';
export type ThemeCustomSettingKind = 'color' | 'select' | 'boolean' | 'range';

export interface ThemeFonts {
  display: string;
  body: string;
  mono: string;
}

export interface ThemePalette {
  canvas: string;
  rail: string;
  surface: string;
  surfaceRaised: string;
  input: string;
  borderSubtle: string;
  borderStrong: string;
  textPrimary: string;
  textSecondary: string;
  textMuted: string;
  accentPrimary: string;
  accentHover: string;
  accentMuted: string;
  accentSecondary: string;
  focusRing: string;
}

export interface ThemeLayoutConfig {
  shell: ThemeShellLayout;
  libraryDefaultView: ThemeLibraryView;
  cardAspect: ThemeCardAspect;
  density: ThemeDensity;
}

export interface ThemeComponentsConfig {
  focusStyle: ThemeFocusStyle;
  surfaceStyle: ThemeSurfaceStyle;
  backdropBlur: boolean;
  showHeroArt: boolean;
  showClock: boolean;
  radiusSm: number;
  radiusMd: number;
  radiusLg: number;
}

export interface ThemeMotionConfig {
  pageTransition: ThemePageTransition;
  durationMs: number;
  respectReducedMotion: boolean;
}

export interface ThemeSettingOption {
  value: string;
  label: string;
}

export interface ThemeCustomSettingDef {
  key: string;
  label: string;
  kind: ThemeCustomSettingKind;
  defaultValue: string;
  options?: ThemeSettingOption[];
  min?: number | null;
  max?: number | null;
}

export interface ThemeManifest {
  id: string;
  name: string;
  author: string;
  version: string;
  description: string;
  hubVersionRange: string;
  previewImage: string | null;
  backgroundImage: string | null;
  fonts: ThemeFonts;
  assets: Record<string, string>;
  palette: ThemePalette;
  layout: ThemeLayoutConfig;
  components: ThemeComponentsConfig;
  motion: ThemeMotionConfig;
  customizableSettings: ThemeCustomSettingDef[];
}

export interface InstalledThemePackage {
  manifest: ThemeManifest;
  installedDir: string;
  previewImagePath: string | null;
  backgroundImagePath: string | null;
  assetPaths: Record<string, string>;
  installedAt: string;
}

export type GamepadGlyphFamily = 'xbox' | 'playstation' | 'nintendo' | 'generic';

export type GamepadNavAction =
  | 'up'
  | 'down'
  | 'left'
  | 'right'
  | 'confirm'
  | 'back'
  | 'secondary'
  | 'context_menu'
  | 'prev_tab'
  | 'next_tab'
  | 'page_prev'
  | 'page_next'
  | 'quick_menu'
  | 'toggle_mode';

export interface ConnectedGamepadInfo {
  slot: number;
  name: string;
  backend: string;
  glyphFamily: GamepadGlyphFamily;
  connected: boolean;
}

export interface GamepadActionEvent {
  slot: number;
  action: GamepadNavAction;
  glyphFamily: GamepadGlyphFamily;
  repeated: boolean;
}

export interface Xbox360DashboardDiagnostics {
  emulatorBuildVariant: string;
  emulatorVersion: string | null;
  configPath: string | null;
  dashPath: string | null;
  dashVersion: string | null;
  dashBuildNumber: number | null;
  dashGeneration: string | null;
  hasXamModule: boolean;
  hasHudModule: boolean;
  foundXzpFiles: string[];
  foundFontFiles: string[];
  missingRecommendedFiles: string[];
  configKernelBuildVersion: number | null;
  configProtectZero: boolean | null;
  configGuideButton: boolean | null;
  configMountCache: boolean | null;
  configAllowAvatarInitialization: boolean | null;
  windowsGamebarInterceptingGuide: boolean | null;
  lastCrashSummary: string | null;
  lastExitIntent: string | null;
  warnings: string[];
  recommendedConfigChanges: string[];
}

export interface XeniaConfigApplyReport {
  configPath: string;
  backupPath: string;
  updatedKeys: string[];
}

// ===== Universal Xbox Live Ecosystem Contracts =====

export type XboxSubscriptionState =
  | 'offline'
  | 'local_account'
  | 'virtual_gold_active'
  | 'virtual_gold_inactive'
  | 'services_unavailable';

export type XboxPresenceState = 'online' | 'offline' | 'playing' | 'in_dashboard' | 'away';

export type XboxGamerZone = 'recreation' | 'pro' | 'family' | 'underground';

export type XboxNativeSyncStatus =
  | 'synced_xenia'
  | 'pending_xenia_provision'
  | 'hub_only'
  | 'missing_on_disk';

export type XboxAchievementOrigin = 'emulator' | 'local';

export type XboxMessageType = 'text' | 'game_invite' | 'party_invite' | 'system';

export type XboxSessionMode = 'local_party' | 'system_link_lan' | 'netplay_api';

export type XboxSessionStatus = 'open' | 'in_game' | 'closed';

export interface XboxLiveProfile {
  id: string;
  xuid: string;
  gamertag: string;
  motto: string;
  bio: string;
  gamerZone: XboxGamerZone;
  gamerpicPath: string | null;
  avatarStyleJson: string;
  avatarAssetPackDetected: boolean;
  gamerscore: number;
  nativeGamerscore: number;
  hubManualGamerscore: number;
  reputationStars: number;
  subscriptionState: XboxSubscriptionState;
  presenceState: XboxPresenceState;
  presenceActivityText: string;
  isPrimary: boolean;
  isActive: boolean;
  nativeSyncStatus: XboxNativeSyncStatus;
  nativeProfilePath: string | null;
  linkedHubProfileId: string | null;
  settingsJson: string;
  saveCount: number;
  titlesPlayedCount: number;
  achievementsUnlockedCount: number;
  createdAt: string;
  updatedAt: string;
}

export interface XboxLiveTitleRecord {
  id: string;
  profileId: string;
  titleIdHex: string;
  gameId: string | null;
  titleName: string;
  iconPath: string | null;
  achievementsUnlocked: number;
  achievementsTotal: number;
  gamerscoreEarned: number;
  gamerscorePossible: number;
  playtimeSeconds: number;
  lastPlayedAt: string | null;
  sourceOrigin: XboxAchievementOrigin;
  updatedAt: string;
}

export interface XboxLiveAchievementRecord {
  id: string;
  profileId: string;
  titleIdHex: string;
  titleName: string;
  achievementId: number;
  name: string;
  description: string;
  lockedDescription: string;
  gamerscore: number;
  isSecret: boolean;
  isUnlocked: boolean;
  unlockedAt: string | null;
  iconPath: string | null;
  origin: XboxAchievementOrigin;
  rarityLabel: string | null;
  updatedAt: string;
}

export interface XboxLiveFriendRecord {
  id: string;
  ownerProfileId: string;
  friendProfileId: string | null;
  friendXuid: string;
  friendGamertag: string;
  gamerpicPath: string | null;
  gamerscore: number;
  presenceState: XboxPresenceState;
  currentActivity: string;
  recentGames: string[];
  isFavorite: boolean;
  notes: string;
  addedAt: string;
}

export interface XboxLiveGroupRecord {
  id: string;
  ownerProfileId: string;
  name: string;
  description: string;
  memberFriendIds: string[];
  createdAt: string;
  updatedAt: string;
}

export interface XboxLiveMessageRecord {
  id: string;
  senderProfileId: string | null;
  senderGamertag: string;
  recipientProfileId: string;
  recipientGamertag: string;
  subject: string;
  body: string;
  messageType: XboxMessageType;
  isRead: boolean;
  sentAt: string;
}

export interface XboxLiveSessionRecord {
  id: string;
  hostProfileId: string;
  hostGamertag: string;
  titleIdHex: string | null;
  gameTitle: string;
  sessionMode: XboxSessionMode;
  status: XboxSessionStatus;
  maxPlayers: number;
  joinCode: string;
  endpointHint: string;
  participants: string[];
  notes: string;
  createdAt: string;
  updatedAt: string;
}

export interface XeniaNetplayCapabilityReport {
  xeniaConfigured: boolean;
  buildVariant: string;
  configPath: string | null;
  supportsNetplayApi: boolean;
  apiAddress: string | null;
  upnpEnabled: boolean | null;
  supportsSystemLinkLan: boolean;
  supportsNativeGuideLle: boolean;
  supportsUchLiveBridge?: boolean;
  avatarAssetPackDetected: boolean;
  avatarAssetPackPath: string | null;
  configuredSlot0Xuid: string | null;
  notes: string[];
}

export interface XboxLiveCapabilityItem {
  key: string;
  label: string;
  classification: string;
  status: string;
  detail: string;
}

export interface XboxLiveSyncReport {
  profilesDiscovered: number;
  profilesSynced: number;
  titlesSynced: number;
  nativeAchievementsSynced: number;
  nativeUnlocksDetected: number;
  gamerpicsCached: number;
  avatarAssetPackDetected: boolean;
  diagnostics: string[];
  syncedAt: string;
}

export interface XboxLiveProfileBackupReport {
  profileId: string;
  xuid: string;
  gamertag: string;
  backupDir: string;
  nativeFilesCopied: number;
  jsonExportPath: string;
  createdAt: string;
}

export interface XboxLiveOverviewDto {
  profiles: XboxLiveProfile[];
  activeProfile: XboxLiveProfile | null;
  titles: XboxLiveTitleRecord[];
  achievements: XboxLiveAchievementRecord[];
  friends: XboxLiveFriendRecord[];
  groups: XboxLiveGroupRecord[];
  messages: XboxLiveMessageRecord[];
  sessions: XboxLiveSessionRecord[];
  netplayCapabilities: XeniaNetplayCapabilityReport;
  capabilityMatrix: XboxLiveCapabilityItem[];
  liveSessionActive: boolean;
  liveSessionLabel: string | null;
}

export interface CreateXboxProfileRequest {
  gamertag: string;
  customXuid?: string | null;
  motto?: string | null;
  bio?: string | null;
  gamerZone?: XboxGamerZone | null;
  subscriptionState?: XboxSubscriptionState | null;
  provisionInXenia?: boolean | null;
  setActive?: boolean | null;
  setPrimary?: boolean | null;
}

export interface UpdateXboxProfileRequest {
  profileId: string;
  gamertag: string;
  motto: string;
  bio: string;
  gamerZone: XboxGamerZone;
  avatarStyleJson?: string | null;
  settingsJson?: string | null;
}

export interface RecordManualXboxAchievementRequest {
  profileId: string;
  titleIdHex: string;
  titleName: string;
  name: string;
  description: string;
  gamerscore: number;
  isSecret?: boolean | null;
}

export interface AddXboxFriendRequest {
  ownerProfileId: string;
  friendGamertag: string;
  friendXuid?: string | null;
  gamerscore?: number | null;
  presenceState?: XboxPresenceState | null;
  currentActivity?: string | null;
  notes?: string | null;
}

export interface SendXboxMessageRequest {
  senderProfileId: string;
  recipientProfileId: string;
  subject: string;
  body: string;
  messageType?: XboxMessageType | null;
}

export interface CreateXboxSessionRequest {
  hostProfileId: string;
  titleIdHex?: string | null;
  gameTitle: string;
  sessionMode: XboxSessionMode;
  maxPlayers?: number | null;
  endpointHint?: string | null;
  notes?: string | null;
}

// ===== Universal Xbox 360 Connected Ecosystem Contracts =====

export type ConnectedFeatureStatus =
  | 'native_xenia'
  | 'hub_integration'
  | 'app_only'
  | 'simulated_local'
  | 'blocked_by_xenia'
  | 'planned_not_implemented';

export type NetworkLayerKind = 'host_internet' | 'xenia_process' | 'hub_local_api' | 'peer_lan';

export interface NetworkLayerProbe {
  layer: NetworkLayerKind;
  title: string;
  connected: boolean;
  statusLabel: string;
  endpoint: string | null;
  latencyMs: number | null;
  detail: string;
}

export interface XboxNetworkLogEntry {
  id: string;
  timestamp: string;
  layer: NetworkLayerKind;
  method: string;
  endpoint: string;
  statusCode: number | null;
  latencyMs: number | null;
  outcome: string;
  detail: string;
}

export interface XboxNetworkStatusDto {
  checkedAt: string;
  localApiBaseUrl: string | null;
  localApiRunning: boolean;
  hostInternet: NetworkLayerProbe;
  xeniaProcess: NetworkLayerProbe;
  hubLocalApi: NetworkLayerProbe;
  peerLan: NetworkLayerProbe;
  recentLogs: XboxNetworkLogEntry[];
}

export interface XboxAuthSessionRecord {
  id: string;
  profileId: string;
  tokenPrefix: string;
  deviceLabel: string;
  isRevoked: boolean;
  createdAt: string;
  lastUsedAt: string | null;
  expiresAt: string;
}

export interface IssuedXboxAuthTokenDto {
  session: XboxAuthSessionRecord;
  bearerToken: string;
}

export interface XboxAvatarProfileRecord {
  profileId: string;
  bodyType: string;
  skinTone: string;
  hairStyle: string;
  hairColor: string;
  eyeStyle: string;
  eyeColor: string;
  facialHair: string;
  outfitStyle: string;
  outfitColor: string;
  bottomStyle: string;
  bottomColor: string;
  accessory: string;
  accessoryColor: string;
  expression: string;
  backdropTheme: string;
  unlockedItems: string[];
  nativeAvatarPackDetected: boolean;
  nativeAvatarEditorPath: string | null;
  updatedAt: string;
}

export interface SaveXboxAvatarRequest {
  profileId: string;
  bodyType: string;
  skinTone: string;
  hairStyle: string;
  hairColor: string;
  eyeStyle: string;
  eyeColor: string;
  facialHair: string;
  outfitStyle: string;
  outfitColor: string;
  bottomStyle: string;
  bottomColor: string;
  accessory: string;
  accessoryColor: string;
  expression: string;
  backdropTheme: string;
}

export interface XboxFriendRequestRecord {
  id: string;
  senderProfileId: string;
  senderGamertag: string;
  senderXuid: string;
  recipientProfileId: string;
  recipientGamertag: string;
  recipientXuid: string;
  message: string;
  status: string;
  createdAt: string;
  respondedAt: string | null;
}

export interface XboxProfilePrivacyRecord {
  profileId: string;
  onlineStatusVisibility: string;
  friendsListVisibility: string;
  achievementsVisibility: string;
  allowMessagesFrom: string;
  allowSessionInvites: boolean;
  networkMode: string;
  preferredEndpoint: string;
  updatedAt: string;
}

export interface SaveXboxPrivacyRequest {
  profileId: string;
  onlineStatusVisibility: string;
  friendsListVisibility: string;
  achievementsVisibility: string;
  allowMessagesFrom: string;
  allowSessionInvites: boolean;
  networkMode: string;
  preferredEndpoint: string;
}

export interface XboxProfileFavoriteTitle {
  profileId: string;
  titleIdHex: string;
  gameId: string | null;
  titleName: string;
  addedAt: string;
}

export interface XboxAchievementComparisonEntry {
  titleIdHex: string;
  titleName: string;
  achievementId: number;
  name: string;
  gamerscore: number;
  origin: string;
  profileAUnlocked: boolean;
  profileAUnlockedAt: string | null;
  profileBUnlocked: boolean;
  profileBUnlockedAt: string | null;
}

export interface XboxAchievementComparisonDto {
  profileAId: string;
  profileAGamertag: string;
  profileAGamerscore: number;
  profileBId: string;
  profileBGamertag: string;
  profileBGamerscore: number;
  sharedTitlesCount: number;
  entries: XboxAchievementComparisonEntry[];
}

export type MarketplaceContentType =
  | 'game'
  | 'dlc'
  | 'title_update'
  | 'avatar_item'
  | 'theme'
  | 'addon'
  | 'system_content';

export type DownloadStatus =
  | 'queued'
  | 'preparing'
  | 'downloading'
  | 'paused'
  | 'verifying'
  | 'installing'
  | 'completed'
  | 'installed'
  | 'failed'
  | 'cancelled';

export interface MarketplaceItemRecord {
  id: string;
  slug: string;
  title: string;
  subtitle: string;
  description: string;
  publisher: string;
  contentType: MarketplaceContentType;
  category: string;
  titleIdHex: string | null;
  version: string;
  priceLabel: string;
  isFree: boolean;
  fileSizeBytes: number;
  sha256Expected: string;
  downloadUrl: string;
  coverPath: string | null;
  screenshots: string[];
  xeniaCompatibilityNote: string;
  installTargetKind: string;
  sourceOrigin: string;
  payloadMetadataJson: string;
  ownedByActiveProfile: boolean;
  installedVersion: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface RegisterMarketplaceItemRequest {
  slug: string;
  title: string;
  subtitle?: string | null;
  description?: string | null;
  publisher?: string | null;
  contentType: MarketplaceContentType;
  category?: string | null;
  titleIdHex?: string | null;
  version?: string | null;
  sha256Expected?: string | null;
  downloadUrl: string;
  xeniaCompatibilityNote?: string | null;
  installTargetKind: string;
}

export interface XboxDownloadRecord {
  id: string;
  profileId: string;
  marketplaceItemId: string;
  title: string;
  contentType: MarketplaceContentType;
  sourceUrl: string;
  localTempPath: string;
  installedPath: string | null;
  backupPath: string | null;
  status: DownloadStatus;
  bytesDownloaded: number;
  totalBytes: number;
  progressPercent: number;
  expectedSha256: string;
  actualSha256: string | null;
  integrityVerified: boolean;
  errorMessage: string | null;
  startedAt: string;
  updatedAt: string;
  completedAt: string | null;
}

export interface ConnectedFeatureMatrixItem {
  key: string;
  title: string;
  status: ConnectedFeatureStatus;
  statusLabel: string;
  detail: string;
}

export interface XboxConnectedEcosystemDto {
  profileId: string | null;
  network: XboxNetworkStatusDto;
  authSessions: XboxAuthSessionRecord[];
  avatar: XboxAvatarProfileRecord | null;
  privacy: XboxProfilePrivacyRecord | null;
  favoriteTitles: XboxProfileFavoriteTitle[];
  friendRequests: XboxFriendRequestRecord[];
  marketplaceItems: MarketplaceItemRecord[];
  downloads: XboxDownloadRecord[];
  featureMatrix: ConnectedFeatureMatrixItem[];
}

// ===== Universal Live Cross-PC LAN, Internet Relay & Diagnostics Contracts =====

export type LanTrustStatus =
  | 'discovered'
  | 'pairing_pending_in'
  | 'pairing_pending_out'
  | 'paired'
  | 'revoked';

export interface LanInstallationIdentity {
  installationId: string;
  displayName: string;
  identityFingerprint: string;
  lanEnabled: boolean;
  lanHttpPort: number;
  discoveryPort: number;
  systemLinkPort: number;
  pairingCode: string;
  pairingCodeExpiresAt: string;
  localLanIp: string;
  createdAt: string;
  updatedAt: string;
}

export interface LanPeerRecord {
  installationId: string;
  displayName: string;
  identityFingerprint: string;
  lastIp: string;
  lanHttpPort: number;
  systemLinkPort: number;
  activeProfileXuid: string;
  activeGamertag: string;
  activeGamerscore: number;
  presenceState: string;
  currentTitleIdHex: string | null;
  currentGameTitle: string;
  trustStatus: LanTrustStatus;
  isOnline: boolean;
  lastSeenAt: string;
  pairedAt: string | null;
  revokedAt: string | null;
  sessionTokenExpiresAt: string | null;
}

export interface LanRemoteFriendRequestRecord {
  id: string;
  direction: string;
  localProfileId: string;
  peerInstallationId: string;
  peerDisplayName: string;
  remoteXuid: string;
  remoteGamertag: string;
  remoteGamerscore: number;
  message: string;
  status: string;
  createdAt: string;
  respondedAt: string | null;
  updatedAt: string;
}

export interface LanRemoteMessageRecord {
  id: string;
  localProfileId: string;
  peerInstallationId: string;
  direction: string;
  senderXuid: string;
  senderGamertag: string;
  recipientXuid: string;
  recipientGamertag: string;
  subject: string;
  body: string;
  messageType: string;
  isRead: boolean;
  sentAt: string;
  syncedAt: string;
}

export interface LanSessionParticipant {
  installationId: string;
  xuid: string;
  gamertag: string;
  joinedAt: string;
}

export interface LanSessionRecord {
  id: string;
  hostInstallationId: string;
  hostXuid: string;
  hostGamertag: string;
  titleIdHex: string | null;
  gameTitle: string;
  sessionMode: string;
  status: string;
  maxPlayers: number;
  joinCode: string;
  hostLanIp: string;
  systemLinkPort: number;
  xnkidHex: string;
  xnkeyHex: string;
  qosPayloadHex: string;
  participants: LanSessionParticipant[];
  lastHeartbeatAt: string;
  createdAt: string;
  updatedAt: string;
}

export interface LanSessionInviteRecord {
  id: string;
  sessionId: string;
  direction: string;
  localProfileId: string;
  peerInstallationId: string;
  senderXuid: string;
  senderGamertag: string;
  recipientXuid: string;
  recipientGamertag: string;
  titleIdHex: string | null;
  gameTitle: string;
  joinCode: string;
  status: string;
  createdAt: string;
  respondedAt: string | null;
}

export interface SystemLinkPeerEndpoint {
  installationId: string;
  displayName: string;
  lanIp: string;
  systemLinkPort: number;
  virtualIpv4: string;
  macHex: string;
  activeXuid: string;
  activeGamertag: string;
  currentTitleIdHex: string | null;
  currentGameTitle: string;
  isOnline: boolean;
}

export interface XboxLanNetworkOverviewDto {
  identity: LanInstallationIdentity;
  lanServerRunning: boolean;
  discoveryRunning: boolean;
  peers: LanPeerRecord[];
  remoteFriendRequests: LanRemoteFriendRequestRecord[];
  remoteMessages: LanRemoteMessageRecord[];
  lanSessions: LanSessionRecord[];
  sessionInvites: LanSessionInviteRecord[];
  systemLinkPeers: SystemLinkPeerEndpoint[];
}

export interface PairXboxLanPeerRequest {
  peerInstallationId?: string | null;
  peerIp?: string | null;
  peerPort?: number | null;
  pairingCode: string;
}

export type UniversalLiveNetworkScope = 'local_loopback' | 'same_lan' | 'internet_relay';

export type UniversalLiveConnectivityMode = 'auto' | 'lan' | 'internet_relay' | 'local_only';

export interface UniversalLiveNetworkConfig {
  publicRelayEndpoint: string;
  publicHubEndpoint: string;
  connectivityMode: UniversalLiveConnectivityMode;
}

export interface UdpPortProbeResult {
  port: number;
  purpose: string;
  status: string;
  detail: string;
}

export interface RelayProbeResult {
  testedEndpoint: string | null;
  reachable: boolean;
  reflexiveAddr: string | null;
  localProbeAddr: string | null;
  portPreserved: boolean | null;
  rttMs: number | null;
  echoOk: boolean;
  natClassification: string;
  detail: string;
}

export interface PeerConnectivityProbeResult {
  installationId: string;
  displayName: string;
  endpoint: string;
  scope: UniversalLiveNetworkScope;
  healthOk: boolean;
  healthStatusCode: number | null;
  healthRttMs: number | null;
  hmacVerified: boolean;
  hmacStatusCode: number | null;
  hmacRttMs: number | null;
  error: string | null;
}

export interface FirewallGuidanceItem {
  severity: string;
  category: string;
  title: string;
  detail: string;
  commandHint: string | null;
}

export interface NetworkDiagnosticReport {
  generatedAt: string;
  scope: UniversalLiveNetworkScope;
  connectivityMode: string;
  localLanIpv4: string;
  localLanIsLoopback: boolean;
  configuredPublicRelay: string | null;
  configuredPublicHub: string | null;
  effectiveRelayEndpoint: string | null;
  effectiveRelaySource: string;
  udpPorts: UdpPortProbeResult[];
  relayProbe: RelayProbeResult;
  peerProbes: PeerConnectivityProbeResult[];
  guidance: FirewallGuidanceItem[];
  summaryReadyForLan: boolean;
  summaryReadyForInternet: boolean;
  officialMicrosoftLive: boolean;
}

export interface RelayBidirectionalEchoResult {
  testedEndpoint: string;
  packetsSent: number;
  packetsReceived: number;
  packetLossPercent: number;
  avgRttMs: number | null;
  passed: boolean;
  detail: string;
}

export interface FieldTestCheck {
  name: string;
  scope: UniversalLiveNetworkScope;
  passed: boolean;
  latencyMs: number | null;
  detail: string;
}

export interface FieldTestReport {
  generatedAt: string;
  overallVerdict: string;
  scope: UniversalLiveNetworkScope;
  diagnostics: NetworkDiagnosticReport;
  relayBidirectionalEcho: RelayBidirectionalEchoResult | null;
  checks: FieldTestCheck[];
  officialMicrosoftLive: boolean;
}

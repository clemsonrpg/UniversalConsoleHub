import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  ActiveSessionSnapshot,
  ActivityEntryDto,
  AddXboxFriendRequest,
  BackupFileEntry,
  BackupInspectionReport,
  BackupReport,
  ConsoleDetailsDto,
  ConsoleEnvironmentDto,
  ConsoleProfileOverviewDto,
  ConsoleScanPath,
  ConsoleSetting,
  ConsoleSyncReport,
  ConnectedGamepadInfo,
  CreateXboxProfileRequest,
  CreateXboxSessionRequest,
  DetailedTrophyRow,
  EmulatorInspectionDto,
  EmulatorRecord,
  FieldTestReport,
  FirmwareRecordDto,
  GameDetailsDto,
  GamepadActionEvent,
  GameRecord,
  HubBootstrapDto,
  InstalledThemePackage,
  IssuedXboxAuthTokenDto,
  LanInstallationIdentity,
  LanPeerRecord,
  LiveRestoreReport,
  MarketplaceItemRecord,
  NetworkDiagnosticReport,
  NewlyUnlockedTrophy,
  PairXboxLanPeerRequest,
  PlayerProfile,
  RecordManualXboxAchievementRequest,
  RecordRuntimeVerificationRequest,
  RegisterGameRequest,
  RegisterMarketplaceItemRequest,
  Rpcs3InspectionDto,
  RuntimeVerificationRecord,
  SaveXboxAvatarRequest,
  SaveXboxPrivacyRequest,
  ScanProgressEvent,
  ScanSummaryDto,
  SendXboxMessageRequest,
  SessionExitedPayload,
  StatisticsOverview,
  SyncTrigger,
  TrophyCenterOverviewDto,
  TrophySyncReport,
  UniversalLiveNetworkConfig,
  UpdateGameMetadataRequest,
  UpdateProfileRequest,
  UpdateXboxProfileRequest,
  Xbox360DashboardDiagnostics,
  XboxAchievementComparisonDto,
  XboxAvatarProfileRecord,
  XboxConnectedEcosystemDto,
  XboxDownloadRecord,
  XboxFriendRequestRecord,
  XboxLanNetworkOverviewDto,
  XboxLiveAchievementRecord,
  XboxLiveFriendRecord,
  XboxLiveGroupRecord,
  XboxLiveMessageRecord,
  XboxLiveOverviewDto,
  XboxLiveProfile,
  XboxLiveProfileBackupReport,
  XboxLiveSessionRecord,
  XboxLiveSyncReport,
  XboxNetworkStatusDto,
  XboxPresenceState,
  XboxProfilePrivacyRecord,
  XboxSessionStatus,
  XboxSubscriptionState,
  XeniaConfigApplyReport,
} from '../types/domain';

export interface HubTransport {
  readonly kind: 'tauri' | 'injected_test';
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>;
}

export class DesktopRuntimeRequiredError extends Error {
  constructor() {
    super(
      'Universal Console Hub requer o runtime desktop Tauri 2 para acessar o backend Rust/SQLite.'
    );
    this.name = 'DesktopRuntimeRequiredError';
  }
}

declare global {
  interface Window {
    __UCH_TEST_TRANSPORT__?: HubTransport;
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriDesktopRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    '__TAURI_INTERNALS__' in window &&
    Boolean(window.__TAURI_INTERNALS__)
  );
}

export function resolveCoverAssetUrl(coverPath: string | null): string | null {
  if (!coverPath || coverPath.trim().length === 0) return null;
  if (coverPath.startsWith('data:') || coverPath.startsWith('http://') || coverPath.startsWith('https://')) {
    return coverPath;
  }
  if (isTauriDesktopRuntime()) {
    // Strip Windows extended-length canonical prefix (`\\?\`) so Tauri's assetProtocol scope matches reliably.
    const normalized = coverPath.startsWith('\\\\?\\') ? coverPath.slice(4) : coverPath;
    return convertFileSrc(normalized);
  }
  return null;
}

export function resolveHubTransport(): HubTransport {
  if (typeof window !== 'undefined' && window.__UCH_TEST_TRANSPORT__) {
    return window.__UCH_TEST_TRANSPORT__;
  }

  if (isTauriDesktopRuntime()) {
    return {
      kind: 'tauri',
      invoke: <T>(command: string, args?: Record<string, unknown>) => invoke<T>(command, args),
    };
  }

  throw new DesktopRuntimeRequiredError();
}

export class HubApiClient {
  constructor(private readonly transport: HubTransport) {}

  get transportKind(): 'tauri' | 'injected_test' {
    return this.transport.kind;
  }

  getBootstrap(): Promise<HubBootstrapDto> {
    return this.transport.invoke('get_hub_bootstrap');
  }

  getConsoleDetails(slug: string): Promise<ConsoleDetailsDto> {
    return this.transport.invoke('get_console_details', { slug });
  }

  configureEmulatorPath(slug: string, exePath: string): Promise<EmulatorRecord> {
    return this.transport.invoke('configure_emulator_path', { slug, exePath });
  }

  inspectRpcs3(): Promise<Rpcs3InspectionDto> {
    return this.transport.invoke('inspect_rpcs3');
  }

  inspectEmulator(slug: string): Promise<EmulatorInspectionDto> {
    return this.transport.invoke('inspect_emulator', { slug });
  }

  registerFirmwareFile(
    consoleSlug: string,
    emulatorSlug: string,
    filePath: string
  ): Promise<FirmwareRecordDto> {
    return this.transport.invoke('register_firmware_file', {
      consoleSlug,
      emulatorSlug,
      filePath,
    });
  }

  updateActiveProfile(request: UpdateProfileRequest): Promise<PlayerProfile> {
    return this.transport.invoke('update_active_profile', { request });
  }

  registerGame(request: RegisterGameRequest): Promise<GameRecord> {
    return this.transport.invoke('register_game', { request });
  }

  toggleGameFavorite(gameId: string): Promise<boolean> {
    return this.transport.invoke('toggle_game_favorite', { gameId });
  }

  updateAppSetting(key: string, value: string): Promise<Record<string, string>> {
    return this.transport.invoke('update_app_setting', { key, value });
  }

  createDatabaseBackup(fileName?: string): Promise<BackupReport> {
    return this.transport.invoke('create_database_backup', { fileName: fileName ?? null });
  }

  // ===== Phase 2 IPC Client Methods (13 new commands) =====

  getConsoleEnvironment(slug: string): Promise<ConsoleEnvironmentDto> {
    return this.transport.invoke('get_console_environment', { slug });
  }

  addConsoleScanPath(
    consoleSlug: string,
    directoryPath: string,
    recursive: boolean
  ): Promise<ConsoleScanPath> {
    return this.transport.invoke('add_console_scan_path', {
      consoleSlug,
      directoryPath,
      recursive,
    });
  }

  removeConsoleScanPath(pathId: string): Promise<boolean> {
    return this.transport.invoke('remove_console_scan_path', { pathId });
  }

  scanConsoleLibrary(
    consoleSlug: string,
    onProgress?: (event: ScanProgressEvent) => void
  ): Promise<ScanSummaryDto> {
    if (this.transport.kind === 'tauri') {
      const channel = new Channel<ScanProgressEvent>();
      if (onProgress) {
        channel.onmessage = onProgress;
      }
      return this.transport.invoke('scan_console_library', {
        consoleSlug,
        onProgress: channel,
      });
    }
    return this.transport.invoke('scan_console_library', {
      consoleSlug,
      onProgress,
    });
  }

  updateConsoleSetting(
    consoleSlug: string,
    key: string,
    value: string
  ): Promise<ConsoleSetting> {
    return this.transport.invoke('update_console_setting', { consoleSlug, key, value });
  }

  getGameDetails(gameId: string): Promise<GameDetailsDto> {
    return this.transport.invoke('get_game_details', { gameId });
  }

  updateGameMetadata(request: UpdateGameMetadataRequest): Promise<GameRecord> {
    return this.transport.invoke('update_game_metadata', { request });
  }

  setGameCover(gameId: string, sourceImagePath: string): Promise<GameRecord> {
    return this.transport.invoke('set_game_cover', { gameId, sourceImagePath });
  }

  getStatisticsOverview(): Promise<StatisticsOverview> {
    return this.transport.invoke('get_statistics_overview');
  }

  listActivityHistory(
    eventTypeFilter?: string | null,
    limit = 100
  ): Promise<ActivityEntryDto[]> {
    return this.transport.invoke('list_activity_history', {
      eventTypeFilter: eventTypeFilter ?? null,
      limit,
    });
  }

  listDatabaseBackups(): Promise<BackupFileEntry[]> {
    return this.transport.invoke('list_database_backups');
  }

  inspectDatabaseBackup(backupPath: string): Promise<BackupInspectionReport> {
    return this.transport.invoke('inspect_database_backup', { backupPath });
  }

  restoreDatabaseBackup(backupPath: string): Promise<LiveRestoreReport> {
    return this.transport.invoke('restore_database_backup', { backupPath });
  }

  // ===== Phase 3 IPC Client Methods (7 new commands) =====

  getConsoleProfile(consoleSlug: string): Promise<ConsoleProfileOverviewDto> {
    return this.transport.invoke('get_console_profile', { consoleSlug });
  }

  syncConsoleProfile(
    consoleSlug: string,
    trigger: SyncTrigger = 'manual'
  ): Promise<ConsoleSyncReport> {
    return this.transport.invoke('sync_console_profile', { consoleSlug, trigger });
  }

  launchConsoleSystem(consoleSlug: string): Promise<ActiveSessionSnapshot> {
    return this.transport.invoke('launch_console_system', { consoleSlug });
  }

  launchGame(gameId: string, gameVersionId?: string | null): Promise<ActiveSessionSnapshot> {
    return this.transport.invoke('launch_game', {
      gameId,
      gameVersionId: gameVersionId ?? null,
    });
  }

  getActiveSession(): Promise<ActiveSessionSnapshot> {
    return this.transport.invoke('get_active_session');
  }

  stopActiveSession(): Promise<boolean> {
    return this.transport.invoke('stop_active_session');
  }

  recordRuntimeVerification(
    request: RecordRuntimeVerificationRequest
  ): Promise<RuntimeVerificationRecord> {
    return this.transport.invoke('record_runtime_verification', { request });
  }

  // ===== Phase 4 IPC Client Methods (3 new commands) =====

  syncConsoleTrophies(consoleSlug: string): Promise<TrophySyncReport> {
    return this.transport.invoke('sync_console_trophies', { consoleSlug });
  }

  getTrophyCenterOverview(consoleSlug?: string | null): Promise<TrophyCenterOverviewDto> {
    return this.transport.invoke('get_trophy_center_overview', {
      consoleSlug: consoleSlug ?? null,
    });
  }

  listGameTrophies(gameId: string): Promise<DetailedTrophyRow[]> {
    return this.transport.invoke('list_game_trophies', { gameId });
  }

  // ===== Theme Packages & Native Windows Gamepad IPC (4 new commands) =====

  listInstalledThemes(): Promise<InstalledThemePackage[]> {
    return this.transport.invoke('list_installed_themes');
  }

  importThemePackage(sourcePath: string): Promise<InstalledThemePackage> {
    return this.transport.invoke('import_theme_package', { sourcePath });
  }

  removeInstalledTheme(themeId: string): Promise<boolean> {
    return this.transport.invoke('remove_installed_theme', { themeId });
  }

  listConnectedGamepads(): Promise<ConnectedGamepadInfo[]> {
    return this.transport.invoke('list_connected_gamepads');
  }

  focusActiveSessionWindow(): Promise<boolean> {
    return this.transport.invoke('focus_active_session_window');
  }

  getXbox360DashboardDiagnostics(): Promise<Xbox360DashboardDiagnostics> {
    return this.transport.invoke('get_xbox360_dashboard_diagnostics');
  }

  applyXeniaDashboardConfig(
    disableProtectZero: boolean,
    enableAvatars: boolean
  ): Promise<XeniaConfigApplyReport> {
    return this.transport.invoke('apply_xenia_dashboard_config', {
      disableProtectZero,
      enableAvatars,
    });
  }

  toggleSessionGuideOverlay(): Promise<boolean> {
    return this.transport.invoke('toggle_session_guide_overlay');
  }

  switchSessionToGame(gameId: string): Promise<ActiveSessionSnapshot> {
    return this.transport.invoke('switch_session_to_game', { gameId });
  }

  switchSessionToSystem(consoleSlug: string): Promise<ActiveSessionSnapshot> {
    return this.transport.invoke('switch_session_to_system', { consoleSlug });
  }

  // ===== Universal Xbox Live Ecosystem IPC =====

  getXboxLiveOverview(selectedProfileId?: string | null): Promise<XboxLiveOverviewDto> {
    return this.transport.invoke('get_xbox_live_overview', {
      selectedProfileId: selectedProfileId ?? null,
    });
  }

  syncXboxLiveFromXenia(): Promise<XboxLiveSyncReport> {
    return this.transport.invoke('sync_xbox_live_from_xenia');
  }

  createXboxLiveProfile(request: CreateXboxProfileRequest): Promise<XboxLiveProfile> {
    return this.transport.invoke('create_xbox_live_profile', { request });
  }

  updateXboxLiveProfile(request: UpdateXboxProfileRequest): Promise<XboxLiveProfile> {
    return this.transport.invoke('update_xbox_live_profile', { request });
  }

  setXboxLiveProfileGamerpic(profileId: string, imagePath: string): Promise<XboxLiveProfile> {
    return this.transport.invoke('set_xbox_live_profile_gamerpic', { profileId, imagePath });
  }

  setActiveXboxLiveProfile(profileId: string): Promise<XboxLiveProfile> {
    return this.transport.invoke('set_active_xbox_live_profile', { profileId });
  }

  setPrimaryXboxLiveProfile(profileId: string): Promise<XboxLiveProfile> {
    return this.transport.invoke('set_primary_xbox_live_profile', { profileId });
  }

  deleteXboxLiveProfile(profileId: string): Promise<void> {
    return this.transport.invoke('delete_xbox_live_profile', { profileId });
  }

  setXboxLiveSubscriptionState(
    profileId: string,
    state: XboxSubscriptionState
  ): Promise<XboxLiveProfile> {
    return this.transport.invoke('set_xbox_live_subscription_state', { profileId, state });
  }

  setXboxLivePresenceState(
    profileId: string,
    state: XboxPresenceState,
    activityText: string
  ): Promise<XboxLiveProfile> {
    return this.transport.invoke('set_xbox_live_presence_state', {
      profileId,
      state,
      activityText,
    });
  }

  recordManualXboxAchievement(
    request: RecordManualXboxAchievementRequest
  ): Promise<XboxLiveAchievementRecord> {
    return this.transport.invoke('record_manual_xbox_achievement', { request });
  }

  addXboxLiveFriend(request: AddXboxFriendRequest): Promise<XboxLiveFriendRecord> {
    return this.transport.invoke('add_xbox_live_friend', { request });
  }

  removeXboxLiveFriend(ownerProfileId: string, friendId: string): Promise<void> {
    return this.transport.invoke('remove_xbox_live_friend', { ownerProfileId, friendId });
  }

  createXboxLiveGroup(
    ownerProfileId: string,
    name: string,
    description: string
  ): Promise<XboxLiveGroupRecord> {
    return this.transport.invoke('create_xbox_live_group', {
      ownerProfileId,
      name,
      description,
    });
  }

  deleteXboxLiveGroup(ownerProfileId: string, groupId: string): Promise<void> {
    return this.transport.invoke('delete_xbox_live_group', { ownerProfileId, groupId });
  }

  setXboxLiveGroupMembership(
    ownerProfileId: string,
    groupId: string,
    friendId: string,
    isMember: boolean
  ): Promise<void> {
    return this.transport.invoke('set_xbox_live_group_membership', {
      ownerProfileId,
      groupId,
      friendId,
      isMember,
    });
  }

  sendXboxLiveMessage(request: SendXboxMessageRequest): Promise<XboxLiveMessageRecord> {
    return this.transport.invoke('send_xbox_live_message', { request });
  }

  markXboxLiveMessageRead(profileId: string, messageId: string): Promise<void> {
    return this.transport.invoke('mark_xbox_live_message_read', { profileId, messageId });
  }

  deleteXboxLiveMessage(profileId: string, messageId: string): Promise<void> {
    return this.transport.invoke('delete_xbox_live_message', { profileId, messageId });
  }

  createXboxLiveSession(request: CreateXboxSessionRequest): Promise<XboxLiveSessionRecord> {
    return this.transport.invoke('create_xbox_live_session', { request });
  }

  joinXboxLiveSession(sessionId: string, profileId: string): Promise<XboxLiveSessionRecord> {
    return this.transport.invoke('join_xbox_live_session', { sessionId, profileId });
  }

  updateXboxLiveSessionStatus(
    sessionId: string,
    status: XboxSessionStatus
  ): Promise<XboxLiveSessionRecord> {
    return this.transport.invoke('update_xbox_live_session_status', { sessionId, status });
  }

  backupXboxLiveProfile(profileId: string): Promise<XboxLiveProfileBackupReport> {
    return this.transport.invoke('backup_xbox_live_profile', { profileId });
  }

  exportXboxLiveProfileJson(profileId: string): Promise<string> {
    return this.transport.invoke('export_xbox_live_profile_json', { profileId });
  }

  importXboxLiveProfileJson(rawJson: string): Promise<XboxLiveProfile> {
    return this.transport.invoke('import_xbox_live_profile_json', { rawJson });
  }

  // ===== Universal Xbox 360 Connected Ecosystem IPC =====

  getXboxConnectedEcosystem(
    selectedProfileId?: string | null,
    runLiveProbe = false
  ): Promise<XboxConnectedEcosystemDto> {
    return this.transport.invoke('get_xbox_connected_ecosystem', {
      selectedProfileId: selectedProfileId ?? null,
      runLiveProbe,
    });
  }

  probeXboxNetworkStatus(): Promise<XboxNetworkStatusDto> {
    return this.transport.invoke('probe_xbox_network_status');
  }

  issueXboxAuthToken(
    profileId: string,
    deviceLabel: string,
    ttlDays?: number
  ): Promise<IssuedXboxAuthTokenDto> {
    return this.transport.invoke('issue_xbox_auth_token', {
      profileId,
      deviceLabel,
      ttlDays: ttlDays ?? null,
    });
  }

  revokeXboxAuthToken(sessionId: string): Promise<boolean> {
    return this.transport.invoke('revoke_xbox_auth_token', { sessionId });
  }

  saveXboxAvatarProfile(request: SaveXboxAvatarRequest): Promise<XboxAvatarProfileRecord> {
    return this.transport.invoke('save_xbox_avatar_profile', { request });
  }

  launchXbox360AvatarEditor(): Promise<ActiveSessionSnapshot> {
    return this.transport.invoke('launch_xbox360_avatar_editor');
  }

  updateXboxProfilePrivacy(request: SaveXboxPrivacyRequest): Promise<XboxProfilePrivacyRecord> {
    return this.transport.invoke('update_xbox_profile_privacy', { request });
  }

  toggleXboxFavoriteTitle(
    profileId: string,
    titleIdHex: string,
    gameId: string | null,
    titleName: string
  ): Promise<boolean> {
    return this.transport.invoke('toggle_xbox_favorite_title', {
      profileId,
      titleIdHex,
      gameId,
      titleName,
    });
  }

  sendXboxFriendRequest(
    senderProfileId: string,
    recipientProfileId: string,
    message: string
  ): Promise<XboxFriendRequestRecord> {
    return this.transport.invoke('send_xbox_friend_request', {
      senderProfileId,
      recipientProfileId,
      message,
    });
  }

  respondXboxFriendRequest(
    requestId: string,
    actorProfileId: string,
    action: 'accept' | 'decline' | 'cancel'
  ): Promise<XboxFriendRequestRecord> {
    return this.transport.invoke('respond_xbox_friend_request', {
      requestId,
      actorProfileId,
      action,
    });
  }

  compareXboxAchievements(
    profileAId: string,
    profileBId: string
  ): Promise<XboxAchievementComparisonDto> {
    return this.transport.invoke('compare_xbox_achievements', { profileAId, profileBId });
  }

  registerMarketplaceItem(
    request: RegisterMarketplaceItemRequest
  ): Promise<MarketplaceItemRecord> {
    return this.transport.invoke('register_marketplace_item', { request });
  }

  acquireMarketplaceItem(
    profileId: string,
    marketplaceItemId: string
  ): Promise<MarketplaceItemRecord> {
    return this.transport.invoke('acquire_marketplace_item', { profileId, marketplaceItemId });
  }

  startMarketplaceDownload(
    profileId: string,
    marketplaceItemId: string
  ): Promise<XboxDownloadRecord> {
    return this.transport.invoke('start_marketplace_download', { profileId, marketplaceItemId });
  }

  pauseMarketplaceDownload(downloadId: string): Promise<XboxDownloadRecord> {
    return this.transport.invoke('pause_marketplace_download', { downloadId });
  }

  resumeMarketplaceDownload(downloadId: string): Promise<XboxDownloadRecord> {
    return this.transport.invoke('resume_marketplace_download', { downloadId });
  }

  cancelMarketplaceDownload(downloadId: string): Promise<XboxDownloadRecord> {
    return this.transport.invoke('cancel_marketplace_download', { downloadId });
  }

  installMarketplaceDownload(downloadId: string): Promise<XboxDownloadRecord> {
    return this.transport.invoke('install_marketplace_download', { downloadId });
  }

  // ===== Universal Live Cross-PC LAN, Internet Relay & Diagnostics IPC =====

  private async invokeWithInjectedFallback<T>(
    command: string,
    args: Record<string, unknown> | undefined,
    fallback: () => T
  ): Promise<T> {
    if (this.transport.kind === 'tauri') {
      return this.transport.invoke<T>(command, args);
    }
    try {
      return await this.transport.invoke<T>(command, args);
    } catch (err) {
      const msg = String(err);
      if (
        msg.includes('Comando não suportado no transporte de teste') ||
        msg.includes('Comando Xbox Live não tratado')
      ) {
        return fallback();
      }
      throw err;
    }
  }

  getXboxLanOverview(profileId?: string | null): Promise<XboxLanNetworkOverviewDto> {
    return this.invokeWithInjectedFallback(
      'get_xbox_lan_overview',
      { profileId: profileId ?? null },
      () => {
        const now = new Date().toISOString();
        return {
          identity: {
            installationId: 'local-test-installation',
            displayName: 'Hub Local (Teste UI)',
            identityFingerprint: '0000000000000000',
            lanEnabled: true,
            lanHttpPort: 36091,
            discoveryPort: 36092,
            systemLinkPort: 3074,
            pairingCode: '000000',
            pairingCodeExpiresAt: now,
            localLanIp: '127.0.0.1',
            createdAt: now,
            updatedAt: now,
          },
          lanServerRunning: false,
          discoveryRunning: false,
          peers: [],
          remoteFriendRequests: [],
          remoteMessages: [],
          lanSessions: [],
          sessionInvites: [],
          systemLinkPeers: [],
        };
      }
    );
  }

  rotateXboxLanPairingCode(): Promise<LanInstallationIdentity> {
    return this.invokeWithInjectedFallback('rotate_xbox_lan_pairing_code', undefined, () => {
      const now = new Date().toISOString();
      return {
        installationId: 'local-test-installation',
        displayName: 'Hub Local (Teste UI)',
        identityFingerprint: '0000000000000000',
        lanEnabled: true,
        lanHttpPort: 36091,
        discoveryPort: 36092,
        systemLinkPort: 3074,
        pairingCode: '482910',
        pairingCodeExpiresAt: now,
        localLanIp: '127.0.0.1',
        createdAt: now,
        updatedAt: now,
      };
    });
  }

  pairXboxLanPeer(request: PairXboxLanPeerRequest): Promise<LanPeerRecord> {
    return this.invokeWithInjectedFallback(
      'pair_xbox_lan_peer',
      {
        peerInstallationId: request.peerInstallationId ?? null,
        peerIp: request.peerIp ?? null,
        peerPort: request.peerPort ?? null,
        pairingCode: request.pairingCode,
      },
      () => {
        const now = new Date().toISOString();
        return {
          installationId: request.peerInstallationId ?? 'peer-test-id',
          displayName: request.peerIp ?? 'Peer Remoto',
          identityFingerprint: '1111111111111111',
          lastIp: request.peerIp ?? '127.0.0.1',
          lanHttpPort: request.peerPort ?? 36091,
          systemLinkPort: 3074,
          activeProfileXuid: 'E030000000000002',
          activeGamertag: 'RemotePlayer',
          activeGamerscore: 0,
          presenceState: 'online',
          currentTitleIdHex: null,
          currentGameTitle: '',
          trustStatus: 'paired',
          isOnline: true,
          lastSeenAt: now,
          pairedAt: now,
          revokedAt: null,
          sessionTokenExpiresAt: null,
        };
      }
    );
  }

  revokeXboxLanPeer(peerInstallationId: string): Promise<LanPeerRecord> {
    return this.invokeWithInjectedFallback(
      'revoke_xbox_lan_peer',
      { peerInstallationId },
      () => {
        const now = new Date().toISOString();
        return {
          installationId: peerInstallationId,
          displayName: 'Peer Revogado',
          identityFingerprint: '1111111111111111',
          lastIp: '127.0.0.1',
          lanHttpPort: 36091,
          systemLinkPort: 3074,
          activeProfileXuid: '',
          activeGamertag: '',
          activeGamerscore: 0,
          presenceState: 'offline',
          currentTitleIdHex: null,
          currentGameTitle: '',
          trustStatus: 'revoked',
          isOnline: false,
          lastSeenAt: now,
          pairedAt: null,
          revokedAt: now,
          sessionTokenExpiresAt: null,
        };
      }
    );
  }

  reconcileXboxLanPeers(): Promise<number> {
    return this.invokeWithInjectedFallback('reconcile_xbox_lan_peers', undefined, () => 0);
  }

  getUniversalLiveNetworkConfig(): Promise<UniversalLiveNetworkConfig> {
    return this.invokeWithInjectedFallback(
      'get_universal_live_network_config',
      undefined,
      () => ({
        publicRelayEndpoint: '',
        publicHubEndpoint: '',
        connectivityMode: 'auto',
      })
    );
  }

  updateUniversalLiveNetworkConfig(
    config: UniversalLiveNetworkConfig
  ): Promise<UniversalLiveNetworkConfig> {
    return this.invokeWithInjectedFallback(
      'update_universal_live_network_config',
      { config },
      () => ({ ...config })
    );
  }

  runUniversalLiveNetworkDiagnostics(): Promise<NetworkDiagnosticReport> {
    return this.invokeWithInjectedFallback(
      'run_universal_live_network_diagnostics',
      undefined,
      () => ({
        generatedAt: new Date().toISOString(),
        scope: 'local_loopback',
        connectivityMode: 'auto',
        localLanIpv4: '127.0.0.1',
        localLanIsLoopback: true,
        configuredPublicRelay: null,
        configuredPublicHub: null,
        effectiveRelayEndpoint: null,
        effectiveRelaySource: 'unavailable',
        udpPorts: [],
        relayProbe: {
          testedEndpoint: null,
          reachable: false,
          reflexiveAddr: null,
          localProbeAddr: null,
          portPreserved: null,
          rttMs: null,
          echoOk: false,
          natClassification: 'unreachable',
          detail: 'Transporte de teste UI (diagnóstico real disponível no runtime Tauri desktop).',
        },
        peerProbes: [],
        guidance: [],
        summaryReadyForLan: false,
        summaryReadyForInternet: false,
        officialMicrosoftLive: false,
      })
    );
  }

  runUniversalLiveNetworkFieldTest(): Promise<FieldTestReport> {
    return this.invokeWithInjectedFallback(
      'run_universal_live_network_field_test',
      undefined,
      () => {
        const now = new Date().toISOString();
        return {
          generatedAt: now,
          overallVerdict: 'degraded_action_required',
          scope: 'local_loopback',
          diagnostics: {
            generatedAt: now,
            scope: 'local_loopback',
            connectivityMode: 'auto',
            localLanIpv4: '127.0.0.1',
            localLanIsLoopback: true,
            configuredPublicRelay: null,
            configuredPublicHub: null,
            effectiveRelayEndpoint: null,
            effectiveRelaySource: 'unavailable',
            udpPorts: [],
            relayProbe: {
              testedEndpoint: null,
              reachable: false,
              reflexiveAddr: null,
              localProbeAddr: null,
              portPreserved: null,
              rttMs: null,
              echoOk: false,
              natClassification: 'unreachable',
              detail: 'Transporte de teste UI (Field Test real disponível no runtime Tauri desktop).',
            },
            peerProbes: [],
            guidance: [],
            summaryReadyForLan: false,
            summaryReadyForInternet: false,
            officialMicrosoftLive: false,
          },
          relayBidirectionalEcho: null,
          checks: [],
          officialMicrosoftLive: false,
        };
      }
    );
  }
}

export interface HubRuntimeEventHandlers {
  onSessionStarted?: (snapshot: ActiveSessionSnapshot) => void;
  onSessionHandoffComplete?: (pid: number) => void;
  onSessionGuideOverlay?: (open: boolean) => void;
  onSessionExiting?: (snapshot: ActiveSessionSnapshot) => void;
  onSessionHeartbeat?: (snapshot: ActiveSessionSnapshot) => void;
  onSessionExited?: (payload: SessionExitedPayload) => void;
  onProfileSynced?: (report: ConsoleSyncReport) => void;
  onTrophiesSynced?: (report: TrophySyncReport) => void;
  onTrophiesUnlocked?: (unlocked: NewlyUnlockedTrophy[]) => void;
  onXboxLiveUpdated?: () => void;
  onGamepadDevices?: (devices: ConnectedGamepadInfo[]) => void;
  onGamepadAction?: (event: GamepadActionEvent) => void;
  onGamepadScroll?: (deltaY: number) => void;
}

export async function subscribeHubRuntimeEvents(
  handlers: HubRuntimeEventHandlers
): Promise<() => void> {
  if (!isTauriDesktopRuntime()) {
    return () => {};
  }

  const unlisteners: UnlistenFn[] = [];
  if (handlers.onSessionStarted) {
    unlisteners.push(
      await listen<ActiveSessionSnapshot>('session:started', (evt) =>
        handlers.onSessionStarted?.(evt.payload)
      )
    );
  }
  if (handlers.onSessionHandoffComplete) {
    unlisteners.push(
      await listen<number>('session:handoff-complete', (evt) =>
        handlers.onSessionHandoffComplete?.(evt.payload)
      )
    );
  }
  if (handlers.onSessionGuideOverlay) {
    unlisteners.push(
      await listen<boolean>('session:guide-overlay', (evt) =>
        handlers.onSessionGuideOverlay?.(evt.payload)
      )
    );
  }
  if (handlers.onSessionExiting) {
    unlisteners.push(
      await listen<ActiveSessionSnapshot>('session:exiting', (evt) =>
        handlers.onSessionExiting?.(evt.payload)
      )
    );
  }
  if (handlers.onSessionHeartbeat) {
    unlisteners.push(
      await listen<ActiveSessionSnapshot>('session:heartbeat', (evt) =>
        handlers.onSessionHeartbeat?.(evt.payload)
      )
    );
  }
  if (handlers.onSessionExited) {
    unlisteners.push(
      await listen<SessionExitedPayload>('session:exited', (evt) =>
        handlers.onSessionExited?.(evt.payload)
      )
    );
  }
  if (handlers.onProfileSynced) {
    unlisteners.push(
      await listen<ConsoleSyncReport>('profile:synced', (evt) =>
        handlers.onProfileSynced?.(evt.payload)
      )
    );
  }
  if (handlers.onTrophiesSynced) {
    unlisteners.push(
      await listen<TrophySyncReport>('trophies:synced', (evt) =>
        handlers.onTrophiesSynced?.(evt.payload)
      )
    );
  }
  if (handlers.onTrophiesUnlocked) {
    unlisteners.push(
      await listen<NewlyUnlockedTrophy[]>('trophies:unlocked', (evt) =>
        handlers.onTrophiesUnlocked?.(evt.payload)
      )
    );
  }
  if (handlers.onXboxLiveUpdated) {
    unlisteners.push(
      await listen<boolean>('xbox-live:updated', () => handlers.onXboxLiveUpdated?.())
    );
  }
  if (handlers.onGamepadDevices) {
    unlisteners.push(
      await listen<ConnectedGamepadInfo[]>('gamepad:devices', (evt) =>
        handlers.onGamepadDevices?.(evt.payload)
      )
    );
  }
  if (handlers.onGamepadAction) {
    unlisteners.push(
      await listen<GamepadActionEvent>('gamepad:action', (evt) =>
        handlers.onGamepadAction?.(evt.payload)
      )
    );
  }
  if (handlers.onGamepadScroll) {
    unlisteners.push(
      await listen<number>('gamepad:scroll', (evt) => handlers.onGamepadScroll?.(evt.payload))
    );
  }

  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}

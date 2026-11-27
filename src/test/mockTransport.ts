import type { HubTransport } from '../api/tauriClient';
import type {
  ActiveSessionSnapshot,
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
  CreateXboxProfileRequest,
  CreateXboxSessionRequest,
  DetailedTrophyRow,
  FirmwareRecordDto,
  GameDetailsDto,
  GameRecord,
  GameVersionRecord,
  HubBootstrapDto,
  InstalledThemePackage,
  IssuedXboxAuthTokenDto,
  LiveRestoreReport,
  MarketplaceItemRecord,
  PlayerProfile,
  RecordManualXboxAchievementRequest,
  RecordRuntimeVerificationRequest,
  RegisterGameRequest,
  RegisterMarketplaceItemRequest,
  RuntimeVerificationRecord,
  SaveXboxAvatarRequest,
  SaveXboxPrivacyRequest,
  ScanProgressEvent,
  ScanSummaryDto,
  SendXboxMessageRequest,
  StatisticsOverview,
  TrophyCenterOverviewDto,
  TrophySyncReport,
  UpdateGameMetadataRequest,
  UpdateProfileRequest,
  UpdateXboxProfileRequest,
  XboxAchievementComparisonDto,
  XboxAuthSessionRecord,
  XboxAvatarProfileRecord,
  XboxConnectedEcosystemDto,
  XboxDownloadRecord,
  XboxFriendRequestRecord,
  XboxLiveAchievementRecord,
  XboxLiveFriendRecord,
  XboxLiveGroupRecord,
  XboxLiveMessageRecord,
  XboxLiveOverviewDto,
  XboxLiveProfile,
  XboxLiveProfileBackupReport,
  XboxLiveSessionRecord,
  XboxLiveSyncReport,
  XboxLiveTitleRecord,
  XboxNetworkLogEntry,
  XboxNetworkStatusDto,
  XboxPresenceState,
  XboxProfileFavoriteTitle,
  XboxProfilePrivacyRecord,
  XboxSessionStatus,
  XboxSubscriptionState,
} from '../types/domain';

export function createFixtureBootstrap(): HubBootstrapDto {
  return {
    appName: 'Universal Console Hub',
    version: '0.1.0',
    phase: 1,
    profile: {
      id: 'profile-default',
      userId: 'user-default',
      username: 'player1',
      handle: 'player1',
      displayName: 'Player 1',
      avatarPath: null,
      bannerPath: null,
      bio: 'Perfil offline local do Universal Console Hub.',
      privacyLevel: 'private',
      createdAt: '2026-11-25T21:00:00Z',
      updatedAt: '2026-11-25T21:00:00Z',
    },
    statistics: {
      gamesRegistered: 0,
      gamesStarted: 0,
      gamesCompleted: 0,
      totalPlaytimeSeconds: 0,
      totalTrophies: 0,
      unlockedTrophies: 0,
      rareTrophies: 0,
    },
    consoles: [
      {
        id: 'console-ps3',
        slug: 'ps3',
        name: 'PlayStation 3',
        manufacturer: 'Sony Interactive Entertainment',
        generation: 7,
        releaseYear: 2006,
        phaseStatus: 'phase_1_prepared_phase_4_full',
        notes: 'Prioridade 1 via RPCS3. Boot ao vivo do XMB reservado à Fase 4.',
        capabilities: {
          supportedStates: ['FULL_SYSTEM_BOOT', 'ORIGINAL_DASHBOARD', 'DIRECT_GAME_ONLY'],
          features: [
            {
              feature: 'system_boot',
              states: ['FULL_SYSTEM_BOOT'],
              availability: 'requires_user_files',
              verification: 'documented_upstream',
              notes: 'Requer PS3UPDAT.PUP instalada em dev_flash/vsh/module/vsh.self.',
            },
            {
              feature: 'original_dashboard',
              states: ['ORIGINAL_DASHBOARD'],
              availability: 'requires_user_files',
              verification: 'documented_upstream',
              notes: 'PS3 XMB original; confirmação runtime reservada à Fase 4.',
            },
            {
              feature: 'direct_game_boot',
              states: ['DIRECT_GAME_ONLY'],
              availability: 'available',
              verification: 'documented_upstream',
              notes: 'Execução direta via EBOOT.BIN.',
            },
            {
              feature: 'online_services',
              states: ['UNSUPPORTED'],
              availability: 'unsupported',
              verification: 'documented_upstream',
              notes: 'PSN oficial não é suportada.',
            },
          ],
        },
      },
      {
        id: 'console-ps4',
        slug: 'ps4',
        name: 'PlayStation 4',
        manufacturer: 'Sony Interactive Entertainment',
        generation: 8,
        releaseYear: 2013,
        phaseStatus: 'planned_phase_5_experimental',
        notes: 'Integração experimental via shadPS4 planejada para Fase 5.',
        capabilities: {
          supportedStates: ['EXPERIMENTAL', 'DIRECT_GAME_ONLY'],
          features: [
            {
              feature: 'original_dashboard',
              states: ['UNSUPPORTED'],
              availability: 'unsupported',
              verification: 'documented_upstream',
              notes: 'Orbis OS completo não é suportado.',
            },
          ],
        },
      },
    ],
    emulators: [
      {
        id: 'emu-rpcs3',
        slug: 'rpcs3',
        name: 'RPCS3',
        consoleId: 'console-ps3',
        consoleSlug: 'ps3',
        executablePath: null,
        configPath: null,
        detectedVersion: null,
        integrationPhase: 'phase_1_preparation',
        capabilities: {
          supportedStates: ['FULL_SYSTEM_BOOT', 'ORIGINAL_DASHBOARD', 'DIRECT_GAME_ONLY'],
          features: [],
        },
      },
    ],
    games: [],
    achievementProviders: [
      {
        id: 'prov-local',
        slug: 'local',
        name: 'LocalAchievementProvider',
        origin: 'local',
        availabilityStatus: 'ready_offline',
        supportsAuth: false,
        supportsSync: false,
        notes: 'Provider local offline do Hub.',
      },
      {
        id: 'prov-playstation',
        slug: 'playstation',
        name: 'PlayStationTrophyProvider',
        origin: 'official',
        availabilityStatus: 'unavailable_no_official_api',
        supportsAuth: true,
        supportsSync: true,
        notes: 'Indisponível sem API oficial autorizada.',
      },
    ],
    trophies: [],
    firmwareRecords: [],
    recentActivity: [],
    settings: {
      'ui.fullscreen_default': 'false',
      'ui.target_resolution': '1920x1080',
      'ui.reduced_motion': 'false',
      'emulation.launch_timeout_seconds': '45',
    },
    rpcs3Inspection: {
      configured: false,
      installation: null,
      readiness: null,
      diagnostic: 'RPCS3 ainda não configurado.',
    },
  };
}

/**
 * In-memory test transport ONLY for Vitest / Playwright UI flow tests.
 * Never presented as real Tauri IPC or real SQLite validation.
 */
export function createStatefulTestTransport(): HubTransport {
  const state = createFixtureBootstrap();
  const scanPaths: ConsoleScanPath[] = [];
  const consoleSettings: ConsoleSetting[] = [];
  const gameVersions: GameVersionRecord[] = [];
  const backups: Array<{ entry: BackupFileEntry; snapshot: HubBootstrapDto }> = [];

  return {
    kind: 'injected_test',
    async invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
      switch (command) {
        case 'get_hub_bootstrap':
          return structuredClone(state) as T;
        case 'get_console_environment': {
          const slug = String(args?.slug ?? '');
          const found = state.consoles.find((c) => c.slug === slug);
          if (!found) throw new Error(`Console '${slug}' não encontrado`);
          const isAuthentic =
            found.capabilities.supportedStates.includes('FULL_SYSTEM_BOOT') &&
            found.capabilities.supportedStates.includes('ORIGINAL_DASHBOARD');
          const env: ConsoleEnvironmentDto = {
            console: structuredClone(found),
            emulator: structuredClone(
              state.emulators.find((e) => e.consoleSlug === slug) ?? null
            ),
            environmentMode: isAuthentic
              ? 'authentic_system_capable'
              : 'integrated_alternative_only',
            games: structuredClone(state.games.filter((g) => g.consoleSlug === slug)),
            scanPaths: structuredClone(scanPaths.filter((p) => p.consoleSlug === slug)),
            settings: structuredClone(consoleSettings.filter((s) => s.consoleSlug === slug)),
            firmwareRecords: structuredClone(
              state.firmwareRecords.filter((f) => f.consoleSlug === slug)
            ),
            runtimeVerifications: [],
            rpcs3Inspection: slug === 'ps3' ? structuredClone(state.rpcs3Inspection) : null,
          };
          return env as T;
        }
        case 'add_console_scan_path': {
          const consoleSlug = String(args?.consoleSlug ?? 'ps3');
          const directoryPath = String(args?.directoryPath ?? '');
          const recursive = Boolean(args?.recursive ?? true);
          const item: ConsoleScanPath = {
            id: `sp-${scanPaths.length + 1}`,
            consoleId: `console-${consoleSlug}`,
            consoleSlug,
            directoryPath,
            recursive,
            enabled: true,
            lastScannedAt: null,
            createdAt: '2026-11-25T22:00:00Z',
          };
          scanPaths.push(item);
          return structuredClone(item) as T;
        }
        case 'remove_console_scan_path': {
          const pathId = String(args?.pathId ?? '');
          const idx = scanPaths.findIndex((p) => p.id === pathId);
          if (idx >= 0) {
            scanPaths.splice(idx, 1);
            return true as T;
          }
          return false as T;
        }
        case 'scan_console_library': {
          const consoleSlug = String(args?.consoleSlug ?? 'ps3');
          const onProgress = args?.onProgress as ((evt: ScanProgressEvent) => void) | undefined;
          const matching = scanPaths.filter((p) => p.consoleSlug === consoleSlug);
          onProgress?.({
            event: 'started',
            data: { consoleSlug, totalDirectories: matching.length },
          });
          let gamesAdded = 0;
          let versionsAdded = 0;
          let skippedExisting = 0;
          if (matching.length > 0 && consoleSlug === 'ps3') {
            const exists = state.games.some((g) => g.canonicalKey === 'serial:BLUS30443');
            if (!exists) {
              const g: GameRecord = {
                id: `game-${state.games.length + 1}`,
                consoleId: 'console-ps3',
                consoleSlug: 'ps3',
                canonicalKey: 'serial:BLUS30443',
                title: "Demon's Souls",
                description: '',
                developer: null,
                publisher: null,
                releaseYear: null,
                genre: null,
                coverPath: null,
                metadataSource: 'ps3_param_sfo',
                installState: 'registered',
                associatedEmulatorId: 'emu-rpcs3',
                totalPlaytimeSeconds: 0,
                lastPlayedAt: null,
                completionPercent: 0,
                isFavorite: false,
                versionCount: 1,
              };
              state.games.push(g);
              gameVersions.push({
                id: `gv-${gameVersions.length + 1}`,
                gameId: g.id,
                versionLabel: '01.00',
                region: 'USA',
                serialCode: 'BLUS30443',
                filePath: `${matching[0]!.directoryPath}\\DemonsSouls\\PS3_GAME\\USRDIR\\EBOOT.BIN`,
                installState: 'registered',
                createdAt: '2026-11-25T22:00:00Z',
              });
              state.statistics.gamesRegistered = state.games.length;
              gamesAdded = 1;
              versionsAdded = 1;
              onProgress?.({
                event: 'gameDiscovered',
                data: {
                  title: g.title,
                  serialCode: 'BLUS30443',
                  filePath: `${matching[0]!.directoryPath}\\DemonsSouls\\PS3_GAME\\USRDIR\\EBOOT.BIN`,
                },
              });
            } else {
              skippedExisting = 1;
            }
          }
          const summary: ScanSummaryDto = {
            consoleSlug,
            scannedDirectories: matching.length,
            scannedFiles: matching.length * 3,
            gamesAdded,
            versionsAdded,
            skippedExisting,
            errors: [],
          };
          onProgress?.({
            event: 'completed',
            data: {
              scannedFiles: summary.scannedFiles,
              gamesAdded,
              versionsAdded,
              skippedExisting,
            },
          });
          return summary as T;
        }
        case 'update_console_setting': {
          const consoleSlug = String(args?.consoleSlug ?? 'ps3');
          const key = String(args?.key ?? '');
          const value = String(args?.value ?? '');
          const existing = consoleSettings.find(
            (s) => s.consoleSlug === consoleSlug && s.key === key
          );
          if (existing) {
            existing.value = value;
            existing.updatedAt = '2026-11-25T22:05:00Z';
            return structuredClone(existing) as T;
          }
          const created: ConsoleSetting = {
            id: `cs-${consoleSettings.length + 1}`,
            consoleId: `console-${consoleSlug}`,
            consoleSlug,
            key,
            value,
            updatedAt: '2026-11-25T22:05:00Z',
          };
          consoleSettings.push(created);
          return structuredClone(created) as T;
        }
        case 'get_game_details': {
          const gameId = String(args?.gameId ?? '');
          const game = state.games.find((g) => g.id === gameId);
          if (!game) throw new Error(`Jogo '${gameId}' não encontrado`);
          const dto: GameDetailsDto = {
            game: structuredClone(game),
            versions: structuredClone(gameVersions.filter((v) => v.gameId === gameId)),
            sessions: [],
          };
          return dto as T;
        }
        case 'update_game_metadata': {
          const req = args?.request as UpdateGameMetadataRequest;
          const game = state.games.find((g) => g.id === req.gameId);
          if (!game) throw new Error('Jogo não encontrado');
          game.description = req.description;
          game.developer = req.developer;
          game.publisher = req.publisher;
          game.releaseYear = req.releaseYear;
          game.genre = req.genre;
          game.completionPercent = req.completionPercent;
          return structuredClone(game) as T;
        }
        case 'set_game_cover': {
          const gameId = String(args?.gameId ?? '');
          const sourceImagePath = String(args?.sourceImagePath ?? '');
          const game = state.games.find((g) => g.id === gameId);
          if (!game) throw new Error('Jogo não encontrado');
          game.coverPath = sourceImagePath;
          return structuredClone(game) as T;
        }
        case 'get_statistics_overview': {
          const overview: StatisticsOverview = {
            totalPlaytimeSeconds: state.statistics.totalPlaytimeSeconds,
            totalSessions: 0,
            gamesRegistered: state.games.length,
            gamesStarted: state.statistics.gamesStarted,
            gamesCompleted: state.games.filter((g) => g.completionPercent === 100).length,
            completionRatePercent:
              state.games.length > 0
                ? Math.floor(
                    (state.games.filter((g) => g.completionPercent === 100).length * 100) /
                      state.games.length
                  )
                : 0,
            byConsole: state.consoles.map((c) => ({
              consoleSlug: c.slug,
              consoleName: c.name,
              gamesCount: state.games.filter((g) => g.consoleSlug === c.slug).length,
              sessionsCount: 0,
              totalPlaytimeSeconds: 0,
            })),
            topGames: [],
            monthlyPlaytime: [],
          };
          return overview as T;
        }
        case 'list_activity_history': {
          const filter = args?.eventTypeFilter as string | null | undefined;
          const items =
            filter && filter !== 'all'
              ? state.recentActivity.filter((e) => e.eventType === filter)
              : state.recentActivity;
          return structuredClone(items) as T;
        }
        case 'list_database_backups':
          return structuredClone(backups.map((b) => b.entry)) as T;
        case 'inspect_database_backup': {
          const backupPath = String(args?.backupPath ?? '');
          const match = backups.find((b) => b.entry.backupPath === backupPath);
          const report: BackupInspectionReport = {
            backupPath,
            sizeBytes: match?.entry.sizeBytes ?? 98304,
            integrityOk: true,
            schemaVersion: 2,
            profilesCount: 1,
            gamesCount: match?.snapshot.games.length ?? state.games.length,
            inspectedAt: '2026-11-25T22:10:00Z',
          };
          return report as T;
        }
        case 'restore_database_backup': {
          const backupPath = String(args?.backupPath ?? '');
          const match = backups.find((b) => b.entry.backupPath === backupPath);
          if (match) {
            const restored = structuredClone(match.snapshot);
            state.profile = restored.profile;
            state.games = restored.games;
            state.statistics = restored.statistics;
            state.settings = restored.settings;
          }
          const report: LiveRestoreReport = {
            sourceBackupPath: backupPath,
            restoredDbPath:
              'C:\\Users\\player\\AppData\\Local\\UniversalConsoleHub\\universal_console_hub.db',
            preRestoreSnapshotPath:
              'C:\\Users\\player\\AppData\\Local\\UniversalConsoleHub\\backups\\pre_restore\\pre_restore_test.db',
            integrityOk: true,
            schemaVersion: 2,
            restoredAt: '2026-11-25T22:11:00Z',
          };
          return report as T;
        }
        case 'get_console_details': {
          const slug = String(args?.slug ?? '');
          const found = state.consoles.find((c) => c.slug === slug);
          if (!found) throw new Error(`Console '${slug}' não encontrado`);
          const dto: ConsoleDetailsDto = {
            console: structuredClone(found),
            emulator: structuredClone(
              state.emulators.find((e) => e.consoleSlug === slug) ?? null
            ),
            firmwareRecords: structuredClone(
              state.firmwareRecords.filter((f) => f.consoleSlug === slug)
            ),
            rpcs3Inspection: slug === 'ps3' ? structuredClone(state.rpcs3Inspection) : null,
          };
          return dto as T;
        }
        case 'update_active_profile': {
          const req = args?.request as UpdateProfileRequest;
          const updated: PlayerProfile = {
            ...state.profile,
            username: req.username,
            handle: req.username,
            displayName: req.displayName,
            bio: req.bio,
            privacyLevel: req.privacyLevel,
            updatedAt: '2026-11-25T22:00:00Z',
          };
          state.profile = updated;
          return structuredClone(updated) as T;
        }
        case 'register_game': {
          const req = args?.request as RegisterGameRequest;
          const game: GameRecord = {
            id: `game-${state.games.length + 1}`,
            consoleId: `console-${req.consoleSlug}`,
            consoleSlug: req.consoleSlug,
            canonicalKey: `title:${req.title.toLowerCase().replace(/\s+/g, '-')}`,
            title: req.title,
            description: '',
            developer: null,
            publisher: null,
            releaseYear: null,
            genre: null,
            coverPath: null,
            metadataSource: req.metadataSource,
            installState: 'registered',
            associatedEmulatorId: 'emu-rpcs3',
            totalPlaytimeSeconds: 0,
            lastPlayedAt: null,
            completionPercent: 0,
            isFavorite: false,
            versionCount: 1,
          };
          state.games.push(game);
          state.statistics.gamesRegistered = state.games.length;
          return structuredClone(game) as T;
        }
        case 'toggle_game_favorite': {
          const gameId = String(args?.gameId ?? '');
          const g = state.games.find((item) => item.id === gameId);
          if (!g) throw new Error('Jogo não encontrado');
          g.isFavorite = !g.isFavorite;
          return g.isFavorite as T;
        }
        case 'configure_emulator_path': {
          const slug = String(args?.slug ?? '');
          const exePath = String(args?.exePath ?? '');
          const emu = state.emulators.find((e) => e.slug === slug);
          if (!emu) throw new Error('Emulador não encontrado');
          emu.executablePath = exePath;
          if (slug === 'rpcs3') {
            state.rpcs3Inspection = {
              configured: true,
              installation: {
                emulatorSlug: 'rpcs3',
                executablePath: exePath,
                rootDir: 'C:\\Emulators\\RPCS3',
                detectedVersion: null,
                isValid: true,
                issues: [],
              },
              readiness: {
                firmwarePackageValidated: state.firmwareRecords.length > 0,
                firmwareSha256: state.firmwareRecords[0]?.sha256 ?? null,
                systemFilesPresent: true,
                commandBuildable: true,
                xmbRuntimeConfirmed: false,
                generatedCommand: {
                  executable: exePath,
                  args: ['--no-gui', 'C:\\Emulators\\RPCS3\\dev_flash\\vsh\\module\\vsh.self'],
                  workingDir: 'C:\\Emulators\\RPCS3',
                },
                notes: [
                  'Estágio 4/4: Execução real do XMB NÃO confirmada na Fase 1 (reservada à Fase 4).',
                ],
              },
              diagnostic: 'RPCS3 configurado com comando preparado; boot runtime reservado à Fase 4.',
            };
          }
          return structuredClone(emu) as T;
        }
        case 'inspect_rpcs3':
          return structuredClone(state.rpcs3Inspection) as T;
        case 'inspect_emulator': {
          const slug = String(args?.slug ?? 'rpcs3');
          if (slug === 'rpcs3') {
            return structuredClone({
              emulatorSlug: 'rpcs3',
              consoleSlug: 'ps3',
              ...state.rpcs3Inspection,
            }) as T;
          }
          return structuredClone({
            emulatorSlug: slug,
            consoleSlug: slug === 'xenia-canary' ? 'xbox360' : 'unknown',
            configured: false,
            installation: null,
            readiness: null,
            diagnostic: `${slug} ainda não configurado.`,
          }) as T;
        }
        case 'register_firmware_file': {
          const consoleSlug = String(args?.consoleSlug ?? 'ps3');
          const emulatorSlug = String(args?.emulatorSlug ?? 'rpcs3');
          const filePath = String(args?.filePath ?? '');
          const rec: FirmwareRecordDto = {
            id: `fw-${state.firmwareRecords.length + 1}`,
            consoleSlug,
            emulatorSlug,
            fileRole: 'system_firmware_package',
            filePath,
            fileSizeBytes: 204800,
            sha256: 'a'.repeat(64),
            validationStatus: 'package_header_and_hash_validated',
            notes: 'Hash SHA-256 validado localmente (sem armazenar firmware).',
            validatedAt: '2026-11-25T22:00:00Z',
          };
          state.firmwareRecords.unshift(rec);
          if (state.rpcs3Inspection.readiness) {
            state.rpcs3Inspection.readiness.firmwarePackageValidated = true;
            state.rpcs3Inspection.readiness.firmwareSha256 = rec.sha256;
          }
          return structuredClone(rec) as T;
        }
        case 'update_app_setting': {
          const key = String(args?.key ?? '');
          const value = String(args?.value ?? '');
          state.settings[key] = value;
          return structuredClone(state.settings) as T;
        }
        case 'create_database_backup': {
          const idx = backups.length + 1;
          const fileName = `phase2_snapshot_${idx}.db`;
          const backupPath = `C:\\Users\\player\\AppData\\Local\\UniversalConsoleHub\\backups\\${fileName}`;
          const report: BackupReport = {
            backupPath,
            sizeBytes: 98304,
            integrityOk: true,
            createdAt: '2026-11-25T22:00:00Z',
          };
          backups.unshift({
            entry: {
              fileName,
              backupPath,
              sizeBytes: report.sizeBytes,
              modifiedAt: report.createdAt,
            },
            snapshot: structuredClone(state),
          });
          return report as T;
        }
        case 'get_console_profile': {
          const consoleSlug = String(args?.consoleSlug ?? 'ps3');
          const found = state.consoles.find((c) => c.slug === consoleSlug);
          if (!found) throw new Error(`Console '${consoleSlug}' não encontrado`);
          const isPs3 = consoleSlug === 'ps3';
          const rpcs3Ready = Boolean(isPs3 && state.rpcs3Inspection.configured);
          const consoleGames = state.games.filter((g) => g.consoleSlug === consoleSlug);
          const availableGames = consoleGames.filter((g) => g.installState !== 'missing_files');
          const overview: ConsoleProfileOverviewDto = {
            consoleSlug,
            consoleName: found.name,
            environmentMode:
              found.capabilities.supportedStates.includes('FULL_SYSTEM_BOOT') &&
              found.capabilities.supportedStates.includes('ORIGINAL_DASHBOARD')
                ? 'authentic_system_capable'
                : 'integrated_alternative_only',
            profile: {
              id: `cprof-${consoleSlug}`,
              consoleId: found.id,
              consoleSlug,
              emulatorId: isPs3 ? 'emu-rpcs3' : null,
              emulatorSlug: isPs3 ? 'rpcs3' : null,
              emulatorStatus: rpcs3Ready ? 'available' : 'unconfigured',
              detectedEmulatorVersion: rpcs3Ready ? 'RPCS3 v0.0.34-test' : null,
              detectedFirmwareVersion: rpcs3Ready ? '4.91' : null,
              emulatorRootDir: rpcs3Ready ? 'C:\\Emulators\\RPCS3' : null,
              nativeSaveCount: rpcs3Ready ? 2 : 0,
              nativeTrophyDirPresent: rpcs3Ready,
              trophySyncReadiness: isPs3 ? 'phase4_planned' : 'unavailable',
              nativeMetadataJson: '{}',
              syncStatus: rpcs3Ready ? 'synced' : 'never_synced',
              syncDiagnostics: '',
              lastSyncedAt: rpcs3Ready ? '2026-11-25T22:15:00Z' : null,
              updatedAt: '2026-11-25T22:15:00Z',
            },
            localUsers: rpcs3Ready
              ? [
                  {
                    id: 'clu-1',
                    consoleId: found.id,
                    consoleSlug: 'ps3',
                    nativeUserKey: '00000001',
                    displayName: 'ClemsonPS3',
                    sourcePath: 'C:\\Emulators\\RPCS3\\dev_hdd0\\home\\00000001',
                    availabilityStatus: 'available',
                    linkedProfileId: 'profile-default',
                    firstDetectedAt: '2026-11-25T22:00:00Z',
                    lastSeenAt: '2026-11-25T22:15:00Z',
                  },
                ]
              : [],
            emulatorStatus: rpcs3Ready
              ? { value: 'available', origin: 'native_platform', notes: null }
              : {
                  value: null,
                  origin: 'unavailable',
                  notes: 'Emulador ainda não configurado para este console.',
                },
            emulatorVersion: rpcs3Ready
              ? { value: 'RPCS3 v0.0.34-test', origin: 'native_platform', notes: null }
              : {
                  value: null,
                  origin: 'unavailable',
                  notes: 'Versão do emulador não detectada automaticamente.',
                },
            firmwareVersion: rpcs3Ready
              ? { value: '4.91', origin: 'native_platform', notes: null }
              : {
                  value: null,
                  origin: 'unavailable',
                  notes: 'Firmware não detectado no diretório do emulador.',
                },
            emulatorRootDir: rpcs3Ready
              ? { value: 'C:\\Emulators\\RPCS3', origin: 'native_platform', notes: null }
              : { value: null, origin: 'unavailable', notes: 'Diretório não configurado.' },
            nativeSaveCount: rpcs3Ready
              ? { value: 2, origin: 'native_platform', notes: null }
              : { value: null, origin: 'unavailable', notes: 'Sem saves nativos detectados.' },
            trophyReadiness: isPs3
              ? {
                  value: 'phase4_planned',
                  origin: 'native_platform',
                  notes:
                    'Diretório local de troféus detectado; leitura real de TROPCONF.SFM/TROPUSR.DAT planejada para a Fase 4.',
                }
              : {
                  value: null,
                  origin: 'unavailable',
                  notes: 'Esta plataforma não possui sistema nativo de troféus.',
                },
            hubStats: {
              totalPlaytimeSeconds: consoleGames.reduce((acc, g) => acc + g.totalPlaytimeSeconds, 0),
              totalSessions: 0,
              gamesTotal: consoleGames.length,
              gamesAvailable: availableGames.length,
              gamesMissingOnDisk: consoleGames.length - availableGames.length,
              mostPlayed: [],
              recentlyPlayed: [],
            },
            recentSessions: [],
          };
          return overview as T;
        }
        case 'sync_console_profile': {
          const consoleSlug = String(args?.consoleSlug ?? 'ps3');
          const isPs3 = consoleSlug === 'ps3';
          const rpcs3Ready = Boolean(isPs3 && state.rpcs3Inspection.configured);
          const consoleGames = state.games.filter((g) => g.consoleSlug === consoleSlug);
          const report: ConsoleSyncReport = {
            consoleSlug,
            trigger: (args?.trigger as ConsoleSyncReport['trigger']) ?? 'manual',
            syncStatus: 'synced',
            emulatorStatus: rpcs3Ready ? 'available' : 'unconfigured',
            localUsersDetected: rpcs3Ready ? 1 : 0,
            localUsersMarkedMissing: 0,
            gamesDiscovered: 0,
            versionsAvailable: consoleGames.length,
            versionsMarkedMissing: 0,
            coversImported: 0,
            diagnostics: [],
            syncedAt: '2026-11-25T22:20:00Z',
          };
          return report as T;
        }
        case 'get_active_session': {
          const snap: ActiveSessionSnapshot =
            (state as unknown as { __activeSession?: ActiveSessionSnapshot }).__activeSession ?? {
              phase: 'idle',
              sessionId: null,
              target: null,
              consoleSlug: null,
              gameId: null,
              gameTitle: null,
              emulatorSlug: null,
              pid: null,
              startedAt: null,
              lastHeartbeatAt: null,
              elapsedSeconds: 0,
            };
          return structuredClone(snap) as T;
        }
        case 'launch_console_system': {
          const consoleSlug = String(args?.consoleSlug ?? 'ps3');
          const snap: ActiveSessionSnapshot = {
            phase: 'running',
            sessionId: null,
            target: { kind: 'system_boot', consoleSlug },
            consoleSlug,
            gameId: null,
            gameTitle: 'Sistema Original do Console (XMB)',
            emulatorSlug: 'rpcs3',
            pid: 4242,
            startedAt: '2026-11-25T22:25:00Z',
            lastHeartbeatAt: '2026-11-25T22:25:00Z',
            elapsedSeconds: 1,
          };
          (state as unknown as { __activeSession?: ActiveSessionSnapshot }).__activeSession = snap;
          return structuredClone(snap) as T;
        }
        case 'launch_game': {
          const gameId = String(args?.gameId ?? '');
          const g = state.games.find((item) => item.id === gameId);
          const snap: ActiveSessionSnapshot = {
            phase: 'running',
            sessionId: `sess-${Date.now()}`,
            target: {
              kind: 'direct_game_boot',
              consoleSlug: g?.consoleSlug ?? 'ps3',
              gameId,
              gameVersionId: (args?.gameVersionId as string | null) ?? null,
            },
            consoleSlug: g?.consoleSlug ?? 'ps3',
            gameId,
            gameTitle: g?.title ?? 'Jogo PS3',
            emulatorSlug: 'rpcs3',
            pid: 4343,
            startedAt: '2026-11-25T22:26:00Z',
            lastHeartbeatAt: '2026-11-25T22:26:00Z',
            elapsedSeconds: 1,
          };
          (state as unknown as { __activeSession?: ActiveSessionSnapshot }).__activeSession = snap;
          return structuredClone(snap) as T;
        }
        case 'stop_active_session': {
          (state as unknown as { __activeSession?: ActiveSessionSnapshot }).__activeSession = {
            phase: 'idle',
            sessionId: null,
            target: null,
            consoleSlug: null,
            gameId: null,
            gameTitle: null,
            emulatorSlug: null,
            pid: null,
            startedAt: null,
            lastHeartbeatAt: null,
            elapsedSeconds: 0,
          };
          return true as T;
        }
        case 'record_runtime_verification': {
          const req = args?.request as RecordRuntimeVerificationRequest;
          const rec: RuntimeVerificationRecord = {
            id: `rv-${Date.now()}`,
            consoleId: `console-${req.consoleSlug}`,
            consoleSlug: req.consoleSlug,
            emulatorId: `emu-${req.emulatorSlug}`,
            emulatorSlug: req.emulatorSlug,
            gameId: req.gameId,
            scopeKey: req.gameId ?? 'console',
            featureKey: req.featureKey,
            emulatorVersion: req.emulatorVersion,
            status: req.status,
            evidenceNotes: req.evidenceNotes,
            verifiedAt: '2026-11-25T22:30:00Z',
          };
          if (req.featureKey === 'original_dashboard' && state.rpcs3Inspection.readiness) {
            state.rpcs3Inspection.readiness.xmbRuntimeConfirmed =
              req.status === 'runtime_confirmed';
          }
          return rec as T;
        }
        case 'get_trophy_center_overview': {
          const overview: TrophyCenterOverviewDto = {
            providers: structuredClone(state.achievementProviders),
            sets: [],
            trophies: [],
            recentUnlocks: [],
            totals: {
              totalSets: 0,
              completedSets: 0,
              totalTrophies: 0,
              unlockedTrophies: 0,
              bronzeTotal: 0,
              bronzeUnlocked: 0,
              silverTotal: 0,
              silverUnlocked: 0,
              goldTotal: 0,
              goldUnlocked: 0,
              platinumTotal: 0,
              platinumUnlocked: 0,
              completionPercent: 0,
            },
          };
          return overview as T;
        }
        case 'sync_console_trophies': {
          const consoleSlug = String(args?.consoleSlug ?? 'ps3');
          const report: TrophySyncReport = {
            consoleSlug,
            setsSynced: 0,
            trophiesSynced: 0,
            unlocksRecorded: 0,
            newlyUnlocked: [],
            iconsCached: 0,
            diagnostics: [],
            syncedAt: '2026-11-25T23:00:00Z',
          };
          return report as T;
        }
        case 'list_game_trophies': {
          const rows: DetailedTrophyRow[] = [];
          return rows as T;
        }
        case 'list_installed_themes': {
          const store =
            (state as unknown as { __installedThemes?: InstalledThemePackage[] })
              .__installedThemes ?? [];
          return structuredClone(store) as T;
        }
        case 'import_theme_package': {
          const sourcePath = String(args?.sourcePath ?? 'C:\\Themes\\custom.json');
          const id = `custom-${Date.now()}`;
          const pkg: InstalledThemePackage = {
            manifest: {
              id,
              name: 'Custom Imported Theme',
              author: 'Local Package',
              version: '1.0.0',
              description: `Tema importado de ${sourcePath}`,
              hubVersionRange: '>=0.1.0',
              previewImage: null,
              backgroundImage: null,
              fonts: {
                display: "'Segoe UI Variable Display', sans-serif",
                body: "'Segoe UI', sans-serif",
                mono: "'Cascadia Code', monospace",
              },
              assets: {},
              palette: {
                canvas: '#0d1117',
                rail: '#121821',
                surface: '#161f2c',
                surfaceRaised: '#1e2a3a',
                input: '#0e141c',
                borderSubtle: '#263447',
                borderStrong: '#384c66',
                textPrimary: '#f2f6fb',
                textSecondary: '#a3b3c6',
                textMuted: '#6f8196',
                accentPrimary: '#06b6d4',
                accentHover: '#22d3ee',
                accentMuted: 'rgba(6, 182, 212, 0.16)',
                accentSecondary: '#f59e0b',
                focusRing: '#06b6d4',
              },
              layout: {
                shell: 'sidebar',
                libraryDefaultView: 'grid',
                cardAspect: 'poster',
                density: 'comfortable',
              },
              components: {
                focusStyle: 'ring',
                surfaceStyle: 'matte',
                backdropBlur: true,
                showHeroArt: true,
                showClock: true,
                radiusSm: 6,
                radiusMd: 10,
                radiusLg: 16,
              },
              motion: {
                pageTransition: 'fade',
                durationMs: 160,
                respectReducedMotion: true,
              },
              customizableSettings: [
                {
                  key: 'accentPrimary',
                  label: 'Cor de destaque',
                  kind: 'color',
                  defaultValue: '#06b6d4',
                },
              ],
            },
            installedDir: `C:\\Users\\player\\AppData\\Local\\UniversalConsoleHub\\themes\\${id}`,
            previewImagePath: null,
            backgroundImagePath: null,
            assetPaths: {},
            installedAt: '2026-11-26T00:00:00Z',
          };
          const holder = state as unknown as { __installedThemes?: InstalledThemePackage[] };
          holder.__installedThemes = [...(holder.__installedThemes ?? []), pkg];
          return structuredClone(pkg) as T;
        }
        case 'remove_installed_theme': {
          const themeId = String(args?.themeId ?? '');
          const holder = state as unknown as { __installedThemes?: InstalledThemePackage[] };
          const prev = holder.__installedThemes ?? [];
          holder.__installedThemes = prev.filter((item) => item.manifest.id !== themeId);
          return (holder.__installedThemes.length < prev.length) as T;
        }
        case 'list_connected_gamepads': {
          return [] as T;
        }
        case 'get_xbox_live_overview':
        case 'sync_xbox_live_from_xenia':
        case 'create_xbox_live_profile':
        case 'update_xbox_live_profile':
        case 'set_xbox_live_profile_gamerpic':
        case 'set_active_xbox_live_profile':
        case 'set_primary_xbox_live_profile':
        case 'delete_xbox_live_profile':
        case 'set_xbox_live_subscription_state':
        case 'set_xbox_live_presence_state':
        case 'record_manual_xbox_achievement':
        case 'add_xbox_live_friend':
        case 'remove_xbox_live_friend':
        case 'create_xbox_live_group':
        case 'delete_xbox_live_group':
        case 'set_xbox_live_group_membership':
        case 'send_xbox_live_message':
        case 'mark_xbox_live_message_read':
        case 'delete_xbox_live_message':
        case 'create_xbox_live_session':
        case 'join_xbox_live_session':
        case 'update_xbox_live_session_status':
        case 'backup_xbox_live_profile':
        case 'export_xbox_live_profile_json':
        case 'import_xbox_live_profile_json':
        case 'get_xbox_connected_ecosystem':
        case 'probe_xbox_network_status':
        case 'issue_xbox_auth_token':
        case 'revoke_xbox_auth_token':
        case 'save_xbox_avatar_profile':
        case 'launch_xbox360_avatar_editor':
        case 'update_xbox_profile_privacy':
        case 'toggle_xbox_favorite_title':
        case 'send_xbox_friend_request':
        case 'respond_xbox_friend_request':
        case 'compare_xbox_achievements':
        case 'register_marketplace_item':
        case 'acquire_marketplace_item':
        case 'start_marketplace_download':
        case 'pause_marketplace_download':
        case 'resume_marketplace_download':
        case 'cancel_marketplace_download':
        case 'install_marketplace_download': {
          const holder = state as unknown as {
            __uxl?: {
              profiles: XboxLiveProfile[];
              titles: XboxLiveTitleRecord[];
              achievements: XboxLiveAchievementRecord[];
              friends: XboxLiveFriendRecord[];
              groups: XboxLiveGroupRecord[];
              messages: XboxLiveMessageRecord[];
              sessions: XboxLiveSessionRecord[];
              authSessions: XboxAuthSessionRecord[];
              avatars: Record<string, XboxAvatarProfileRecord>;
              privacy: Record<string, XboxProfilePrivacyRecord>;
              favorites: XboxProfileFavoriteTitle[];
              friendRequests: XboxFriendRequestRecord[];
              marketplaceItems: MarketplaceItemRecord[];
              downloads: XboxDownloadRecord[];
              networkLogs: XboxNetworkLogEntry[];
              seq: number;
            };
          };
          if (!holder.__uxl) {
            holder.__uxl = {
              profiles: [
                {
                  id: 'uxl-prof-1',
                  xuid: 'E030000077AD8650',
                  gamertag: 'SpartanPrime',
                  motto: 'Finish the Fight',
                  bio: 'Perfil local sincronizado com Xenia Guide LLE.',
                  gamerZone: 'pro',
                  gamerpicPath: null,
                  avatarStyleJson: '{}',
                  avatarAssetPackDetected: true,
                  gamerscore: 20,
                  nativeGamerscore: 20,
                  hubManualGamerscore: 0,
                  reputationStars: 5,
                  subscriptionState: 'virtual_gold_active',
                  presenceState: 'online',
                  presenceActivityText: '',
                  isPrimary: true,
                  isActive: true,
                  nativeSyncStatus: 'synced_xenia',
                  nativeProfilePath: 'C:\\Xenia\\hdd\\Partition1\\Content\\E030000077AD8650',
                  linkedHubProfileId: 'profile-default',
                  settingsJson: '{}',
                  saveCount: 2,
                  titlesPlayedCount: 1,
                  achievementsUnlockedCount: 1,
                  createdAt: '2026-11-27T10:00:00Z',
                  updatedAt: '2026-11-27T10:00:00Z',
                },
              ],
              titles: [
                {
                  id: 'uxl-title-1',
                  profileId: 'uxl-prof-1',
                  titleIdHex: '584111F7',
                  gameId: null,
                  titleName: 'Minecraft',
                  iconPath: null,
                  achievementsUnlocked: 1,
                  achievementsTotal: 2,
                  gamerscoreEarned: 20,
                  gamerscorePossible: 40,
                  playtimeSeconds: 0,
                  lastPlayedAt: '2026-11-27T10:00:00Z',
                  sourceOrigin: 'emulator',
                  updatedAt: '2026-11-27T10:00:00Z',
                },
              ],
              achievements: [
                {
                  id: 'uxl-ach-1',
                  profileId: 'uxl-prof-1',
                  titleIdHex: '584111F7',
                  titleName: 'Minecraft',
                  achievementId: 1,
                  name: 'Taking Inventory',
                  description: 'Open your inventory.',
                  lockedDescription: 'Open your inventory.',
                  gamerscore: 20,
                  isSecret: false,
                  isUnlocked: true,
                  unlockedAt: '2026-11-27T10:00:00Z',
                  iconPath: null,
                  origin: 'emulator',
                  rarityLabel: 'Incomum (≤30G)',
                  updatedAt: '2026-11-27T10:00:00Z',
                },
                {
                  id: 'uxl-ach-2',
                  profileId: 'uxl-prof-1',
                  titleIdHex: '584111F7',
                  titleName: 'Minecraft',
                  achievementId: 2,
                  name: 'Getting Wood',
                  description: 'Attack a tree until a block of wood pops out.',
                  lockedDescription: 'Attack a tree until a block of wood pops out.',
                  gamerscore: 20,
                  isSecret: false,
                  isUnlocked: false,
                  unlockedAt: null,
                  iconPath: null,
                  origin: 'emulator',
                  rarityLabel: 'Incomum (≤30G)',
                  updatedAt: '2026-11-27T10:00:00Z',
                },
              ],
              friends: [],
              groups: [],
              messages: [],
              sessions: [],
              authSessions: [],
              avatars: {
                'uxl-prof-1': {
                  profileId: 'uxl-prof-1',
                  bodyType: 'standard',
                  skinTone: '#D8A47F',
                  hairStyle: 'short_crop',
                  hairColor: '#2B211A',
                  eyeStyle: 'classic',
                  eyeColor: '#2F6F4E',
                  facialHair: 'none',
                  outfitStyle: 'hoodie',
                  outfitColor: '#107C10',
                  bottomStyle: 'jeans',
                  bottomColor: '#26323D',
                  accessory: 'none',
                  accessoryColor: '#52B043',
                  expression: 'smile',
                  backdropTheme: 'nxe_green',
                  unlockedItems: [],
                  nativeAvatarPackDetected: true,
                  nativeAvatarEditorPath: 'C:\\Xenia\\systems\\17559\\AvatarEditor.xex',
                  updatedAt: '2026-11-27T10:00:00Z',
                },
              },
              privacy: {},
              favorites: [],
              friendRequests: [],
              marketplaceItems: [
                {
                  id: 'mkt-avatar-visor-nxe',
                  slug: 'avatar-visor-nxe',
                  title: 'Traje Visor NXE + Headset',
                  subtitle: 'Desbloqueia Traje Visor e Headset no Editor de Avatar',
                  description: 'Pacote autoral do Universal Console Hub.',
                  publisher: 'Universal Console Hub',
                  contentType: 'avatar_item',
                  category: 'Avatares',
                  titleIdHex: null,
                  version: '1.0.0',
                  priceLabel: 'Gratuito (Ecossistema Local)',
                  isFree: true,
                  fileSizeBytes: 312,
                  sha256Expected: 'abc123def456',
                  downloadUrl: 'hub://catalog/avatar-visor-nxe',
                  coverPath: null,
                  screenshots: [],
                  xeniaCompatibilityNote: 'Aplicado ao Avatar do Hub.',
                  installTargetKind: 'hub_avatar_item',
                  sourceOrigin: 'hub_catalog',
                  payloadMetadataJson: '{"unlockItems":["visor_suit","headset"]}',
                  ownedByActiveProfile: false,
                  installedVersion: null,
                  createdAt: '2026-11-27T10:00:00Z',
                  updatedAt: '2026-11-27T10:00:00Z',
                },
                {
                  id: 'mkt-theme-metro-17559',
                  slug: 'theme-metro-17559',
                  title: 'Tema Metro 17559 (Hub)',
                  subtitle: 'Tema instalável para o Universal Console Hub',
                  description: 'Instala tema Metro 17559 via ThemePackageService.',
                  publisher: 'Universal Console Hub',
                  contentType: 'theme',
                  category: 'Temas',
                  titleIdHex: null,
                  version: '1.0.0',
                  priceLabel: 'Gratuito (Ecossistema Local)',
                  isFree: true,
                  fileSizeBytes: 980,
                  sha256Expected: 'def789abc012',
                  downloadUrl: 'hub://catalog/theme-metro-17559',
                  coverPath: null,
                  screenshots: [],
                  xeniaCompatibilityNote: 'Tema instalável no aplicativo.',
                  installTargetKind: 'hub_theme_package',
                  sourceOrigin: 'hub_catalog',
                  payloadMetadataJson: '{"themeId":"xbox360-metro-17559"}',
                  ownedByActiveProfile: false,
                  installedVersion: null,
                  createdAt: '2026-11-27T10:00:00Z',
                  updatedAt: '2026-11-27T10:00:00Z',
                },
                {
                  id: 'mkt-title-update-local-channel',
                  slug: 'title-update-local-channel',
                  title: 'Canal Local de Title Updates (TU)',
                  subtitle: 'Instalação segura com backup .bak',
                  description: 'Instala TUs legais do usuário em 000B0000 com .bak.',
                  publisher: 'Universal Console Hub',
                  contentType: 'title_update',
                  category: 'Atualizações',
                  titleIdHex: '584111F7',
                  version: '1.0.0',
                  priceLabel: 'Gratuito (Ecossistema Local)',
                  isFree: true,
                  fileSizeBytes: 256,
                  sha256Expected: '11223344',
                  downloadUrl: 'hub://catalog/title-update-local-channel',
                  coverPath: null,
                  screenshots: [],
                  xeniaCompatibilityNote: 'Compatível com 000B0000 no Xenia.',
                  installTargetKind: 'metadata_only',
                  sourceOrigin: 'hub_catalog',
                  payloadMetadataJson: '{}',
                  ownedByActiveProfile: false,
                  installedVersion: null,
                  createdAt: '2026-11-27T10:00:00Z',
                  updatedAt: '2026-11-27T10:00:00Z',
                },
              ],
              downloads: [],
              networkLogs: [
                {
                  id: 'log-init-1',
                  timestamp: '2026-11-27T10:00:00Z',
                  layer: 'hub_local_api',
                  method: 'GET',
                  endpoint: '/health',
                  statusCode: 200,
                  latencyMs: 2,
                  outcome: 'ok',
                  detail: 'HTTP 200 em 127.0.0.1:36090',
                },
              ],
              seq: 10,
            };
          }
          const uxl = holder.__uxl;
          const now = '2026-11-27T12:00:00Z';

          const recomputeGs = (pid: string) => {
            const prof = uxl.profiles.find((p) => p.id === pid);
            if (!prof) return;
            const unlocked = uxl.achievements.filter((a) => a.profileId === pid && a.isUnlocked);
            prof.nativeGamerscore = unlocked
              .filter((a) => a.origin === 'emulator')
              .reduce((s, a) => s + a.gamerscore, 0);
            prof.hubManualGamerscore = unlocked
              .filter((a) => a.origin === 'local')
              .reduce((s, a) => s + a.gamerscore, 0);
            prof.gamerscore = prof.nativeGamerscore + prof.hubManualGamerscore;
            prof.achievementsUnlockedCount = unlocked.length;
            prof.titlesPlayedCount = uxl.titles.filter((t) => t.profileId === pid).length;
          };

          if (command === 'get_xbox_live_overview') {
            const selId = (args?.selectedProfileId as string | null) ?? null;
            const active =
              (selId ? uxl.profiles.find((p) => p.id === selId) : null) ??
              uxl.profiles.find((p) => p.isActive) ??
              uxl.profiles[0] ??
              null;
            const pid = active?.id ?? '';
            const dto: XboxLiveOverviewDto = {
              profiles: structuredClone(uxl.profiles),
              activeProfile: structuredClone(active),
              titles: structuredClone(uxl.titles.filter((t) => t.profileId === pid)),
              achievements: structuredClone(uxl.achievements.filter((a) => a.profileId === pid)),
              friends: structuredClone(uxl.friends.filter((f) => f.ownerProfileId === pid)),
              groups: structuredClone(uxl.groups.filter((g) => g.ownerProfileId === pid)),
              messages: structuredClone(
                uxl.messages.filter((m) => m.recipientProfileId === pid || m.senderProfileId === pid)
              ),
              sessions: structuredClone(uxl.sessions),
              netplayCapabilities: {
                xeniaConfigured: true,
                buildVariant: 'Xenia Guide LLE',
                configPath: 'C:\\Xenia\\xenia-canary.config.toml',
                supportsNetplayApi: false,
                apiAddress: null,
                upnpEnabled: null,
                supportsSystemLinkLan: false,
                supportsNativeGuideLle: true,
                supportsUchLiveBridge: true,
                avatarAssetPackDetected: true,
                avatarAssetPackPath: 'C:\\Xenia\\systems\\17559\\_packages\\FFFE07DF00000002',
                configuredSlot0Xuid: active?.xuid ?? null,
                notes: [
                  'Xenia Guide LLE detectado: Dashboard Metro/NXE e Xbox Guide (hud.xex) executam nativamente.',
                  'Fork Netplay (`api_address`) ausente: sessões de Grupo Local funcionam no Hub.',
                ],
              },
              capabilityMatrix: [
                {
                  key: 'profiles_xuid',
                  label: 'Perfis Múltiplos, XUID Compatível e Seleção Automática',
                  classification: 'implemented_tested',
                  status: 'Operacional',
                  detail: 'Persistência SQLite v5 e backup .bak.',
                },
                {
                  key: 'gpd_achievements',
                  label: 'Leitura Nativa de Conquistas & Gamerscore (XDBF / .gpd)',
                  classification: 'implemented_tested',
                  status: 'Operacional',
                  detail: 'Leitor somente leitura de arquivos .gpd.',
                },
                {
                  key: 'virtual_gold_social',
                  label: 'Gold Virtual, Amigos, Grupos, Mensagens e Presença Real',
                  classification: 'simulated_local',
                  status: 'Ecossistema Local Independente',
                  detail: 'Não representa Xbox Live Gold oficial da Microsoft.',
                },
              ],
              liveSessionActive: false,
              liveSessionLabel: null,
            };
            return dto as T;
          }
          if (command === 'sync_xbox_live_from_xenia') {
            const report: XboxLiveSyncReport = {
              profilesDiscovered: uxl.profiles.length,
              profilesSynced: uxl.profiles.length,
              titlesSynced: uxl.titles.length,
              nativeAchievementsSynced: uxl.achievements.filter((a) => a.origin === 'emulator')
                .length,
              nativeUnlocksDetected: 0,
              gamerpicsCached: 0,
              avatarAssetPackDetected: true,
              diagnostics: [],
              syncedAt: now,
            };
            return report as T;
          }
          if (command === 'create_xbox_live_profile') {
            const req = args?.request as CreateXboxProfileRequest;
            uxl.seq += 1;
            const id = `uxl-prof-${uxl.seq}`;
            const xuid = `E0300000${String(uxl.seq).padStart(8, '0')}`;
            if (req.setActive) {
              uxl.profiles.forEach((p) => {
                p.isActive = false;
              });
            }
            const created: XboxLiveProfile = {
              id,
              xuid,
              gamertag: req.gamertag.trim(),
              motto: req.motto ?? '',
              bio: req.bio ?? '',
              gamerZone: req.gamerZone ?? 'recreation',
              gamerpicPath: null,
              avatarStyleJson: '{}',
              avatarAssetPackDetected: true,
              gamerscore: 0,
              nativeGamerscore: 0,
              hubManualGamerscore: 0,
              reputationStars: 5,
              subscriptionState: req.subscriptionState ?? 'local_account',
              presenceState: req.subscriptionState === 'offline' ? 'offline' : 'online',
              presenceActivityText: '',
              isPrimary: Boolean(req.setPrimary || uxl.profiles.length === 0),
              isActive: Boolean(req.setActive || uxl.profiles.length === 0),
              nativeSyncStatus: req.provisionInXenia ? 'pending_xenia_provision' : 'hub_only',
              nativeProfilePath: null,
              linkedHubProfileId: 'profile-default',
              settingsJson: '{}',
              saveCount: 0,
              titlesPlayedCount: 0,
              achievementsUnlockedCount: 0,
              createdAt: now,
              updatedAt: now,
            };
            uxl.profiles.push(created);
            return structuredClone(created) as T;
          }
          if (command === 'update_xbox_live_profile') {
            const req = args?.request as UpdateXboxProfileRequest;
            const prof = uxl.profiles.find((p) => p.id === req.profileId);
            if (!prof) throw new Error('Perfil não encontrado');
            prof.gamertag = req.gamertag.trim();
            prof.motto = req.motto;
            prof.bio = req.bio;
            prof.gamerZone = req.gamerZone;
            return structuredClone(prof) as T;
          }
          if (command === 'set_xbox_live_profile_gamerpic') {
            const prof = uxl.profiles.find((p) => p.id === args?.profileId);
            if (!prof) throw new Error('Perfil não encontrado');
            prof.gamerpicPath = String(args?.imagePath ?? '');
            return structuredClone(prof) as T;
          }
          if (command === 'set_active_xbox_live_profile') {
            const pid = String(args?.profileId ?? '');
            uxl.profiles.forEach((p) => {
              p.isActive = p.id === pid;
            });
            const prof = uxl.profiles.find((p) => p.id === pid);
            if (!prof) throw new Error('Perfil não encontrado');
            return structuredClone(prof) as T;
          }
          if (command === 'set_primary_xbox_live_profile') {
            const pid = String(args?.profileId ?? '');
            uxl.profiles.forEach((p) => {
              p.isPrimary = p.id === pid;
            });
            const prof = uxl.profiles.find((p) => p.id === pid);
            if (!prof) throw new Error('Perfil não encontrado');
            return structuredClone(prof) as T;
          }
          if (command === 'delete_xbox_live_profile') {
            const pid = String(args?.profileId ?? '');
            uxl.profiles = uxl.profiles.filter((p) => p.id !== pid);
            if (uxl.profiles.length > 0 && !uxl.profiles.some((p) => p.isActive)) {
              const first = uxl.profiles[0];
              if (first) first.isActive = true;
            }
            return undefined as T;
          }
          if (command === 'set_xbox_live_subscription_state') {
            const prof = uxl.profiles.find((p) => p.id === args?.profileId);
            if (!prof) throw new Error('Perfil não encontrado');
            const st = args?.state as XboxSubscriptionState;
            prof.subscriptionState = st;
            if (st === 'offline') prof.presenceState = 'offline';
            else if (prof.presenceState === 'offline') prof.presenceState = 'online';
            return structuredClone(prof) as T;
          }
          if (command === 'set_xbox_live_presence_state') {
            const prof = uxl.profiles.find((p) => p.id === args?.profileId);
            if (!prof) throw new Error('Perfil não encontrado');
            prof.presenceState = args?.state as XboxPresenceState;
            prof.presenceActivityText = String(args?.activityText ?? '');
            return structuredClone(prof) as T;
          }
          if (command === 'record_manual_xbox_achievement') {
            const req = args?.request as RecordManualXboxAchievementRequest;
            uxl.seq += 1;
            const rec: XboxLiveAchievementRecord = {
              id: `uxl-ach-${uxl.seq}`,
              profileId: req.profileId,
              titleIdHex: req.titleIdHex.toUpperCase(),
              titleName: req.titleName,
              achievementId: 9000 + uxl.seq,
              name: req.name,
              description: req.description,
              lockedDescription: req.description,
              gamerscore: req.gamerscore,
              isSecret: Boolean(req.isSecret),
              isUnlocked: true,
              unlockedAt: now,
              iconPath: null,
              origin: 'local',
              rarityLabel: 'Registro Manual do Hub',
              updatedAt: now,
            };
            uxl.achievements.push(rec);
            recomputeGs(req.profileId);
            return structuredClone(rec) as T;
          }
          if (command === 'add_xbox_live_friend') {
            const req = args?.request as AddXboxFriendRequest;
            uxl.seq += 1;
            const fr: XboxLiveFriendRecord = {
              id: `uxl-fr-${uxl.seq}`,
              ownerProfileId: req.ownerProfileId,
              friendProfileId: null,
              friendXuid: req.friendXuid ?? `E0300001${String(uxl.seq).padStart(8, '0')}`,
              friendGamertag: req.friendGamertag.trim(),
              gamerpicPath: null,
              gamerscore: req.gamerscore ?? 0,
              presenceState: req.presenceState ?? 'online',
              currentActivity: req.currentActivity ?? '',
              recentGames: [],
              isFavorite: false,
              notes: req.notes ?? '',
              addedAt: now,
            };
            uxl.friends.push(fr);
            return structuredClone(fr) as T;
          }
          if (command === 'remove_xbox_live_friend') {
            uxl.friends = uxl.friends.filter((f) => f.id !== args?.friendId);
            return undefined as T;
          }
          if (command === 'create_xbox_live_group') {
            uxl.seq += 1;
            const grp: XboxLiveGroupRecord = {
              id: `uxl-grp-${uxl.seq}`,
              ownerProfileId: String(args?.ownerProfileId ?? ''),
              name: String(args?.name ?? ''),
              description: String(args?.description ?? ''),
              memberFriendIds: [],
              createdAt: now,
              updatedAt: now,
            };
            uxl.groups.push(grp);
            return structuredClone(grp) as T;
          }
          if (command === 'delete_xbox_live_group') {
            uxl.groups = uxl.groups.filter((g) => g.id !== args?.groupId);
            return undefined as T;
          }
          if (command === 'set_xbox_live_group_membership') {
            const grp = uxl.groups.find((g) => g.id === args?.groupId);
            const fid = String(args?.friendId ?? '');
            if (grp) {
              if (args?.isMember) {
                if (!grp.memberFriendIds.includes(fid)) grp.memberFriendIds.push(fid);
              } else {
                grp.memberFriendIds = grp.memberFriendIds.filter((id) => id !== fid);
              }
            }
            return undefined as T;
          }
          if (command === 'send_xbox_live_message') {
            const req = args?.request as SendXboxMessageRequest;
            const sender = uxl.profiles.find((p) => p.id === req.senderProfileId);
            const recipient = uxl.profiles.find((p) => p.id === req.recipientProfileId);
            if (!sender || sender.subscriptionState !== 'virtual_gold_active') {
              throw new Error('Ative o Gold Virtual neste perfil para enviar mensagens locais.');
            }
            uxl.seq += 1;
            const msg: XboxLiveMessageRecord = {
              id: `uxl-msg-${uxl.seq}`,
              senderProfileId: sender.id,
              senderGamertag: sender.gamertag,
              recipientProfileId: recipient?.id ?? sender.id,
              recipientGamertag: recipient?.gamertag ?? sender.gamertag,
              subject: req.subject,
              body: req.body,
              messageType: req.messageType ?? 'text',
              isRead: false,
              sentAt: now,
            };
            uxl.messages.unshift(msg);
            return structuredClone(msg) as T;
          }
          if (command === 'mark_xbox_live_message_read') {
            const m = uxl.messages.find((item) => item.id === args?.messageId);
            if (m) m.isRead = true;
            return undefined as T;
          }
          if (command === 'delete_xbox_live_message') {
            uxl.messages = uxl.messages.filter((item) => item.id !== args?.messageId);
            return undefined as T;
          }
          if (command === 'create_xbox_live_session') {
            const req = args?.request as CreateXboxSessionRequest;
            const host = uxl.profiles.find((p) => p.id === req.hostProfileId);
            if (!host || host.subscriptionState !== 'virtual_gold_active') {
              throw new Error('Ative o Gold Virtual neste perfil para criar sessões locais.');
            }
            uxl.seq += 1;
            const sess: XboxLiveSessionRecord = {
              id: `uxl-sess-${uxl.seq}`,
              hostProfileId: host.id,
              hostGamertag: host.gamertag,
              titleIdHex: req.titleIdHex ?? null,
              gameTitle: req.gameTitle,
              sessionMode: req.sessionMode,
              status: 'open',
              maxPlayers: req.maxPlayers ?? 4,
              joinCode: `UXL-T${uxl.seq}`,
              endpointHint: req.endpointHint ?? '',
              participants: [host.gamertag],
              notes: req.notes ?? '',
              createdAt: now,
              updatedAt: now,
            };
            uxl.sessions.unshift(sess);
            return structuredClone(sess) as T;
          }
          if (command === 'join_xbox_live_session') {
            const sess = uxl.sessions.find((s) => s.id === args?.sessionId);
            const prof = uxl.profiles.find((p) => p.id === args?.profileId);
            if (sess && prof && !sess.participants.includes(prof.gamertag)) {
              sess.participants.push(prof.gamertag);
            }
            return structuredClone(sess) as T;
          }
          if (command === 'update_xbox_live_session_status') {
            const sess = uxl.sessions.find((s) => s.id === args?.sessionId);
            if (sess) sess.status = args?.status as XboxSessionStatus;
            return structuredClone(sess) as T;
          }
          if (command === 'backup_xbox_live_profile') {
            const prof = uxl.profiles.find((p) => p.id === args?.profileId) ?? uxl.profiles[0];
            const rep: XboxLiveProfileBackupReport = {
              profileId: prof?.id ?? 'uxl-prof-1',
              xuid: prof?.xuid ?? 'E030000077AD8650',
              gamertag: prof?.gamertag ?? 'SpartanPrime',
              backupDir: 'C:\\Backups\\xbox360_profiles\\E030000077AD8650',
              nativeFilesCopied: 2,
              jsonExportPath: 'C:\\Backups\\xbox360_profiles\\profile_export.json',
              createdAt: now,
            };
            return rep as T;
          }
          if (command === 'export_xbox_live_profile_json') {
            const prof = uxl.profiles.find((p) => p.id === args?.profileId) ?? uxl.profiles[0];
            return JSON.stringify(
              {
                schemaVersion: 1,
                gamertag: prof?.gamertag ?? 'SpartanPrime',
                xuid: prof?.xuid ?? 'E030000077AD8650',
              },
              null,
              2
            ) as T;
          }
          if (command === 'import_xbox_live_profile_json') {
            const parsed = JSON.parse(String(args?.rawJson ?? '{}')) as { gamertag?: string };
            uxl.seq += 1;
            const imported: XboxLiveProfile = {
              id: `uxl-prof-${uxl.seq}`,
              xuid: `E0300009${String(uxl.seq).padStart(8, '0')}`,
              gamertag: parsed.gamertag ? `${parsed.gamertag.slice(0, 12)}Imp` : `Imported${uxl.seq}`,
              motto: '',
              bio: 'Importado via JSON.',
              gamerZone: 'recreation',
              gamerpicPath: null,
              avatarStyleJson: '{}',
              avatarAssetPackDetected: false,
              gamerscore: 0,
              nativeGamerscore: 0,
              hubManualGamerscore: 0,
              reputationStars: 5,
              subscriptionState: 'local_account',
              presenceState: 'online',
              presenceActivityText: '',
              isPrimary: false,
              isActive: false,
              nativeSyncStatus: 'hub_only',
              nativeProfilePath: null,
              linkedHubProfileId: 'profile-default',
              settingsJson: '{}',
              saveCount: 0,
              titlesPlayedCount: 0,
              achievementsUnlockedCount: 0,
              createdAt: now,
              updatedAt: now,
            };
            uxl.profiles.push(imported);
            return structuredClone(imported) as T;
          }

          const buildMockNetwork = (): XboxNetworkStatusDto => ({
            checkedAt: now,
            localApiBaseUrl: 'http://127.0.0.1:36090',
            localApiRunning: true,
            hostInternet: {
              layer: 'host_internet',
              title: '1. Internet no Computador',
              connected: true,
              statusLabel: 'Conectado',
              endpoint: '1.1.1.1:53',
              latencyMs: 12,
              detail: 'Conexão TCP neutra verificada (zero servidores Microsoft).',
            },
            xeniaProcess: {
              layer: 'xenia_process',
              title: '2. Conectividade do Processo Xenia',
              connected: false,
              statusLabel: 'Limitado ao build Guide LLE',
              endpoint: null,
              latencyMs: null,
              detail: 'Xenia Guide LLE executa Dashboard e Guide nativos; XOnline requer fork Netplay.',
            },
            hubLocalApi: {
              layer: 'hub_local_api',
              title: '3. Serviços Próprios do Hub (API Local)',
              connected: true,
              statusLabel: 'Online (127.0.0.1)',
              endpoint: 'http://127.0.0.1:36090/health',
              latencyMs: 1,
              detail: 'API HTTP/1.1 própria respondendo em 127.0.0.1:36090.',
            },
            peerLan: {
              layer: 'peer_lan',
              title: '4. Conectividade Entre Consoles / Usuários',
              connected: false,
              statusLabel: `Apenas Grupo Local no Hub (${uxl.sessions.length} salas)`,
              endpoint: 'http://127.0.0.1:36090/sessions',
              latencyMs: null,
              detail: 'Salas de Grupo Local no Hub + rota /sessions pronta para forks Netplay.',
            },
            recentLogs: structuredClone(uxl.networkLogs),
          });

          if (command === 'get_xbox_connected_ecosystem') {
            const selId = (args?.selectedProfileId as string | null) ?? null;
            const active =
              (selId ? uxl.profiles.find((p) => p.id === selId) : null) ??
              uxl.profiles.find((p) => p.isActive) ??
              uxl.profiles[0] ??
              null;
            const pid = active?.id ?? '';
            const avatar = active
              ? (uxl.avatars[pid] ?? {
                  profileId: pid,
                  bodyType: 'standard',
                  skinTone: '#D8A47F',
                  hairStyle: 'short_crop',
                  hairColor: '#2B211A',
                  eyeStyle: 'classic',
                  eyeColor: '#2F6F4E',
                  facialHair: 'none',
                  outfitStyle: 'hoodie',
                  outfitColor: '#107C10',
                  bottomStyle: 'jeans',
                  bottomColor: '#26323D',
                  accessory: 'none',
                  accessoryColor: '#52B043',
                  expression: 'smile',
                  backdropTheme: 'nxe_green',
                  unlockedItems: [],
                  nativeAvatarPackDetected: true,
                  nativeAvatarEditorPath: 'C:\\Xenia\\systems\\17559\\AvatarEditor.xex',
                  updatedAt: now,
                })
              : null;
            const privacy = active
              ? (uxl.privacy[pid] ?? {
                  profileId: pid,
                  onlineStatusVisibility: 'everyone',
                  friendsListVisibility: 'friends_only',
                  achievementsVisibility: 'everyone',
                  allowMessagesFrom: 'everyone',
                  allowSessionInvites: true,
                  networkMode: 'connected_hub',
                  preferredEndpoint: '',
                  updatedAt: now,
                })
              : null;
            const dto: XboxConnectedEcosystemDto = {
              profileId: active?.id ?? null,
              network: buildMockNetwork(),
              authSessions: structuredClone(uxl.authSessions.filter((s) => s.profileId === pid)),
              avatar: structuredClone(avatar),
              privacy: structuredClone(privacy),
              favoriteTitles: structuredClone(uxl.favorites.filter((f) => f.profileId === pid)),
              friendRequests: structuredClone(
                uxl.friendRequests.filter(
                  (r) => r.senderProfileId === pid || r.recipientProfileId === pid
                )
              ),
              marketplaceItems: structuredClone(uxl.marketplaceItems),
              downloads: structuredClone(uxl.downloads.filter((d) => d.profileId === pid)),
              featureMatrix: [
                {
                  key: 'native_dash',
                  title: 'Dashboard Xbox 360 Original & Guide (hud.xex)',
                  status: 'native_xenia',
                  statusLabel: 'FUNCIONANDO NATIVAMENTE NO XENIA',
                  detail: 'Execução real no Xenia Guide LLE.',
                },
                {
                  key: 'hub_api',
                  title: 'API HTTP Local (127.0.0.1), Auth Bearer e Downloads SHA-256',
                  status: 'hub_integration',
                  statusLabel: 'FUNCIONANDO POR INTEGRAÇÃO COM O HUB',
                  detail: 'Servidor HTTP local + instalação com backup .bak.',
                },
                {
                  key: 'avatar_svg',
                  title: 'Editor Interativo de Avatar SVG & Pedidos de Amizade',
                  status: 'app_only',
                  statusLabel: 'FUNCIONANDO APENAS NO APLICATIVO',
                  detail: 'Persistido em SQLite v6.',
                },
                {
                  key: 'virtual_gold',
                  title: 'Gold Virtual, Mensagens Locais e Party Hub',
                  status: 'simulated_local',
                  statusLabel: 'SIMULADO LOCALMENTE',
                  detail: 'Ecossistema local independente.',
                },
                {
                  key: 'xonline',
                  title: 'XOnline / XSessionCreate no Xenia Guide LLE',
                  status: 'blocked_by_xenia',
                  statusLabel: 'BLOQUEADO POR LIMITAÇÃO DO XENIA',
                  detail: 'Stubs retornam implemented in netplay.',
                },
                {
                  key: 'wan_cloud',
                  title: 'Sincronização em Nuvem Multi-Dispositivo e VoIP WAN',
                  status: 'planned_not_implemented',
                  statusLabel: 'PLANEJADO, AINDA NÃO IMPLEMENTADO',
                  detail: 'Previsto para fase futura.',
                },
              ],
            };
            return dto as T;
          }
          if (command === 'probe_xbox_network_status') {
            uxl.seq += 1;
            uxl.networkLogs.unshift({
              id: `log-${uxl.seq}`,
              timestamp: now,
              layer: 'host_internet',
              method: 'TCP',
              endpoint: '1.1.1.1:53',
              statusCode: 200,
              latencyMs: 11,
              outcome: 'ok',
              detail: 'Sonda TCP neutra concluída.',
            });
            return buildMockNetwork() as T;
          }
          if (command === 'issue_xbox_auth_token') {
            uxl.seq += 1;
            const pid = String(args?.profileId ?? 'uxl-prof-1');
            const token = `uch_xl_mocktoken_${uxl.seq}_abcdef123456`;
            const sess: XboxAuthSessionRecord = {
              id: `auth-${uxl.seq}`,
              profileId: pid,
              tokenPrefix: token.slice(0, 12),
              deviceLabel: String(args?.deviceLabel ?? 'Local'),
              isRevoked: false,
              createdAt: now,
              lastUsedAt: null,
              expiresAt: '2026-12-27T12:00:00Z',
            };
            uxl.authSessions.unshift(sess);
            const issued: IssuedXboxAuthTokenDto = { session: sess, bearerToken: token };
            return structuredClone(issued) as T;
          }
          if (command === 'revoke_xbox_auth_token') {
            const s = uxl.authSessions.find((x) => x.id === args?.sessionId);
            if (s) s.isRevoked = true;
            return Boolean(s) as T;
          }
          if (command === 'save_xbox_avatar_profile') {
            const req = args?.request as SaveXboxAvatarRequest;
            const prev = uxl.avatars[req.profileId];
            const saved: XboxAvatarProfileRecord = {
              ...req,
              unlockedItems: prev?.unlockedItems ?? [],
              nativeAvatarPackDetected: true,
              nativeAvatarEditorPath: 'C:\\Xenia\\systems\\17559\\AvatarEditor.xex',
              updatedAt: `${now.slice(0, 18)}${uxl.seq++ % 10}Z`,
            };
            uxl.avatars[req.profileId] = saved;
            return structuredClone(saved) as T;
          }
          if (command === 'launch_xbox360_avatar_editor') {
            return {
              phase: 'running',
              sessionId: null,
              target: { kind: 'system_boot', consoleSlug: 'xbox360' },
              consoleSlug: 'xbox360',
              gameId: null,
              gameTitle: 'Xbox 360 — Editor de Avatar Nativo (AvatarEditor.xex)',
              emulatorSlug: 'xenia-canary',
              pid: 4321,
              startedAt: now,
              lastHeartbeatAt: now,
              elapsedSeconds: 0,
            } as T;
          }
          if (command === 'update_xbox_profile_privacy') {
            const req = args?.request as SaveXboxPrivacyRequest;
            const saved: XboxProfilePrivacyRecord = { ...req, updatedAt: now };
            uxl.privacy[req.profileId] = saved;
            return structuredClone(saved) as T;
          }
          if (command === 'toggle_xbox_favorite_title') {
            const pid = String(args?.profileId ?? '');
            const tid = String(args?.titleIdHex ?? '').toUpperCase();
            const exists = uxl.favorites.findIndex(
              (f) => f.profileId === pid && f.titleIdHex === tid
            );
            if (exists >= 0) {
              uxl.favorites.splice(exists, 1);
              return false as T;
            }
            uxl.favorites.push({
              profileId: pid,
              titleIdHex: tid,
              gameId: (args?.gameId as string | null) ?? null,
              titleName: String(args?.titleName ?? tid),
              addedAt: now,
            });
            return true as T;
          }
          if (command === 'send_xbox_friend_request') {
            uxl.seq += 1;
            const sender = uxl.profiles.find((p) => p.id === args?.senderProfileId);
            const recip = uxl.profiles.find((p) => p.id === args?.recipientProfileId);
            const fr: XboxFriendRequestRecord = {
              id: `fr-${uxl.seq}`,
              senderProfileId: sender?.id ?? '',
              senderGamertag: sender?.gamertag ?? 'Sender',
              senderXuid: sender?.xuid ?? 'E030000000000001',
              recipientProfileId: recip?.id ?? '',
              recipientGamertag: recip?.gamertag ?? 'Recipient',
              recipientXuid: recip?.xuid ?? 'E030000000000002',
              message: String(args?.message ?? ''),
              status: 'pending',
              createdAt: now,
              respondedAt: null,
            };
            uxl.friendRequests.unshift(fr);
            return structuredClone(fr) as T;
          }
          if (command === 'respond_xbox_friend_request') {
            const fr = uxl.friendRequests.find((r) => r.id === args?.requestId);
            const act = String(args?.action ?? 'decline');
            if (fr) {
              fr.status = act === 'accept' ? 'accepted' : act === 'cancel' ? 'cancelled' : 'declined';
              fr.respondedAt = now;
              if (act === 'accept') {
                uxl.seq += 1;
                uxl.friends.push({
                  id: `uxl-fr-m1-${uxl.seq}`,
                  ownerProfileId: fr.senderProfileId,
                  friendProfileId: fr.recipientProfileId,
                  friendXuid: fr.recipientXuid,
                  friendGamertag: fr.recipientGamertag,
                  gamerpicPath: null,
                  gamerscore: 0,
                  presenceState: 'online',
                  currentActivity: '',
                  recentGames: [],
                  isFavorite: false,
                  notes: 'Amizade aceita',
                  addedAt: now,
                });
                uxl.friends.push({
                  id: `uxl-fr-m2-${uxl.seq}`,
                  ownerProfileId: fr.recipientProfileId,
                  friendProfileId: fr.senderProfileId,
                  friendXuid: fr.senderXuid,
                  friendGamertag: fr.senderGamertag,
                  gamerpicPath: null,
                  gamerscore: 0,
                  presenceState: 'online',
                  currentActivity: '',
                  recentGames: [],
                  isFavorite: false,
                  notes: 'Amizade aceita',
                  addedAt: now,
                });
              }
            }
            return structuredClone(fr) as T;
          }
          if (command === 'compare_xbox_achievements') {
            const pa = uxl.profiles.find((p) => p.id === args?.profileAId) ?? uxl.profiles[0];
            const pb = uxl.profiles.find((p) => p.id === args?.profileBId) ?? uxl.profiles[1] ?? pa;
            const entries = uxl.achievements
              .filter((a) => a.profileId === pa?.id || a.profileId === pb?.id)
              .map((a) => ({
                titleIdHex: a.titleIdHex,
                titleName: a.titleName,
                achievementId: a.achievementId,
                name: a.name,
                gamerscore: a.gamerscore,
                origin: a.origin,
                profileAUnlocked: a.profileId === pa?.id && a.isUnlocked,
                profileAUnlockedAt: a.profileId === pa?.id ? a.unlockedAt : null,
                profileBUnlocked: a.profileId === pb?.id && a.isUnlocked,
                profileBUnlockedAt: a.profileId === pb?.id ? a.unlockedAt : null,
              }));
            const cmp: XboxAchievementComparisonDto = {
              profileAId: pa?.id ?? '',
              profileAGamertag: pa?.gamertag ?? 'A',
              profileAGamerscore: pa?.gamerscore ?? 0,
              profileBId: pb?.id ?? '',
              profileBGamertag: pb?.gamertag ?? 'B',
              profileBGamerscore: pb?.gamerscore ?? 0,
              sharedTitlesCount: 1,
              entries,
            };
            return cmp as T;
          }
          if (command === 'register_marketplace_item') {
            const req = args?.request as RegisterMarketplaceItemRequest;
            uxl.seq += 1;
            const created: MarketplaceItemRecord = {
              id: `mkt-custom-${uxl.seq}`,
              slug: req.slug,
              title: req.title,
              subtitle: req.subtitle ?? '',
              description: req.description ?? 'Conteúdo autorizado do usuário.',
              publisher: req.publisher ?? 'Usuário',
              contentType: req.contentType,
              category: req.category ?? 'Autorizado',
              titleIdHex: req.titleIdHex ?? null,
              version: req.version ?? '1.0.0',
              priceLabel: 'Autorizado pelo Usuário',
              isFree: true,
              fileSizeBytes: 512,
              sha256Expected: req.sha256Expected ?? 'deadbeef',
              downloadUrl: req.downloadUrl,
              coverPath: null,
              screenshots: [],
              xeniaCompatibilityNote: req.xeniaCompatibilityNote ?? '',
              installTargetKind: req.installTargetKind,
              sourceOrigin: 'user_local_source',
              payloadMetadataJson: '{}',
              ownedByActiveProfile: false,
              installedVersion: null,
              createdAt: now,
              updatedAt: now,
            };
            uxl.marketplaceItems.unshift(created);
            return structuredClone(created) as T;
          }
          if (command === 'acquire_marketplace_item') {
            const item = uxl.marketplaceItems.find((i) => i.id === args?.marketplaceItemId);
            if (item) item.ownedByActiveProfile = true;
            return structuredClone(item) as T;
          }
          if (command === 'start_marketplace_download') {
            const pid = String(args?.profileId ?? 'uxl-prof-1');
            const item = uxl.marketplaceItems.find((i) => i.id === args?.marketplaceItemId);
            if (!item) throw new Error('Item Marketplace não encontrado');
            item.ownedByActiveProfile = true;
            uxl.seq += 1;
            const dl: XboxDownloadRecord = {
              id: `dl-${uxl.seq}`,
              profileId: pid,
              marketplaceItemId: item.id,
              title: item.title,
              contentType: item.contentType,
              sourceUrl: `http://127.0.0.1:36090/api/v1/marketplace/files/${item.slug}`,
              localTempPath: `C:\\Downloads\\${item.slug}.verified`,
              installedPath: null,
              backupPath: null,
              status: 'completed',
              bytesDownloaded: item.fileSizeBytes,
              totalBytes: item.fileSizeBytes,
              progressPercent: 100,
              expectedSha256: item.sha256Expected,
              actualSha256: item.sha256Expected,
              integrityVerified: true,
              errorMessage: null,
              startedAt: now,
              updatedAt: now,
              completedAt: now,
            };
            uxl.downloads.unshift(dl);
            return structuredClone(dl) as T;
          }
          if (command === 'pause_marketplace_download') {
            const dl = uxl.downloads.find((d) => d.id === args?.downloadId);
            if (dl) dl.status = 'paused';
            return structuredClone(dl) as T;
          }
          if (command === 'resume_marketplace_download') {
            const dl = uxl.downloads.find((d) => d.id === args?.downloadId);
            if (dl) {
              dl.status = 'completed';
              dl.progressPercent = 100;
              dl.integrityVerified = true;
            }
            return structuredClone(dl) as T;
          }
          if (command === 'cancel_marketplace_download') {
            const dl = uxl.downloads.find((d) => d.id === args?.downloadId);
            if (dl) dl.status = 'cancelled';
            return structuredClone(dl) as T;
          }
          if (command === 'install_marketplace_download') {
            const dl = uxl.downloads.find((d) => d.id === args?.downloadId);
            if (dl) {
              dl.status = 'installed';
              dl.installedPath = `hub://installed/${dl.marketplaceItemId}`;
              const item = uxl.marketplaceItems.find((i) => i.id === dl.marketplaceItemId);
              if (item) {
                item.installedVersion = item.version;
                if (item.installTargetKind === 'hub_avatar_item') {
                  const av = uxl.avatars[dl.profileId];
                  if (av && !av.unlockedItems.includes('visor_suit')) {
                    av.unlockedItems.push('visor_suit', 'headset');
                  }
                }
              }
            }
            return structuredClone(dl) as T;
          }
          throw new Error(`Comando Xbox Live não tratado: ${command}`);
        }
        default:
          throw new Error(`Comando não suportado no transporte de teste: ${command}`);
      }
    },
  };
}

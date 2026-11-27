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
  LiveRestoreReport,
  PlayerProfile,
  RecordManualXboxAchievementRequest,
  RecordRuntimeVerificationRequest,
  RegisterGameRequest,
  RuntimeVerificationRecord,
  ScanProgressEvent,
  ScanSummaryDto,
  SendXboxMessageRequest,
  StatisticsOverview,
  TrophyCenterOverviewDto,
  TrophySyncReport,
  UpdateGameMetadataRequest,
  UpdateProfileRequest,
  UpdateXboxProfileRequest,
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
  XboxPresenceState,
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
        case 'import_xbox_live_profile_json': {
          const holder = state as unknown as {
            __uxl?: {
              profiles: XboxLiveProfile[];
              titles: XboxLiveTitleRecord[];
              achievements: XboxLiveAchievementRecord[];
              friends: XboxLiveFriendRecord[];
              groups: XboxLiveGroupRecord[];
              messages: XboxLiveMessageRecord[];
              sessions: XboxLiveSessionRecord[];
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
          throw new Error(`Comando Xbox Live não tratado: ${command}`);
        }
        default:
          throw new Error(`Comando não suportado no transporte de teste: ${command}`);
      }
    },
  };
}

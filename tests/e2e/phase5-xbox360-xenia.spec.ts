import { expect, test } from '@playwright/test';

/**
 * LAYER 3 — UI E2E TESTS (Playwright + Injected Test Transport) — PHASE 5.1 (Xbox 360 / Xenia Canary)
 *
 * Scope disclaimer:
 * Validates browser UI flows for multi-emulator setup (`EmulatorsPage` RPCS3 + Xenia Canary tabs),
 * optional `dash.xex` (`PARTIAL_DASHBOARD`) validation, permanent Integrated Alternative banner on
 * Xbox 360, direct Xbox 360 game launching across `ConsoleEnvironmentPage`, `LibraryPage`, and
 * `HomePage`, and `ConsoleBootCurtain` seamless transition using `window.__UCH_TEST_TRANSPORT__`.
 * Does NOT replace Layer 2 real Rust/SQLite/Windows OS process integration tests or standalone `.exe` audit.
 */

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const state = {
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
        bio: 'Perfil offline local.',
        privacyLevel: 'private',
        createdAt: '2026-11-25T21:00:00Z',
        updatedAt: '2026-11-25T21:00:00Z',
      },
      statistics: {
        gamesRegistered: 1,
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
          phaseStatus: 'phase_3_playable',
          notes: 'PlayStation 3 via RPCS3.',
          capabilities: {
            supportedStates: ['FULL_SYSTEM_BOOT', 'ORIGINAL_DASHBOARD', 'DIRECT_GAME_ONLY'],
            features: [],
          },
        },
        {
          id: 'console-xbox360',
          slug: 'xbox360',
          name: 'Xbox 360',
          manufacturer: 'Microsoft',
          generation: 7,
          releaseYear: 2005,
          phaseStatus: 'phase_5_live',
          notes: 'Xbox 360 ao vivo via Xenia Canary (Fase 5).',
          capabilities: {
            supportedStates: ['DIRECT_GAME_ONLY', 'PARTIAL_DASHBOARD'],
            features: [
              {
                feature: 'direct_game_boot',
                states: ['DIRECT_GAME_ONLY'],
                availability: 'available',
                verification: 'documented_upstream',
                notes: 'Execução direta de .xex, .iso, .zar e pacotes STFS/GOD.',
              },
              {
                feature: 'original_dashboard',
                states: ['PARTIAL_DASHBOARD'],
                availability: 'partial',
                verification: 'documented_upstream',
                notes: 'Suporte opcional e parcial a dash.xex.',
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
          integrationPhase: 'phase_3_playable',
          capabilities: {
            supportedStates: ['FULL_SYSTEM_BOOT', 'ORIGINAL_DASHBOARD', 'DIRECT_GAME_ONLY'],
            features: [],
          },
        },
        {
          id: 'emu-xenia-canary',
          slug: 'xenia-canary',
          name: 'Xenia Canary',
          consoleId: 'console-xbox360',
          consoleSlug: 'xbox360',
          executablePath: null as string | null,
          configPath: null,
          detectedVersion: null as string | null,
          integrationPhase: 'phase_5_live',
          capabilities: {
            supportedStates: ['DIRECT_GAME_ONLY', 'PARTIAL_DASHBOARD'],
            features: [],
          },
        },
      ],
      games: [
        {
          id: 'game-360-halo3',
          consoleId: 'console-xbox360',
          consoleSlug: 'xbox360',
          canonicalKey: 'serial:4D5307E6',
          title: 'Halo 3',
          description: '',
          developer: 'Bungie',
          publisher: 'Microsoft',
          releaseYear: 2007,
          genre: 'FPS',
          coverPath: null,
          metadataSource: 'xbox360_xex2',
          installState: 'installed',
          associatedEmulatorId: 'emu-xenia-canary',
          totalPlaytimeSeconds: 0,
          lastPlayedAt: null,
          completionPercent: 0,
          isFavorite: false,
          versionCount: 1,
        },
      ],
      achievementProviders: [],
      trophies: [],
      firmwareRecords: [] as Array<{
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
      }>,
      recentActivity: [],
      settings: { 'ui.fullscreen_default': 'false' },
      rpcs3Inspection: {
        configured: false,
        installation: null,
        readiness: null,
        diagnostic: 'RPCS3 ainda não configurado.',
      },
      emulatorInspections: {
        rpcs3: {
          emulatorSlug: 'rpcs3',
          consoleSlug: 'ps3',
          configured: false,
          installation: null,
          readiness: null,
          diagnostic: 'RPCS3 ainda não configurado.',
        },
        'xenia-canary': {
          emulatorSlug: 'xenia-canary',
          consoleSlug: 'xbox360',
          configured: false,
          installation: null as {
            emulatorSlug: string;
            executablePath: string;
            rootDir: string;
            detectedVersion: string | null;
            isValid: boolean;
            issues: string[];
          } | null,
          readiness: null as {
            firmwarePackageValidated: boolean;
            firmwareSha256: string | null;
            systemFilesPresent: boolean;
            commandBuildable: boolean;
            xmbRuntimeConfirmed: boolean;
            generatedCommand: { executable: string; args: string[]; workingDir: string | null } | null;
            notes: string[];
          } | null,
          diagnostic: 'Xenia Canary ainda não configurado.',
        },
      },
    };

    let activeSession: Record<string, unknown> = {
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

    (window as unknown as { __UCH_TEST_TRANSPORT__: unknown }).__UCH_TEST_TRANSPORT__ = {
      kind: 'injected_test',
      async invoke(command: string, args?: Record<string, unknown>) {
        switch (command) {
          case 'get_hub_bootstrap':
            return structuredClone(state);
          case 'list_installed_themes':
          case 'list_connected_gamepads':
            return [];
          case 'get_active_session':
            return structuredClone(activeSession);
          case 'configure_emulator_path': {
            const slug = String(args?.slug ?? '');
            const exePath = String(args?.exePath ?? '');
            const emu = state.emulators.find((e) => e.slug === slug);
            if (emu) {
              emu.executablePath = exePath;
              emu.detectedVersion = slug === 'xenia-canary' ? 'canary@e2e1234' : '0.0.34';
            }
            if (slug === 'xenia-canary') {
              state.emulatorInspections['xenia-canary'] = {
                emulatorSlug: 'xenia-canary',
                consoleSlug: 'xbox360',
                configured: true,
                installation: {
                  emulatorSlug: 'xenia-canary',
                  executablePath: exePath,
                  rootDir: 'D:\\Emulators\\Xenia Canary',
                  detectedVersion: 'canary@e2e1234',
                  isValid: true,
                  issues: [],
                },
                readiness: {
                  firmwarePackageValidated: false,
                  firmwareSha256: null,
                  systemFilesPresent: false,
                  commandBuildable: false,
                  xmbRuntimeConfirmed: false,
                  generatedCommand: null,
                  notes: ['Modo primário DIRECT_GAME_ONLY ativo.'],
                },
                diagnostic:
                  'Xenia Canary configurado e pronto para execução direta de jogos Xbox 360.',
              };
            }
            return structuredClone(emu);
          }
          case 'register_firmware_file': {
            const consoleSlug = String(args?.consoleSlug ?? '');
            const emulatorSlug = String(args?.emulatorSlug ?? '');
            const filePath = String(args?.filePath ?? '');
            const rec = {
              id: 'fw-xenia-1',
              consoleSlug,
              emulatorSlug,
              fileRole: 'system_firmware_package',
              filePath,
              fileSizeBytes: 2048,
              sha256: 'b'.repeat(64),
              validationStatus: 'xex2_header_and_hash_validated',
              notes: 'Cabeçalho XEX2 validado localmente.',
              validatedAt: '2026-11-26T10:00:00Z',
            };
            state.firmwareRecords.push(rec);
            if (emulatorSlug === 'xenia-canary' && state.emulatorInspections['xenia-canary'].installation) {
              state.emulatorInspections['xenia-canary'].readiness = {
                firmwarePackageValidated: true,
                firmwareSha256: rec.sha256,
                systemFilesPresent: true,
                commandBuildable: true,
                xmbRuntimeConfirmed: false,
                generatedCommand: {
                  executable: state.emulatorInspections['xenia-canary'].installation.executablePath,
                  args: [filePath, '--fullscreen=true'],
                  workingDir: 'D:\\Emulators\\Xenia Canary',
                },
                notes: ['Estágio 4/4: Confirmação em execução depende de teste real.'],
              };
            }
            return structuredClone(rec);
          }
          case 'inspect_emulator': {
            const slug = String(args?.slug ?? 'xenia-canary');
            return structuredClone(
              state.emulatorInspections[slug as keyof typeof state.emulatorInspections]
            );
          }
          case 'get_console_environment': {
            const slug = String(args?.slug ?? 'xbox360');
            const consoleRec = state.consoles.find((c) => c.slug === slug)!;
            const emu = state.emulators.find((e) => e.consoleSlug === slug) ?? null;
            return structuredClone({
              console: consoleRec,
              emulator: emu,
              environmentMode:
                slug === 'ps3' ? 'authentic_system_capable' : 'integrated_alternative_only',
              games: state.games.filter((g) => g.consoleSlug === slug),
              scanPaths: [],
              settings: [],
              firmwareRecords: state.firmwareRecords.filter((f) => f.consoleSlug === slug),
              runtimeVerifications: [],
              rpcs3Inspection: slug === 'ps3' ? state.rpcs3Inspection : null,
              emulatorInspection:
                slug === 'xbox360'
                  ? state.emulatorInspections['xenia-canary']
                  : state.emulatorInspections.rpcs3,
            });
          }
          case 'get_console_profile':
            return {
              consoleSlug: 'xbox360',
              consoleName: 'Xbox 360',
              environmentMode: 'integrated_alternative_only',
              profile: null,
              localUsers: [
                {
                  id: 'clu-x360',
                  consoleId: 'console-xbox360',
                  consoleSlug: 'xbox360',
                  nativeUserKey: 'E000000011223344',
                  displayName: 'Perfil Xbox 360 (E000000011223344)',
                  sourcePath: 'D:\\Emulators\\Xenia Canary\\content\\FFFE07D1\\00010000\\E000000011223344',
                  availabilityStatus: 'available',
                  linkedProfileId: null,
                  firstDetectedAt: '2026-11-26T10:00:00Z',
                  lastSeenAt: '2026-11-26T10:00:00Z',
                },
              ],
              emulatorStatus: {
                value: state.emulatorInspections['xenia-canary'].configured
                  ? 'available'
                  : 'unconfigured',
                origin: state.emulatorInspections['xenia-canary'].configured
                  ? 'native_platform'
                  : 'unavailable',
                notes: null,
              },
              emulatorVersion: {
                value: state.emulatorInspections['xenia-canary'].configured ? 'canary@e2e1234' : null,
                origin: state.emulatorInspections['xenia-canary'].configured
                  ? 'native_platform'
                  : 'unavailable',
                notes: null,
              },
              firmwareVersion: { value: null, origin: 'unavailable', notes: 'Opcional' },
              emulatorRootDir: {
                value: state.emulatorInspections['xenia-canary'].configured
                  ? 'D:\\Emulators\\Xenia Canary'
                  : null,
                origin: state.emulatorInspections['xenia-canary'].configured
                  ? 'native_platform'
                  : 'unavailable',
                notes: null,
              },
              nativeSaveCount: { value: 2, origin: 'native_platform', notes: null },
              trophyReadiness: {
                value: null,
                origin: 'unavailable',
                notes:
                  'Leitura local experimental de conquistas Xbox 360 (.gpd) ainda não ativada na Fase 5.1.',
              },
              hubStats: {
                totalPlaytimeSeconds: 0,
                totalSessions: 0,
                gamesTotal: 1,
                gamesAvailable: 1,
                gamesMissingOnDisk: 0,
                mostPlayed: [],
                recentlyPlayed: [],
              },
              recentSessions: [],
            };
          case 'launch_console_system': {
            const slug = String(args?.consoleSlug ?? 'xbox360');
            activeSession = {
              phase: 'running',
              sessionId: null,
              target: { kind: 'system_boot', consoleSlug: slug },
              consoleSlug: slug,
              gameId: null,
              gameTitle:
                slug === 'xbox360'
                  ? 'Dashboard Parcial Xbox 360 (dash.xex)'
                  : 'Sistema Original do Console (XMB)',
              emulatorSlug: slug === 'xbox360' ? 'xenia-canary' : 'rpcs3',
              pid: 8833,
              startedAt: '2026-11-26T10:16:00Z',
              lastHeartbeatAt: '2026-11-26T10:16:00Z',
              elapsedSeconds: 1,
            };
            return structuredClone(activeSession);
          }
          case 'launch_game': {
            const gameId = String(args?.gameId ?? '');
            const game = state.games.find((g) => g.id === gameId)!;
            activeSession = {
              phase: 'running',
              sessionId: 'sess-x360-1',
              target: {
                kind: 'direct_game_boot',
                consoleSlug: 'xbox360',
                gameId: game.id,
                gameVersionId: null,
              },
              consoleSlug: 'xbox360',
              gameId: game.id,
              gameTitle: game.title,
              emulatorSlug: 'xenia-canary',
              pid: 8822,
              startedAt: '2026-11-26T10:15:00Z',
              lastHeartbeatAt: '2026-11-26T10:15:00Z',
              elapsedSeconds: 1,
            };
            return structuredClone(activeSession);
          }
          case 'get_xbox360_dashboard_diagnostics':
            return {
              emulatorBuildVariant: 'Xenia Canary',
              emulatorVersion: 'canary@e2e1234',
              configPath: 'D:\\Emulators\\Xenia Canary\\xenia-canary.config.toml',
              dashPath: 'D:\\Emulators\\Xenia Canary\\dash.xex',
              dashVersion: '2.0.17559.0',
              dashBuildNumber: 17559,
              dashGeneration: 'Metro',
              hasXamModule: false,
              hasHudModule: false,
              foundXzpFiles: ['shrdres.xzp'],
              foundFontFiles: [],
              missingRecommendedFiles: ['xam.xex'],
              configKernelBuildVersion: 1888,
              configProtectZero: true,
              configGuideButton: true,
              configMountCache: true,
              configAllowAvatarInitialization: false,
              windowsGamebarInterceptingGuide: true,
              lastCrashSummary: 'Access violation (read) at 0x0000000100000008',
              lastExitIntent: null,
              warnings: ['kernel_build_version (1888) diverge do dash.xex (17559).'],
              recommendedConfigChanges: ['kernel_build_version = 17559'],
            };
          case 'apply_xenia_dashboard_config':
            return {
              configPath: 'D:\\Emulators\\Xenia Canary\\xenia-canary.config.toml',
              backupPath: 'D:\\Emulators\\Xenia Canary\\xenia-canary.config.toml.bak.e2e',
              updatedKeys: ['kernel_build_version=17559', 'guide_button=true', 'mount_cache=true'],
            };
          case 'stop_active_session':
            activeSession = {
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
            return true;
          default:
            return null;
        }
      },
    };
  });
});

test('Phase 5.1 Xbox 360 (Xenia Canary): configures executable, validates optional dash.xex, and launches Halo 3 into ConsoleBootCurtain', async ({
  page,
}) => {
  await page.goto('/');

  // 1. Open EmulatorsPage and configure Xbox 360 · Xenia Canary
  await page.getByRole('button', { name: /Emuladores & Firmware/i }).click();
  await page.getByRole('tab', { name: /Xbox 360 · Xenia Canary/i }).click();

  await page
    .getByLabel(/Caminho local do xenia_canary\.exe/i)
    .fill('D:\\Emulators\\Xenia Canary\\xenia_canary.exe');
  await page.getByRole('button', { name: /Validar e Salvar Xenia Canary/i }).click();
  await expect(page.getByText(/Caminho do Xenia Canary validado e salvo/i)).toBeVisible();

  // Validate optional dash.xex (PARTIAL_DASHBOARD)
  await page
    .getByLabel(/Validar dash\.xex \(Opcional/i)
    .fill('D:\\Emulators\\Xenia Canary\\dash.xex');
  await page.getByRole('button', { name: /Validar dash\.xex/i }).click();
  await expect(page.getByText(/Dashboard Parcial \(dash\.xex · Opcional/i)).toBeVisible();

  // 2. Enter Xbox 360 Console Environment: permanent Alternative Mode banner + Jogar + optional dash.xex
  await page.getByRole('button', { name: 'Consoles', exact: true }).click();
  await page.getByRole('button', { name: 'Abrir detalhes de Xbox 360' }).click();

  await expect(
    page.getByText(/Ambiente Integrado do Hub — Este não é o dashboard original do console/i)
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: /Dashboard Parcial \(dash\.xex\)/i })
  ).toBeVisible();

  // 2b. Verify Xbox 360 Dashboard Pre-Boot Audit & backup-first .toml confirmation dialog
  await page.getByRole('tab', { name: /Emulador & Verificações/i }).click();
  await expect(page.getByText(/Auditoria Pré-Boot da Dashboard Xbox 360/i)).toBeVisible();
  await expect(page.getByText(/Metro · v2\.0\.17559\.0/i)).toBeVisible();
  await page.getByRole('button', { name: /Aplicar Ajustes Recomendados no \.toml/i }).click();
  await page.getByRole('button', { name: /Criar Backup \.bak e Aplicar/i }).click();
  await expect(page.getByText(/Backup criado em:/i)).toBeVisible();
  await page.getByRole('tab', { name: /Jogos do Console/i }).click();

  // 3. Launch Halo 3 directly and verify seamless ConsoleBootCurtain with XENIA CANARY
  await page.getByRole('button', { name: /^Jogar$/i }).click();
  const curtain = page.getByRole('status', { name: 'Sessão ativa do emulador' });
  await expect(curtain).toBeVisible();
  await expect(curtain.getByRole('heading', { name: 'Halo 3' })).toBeVisible();
  await expect(curtain.getByText(/XENIA CANARY · PID 8822/i)).toBeVisible();

  // Stop session and return cleanly
  await curtain.getByRole('button', { name: /Encerrar Sessão/i }).click();
  await expect(curtain).toBeHidden();

  // 4. Return to Home and verify 1-tap seamless launch for Xbox 360 (dash.xex pronto -> Ligar)
  await page.getByRole('button', { name: 'Início', exact: true }).click();
  await expect(page.getByText('dash.xex pronto')).toBeVisible();
  await page.getByRole('button', { name: /^Ligar$/i }).click();
  await expect(curtain).toBeVisible();
  await expect(curtain.getByRole('heading', { name: 'Xbox 360' })).toBeVisible();
  await expect(
    curtain.getByText(/Iniciando dashboard parcial \(dash\.xex\) em tela cheia/i)
  ).toBeVisible();
  await curtain.getByRole('button', { name: /Encerrar Sessão/i }).click();
  await expect(curtain).toBeHidden();
});

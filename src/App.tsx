import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  DesktopRuntimeRequiredError,
  HubApiClient,
  resolveHubTransport,
  subscribeHubRuntimeEvents,
} from './api/tauriClient';
import { AppShell } from './components/AppShell';
import { ConsoleBootCurtain } from './components/ConsoleBootCurtain';
import { QuickMenuModal } from './components/QuickMenuModal';
import { HUB_SECTIONS, type HubSectionId } from './hooks/useHubNavigation';
import { globalFocusManager } from './input/focusManager';
import { InputProvider, useInput } from './input/InputProvider';
import { ConsoleEnvironmentPage } from './pages/ConsoleEnvironmentPage';
import { ConsolesPage } from './pages/ConsolesPage';
import { EmulatorsPage } from './pages/EmulatorsPage';
import { GameDetailsPage } from './pages/GameDetailsPage';
import { HomePage } from './pages/HomePage';
import { LibraryPage } from './pages/LibraryPage';
import pageStyles from './pages/Pages.module.css';
import { ProfilePage } from './pages/ProfilePage';
import { SettingsPage } from './pages/SettingsPage';
import { StatisticsPage } from './pages/StatisticsPage';
import { ThemesPage } from './pages/ThemesPage';
import { TrophiesPage } from './pages/TrophiesPage';
import trophyStyles from './pages/TrophiesPage.module.css';
import { UniversalXboxLivePage } from './pages/UniversalXboxLivePage';
import { ThemeProvider } from './themes/ThemeProvider';
import type {
  ActiveSessionSnapshot,
  ActivityEntryDto,
  AddXboxFriendRequest,
  BackupFileEntry,
  ConnectedGamepadInfo,
  ConsoleEnvironmentDto,
  ConsoleProfileOverviewDto,
  CreateXboxProfileRequest,
  CreateXboxSessionRequest,
  DetailedTrophyRow,
  GameDetailsDto,
  GamepadActionEvent,
  HubBootstrapDto,
  InstalledThemePackage,
  NewlyUnlockedTrophy,
  RecordManualXboxAchievementRequest,
  RecordRuntimeVerificationRequest,
  RegisterMarketplaceItemRequest,
  SaveXboxAvatarRequest,
  SaveXboxPrivacyRequest,
  ScanProgressEvent,
  SendXboxMessageRequest,
  StatisticsOverview,
  TrophyCenterOverviewDto,
  UpdateGameMetadataRequest,
  UpdateProfileRequest,
  UpdateXboxProfileRequest,
  Xbox360DashboardDiagnostics,
  XboxConnectedEcosystemDto,
  XboxLiveOverviewDto,
  XboxPresenceState,
  XboxSessionStatus,
  XboxSubscriptionState,
  XeniaConfigApplyReport,
} from './types/domain';

const IDLE_SESSION: ActiveSessionSnapshot = {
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

export function App() {
  const clientResolution = useMemo(() => {
    try {
      const transport = resolveHubTransport();
      return { client: new HubApiClient(transport), error: null as Error | null };
    } catch (err) {
      return {
        client: null as HubApiClient | null,
        error: err instanceof Error ? err : new Error(String(err)),
      };
    }
  }, []);

  const [section, setSection] = useState<HubSectionId>('home');
  const [selectedConsoleSlug, setSelectedConsoleSlug] = useState<string | null>(null);
  const [consoleEnv, setConsoleEnv] = useState<ConsoleEnvironmentDto | null>(null);
  const [consoleProfile, setConsoleProfile] = useState<ConsoleProfileOverviewDto | null>(null);
  const [consoleTrophyOverview, setConsoleTrophyOverview] =
    useState<TrophyCenterOverviewDto | null>(null);
  const [trophyOverview, setTrophyOverview] = useState<TrophyCenterOverviewDto | null>(null);
  const [recentUnlockedToast, setRecentUnlockedToast] = useState<NewlyUnlockedTrophy[]>([]);
  const [selectedGameDetails, setSelectedGameDetails] = useState<GameDetailsDto | null>(null);
  const [selectedGameTrophies, setSelectedGameTrophies] = useState<DetailedTrophyRow[]>([]);
  const [activeSession, setActiveSession] = useState<ActiveSessionSnapshot>(IDLE_SESSION);
  const [sessionHandoffComplete, setSessionHandoffComplete] = useState(false);
  const [sessionGuideOverlayOpen, setSessionGuideOverlayOpen] = useState(false);
  const [activeSessionConsoleProfile, setActiveSessionConsoleProfile] =
    useState<ConsoleProfileOverviewDto | null>(null);
  const [xbox360Diagnostics, setXbox360Diagnostics] =
    useState<Xbox360DashboardDiagnostics | null>(null);
  const [xboxLiveOverview, setXboxLiveOverview] = useState<XboxLiveOverviewDto | null>(null);
  const [xboxConnectedEcosystem, setXboxConnectedEcosystem] =
    useState<XboxConnectedEcosystemDto | null>(null);
  const [selectedXboxLiveProfileId, setSelectedXboxLiveProfileId] = useState<string | null>(null);
  const [sessionDiagnosticBanner, setSessionDiagnosticBanner] = useState<{
    consoleSlug: string;
    text: string;
  } | null>(null);
  const [statsOverview, setStatsOverview] = useState<StatisticsOverview | null>(null);
  const [activityItems, setActivityItems] = useState<ActivityEntryDto[]>([]);
  const [backups, setBackups] = useState<BackupFileEntry[]>([]);
  const [installedThemes, setInstalledThemes] = useState<InstalledThemePackage[]>([]);
  const [nativeGamepads, setNativeGamepads] = useState<ConnectedGamepadInfo[]>([]);
  const nativeActionListenerRef = useRef<((evt: GamepadActionEvent) => void) | null>(null);
  const registerNativeActionListener = useCallback(
    (listener: ((evt: GamepadActionEvent) => void) | null) => {
      nativeActionListenerRef.current = listener;
    },
    []
  );
  const [bootstrap, setBootstrap] = useState<HubBootstrapDto | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  const refreshInstalledThemes = useCallback(async () => {
    if (!clientResolution.client) return;
    try {
      const list = await clientResolution.client.listInstalledThemes();
      setInstalledThemes(list);
    } catch {
      setInstalledThemes([]);
    }
  }, [clientResolution.client]);

  const refreshBootstrap = useCallback(async () => {
    if (!clientResolution.client) return;
    try {
      const data = await clientResolution.client.getBootstrap();
      setBootstrap(data);
      setLoadError(null);
    } catch (err) {
      setLoadError(String(err));
    }
  }, [clientResolution.client]);

  const refreshBackups = useCallback(async () => {
    if (!clientResolution.client) return;
    try {
      const list = await clientResolution.client.listDatabaseBackups();
      setBackups(list);
    } catch {
      setBackups([]);
    }
  }, [clientResolution.client]);

  const refreshStatistics = useCallback(async () => {
    if (!clientResolution.client) return;
    try {
      const [overview, activity] = await Promise.all([
        clientResolution.client.getStatisticsOverview(),
        clientResolution.client.listActivityHistory(null, 100),
      ]);
      setStatsOverview(overview);
      setActivityItems(activity);
    } catch (err) {
      setLoadError(String(err));
    }
  }, [clientResolution.client]);

  const refreshTrophyOverview = useCallback(async () => {
    if (!clientResolution.client) return;
    try {
      const overview = await clientResolution.client.getTrophyCenterOverview(null);
      setTrophyOverview(overview);
    } catch {
      // Fallback safely if legacy test transport does not register Phase 4 command
    }
  }, [clientResolution.client]);

  const refreshXbox360Diagnostics = useCallback(async () => {
    if (!clientResolution.client) return;
    try {
      const diag = await clientResolution.client.getXbox360DashboardDiagnostics();
      setXbox360Diagnostics(diag);
    } catch {
      setXbox360Diagnostics(null);
    }
  }, [clientResolution.client]);

  const refreshXboxLiveOverview = useCallback(
    async (overrideProfileId?: string | null) => {
      if (!clientResolution.client) return;
      const targetId =
        overrideProfileId !== undefined ? overrideProfileId : selectedXboxLiveProfileId;
      try {
        const [dto, connected] = await Promise.all([
          clientResolution.client.getXboxLiveOverview(targetId),
          clientResolution.client.getXboxConnectedEcosystem(targetId, false).catch(() => null),
        ]);
        setXboxLiveOverview(dto);
        if (connected) {
          setXboxConnectedEcosystem(connected);
        }
        if (overrideProfileId !== undefined) {
          setSelectedXboxLiveProfileId(overrideProfileId);
        }
      } catch {
        // Ignore cleanly if legacy test transport does not register Universal Xbox Live commands
      }
    },
    [clientResolution.client, selectedXboxLiveProfileId]
  );

  const refreshActiveConsoleEnv = useCallback(async () => {
    if (!clientResolution.client || !selectedConsoleSlug) return;
    const [env, profile, consoleTrophies, x360Diag] = await Promise.all([
      clientResolution.client.getConsoleEnvironment(selectedConsoleSlug),
      clientResolution.client.getConsoleProfile(selectedConsoleSlug).catch(() => null),
      selectedConsoleSlug === 'ps3' || selectedConsoleSlug === 'xbox360'
        ? clientResolution.client.getTrophyCenterOverview(selectedConsoleSlug).catch(() => null)
        : Promise.resolve(null),
      selectedConsoleSlug === 'xbox360'
        ? clientResolution.client.getXbox360DashboardDiagnostics().catch(() => null)
        : Promise.resolve(null),
    ]);
    setConsoleEnv(env);
    setConsoleProfile(profile);
    setConsoleTrophyOverview(consoleTrophies);
    if (selectedConsoleSlug === 'xbox360') {
      setXbox360Diagnostics(x360Diag);
    }
  }, [clientResolution.client, selectedConsoleSlug]);

  const handleSelectSection = useCallback(
    (next: HubSectionId) => {
      globalFocusManager.rememberSectionFocus(section);
      setSection(next);
      setSelectedConsoleSlug(null);
      setConsoleEnv(null);
      setConsoleProfile(null);
      setConsoleTrophyOverview(null);
      setSelectedGameDetails(null);
      setSelectedGameTrophies([]);
      if (next === 'statistics') {
        void refreshStatistics();
      } else if (next === 'settings') {
        void refreshBackups();
      } else if (next === 'trophies') {
        void refreshTrophyOverview();
      } else if (next === 'themes') {
        void refreshInstalledThemes();
      } else if (next === 'xbox_live') {
        void refreshXboxLiveOverview(null);
      }
      if (typeof document !== 'undefined') {
        document.documentElement.scrollTop = 0;
        document.body.scrollTop = 0;
      }
      const keepVisibleFocus = Boolean(document.querySelector('[data-gamepad-focused="true"]'));
      window.setTimeout(() => globalFocusManager.focusSectionEntry(next, keepVisibleFocus), 20);
    },
    [
      section,
      refreshBackups,
      refreshStatistics,
      refreshTrophyOverview,
      refreshInstalledThemes,
      refreshXboxLiveOverview,
    ]
  );

  const handleCycleSection = useCallback(
    (delta: number) => {
      const idx = HUB_SECTIONS.indexOf(section);
      const next = HUB_SECTIONS[(idx + delta + HUB_SECTIONS.length) % HUB_SECTIONS.length];
      if (next) handleSelectSection(next);
    },
    [section, handleSelectSection]
  );

  const handleNavigateBack = useCallback((): boolean => {
    if (sessionGuideOverlayOpen && clientResolution.client) {
      setSessionGuideOverlayOpen(false);
      void clientResolution.client.focusActiveSessionWindow().catch(() => {});
      return true;
    }
    const keepVisibleFocus = Boolean(document.querySelector('[data-gamepad-focused="true"]'));
    if (selectedGameDetails) {
      setSelectedGameDetails(null);
      setSelectedGameTrophies([]);
      window.setTimeout(() => globalFocusManager.focusSectionEntry(section, keepVisibleFocus), 20);
      return true;
    }
    if (selectedConsoleSlug) {
      setSelectedConsoleSlug(null);
      setConsoleEnv(null);
      setConsoleProfile(null);
      setConsoleTrophyOverview(null);
      window.setTimeout(() => globalFocusManager.focusSectionEntry(section, keepVisibleFocus), 20);
      return true;
    }
    return false;
  }, [sessionGuideOverlayOpen, clientResolution.client, selectedGameDetails, selectedConsoleSlug, section]);

  useEffect(() => {
    void refreshBootstrap();
    void refreshInstalledThemes();
    void refreshXboxLiveOverview(null);
    if (clientResolution.client) {
      void clientResolution.client
        .getActiveSession()
        .then(setActiveSession)
        .catch(() => setActiveSession(IDLE_SESSION));
      void clientResolution.client
        .listConnectedGamepads()
        .then(setNativeGamepads)
        .catch(() => setNativeGamepads([]));
    }
  }, [refreshBootstrap, refreshInstalledThemes, refreshXboxLiveOverview, clientResolution.client]);

  useEffect(() => {
    if (!clientResolution.client || activeSession.phase === 'idle' || !activeSession.consoleSlug) {
      setActiveSessionConsoleProfile(null);
      return;
    }
    let cancelled = false;
    void clientResolution.client
      .getConsoleProfile(activeSession.consoleSlug)
      .then((profile) => {
        if (!cancelled) setActiveSessionConsoleProfile(profile);
      })
      .catch(() => {
        if (!cancelled) setActiveSessionConsoleProfile(null);
      });
    return () => {
      cancelled = true;
    };
  }, [clientResolution.client, activeSession.phase, activeSession.consoleSlug]);

  useEffect(() => {
    let cleanup: (() => void) | null = null;
    void subscribeHubRuntimeEvents({
      onSessionStarted: (snap) => {
        setSessionHandoffComplete(false);
        setSessionGuideOverlayOpen(false);
        setSessionDiagnosticBanner(null);
        setActiveSession(snap);
      },
      onSessionHandoffComplete: () => setSessionHandoffComplete(true),
      onSessionGuideOverlay: (open) => {
        setSessionGuideOverlayOpen(open);
        if (open) {
          window.setTimeout(() => {
            const target = document.querySelector<HTMLElement>(
              '[data-focus-scope="modal"] [data-focus-default="true"]'
            );
            target?.focus();
          }, 40);
        }
      },
      onSessionExiting: (snap) => {
        setSessionHandoffComplete(false);
        setSessionGuideOverlayOpen(false);
        setActiveSession(snap);
      },
      onSessionHeartbeat: (snap) => setActiveSession(snap),
      onSessionExited: (payload) => {
        setSessionHandoffComplete(false);
        setSessionGuideOverlayOpen(false);
        setActiveSession(IDLE_SESSION);
        if (
          payload.exitStatus === 'non_zero_exit' ||
          payload.exitStatus === 'crashed' ||
          payload.diagnostic.includes('CRASH DUMP') ||
          payload.diagnostic.includes('Access violation') ||
          payload.diagnostic.includes('xenia.log:')
        ) {
          setSessionDiagnosticBanner({
            consoleSlug: payload.consoleSlug,
            text: payload.diagnostic,
          });
        }
        void refreshBootstrap();
        void refreshActiveConsoleEnv();
      },
      onProfileSynced: () => {
        void refreshBootstrap();
        void refreshActiveConsoleEnv();
      },
      onTrophiesSynced: () => {
        void refreshBootstrap();
        void refreshTrophyOverview();
        void refreshActiveConsoleEnv();
      },
      onTrophiesUnlocked: (unlocked) => {
        if (unlocked.length > 0) {
          setRecentUnlockedToast(unlocked);
        }
      },
      onXboxLiveUpdated: () => {
        void refreshXboxLiveOverview();
        void refreshBootstrap();
      },
      onGamepadDevices: (devices) => setNativeGamepads(devices),
      onGamepadAction: (evt) => nativeActionListenerRef.current?.(evt),
      onGamepadScroll: (deltaY) => {
        if (typeof window.scrollBy === 'function') {
          try {
            window.scrollBy({ top: deltaY, behavior: 'auto' });
          } catch {
            // ignore in jsdom
          }
        }
      },
    }).then((unlisten) => {
      cleanup = unlisten;
    });

    return () => {
      cleanup?.();
    };
  }, [refreshBootstrap, refreshActiveConsoleEnv, refreshTrophyOverview, refreshXboxLiveOverview]);

  const openConsoleEnvironment = useCallback(
    async (slug: string) => {
      if (!clientResolution.client) return;
      const keepVisibleFocus = Boolean(document.querySelector('[data-gamepad-focused="true"]'));
      setSection('consoles');
      setSelectedConsoleSlug(slug);
      setSelectedGameDetails(null);
      setSelectedGameTrophies([]);
      try {
        const [env, profile, consoleTrophies, x360Diag] = await Promise.all([
          clientResolution.client.getConsoleEnvironment(slug),
          clientResolution.client.getConsoleProfile(slug).catch(() => null),
          slug === 'ps3' || slug === 'xbox360'
            ? clientResolution.client.getTrophyCenterOverview(slug).catch(() => null)
            : Promise.resolve(null),
          slug === 'xbox360'
            ? clientResolution.client.getXbox360DashboardDiagnostics().catch(() => null)
            : Promise.resolve(null),
        ]);
        setConsoleEnv(env);
        setConsoleProfile(profile);
        setConsoleTrophyOverview(consoleTrophies);
        setXbox360Diagnostics(x360Diag);
        window.setTimeout(
          () => globalFocusManager.focusSectionEntry(`console-${slug}`, keepVisibleFocus),
          30
        );
      } catch (err) {
        setLoadError(String(err));
      }
    },
    [clientResolution.client]
  );

  const openGameDetails = useCallback(
    async (gameId: string) => {
      if (!clientResolution.client) return;
      const keepVisibleFocus = Boolean(document.querySelector('[data-gamepad-focused="true"]'));
      try {
        const [details, gameTrophies] = await Promise.all([
          clientResolution.client.getGameDetails(gameId),
          clientResolution.client.listGameTrophies(gameId).catch(() => []),
        ]);
        setSelectedGameDetails(details);
        setSelectedGameTrophies(gameTrophies);
        window.setTimeout(
          () => globalFocusManager.focusSectionEntry(`game-${gameId}`, keepVisibleFocus),
          30
        );
      } catch (err) {
        setLoadError(String(err));
      }
    },
    [clientResolution.client]
  );

  if (clientResolution.error instanceof DesktopRuntimeRequiredError) {
    return (
      <main style={{ padding: '48px', maxWidth: '720px', margin: '0 auto' }}>
        <h1 className={pageStyles.title}>Universal Console Hub</h1>
        <p className={pageStyles.subtitle} style={{ marginTop: '12px' }}>
          {clientResolution.error.message}
        </p>
        <div
          className={`${pageStyles.banner} ${pageStyles.bannerInfo}`}
          style={{ marginTop: '20px' }}
        >
          Inicie o aplicativo desktop via Tauri 2 para conectar-se ao backend Rust, ao banco SQLite
          real e aos adaptadores de emuladores no Windows.
        </div>
      </main>
    );
  }

  if (clientResolution.error || !clientResolution.client) {
    return (
      <main style={{ padding: '48px' }}>
        <h1 className={pageStyles.title}>Universal Console Hub</h1>
        <p className={pageStyles.muted}>{String(clientResolution.error)}</p>
      </main>
    );
  }

  const client = clientResolution.client;

  if (loadError) {
    return (
      <main style={{ padding: '48px' }}>
        <h1 className={pageStyles.title}>Universal Console Hub</h1>
        <div className={`${pageStyles.banner} ${pageStyles.bannerError}`}>{loadError}</div>
      </main>
    );
  }

  if (!bootstrap) {
    return (
      <main style={{ padding: '48px' }}>
        <h1 className={pageStyles.title}>Universal Console Hub</h1>
        <p className={pageStyles.muted}>Carregando banco local SQLite e catálogo de consoles...</p>
      </main>
    );
  }

  const rpcs3Ready = Boolean(
    bootstrap.rpcs3Inspection.configured && bootstrap.rpcs3Inspection.installation?.isValid
  );
  const ps3XmbReady = Boolean(
    rpcs3Ready &&
      bootstrap.rpcs3Inspection.readiness?.systemFilesPresent &&
      bootstrap.rpcs3Inspection.readiness?.commandBuildable
  );
  const readyConsoleSlugs = new Set<string>();
  const systemBootReadySlugs = new Set<string>();
  if (rpcs3Ready) {
    readyConsoleSlugs.add('ps3');
  }
  if (ps3XmbReady) {
    systemBootReadySlugs.add('ps3');
  }
  if (bootstrap.emulatorInspections) {
    for (const insp of Object.values(bootstrap.emulatorInspections)) {
      if (insp.configured && insp.installation?.isValid) {
        readyConsoleSlugs.add(insp.consoleSlug);
        if (insp.readiness?.systemFilesPresent && insp.readiness?.commandBuildable) {
          systemBootReadySlugs.add(insp.consoleSlug);
        }
      }
    }
  }

  const handleUpdateProfile = async (request: UpdateProfileRequest) => {
    await client.updateActiveProfile(request);
    await refreshBootstrap();
  };

  const handleToggleFavorite = async (gameId: string) => {
    await client.toggleGameFavorite(gameId);
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
    if (selectedGameDetails?.game.id === gameId) {
      const updated = await client.getGameDetails(gameId);
      setSelectedGameDetails(updated);
    }
  };

  const handleUpdateGameMetadata = async (request: UpdateGameMetadataRequest) => {
    await client.updateGameMetadata(request);
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
    const updated = await client.getGameDetails(request.gameId);
    setSelectedGameDetails(updated);
  };

  const handleSetGameCover = async (gameId: string, sourceImagePath: string) => {
    await client.setGameCover(gameId, sourceImagePath);
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
    const updated = await client.getGameDetails(gameId);
    setSelectedGameDetails(updated);
  };

  const handleAddScanPath = async (
    consoleSlug: string,
    directoryPath: string,
    recursive: boolean
  ) => {
    await client.addConsoleScanPath(consoleSlug, directoryPath, recursive);
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
  };

  const handleRemoveScanPath = async (pathId: string) => {
    await client.removeConsoleScanPath(pathId);
    await refreshActiveConsoleEnv();
  };

  const handleScanLibrary = async (
    consoleSlug: string,
    onProgress?: (evt: ScanProgressEvent) => void
  ) => {
    const summary = await client.scanConsoleLibrary(consoleSlug, onProgress);
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
    return summary;
  };

  const handleUpdateConsoleSetting = async (
    consoleSlug: string,
    key: string,
    value: string
  ) => {
    await client.updateConsoleSetting(consoleSlug, key, value);
    await refreshActiveConsoleEnv();
  };

  const handleSyncConsoleProfile = async (consoleSlug: string) => {
    const report = await client.syncConsoleProfile(consoleSlug, 'manual');
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
    return report;
  };

  const handleSyncConsoleTrophies = async (consoleSlug: string) => {
    const report = await client.syncConsoleTrophies(consoleSlug);
    if (report.newlyUnlocked.length > 0) {
      setRecentUnlockedToast(report.newlyUnlocked);
    }
    await Promise.all([refreshBootstrap(), refreshTrophyOverview(), refreshActiveConsoleEnv()]);
    if (selectedGameDetails) {
      const updatedTrophies = await client
        .listGameTrophies(selectedGameDetails.game.id)
        .catch(() => []);
      setSelectedGameTrophies(updatedTrophies);
    }
    return report;
  };

  const waitForCurtainPaint = async () => {
    if (
      client.transportKind !== 'tauri' ||
      typeof window === 'undefined' ||
      typeof window.requestAnimationFrame !== 'function'
    ) {
      return;
    }
    await new Promise<void>((resolve) => {
      window.requestAnimationFrame(() => {
        window.requestAnimationFrame(() => resolve());
      });
    });
  };

  const handleLaunchConsoleSystem = async (consoleSlug: string) => {
    const consoleName =
      bootstrap.consoles.find((c) => c.slug === consoleSlug)?.name ?? consoleSlug.toUpperCase();
    const emuSlug =
      bootstrap.emulators.find((e) => e.consoleSlug === consoleSlug)?.slug ?? null;
    setSessionHandoffComplete(false);
    setActiveSession({
      ...IDLE_SESSION,
      phase: 'launching',
      target: { kind: 'system_boot', consoleSlug },
      consoleSlug,
      gameTitle: consoleName,
      emulatorSlug: emuSlug,
    });
    await waitForCurtainPaint();
    try {
      const snap = await client.launchConsoleSystem(consoleSlug);
      setActiveSession(snap);
      await refreshActiveConsoleEnv();
    } catch (err) {
      setActiveSession(IDLE_SESSION);
      throw err;
    }
  };

  const handleLaunchGame = async (gameId: string, versionId?: string | null) => {
    const game = bootstrap.games.find((g) => g.id === gameId) ?? null;
    const slug = game?.consoleSlug ?? 'ps3';
    const emuSlug = bootstrap.emulators.find((e) => e.consoleSlug === slug)?.slug ?? null;
    setSessionHandoffComplete(false);
    setActiveSession({
      ...IDLE_SESSION,
      phase: 'launching',
      target: {
        kind: 'direct_game_boot',
        consoleSlug: slug,
        gameId,
        gameVersionId: versionId ?? null,
      },
      consoleSlug: slug,
      gameId,
      gameTitle: game?.title ?? 'Iniciando título...',
      emulatorSlug: emuSlug,
    });
    await waitForCurtainPaint();
    try {
      const snap = await client.launchGame(gameId, versionId ?? null);
      setActiveSession(snap);
      await refreshActiveConsoleEnv();
    } catch (err) {
      setActiveSession(IDLE_SESSION);
      throw err;
    }
  };

  const handleResumeConsoleWindow = async () => {
    setSessionGuideOverlayOpen(false);
    try {
      await client.focusActiveSessionWindow();
    } catch {
      // ignore in test transports that do not register Win32 focus command
    }
  };

  const handleSwitchSessionToGame = async (gameId: string) => {
    setSessionGuideOverlayOpen(false);
    setSessionHandoffComplete(false);
    const snap = await client.switchSessionToGame(gameId);
    setActiveSession(snap);
    await refreshActiveConsoleEnv();
  };

  const handleSwitchSessionToDashboard = async () => {
    const slug = activeSession.consoleSlug;
    if (!slug) return;
    setSessionGuideOverlayOpen(false);
    setSessionHandoffComplete(false);
    const snap = await client.switchSessionToSystem(slug);
    setActiveSession(snap);
    await refreshActiveConsoleEnv();
  };

  const handleApplyXeniaDashboardConfig = async (
    disableProtectZero: boolean,
    enableAvatars: boolean
  ): Promise<XeniaConfigApplyReport> => {
    const report = await client.applyXeniaDashboardConfig(disableProtectZero, enableAvatars);
    await refreshXbox360Diagnostics();
    await refreshActiveConsoleEnv();
    return report;
  };

  const handleStopActiveSession = async () => {
    setSessionGuideOverlayOpen(false);
    await client.stopActiveSession();
    const snap = await client.getActiveSession();
    if (snap.phase === 'idle') {
      setSessionHandoffComplete(false);
    }
    setActiveSession(snap);
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
  };

  const handleRecordRuntimeVerification = async (request: RecordRuntimeVerificationRequest) => {
    await client.recordRuntimeVerification(request);
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
  };

  const handleConfigureEmulator = async (slug: string, exePath: string) => {
    await client.configureEmulatorPath(slug, exePath);
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
  };

  const handleInspectRpcs3 = async () => {
    await client.inspectRpcs3();
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
  };

  const handleInspectEmulator = async (slug: string) => {
    await client.inspectEmulator(slug);
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
  };

  const handleRegisterFirmware = async (
    consoleSlug: string,
    emulatorSlug: string,
    filePath: string
  ) => {
    const rec = await client.registerFirmwareFile(consoleSlug, emulatorSlug, filePath);
    await refreshBootstrap();
    await refreshActiveConsoleEnv();
    return rec;
  };

  const handleUpdateSetting = async (key: string, value: string) => {
    await client.updateAppSetting(key, value);
    await refreshBootstrap();
  };

  const handleCreateBackup = async () => {
    const report = await client.createDatabaseBackup();
    await refreshBackups();
    return report;
  };

  const handleInspectBackup = async (backupPath: string) => {
    return client.inspectDatabaseBackup(backupPath);
  };

  const handleRestoreBackup = async (backupPath: string) => {
    const report = await client.restoreDatabaseBackup(backupPath);
    await refreshBootstrap();
    await refreshBackups();
    return report;
  };

  const effectiveTrophyOverview: TrophyCenterOverviewDto = trophyOverview ?? {
    providers: bootstrap.achievementProviders,
    sets: [],
    trophies: [],
    recentUnlocks: [],
    totals: {
      totalSets: 0,
      completedSets: 0,
      totalTrophies: bootstrap.trophies.length,
      unlockedTrophies: bootstrap.trophies.filter((t) => t.isUnlocked).length,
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

  return (
    <InputProvider
      settings={bootstrap.settings}
      suspended={activeSession.phase !== 'idle' && !sessionGuideOverlayOpen}
      nativeGamepads={nativeGamepads}
      lastNativeAction={null}
      registerNativeActionListener={registerNativeActionListener}
      onUpdateSetting={handleUpdateSetting}
      onNavigateBack={handleNavigateBack}
      onCycleSection={handleCycleSection}
    >
      <AppThemedWorkspace
        bootstrap={bootstrap}
        client={client}
        section={section}
        selectedConsoleSlug={selectedConsoleSlug}
        consoleEnv={consoleEnv}
        consoleProfile={consoleProfile}
        consoleTrophyOverview={consoleTrophyOverview}
        xbox360Diagnostics={xbox360Diagnostics}
        xboxLiveOverview={xboxLiveOverview}
        xboxConnectedEcosystem={xboxConnectedEcosystem}
        onRefreshXboxLiveOverview={refreshXboxLiveOverview}
        activeSessionConsoleProfile={activeSessionConsoleProfile}
        sessionGuideOverlayOpen={sessionGuideOverlayOpen}
        sessionDiagnosticBanner={sessionDiagnosticBanner}
        onDismissSessionDiagnostic={() => setSessionDiagnosticBanner(null)}
        effectiveTrophyOverview={effectiveTrophyOverview}
        recentUnlockedToast={recentUnlockedToast}
        setRecentUnlockedToast={setRecentUnlockedToast}
        selectedGameDetails={selectedGameDetails}
        setSelectedGameDetails={setSelectedGameDetails}
        selectedGameTrophies={selectedGameTrophies}
        setSelectedGameTrophies={setSelectedGameTrophies}
        activeSession={activeSession}
        sessionHandoffComplete={sessionHandoffComplete}
        statsOverview={statsOverview}
        activityItems={activityItems}
        backups={backups}
        installedThemes={installedThemes}
        rpcs3Ready={rpcs3Ready}
        ps3XmbReady={ps3XmbReady}
        readyConsoleSlugs={readyConsoleSlugs}
        systemBootReadySlugs={systemBootReadySlugs}
        onSelectSection={handleSelectSection}
        onOpenConsoleEnvironment={(slug) => void openConsoleEnvironment(slug)}
        onCloseConsoleEnvironment={() => {
          setSelectedConsoleSlug(null);
          setConsoleEnv(null);
          setConsoleProfile(null);
          setConsoleTrophyOverview(null);
          setXbox360Diagnostics(null);
        }}
        onOpenGame={(gameId) => void openGameDetails(gameId)}
        onToggleFavorite={handleToggleFavorite}
        onUpdateGameMetadata={handleUpdateGameMetadata}
        onSetGameCover={handleSetGameCover}
        onAddScanPath={handleAddScanPath}
        onRemoveScanPath={handleRemoveScanPath}
        onScanLibrary={handleScanLibrary}
        onUpdateConsoleSetting={handleUpdateConsoleSetting}
        onSyncConsoleProfile={handleSyncConsoleProfile}
        onSyncConsoleTrophies={handleSyncConsoleTrophies}
        onLaunchConsoleSystem={handleLaunchConsoleSystem}
        onLaunchGame={handleLaunchGame}
        onResumeConsoleWindow={handleResumeConsoleWindow}
        onSwitchSessionToGame={handleSwitchSessionToGame}
        onSwitchSessionToDashboard={handleSwitchSessionToDashboard}
        onStopActiveSession={handleStopActiveSession}
        onRecordRuntimeVerification={handleRecordRuntimeVerification}
        onRefreshXbox360Diagnostics={refreshXbox360Diagnostics}
        onApplyXeniaDashboardConfig={handleApplyXeniaDashboardConfig}
        onUpdateProfile={handleUpdateProfile}
        onConfigureEmulator={handleConfigureEmulator}
        onInspectRpcs3={handleInspectRpcs3}
        onInspectEmulator={handleInspectEmulator}
        onRegisterFirmware={handleRegisterFirmware}
        onUpdateSetting={handleUpdateSetting}
        onCreateBackup={handleCreateBackup}
        onInspectBackup={handleInspectBackup}
        onRestoreBackup={handleRestoreBackup}
        onRefreshInstalledThemes={refreshInstalledThemes}
      />
    </InputProvider>
  );
}

interface AppThemedWorkspaceProps {
  bootstrap: HubBootstrapDto;
  client: HubApiClient;
  section: HubSectionId;
  selectedConsoleSlug: string | null;
  consoleEnv: ConsoleEnvironmentDto | null;
  consoleProfile: ConsoleProfileOverviewDto | null;
  consoleTrophyOverview: TrophyCenterOverviewDto | null;
  xbox360Diagnostics: Xbox360DashboardDiagnostics | null;
  xboxLiveOverview: XboxLiveOverviewDto | null;
  xboxConnectedEcosystem: XboxConnectedEcosystemDto | null;
  onRefreshXboxLiveOverview: (selectedProfileId?: string | null) => Promise<void>;
  activeSessionConsoleProfile: ConsoleProfileOverviewDto | null;
  sessionGuideOverlayOpen: boolean;
  sessionDiagnosticBanner: { consoleSlug: string; text: string } | null;
  onDismissSessionDiagnostic: () => void;
  effectiveTrophyOverview: TrophyCenterOverviewDto;
  recentUnlockedToast: NewlyUnlockedTrophy[];
  setRecentUnlockedToast: (next: NewlyUnlockedTrophy[]) => void;
  selectedGameDetails: GameDetailsDto | null;
  setSelectedGameDetails: (next: GameDetailsDto | null) => void;
  selectedGameTrophies: DetailedTrophyRow[];
  setSelectedGameTrophies: (next: DetailedTrophyRow[]) => void;
  activeSession: ActiveSessionSnapshot;
  sessionHandoffComplete: boolean;
  statsOverview: StatisticsOverview | null;
  activityItems: ActivityEntryDto[];
  backups: BackupFileEntry[];
  installedThemes: InstalledThemePackage[];
  rpcs3Ready: boolean;
  ps3XmbReady: boolean;
  readyConsoleSlugs: ReadonlySet<string>;
  systemBootReadySlugs: ReadonlySet<string>;
  onSelectSection: (section: HubSectionId) => void;
  onOpenConsoleEnvironment: (slug: string) => void;
  onCloseConsoleEnvironment: () => void;
  onOpenGame: (gameId: string) => void;
  onToggleFavorite: (gameId: string) => Promise<void>;
  onUpdateGameMetadata: (req: UpdateGameMetadataRequest) => Promise<void>;
  onSetGameCover: (gameId: string, path: string) => Promise<void>;
  onAddScanPath: (slug: string, dir: string, rec: boolean) => Promise<void>;
  onRemoveScanPath: (pathId: string) => Promise<void>;
  onScanLibrary: (
    slug: string,
    onProgress?: (evt: ScanProgressEvent) => void
  ) => Promise<import('./types/domain').ScanSummaryDto>;
  onUpdateConsoleSetting: (slug: string, key: string, value: string) => Promise<void>;
  onSyncConsoleProfile: (slug: string) => Promise<import('./types/domain').ConsoleSyncReport>;
  onSyncConsoleTrophies: (slug: string) => Promise<import('./types/domain').TrophySyncReport>;
  onLaunchConsoleSystem: (slug: string) => Promise<void>;
  onLaunchGame: (gameId: string, versionId?: string | null) => Promise<void>;
  onResumeConsoleWindow: () => Promise<void>;
  onSwitchSessionToGame: (gameId: string) => Promise<void>;
  onSwitchSessionToDashboard: () => Promise<void>;
  onStopActiveSession: () => Promise<void>;
  onRecordRuntimeVerification: (req: RecordRuntimeVerificationRequest) => Promise<void>;
  onRefreshXbox360Diagnostics: () => Promise<void>;
  onApplyXeniaDashboardConfig: (
    disableProtectZero: boolean,
    enableAvatars: boolean
  ) => Promise<XeniaConfigApplyReport>;
  onUpdateProfile: (req: UpdateProfileRequest) => Promise<void>;
  onConfigureEmulator: (slug: string, exePath: string) => Promise<void>;
  onInspectRpcs3: () => Promise<void>;
  onInspectEmulator: (slug: string) => Promise<void>;
  onRegisterFirmware: (
    consoleSlug: string,
    emuSlug: string,
    filePath: string
  ) => Promise<import('./types/domain').FirmwareRecordDto | void>;
  onUpdateSetting: (key: string, value: string) => Promise<void>;
  onCreateBackup: () => Promise<import('./types/domain').BackupReport>;
  onInspectBackup: (path: string) => Promise<import('./types/domain').BackupInspectionReport>;
  onRestoreBackup: (path: string) => Promise<import('./types/domain').LiveRestoreReport>;
  onRefreshInstalledThemes: () => Promise<void>;
}

function AppThemedWorkspace(props: AppThemedWorkspaceProps) {
  const { displayMode, quickMenuOpen, setQuickMenuOpen } = useInput();
  const {
    bootstrap,
    client,
    section,
    selectedConsoleSlug,
    consoleEnv,
    consoleProfile,
    consoleTrophyOverview,
    xbox360Diagnostics,
    xboxLiveOverview,
    xboxConnectedEcosystem,
    onRefreshXboxLiveOverview,
    activeSessionConsoleProfile,
    sessionGuideOverlayOpen,
    sessionDiagnosticBanner,
    onDismissSessionDiagnostic,
    effectiveTrophyOverview,
    recentUnlockedToast,
    setRecentUnlockedToast,
    selectedGameDetails,
    setSelectedGameDetails,
    selectedGameTrophies,
    setSelectedGameTrophies,
    activeSession,
    sessionHandoffComplete,
    statsOverview,
    activityItems,
    backups,
    installedThemes,
    rpcs3Ready,
    ps3XmbReady,
    readyConsoleSlugs,
    systemBootReadySlugs,
    onSelectSection,
    onOpenConsoleEnvironment,
    onCloseConsoleEnvironment,
    onOpenGame,
    onToggleFavorite,
    onUpdateGameMetadata,
    onSetGameCover,
    onAddScanPath,
    onRemoveScanPath,
    onScanLibrary,
    onUpdateConsoleSetting,
    onSyncConsoleProfile,
    onSyncConsoleTrophies,
    onLaunchConsoleSystem,
    onLaunchGame,
    onResumeConsoleWindow,
    onSwitchSessionToGame,
    onSwitchSessionToDashboard,
    onStopActiveSession,
    onRecordRuntimeVerification,
    onRefreshXbox360Diagnostics,
    onApplyXeniaDashboardConfig,
    onUpdateProfile,
    onConfigureEmulator,
    onInspectRpcs3,
    onInspectEmulator,
    onRegisterFirmware,
    onUpdateSetting,
    onCreateBackup,
    onInspectBackup,
    onRestoreBackup,
    onRefreshInstalledThemes,
  } = props;

  const sessionNativeUser = activeSessionConsoleProfile?.localUsers[0] ?? null;
  let sessionNativeAvatarPath: string | null = null;
  if (sessionNativeUser && activeSessionConsoleProfile?.profile?.nativeMetadataJson) {
    try {
      const parsed = JSON.parse(activeSessionConsoleProfile.profile.nativeMetadataJson) as {
        localUserAvatars?: Record<string, string>;
      };
      sessionNativeAvatarPath =
        parsed?.localUserAvatars?.[sessionNativeUser.nativeUserKey] ?? null;
    } catch {
      sessionNativeAvatarPath = null;
    }
  }
  const activeSessionGames = activeSession.consoleSlug
    ? bootstrap.games.filter((g) => g.consoleSlug === activeSession.consoleSlug)
    : [];
  const activeSessionCanBootDashboard = Boolean(
    activeSession.consoleSlug && systemBootReadySlugs.has(activeSession.consoleSlug)
  );

  return (
    <ThemeProvider
      settings={bootstrap.settings}
      displayMode={displayMode}
      installedPackages={installedThemes}
      onUpdateSetting={onUpdateSetting}
      onImportThemePackage={(src) => client.importThemePackage(src)}
      onRemoveInstalledTheme={(id) => client.removeInstalledTheme(id)}
      onRefreshInstalledThemes={onRefreshInstalledThemes}
    >
      <AppShell
        activeSection={section}
        onSelectSection={onSelectSection}
        profileDisplayName={bootstrap.profile.displayName}
        profileHandle={bootstrap.profile.handle}
        unlockedTrophiesCount={bootstrap.statistics.unlockedTrophies}
        hasDetailView={Boolean(selectedGameDetails || selectedConsoleSlug)}
        hasGames={bootstrap.games.length > 0}
        transportKind={client.transportKind}
        showActionBar={bootstrap.settings['ui.show_action_bar'] !== 'false'}
        fullBleed={!selectedGameDetails && (section === 'home' || section === 'library')}
      >
        <ConsoleBootCurtain
          session={activeSession}
          consoleName={
            bootstrap.consoles.find((c) => c.slug === activeSession.consoleSlug)?.name
          }
          gameCoverPath={
            activeSession.gameId
              ? bootstrap.games.find((g) => g.id === activeSession.gameId)?.coverPath ?? null
              : null
          }
          playerName={bootstrap.profile.displayName}
          nativeUserName={
            activeSession.consoleSlug === 'xbox360' && xboxLiveOverview?.activeProfile
              ? xboxLiveOverview.activeProfile.gamertag
              : sessionNativeUser?.displayName ?? null
          }
          nativeUserAvatarPath={
            activeSession.consoleSlug === 'xbox360' && xboxLiveOverview?.activeProfile?.gamerpicPath
              ? xboxLiveOverview.activeProfile.gamerpicPath
              : sessionNativeAvatarPath
          }
          xboxLiveGamerscore={
            activeSession.consoleSlug === 'xbox360' && xboxLiveOverview?.activeProfile
              ? xboxLiveOverview.activeProfile.gamerscore
              : null
          }
          xboxLiveGoldActive={
            activeSession.consoleSlug === 'xbox360' &&
            xboxLiveOverview?.activeProfile?.subscriptionState === 'virtual_gold_active'
          }
          consoleGames={activeSessionGames}
          canBootDashboard={activeSessionCanBootDashboard}
          handoffComplete={sessionHandoffComplete}
          guideOverlayOpen={sessionGuideOverlayOpen}
          onResumeConsole={onResumeConsoleWindow}
          onSwitchToGame={onSwitchSessionToGame}
          onSwitchToDashboard={onSwitchSessionToDashboard}
          onStopSession={onStopActiveSession}
        />

        {sessionDiagnosticBanner ? (
          <div
            className={`${pageStyles.banner} ${pageStyles.bannerError}`}
            role="alert"
            style={{
              margin: '12px 24px 0',
              display: 'flex',
              justifyContent: 'space-between',
              alignItems: 'center',
              gap: '12px',
            }}
          >
            <div>
              <strong>Diagnóstico da última sessão do emulador:</strong>{' '}
              {sessionDiagnosticBanner.text}
            </div>
            <div className={pageStyles.actionsRow}>
              <button
                type="button"
                className={pageStyles.btnSecondary}
                onClick={() => {
                  const targetSlug = sessionDiagnosticBanner.consoleSlug;
                  onDismissSessionDiagnostic();
                  onOpenConsoleEnvironment(targetSlug);
                }}
              >
                {sessionDiagnosticBanner.consoleSlug === 'xbox360'
                  ? 'Abrir Auditoria Xbox 360'
                  : 'Abrir Ambiente do Console'}
              </button>
              <button
                type="button"
                className={pageStyles.btnSecondary}
                onClick={onDismissSessionDiagnostic}
              >
                Fechar
              </button>
            </div>
          </div>
        ) : null}

        {recentUnlockedToast.length > 0 ? (
          <div
            className={trophyStyles.toastBanner}
            role="status"
            aria-live="polite"
            aria-label="Novos troféus desbloqueados"
          >
            <div>
              <strong>
                {recentUnlockedToast.length === 1 && recentUnlockedToast[0]
                  ? `Novo troféu desbloqueado: ${recentUnlockedToast[0].name}`
                  : `${recentUnlockedToast.length} novos troféus desbloqueados`}
              </strong>
              <div className={pageStyles.muted}>
                {recentUnlockedToast.map((t) => `${t.gameTitle} — ${t.name}`).join(' · ')}
              </div>
            </div>
            <div className={pageStyles.actionsRow}>
              <button
                type="button"
                className={pageStyles.btnSecondary}
                onClick={() => {
                  setRecentUnlockedToast([]);
                  onSelectSection('trophies');
                }}
              >
                Ver Troféus
              </button>
              <button
                type="button"
                className={pageStyles.btnSecondary}
                onClick={() => setRecentUnlockedToast([])}
              >
                Fechar
              </button>
            </div>
          </div>
        ) : null}

        {selectedGameDetails ? (
          <GameDetailsPage
            details={selectedGameDetails}
            trophies={selectedGameTrophies}
            canLaunch={readyConsoleSlugs.has(selectedGameDetails.game.consoleSlug)}
            emulatorName={
              bootstrap.emulators.find(
                (e) => e.consoleSlug === selectedGameDetails.game.consoleSlug
              )?.name
            }
            activeSession={activeSession}
            onBack={() => {
              setSelectedGameDetails(null);
              setSelectedGameTrophies([]);
            }}
            onToggleFavorite={onToggleFavorite}
            onUpdateMetadata={onUpdateGameMetadata}
            onSetCover={onSetGameCover}
            onLaunchGame={onLaunchGame}
          />
        ) : null}

        {!selectedGameDetails && section === 'home' ? (
          <HomePage
            data={bootstrap}
            rpcs3Ready={rpcs3Ready}
            ps3XmbReady={ps3XmbReady}
            readyConsoleSlugs={readyConsoleSlugs}
            systemBootReadySlugs={systemBootReadySlugs}
            activeSession={activeSession}
            onNavigate={onSelectSection}
            onSelectConsole={onOpenConsoleEnvironment}
            onLaunchConsoleSystem={onLaunchConsoleSystem}
            onOpenGame={onOpenGame}
            onLaunchGame={(gameId) => onLaunchGame(gameId, null)}
          />
        ) : null}

        {!selectedGameDetails && section === 'consoles' && !selectedConsoleSlug ? (
          <ConsolesPage
            consoles={bootstrap.consoles}
            emulators={bootstrap.emulators}
            games={bootstrap.games}
            onSelectConsole={onOpenConsoleEnvironment}
          />
        ) : null}

        {!selectedGameDetails && section === 'consoles' && selectedConsoleSlug && consoleEnv ? (
          <ConsoleEnvironmentPage
            environment={consoleEnv}
            consoleProfile={consoleProfile}
            consoleTrophyOverview={consoleTrophyOverview}
            xbox360Diagnostics={selectedConsoleSlug === 'xbox360' ? xbox360Diagnostics : null}
            activeSession={activeSession}
            onBack={onCloseConsoleEnvironment}
            onOpenEmulators={() => onSelectSection('emulators')}
            onOpenTrophies={() => onSelectSection('trophies')}
            onOpenXboxLive={() => onSelectSection('xbox_live')}
            onOpenGame={onOpenGame}
            onToggleFavorite={onToggleFavorite}
            onAddScanPath={onAddScanPath}
            onRemoveScanPath={onRemoveScanPath}
            onScanLibrary={onScanLibrary}
            onUpdateConsoleSetting={onUpdateConsoleSetting}
            onSyncProfile={onSyncConsoleProfile}
            onSyncConsoleTrophies={onSyncConsoleTrophies}
            onLaunchSystem={onLaunchConsoleSystem}
            onLaunchGame={onLaunchGame}
            onRecordVerification={onRecordRuntimeVerification}
            onRefreshXbox360Diagnostics={onRefreshXbox360Diagnostics}
            onApplyXeniaDashboardConfig={onApplyXeniaDashboardConfig}
          />
        ) : null}

        {!selectedGameDetails && section === 'xbox_live' ? (
          <UniversalXboxLivePage
            overview={xboxLiveOverview}
            connected={xboxConnectedEcosystem}
            activeSession={activeSession}
            canLaunchXbox360={systemBootReadySlugs.has('xbox360')}
            onRefresh={onRefreshXboxLiveOverview}
            onSyncFromXenia={async () => {
              const rep = await client.syncXboxLiveFromXenia();
              await onRefreshXboxLiveOverview();
              return rep;
            }}
            onLaunchXbox360={() => onLaunchConsoleSystem('xbox360')}
            onCreateProfile={async (req: CreateXboxProfileRequest) => {
              const created = await client.createXboxLiveProfile(req);
              await onRefreshXboxLiveOverview(created.id);
            }}
            onUpdateProfile={async (req: UpdateXboxProfileRequest) => {
              await client.updateXboxLiveProfile(req);
              await onRefreshXboxLiveOverview();
            }}
            onSetProfileGamerpic={async (profileId, imagePath) => {
              await client.setXboxLiveProfileGamerpic(profileId, imagePath);
              await onRefreshXboxLiveOverview();
            }}
            onSetActiveProfile={async (profileId) => {
              await client.setActiveXboxLiveProfile(profileId);
              await onRefreshXboxLiveOverview(profileId);
            }}
            onSetPrimaryProfile={async (profileId) => {
              await client.setPrimaryXboxLiveProfile(profileId);
              await onRefreshXboxLiveOverview();
            }}
            onDeleteProfile={async (profileId) => {
              await client.deleteXboxLiveProfile(profileId);
              await onRefreshXboxLiveOverview(null);
            }}
            onSetSubscriptionState={async (profileId, state: XboxSubscriptionState) => {
              await client.setXboxLiveSubscriptionState(profileId, state);
              await onRefreshXboxLiveOverview();
            }}
            onSetPresenceState={async (profileId, state: XboxPresenceState, activityText) => {
              await client.setXboxLivePresenceState(profileId, state, activityText);
              await onRefreshXboxLiveOverview();
            }}
            onRecordManualAchievement={async (req: RecordManualXboxAchievementRequest) => {
              await client.recordManualXboxAchievement(req);
              await onRefreshXboxLiveOverview();
            }}
            onAddFriend={async (req: AddXboxFriendRequest) => {
              await client.addXboxLiveFriend(req);
              await onRefreshXboxLiveOverview();
            }}
            onRemoveFriend={async (ownerId, friendId) => {
              await client.removeXboxLiveFriend(ownerId, friendId);
              await onRefreshXboxLiveOverview();
            }}
            onCreateGroup={async (ownerId, name, desc) => {
              await client.createXboxLiveGroup(ownerId, name, desc);
              await onRefreshXboxLiveOverview();
            }}
            onDeleteGroup={async (ownerId, groupId) => {
              await client.deleteXboxLiveGroup(ownerId, groupId);
              await onRefreshXboxLiveOverview();
            }}
            onSetGroupMembership={async (ownerId, groupId, friendId, isMember) => {
              await client.setXboxLiveGroupMembership(ownerId, groupId, friendId, isMember);
              await onRefreshXboxLiveOverview();
            }}
            onSendMessage={async (req: SendXboxMessageRequest) => {
              await client.sendXboxLiveMessage(req);
              await onRefreshXboxLiveOverview();
            }}
            onMarkMessageRead={async (profileId, msgId) => {
              await client.markXboxLiveMessageRead(profileId, msgId);
              await onRefreshXboxLiveOverview();
            }}
            onDeleteMessage={async (profileId, msgId) => {
              await client.deleteXboxLiveMessage(profileId, msgId);
              await onRefreshXboxLiveOverview();
            }}
            onCreateSession={async (req: CreateXboxSessionRequest) => {
              await client.createXboxLiveSession(req);
              await onRefreshXboxLiveOverview();
            }}
            onJoinSession={async (sessionId, profileId) => {
              await client.joinXboxLiveSession(sessionId, profileId);
              await onRefreshXboxLiveOverview();
            }}
            onUpdateSessionStatus={async (sessionId, status: XboxSessionStatus) => {
              await client.updateXboxLiveSessionStatus(sessionId, status);
              await onRefreshXboxLiveOverview();
            }}
            onBackupProfile={(profileId) => client.backupXboxLiveProfile(profileId)}
            onExportProfileJson={(profileId) => client.exportXboxLiveProfileJson(profileId)}
            onImportProfileJson={async (rawJson) => {
              const imported = await client.importXboxLiveProfileJson(rawJson);
              await onRefreshXboxLiveOverview(imported.id);
            }}
            onProbeNetwork={async () => {
              await client.probeXboxNetworkStatus();
              await onRefreshXboxLiveOverview();
            }}
            onIssueAuthToken={async (profileId, deviceLabel) => {
              const issued = await client.issueXboxAuthToken(profileId, deviceLabel);
              await onRefreshXboxLiveOverview();
              return issued;
            }}
            onRevokeAuthToken={async (sessionId) => {
              await client.revokeXboxAuthToken(sessionId);
              await onRefreshXboxLiveOverview();
            }}
            onSaveAvatar={async (req: SaveXboxAvatarRequest) => {
              await client.saveXboxAvatarProfile(req);
              await onRefreshXboxLiveOverview();
            }}
            onLaunchNativeAvatarEditor={async () => {
              await client.launchXbox360AvatarEditor();
            }}
            onSavePrivacy={async (req: SaveXboxPrivacyRequest) => {
              await client.updateXboxProfilePrivacy(req);
              await onRefreshXboxLiveOverview();
            }}
            onToggleFavoriteTitle={async (profileId, titleIdHex, gameId, titleName) => {
              const isFav = await client.toggleXboxFavoriteTitle(
                profileId,
                titleIdHex,
                gameId,
                titleName
              );
              await onRefreshXboxLiveOverview();
              return isFav;
            }}
            onSendFriendRequest={async (senderId, recipientId, message) => {
              await client.sendXboxFriendRequest(senderId, recipientId, message);
              await onRefreshXboxLiveOverview();
            }}
            onRespondFriendRequest={async (requestId, actorId, action) => {
              await client.respondXboxFriendRequest(requestId, actorId, action);
              await onRefreshXboxLiveOverview();
            }}
            onCompareAchievements={(profileAId, profileBId) =>
              client.compareXboxAchievements(profileAId, profileBId)
            }
            onRegisterMarketplaceItem={async (req: RegisterMarketplaceItemRequest) => {
              await client.registerMarketplaceItem(req);
              await onRefreshXboxLiveOverview();
            }}
            onAcquireMarketplaceItem={async (profileId, itemId) => {
              await client.acquireMarketplaceItem(profileId, itemId);
              await onRefreshXboxLiveOverview();
            }}
            onStartMarketplaceDownload={async (profileId, itemId) => {
              await client.startMarketplaceDownload(profileId, itemId);
              await onRefreshXboxLiveOverview();
            }}
            onPauseMarketplaceDownload={async (downloadId) => {
              await client.pauseMarketplaceDownload(downloadId);
              await onRefreshXboxLiveOverview();
            }}
            onResumeMarketplaceDownload={async (downloadId) => {
              await client.resumeMarketplaceDownload(downloadId);
              await onRefreshXboxLiveOverview();
            }}
            onCancelMarketplaceDownload={async (downloadId) => {
              await client.cancelMarketplaceDownload(downloadId);
              await onRefreshXboxLiveOverview();
            }}
            onInstallMarketplaceDownload={async (downloadId) => {
              await client.installMarketplaceDownload(downloadId);
              await Promise.all([onRefreshXboxLiveOverview(), onRefreshInstalledThemes()]);
            }}
          />
        ) : null}

        {!selectedGameDetails && section === 'library' ? (
          <LibraryPage
            key={`${bootstrap.settings['theme.active_id'] ?? 'universal-modern'}-${bootstrap.settings['ui.library_default_view'] ?? 'auto'}`}
            consoles={bootstrap.consoles}
            games={bootstrap.games}
            rpcs3Ready={rpcs3Ready}
            readyConsoleSlugs={readyConsoleSlugs}
            defaultView={
              bootstrap.settings['ui.library_default_view'] === 'list'
                ? 'list'
                : bootstrap.settings['ui.library_default_view'] === 'grid'
                  ? 'grid'
                  : bootstrap.settings['theme.active_id'] === 'xmb-inspired'
                    ? 'list'
                    : 'grid'
            }
            activeSession={activeSession}
            onToggleFavorite={onToggleFavorite}
            onOpenGame={onOpenGame}
            onSelectConsole={onOpenConsoleEnvironment}
            onLaunchGame={(gameId) => onLaunchGame(gameId, null)}
          />
        ) : null}

        {!selectedGameDetails && section === 'profile' ? (
          <ProfilePage
            profile={bootstrap.profile}
            statistics={bootstrap.statistics}
            onUpdateProfile={onUpdateProfile}
          />
        ) : null}

        {!selectedGameDetails && section === 'statistics' && statsOverview ? (
          <StatisticsPage
            overview={statsOverview}
            activity={activityItems}
            onFilterActivity={(eventType) => client.listActivityHistory(eventType, 100)}
          />
        ) : null}

        {!selectedGameDetails && section === 'trophies' ? (
          <TrophiesPage
            overview={effectiveTrophyOverview}
            onSyncConsoleTrophies={onSyncConsoleTrophies}
            onOpenGame={onOpenGame}
          />
        ) : null}

        {!selectedGameDetails && section === 'themes' ? <ThemesPage /> : null}

        {!selectedGameDetails && section === 'emulators' ? (
          <EmulatorsPage
            emulators={bootstrap.emulators}
            firmwareRecords={bootstrap.firmwareRecords}
            rpcs3Inspection={bootstrap.rpcs3Inspection}
            emulatorInspections={bootstrap.emulatorInspections}
            onConfigureEmulator={onConfigureEmulator}
            onInspectRpcs3={onInspectRpcs3}
            onInspectEmulator={onInspectEmulator}
            onRegisterFirmware={onRegisterFirmware}
          />
        ) : null}

        {!selectedGameDetails && section === 'settings' ? (
          <SettingsPage
            settings={bootstrap.settings}
            backups={backups}
            appVersion={bootstrap.version}
            transportKind={client.transportKind}
            gamesCount={bootstrap.games.length}
            consolesCount={bootstrap.consoles.length}
            rpcs3Ready={rpcs3Ready}
            onUpdateSetting={onUpdateSetting}
            onCreateBackup={onCreateBackup}
            onInspectBackup={onInspectBackup}
            onRestoreBackup={onRestoreBackup}
            onOpenThemes={() => onSelectSection('themes')}
            onOpenLibrary={() => onSelectSection('library')}
            onOpenEmulators={() => onSelectSection('emulators')}
            onOpenTrophies={() => onSelectSection('trophies')}
          />
        ) : null}
      </AppShell>

      <QuickMenuModal
        open={quickMenuOpen}
        activeSection={section}
        activeSession={activeSession}
        onSelectSection={onSelectSection}
        onStopSession={onStopActiveSession}
        onClose={() => setQuickMenuOpen(false)}
      />
    </ThemeProvider>
  );
}

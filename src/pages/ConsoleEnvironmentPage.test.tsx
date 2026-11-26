import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type {
  ConsoleEnvironmentDto,
  ConsoleProfileOverviewDto,
  ScanSummaryDto,
} from '../types/domain';
import { ConsoleEnvironmentPage } from './ConsoleEnvironmentPage';

function makePs3Env(): ConsoleEnvironmentDto {
  return {
    console: {
      id: 'console-ps3',
      slug: 'ps3',
      name: 'PlayStation 3',
      manufacturer: 'Sony Interactive Entertainment',
      generation: 7,
      releaseYear: 2006,
      phaseStatus: 'phase_1_prepared_phase_4_full',
      notes: 'Prioridade 1 via RPCS3.',
      capabilities: {
        supportedStates: ['FULL_SYSTEM_BOOT', 'ORIGINAL_DASHBOARD', 'DIRECT_GAME_ONLY'],
        features: [
          {
            feature: 'system_boot',
            states: ['FULL_SYSTEM_BOOT'],
            availability: 'requires_user_files',
            verification: 'documented_upstream',
            notes: 'Requer PS3UPDAT.PUP instalada.',
          },
        ],
      },
    },
    emulator: {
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
    environmentMode: 'authentic_system_capable',
    games: [
      {
        id: 'game-ps3-1',
        consoleId: 'console-ps3',
        consoleSlug: 'ps3',
        canonicalKey: 'serial:BLUS30443',
        title: "Demon's Souls",
        description: 'RPG clássico',
        developer: 'FromSoftware',
        publisher: 'Atlus',
        releaseYear: 2009,
        genre: 'Action RPG',
        coverPath: null,
        metadataSource: 'ps3_param_sfo',
        installState: 'registered',
        associatedEmulatorId: 'emu-rpcs3',
        totalPlaytimeSeconds: 3600,
        lastPlayedAt: null,
        completionPercent: 50,
        isFavorite: false,
        versionCount: 1,
      },
    ],
    scanPaths: [
      {
        id: 'sp-1',
        consoleId: 'console-ps3',
        consoleSlug: 'ps3',
        directoryPath: 'D:\\Jogos PS3',
        recursive: true,
        enabled: true,
        lastScannedAt: null,
        createdAt: '2026-11-25T21:00:00Z',
      },
    ],
    settings: [],
    firmwareRecords: [],
    runtimeVerifications: [],
    rpcs3Inspection: {
      configured: false,
      installation: null,
      readiness: null,
      diagnostic: 'RPCS3 ainda não configurado.',
    },
  };
}

function makePs4Env(): ConsoleEnvironmentDto {
  return {
    console: {
      id: 'console-ps4',
      slug: 'ps4',
      name: 'PlayStation 4',
      manufacturer: 'Sony Interactive Entertainment',
      generation: 8,
      releaseYear: 2013,
      phaseStatus: 'planned_phase_5_experimental',
      notes: 'Integração experimental via shadPS4.',
      capabilities: {
        supportedStates: ['EXPERIMENTAL', 'DIRECT_GAME_ONLY'],
        features: [
          {
            feature: 'original_dashboard',
            states: ['UNSUPPORTED'],
            availability: 'unsupported',
            verification: 'documented_upstream',
            notes: 'Orbis OS não é suportado.',
          },
        ],
      },
    },
    emulator: null,
    environmentMode: 'integrated_alternative_only',
    games: [],
    scanPaths: [],
    settings: [],
    firmwareRecords: [],
    runtimeVerifications: [],
    rpcs3Inspection: null,
  };
}

describe('ConsoleEnvironmentPage (independent console experience)', () => {
  it('shows isolated PS3 games, triggers real scanner summary, and never shows fake boot button in Phase 2', async () => {
    const summary: ScanSummaryDto = {
      consoleSlug: 'ps3',
      scannedDirectories: 1,
      scannedFiles: 5,
      gamesAdded: 1,
      versionsAdded: 1,
      skippedExisting: 0,
      errors: [],
    };
    const onScan = vi.fn().mockImplementation(async (_slug, onProgress) => {
      onProgress?.({ event: 'started', data: { consoleSlug: 'ps3', totalDirectories: 1 } });
      onProgress?.({
        event: 'completed',
        data: { scannedFiles: 5, gamesAdded: 1, versionsAdded: 1, skippedExisting: 0 },
      });
      return summary;
    });

    render(
      <ConsoleEnvironmentPage
        environment={makePs3Env()}
        onBack={() => {}}
        onOpenEmulators={() => {}}
        onOpenGame={() => {}}
        onToggleFavorite={async () => {}}
        onAddScanPath={async () => {}}
        onRemoveScanPath={async () => {}}
        onScanLibrary={onScan}
        onUpdateConsoleSetting={async () => {}}
      />
    );

    expect(screen.getByRole('heading', { name: 'PlayStation 3' })).toBeInTheDocument();
    expect(screen.getByText("Demon's Souls")).toBeInTheDocument();
    // When onLaunchSystem is omitted or vsh.self is not ready, XMB launch cannot fire
    expect(
      screen.queryByRole('button', { name: /Iniciar Sistema Original|Iniciar PS3 XMB/i })
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/Este não é o dashboard original do console/i)
    ).not.toBeInTheDocument();

    // Switch to Pastas & Descoberta tab and run scan
    fireEvent.click(screen.getByRole('tab', { name: /Pastas & Descoberta/i }));
    fireEvent.click(screen.getByRole('button', { name: /Escanear Biblioteca/i }));
    await waitFor(() => {
      expect(onScan).toHaveBeenCalledWith('ps3', expect.any(Function));
      expect(screen.getByText(/1 novos jogos/i)).toBeInTheDocument();
    });
  });

  it('displays permanent Integrated Alternative banner for PS4/Xbox 360 consoles', () => {
    render(
      <ConsoleEnvironmentPage
        environment={makePs4Env()}
        onBack={() => {}}
        onOpenEmulators={() => {}}
        onOpenGame={() => {}}
        onToggleFavorite={async () => {}}
        onAddScanPath={async () => {}}
        onRemoveScanPath={async () => {}}
        onScanLibrary={async () => ({
          consoleSlug: 'ps4',
          scannedDirectories: 0,
          scannedFiles: 0,
          gamesAdded: 0,
          versionsAdded: 0,
          skippedExisting: 0,
          errors: [],
        })}
        onUpdateConsoleSetting={async () => {}}
      />
    );

    expect(
      screen.getByText(/Ambiente Integrado do Hub — Este não é o dashboard original do console/i)
    ).toBeInTheDocument();
  });

  it('renders real PS3 profile provenance, local users, XMB launch when ready, and direct game play', async () => {
    const readyEnv = makePs3Env();
    readyEnv.rpcs3Inspection = {
      configured: true,
      installation: {
        emulatorSlug: 'rpcs3',
        executablePath: 'D:\\RPCS3\\rpcs3.exe',
        rootDir: 'D:\\RPCS3',
        detectedVersion: 'RPCS3 v0.0.34',
        isValid: true,
        issues: [],
      },
      readiness: {
        firmwarePackageValidated: true,
        firmwareSha256: 'abc123',
        systemFilesPresent: true,
        commandBuildable: true,
        xmbRuntimeConfirmed: false,
        generatedCommand: {
          executable: 'D:\\RPCS3\\rpcs3.exe',
          args: ['--no-gui', 'D:\\RPCS3\\dev_flash\\vsh\\module\\vsh.self'],
          workingDir: 'D:\\RPCS3',
        },
        notes: [],
      },
      diagnostic: 'Pronto para iniciar PS3 XMB.',
    };

    const profileOverview: ConsoleProfileOverviewDto = {
      consoleSlug: 'ps3',
      consoleName: 'PlayStation 3',
      environmentMode: 'authentic_system_capable',
      profile: {
        id: 'cp-1',
        consoleId: 'console-ps3',
        consoleSlug: 'ps3',
        emulatorId: 'emu-rpcs3',
        emulatorSlug: 'rpcs3',
        emulatorStatus: 'available',
        detectedEmulatorVersion: 'RPCS3 v0.0.34',
        detectedFirmwareVersion: '4.91',
        emulatorRootDir: 'D:\\RPCS3',
        nativeSaveCount: 5,
        nativeTrophyDirPresent: true,
        trophySyncReadiness: 'phase4_planned',
        nativeMetadataJson: '{}',
        syncStatus: 'synced',
        syncDiagnostics: '',
        lastSyncedAt: '2026-11-25T22:00:00Z',
        updatedAt: '2026-11-25T22:00:00Z',
      },
      localUsers: [
        {
          id: 'clu-1',
          consoleId: 'console-ps3',
          consoleSlug: 'ps3',
          nativeUserKey: '00000001',
          displayName: 'ClemsonPS3',
          sourcePath: 'D:\\RPCS3\\dev_hdd0\\home\\00000001',
          availabilityStatus: 'available',
          linkedProfileId: 'profile-default',
          firstDetectedAt: '2026-11-25T21:00:00Z',
          lastSeenAt: '2026-11-25T22:00:00Z',
        },
      ],
      emulatorStatus: { value: 'available', origin: 'native_platform', notes: null },
      emulatorVersion: { value: 'RPCS3 v0.0.34', origin: 'native_platform', notes: null },
      firmwareVersion: { value: '4.91', origin: 'native_platform', notes: null },
      emulatorRootDir: { value: 'D:\\RPCS3', origin: 'native_platform', notes: null },
      nativeSaveCount: { value: 5, origin: 'native_platform', notes: null },
      trophyReadiness: {
        value: 'phase4_planned',
        origin: 'native_platform',
        notes: 'Leitura real de troféus planejada para a Fase 4.',
      },
      hubStats: {
        totalPlaytimeSeconds: 3600,
        totalSessions: 2,
        gamesTotal: 1,
        gamesAvailable: 1,
        gamesMissingOnDisk: 0,
        mostPlayed: [],
        recentlyPlayed: [],
      },
      recentSessions: [],
    };

    const onLaunchSystem = vi.fn().mockResolvedValue(undefined);
    const onLaunchGame = vi.fn().mockResolvedValue(undefined);
    const onSyncProfile = vi.fn().mockResolvedValue({
      consoleSlug: 'ps3',
      trigger: 'manual',
      syncStatus: 'synced',
      emulatorStatus: 'available',
      localUsersDetected: 1,
      localUsersMarkedMissing: 0,
      gamesDiscovered: 0,
      versionsAvailable: 1,
      versionsMarkedMissing: 0,
      coversImported: 0,
      diagnostics: [],
      syncedAt: '2026-11-25T22:10:00Z',
    });

    render(
      <ConsoleEnvironmentPage
        environment={readyEnv}
        consoleProfile={profileOverview}
        onBack={() => {}}
        onOpenEmulators={() => {}}
        onOpenGame={() => {}}
        onToggleFavorite={async () => {}}
        onAddScanPath={async () => {}}
        onRemoveScanPath={async () => {}}
        onScanLibrary={async () => ({
          consoleSlug: 'ps3',
          scannedDirectories: 0,
          scannedFiles: 0,
          gamesAdded: 0,
          versionsAdded: 0,
          skippedExisting: 0,
          errors: [],
        })}
        onUpdateConsoleSetting={async () => {}}
        onSyncProfile={onSyncProfile}
        onLaunchSystem={onLaunchSystem}
        onLaunchGame={onLaunchGame}
      />
    );

    // Real firmware & native/hub separation visible in profile summary
    expect(screen.getByText('4.91')).toBeInTheDocument();
    expect(screen.getByText(/5 diretório\(s\)/i)).toBeInTheDocument();

    // Launch XMB & Direct Game Boot wired cleanly
    fireEvent.click(screen.getByRole('button', { name: /Iniciar PS3 XMB/i }));
    await waitFor(() => expect(onLaunchSystem).toHaveBeenCalledWith('ps3'));

    fireEvent.click(screen.getByRole('button', { name: /^Jogar$/i }));
    await waitFor(() => expect(onLaunchGame).toHaveBeenCalledWith('game-ps3-1', null));

    fireEvent.click(screen.getByRole('button', { name: /Sincronizar Agora/i }));
    await waitFor(() => expect(onSyncProfile).toHaveBeenCalledWith('ps3'));

    // Real local users live cleanly in dedicated tab separated from console identity
    fireEvent.click(screen.getByRole('tab', { name: /Perfil & Usuários Locais/i }));
    expect(screen.getByText('ClemsonPS3')).toBeInTheDocument();
    expect(screen.getByText(/\(00000001\)/)).toBeInTheDocument();
  });

  it('enables Xbox 360 direct game launch via Xenia Canary, keeps permanent Alternative Mode banner, and exposes optional dash.xex only when validated', async () => {
    const xbox360Env: ConsoleEnvironmentDto = {
      console: {
        id: 'console-xbox360',
        slug: 'xbox360',
        name: 'Xbox 360',
        manufacturer: 'Microsoft',
        generation: 7,
        releaseYear: 2005,
        phaseStatus: 'phase_5_live',
        notes: 'Xbox 360 via Xenia Canary.',
        capabilities: {
          supportedStates: ['DIRECT_GAME_ONLY', 'PARTIAL_DASHBOARD'],
          features: [],
        },
      },
      emulator: {
        id: 'emu-xenia-canary',
        slug: 'xenia-canary',
        name: 'Xenia Canary',
        consoleId: 'console-xbox360',
        consoleSlug: 'xbox360',
        executablePath: 'D:\\Xenia\\xenia_canary.exe',
        configPath: null,
        detectedVersion: 'canary@live1234',
        integrationPhase: 'phase_5_live',
        capabilities: {
          supportedStates: ['DIRECT_GAME_ONLY', 'PARTIAL_DASHBOARD'],
          features: [],
        },
      },
      environmentMode: 'integrated_alternative_only',
      games: [
        {
          id: 'game-360-1',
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
      scanPaths: [],
      settings: [],
      firmwareRecords: [],
      runtimeVerifications: [],
      rpcs3Inspection: null,
      emulatorInspection: {
        emulatorSlug: 'xenia-canary',
        consoleSlug: 'xbox360',
        configured: true,
        installation: {
          emulatorSlug: 'xenia-canary',
          executablePath: 'D:\\Xenia\\xenia_canary.exe',
          rootDir: 'D:\\Xenia',
          detectedVersion: 'canary@live1234',
          isValid: true,
          issues: [],
        },
        readiness: {
          firmwarePackageValidated: true,
          firmwareSha256: 'def456',
          systemFilesPresent: true,
          commandBuildable: true,
          xmbRuntimeConfirmed: false,
          generatedCommand: {
            executable: 'D:\\Xenia\\xenia_canary.exe',
            args: ['D:\\Xenia\\dash.xex', '--fullscreen=true'],
            workingDir: 'D:\\Xenia',
          },
          notes: [],
        },
        diagnostic: 'Xenia Canary pronto.',
      },
    };

    const onLaunchSystem = vi.fn().mockResolvedValue(undefined);
    const onLaunchGame = vi.fn().mockResolvedValue(undefined);

    render(
      <ConsoleEnvironmentPage
        environment={xbox360Env}
        onBack={() => {}}
        onOpenEmulators={() => {}}
        onOpenGame={() => {}}
        onToggleFavorite={async () => {}}
        onAddScanPath={async () => {}}
        onRemoveScanPath={async () => {}}
        onScanLibrary={async () => ({
          consoleSlug: 'xbox360',
          scannedDirectories: 0,
          scannedFiles: 0,
          gamesAdded: 0,
          versionsAdded: 0,
          skippedExisting: 0,
          errors: [],
        })}
        onUpdateConsoleSetting={async () => {}}
        onLaunchSystem={onLaunchSystem}
        onLaunchGame={onLaunchGame}
      />
    );

    // Permanent honest Alternative Mode banner MUST remain visible
    expect(
      screen.getByText(/Ambiente Integrado do Hub — Este não é o dashboard original do console/i)
    ).toBeInTheDocument();

    // Direct game boot works via Xenia Canary (not hardcoded to RPCS3!)
    fireEvent.click(screen.getByRole('button', { name: /^Jogar$/i }));
    await waitFor(() => expect(onLaunchGame).toHaveBeenCalledWith('game-360-1', null));
    expect(screen.getByText(/via Xenia Canary/i)).toBeInTheDocument();

    // Optional PARTIAL_DASHBOARD button launches dash.xex when validated and is focus-default primary
    const dashBtn = screen.getByRole('button', { name: /Dashboard Parcial \(dash\.xex\)/i });
    expect(dashBtn).toHaveAttribute('data-focus-default', 'true');
    fireEvent.click(dashBtn);
    await waitFor(() => expect(onLaunchSystem).toHaveBeenCalledWith('xbox360'));

    // Emulator & Verifications tab shows Xbox 360 ReadinessTracker
    fireEvent.click(screen.getByRole('tab', { name: /Emulador & Verificações/i }));
    expect(screen.getByText(/Dashboard Parcial \(dash\.xex · Opcional/i)).toBeInTheDocument();
  });

  it('displays Xbox 360 pre-boot dashboard diagnostics, crash summary, and ConfirmDialog-guarded .toml preset apply', async () => {
    const xbox360Env: ConsoleEnvironmentDto = {
      console: {
        id: 'console-xbox360',
        slug: 'xbox360',
        name: 'Xbox 360',
        manufacturer: 'Microsoft',
        generation: 7,
        releaseYear: 2005,
        phaseStatus: 'phase_5_live',
        notes: 'Xbox 360 via Xenia Canary.',
        capabilities: {
          supportedStates: ['DIRECT_GAME_ONLY', 'PARTIAL_DASHBOARD'],
          features: [],
        },
      },
      emulator: {
        id: 'emu-xenia-canary',
        slug: 'xenia-canary',
        name: 'Xenia Canary',
        consoleId: 'console-xbox360',
        consoleSlug: 'xbox360',
        executablePath: 'D:\\Xenia\\xenia_canary.exe',
        configPath: 'D:\\Xenia\\xenia-canary.config.toml',
        detectedVersion: 'canary_experimental@2da251989',
        integrationPhase: 'phase_5_live',
        capabilities: {
          supportedStates: ['DIRECT_GAME_ONLY', 'PARTIAL_DASHBOARD'],
          features: [],
        },
      },
      environmentMode: 'integrated_alternative_only',
      games: [],
      scanPaths: [],
      settings: [],
      firmwareRecords: [],
      runtimeVerifications: [],
      rpcs3Inspection: null,
      emulatorInspection: {
        emulatorSlug: 'xenia-canary',
        consoleSlug: 'xbox360',
        configured: true,
        installation: {
          emulatorSlug: 'xenia-canary',
          executablePath: 'D:\\Xenia\\xenia_canary.exe',
          rootDir: 'D:\\Xenia',
          detectedVersion: 'canary_experimental@2da251989',
          isValid: true,
          issues: [],
        },
        readiness: null,
        diagnostic: 'Xenia Canary pronto.',
      },
    };

    const onApply = vi.fn().mockResolvedValue({
      configPath: 'D:\\Xenia\\xenia-canary.config.toml',
      backupPath: 'D:\\Xenia\\xenia-canary.config.toml.bak.123',
      updatedKeys: ['kernel_build_version=1888', 'protect_zero=false'],
    });

    render(
      <ConsoleEnvironmentPage
        environment={xbox360Env}
        xbox360Diagnostics={{
          emulatorBuildVariant: 'Xenia Canary',
          emulatorVersion: 'canary_experimental@2da251989',
          configPath: 'D:\\Xenia\\xenia-canary.config.toml',
          dashPath: 'D:\\Xenia\\dash\\dash.xex',
          dashVersion: '2.0.1888.0',
          dashBuildNumber: 1888,
          dashGeneration: 'Blades',
          hasXamModule: false,
          hasHudModule: false,
          foundXzpFiles: ['shrdres.xzp'],
          foundFontFiles: [],
          missingRecommendedFiles: ['xam.xex', 'XenonJKLatin.xtt'],
          configKernelBuildVersion: 1888,
          configProtectZero: true,
          configGuideButton: true,
          configMountCache: true,
          configAllowAvatarInitialization: false,
          windowsGamebarInterceptingGuide: true,
          lastCrashSummary: 'Access violation (read) at 0x0000000100000008',
          lastExitIntent: null,
          warnings: ['Faltam arquivos de flash da dashboard (xam.xex e fontes .xtt).'],
          recommendedConfigChanges: ['protect_zero = false', 'allow_avatar_initialization = true'],
        }}
        onBack={() => {}}
        onOpenEmulators={() => {}}
        onOpenGame={() => {}}
        onToggleFavorite={async () => {}}
        onAddScanPath={async () => {}}
        onRemoveScanPath={async () => {}}
        onScanLibrary={async () => ({
          consoleSlug: 'xbox360',
          scannedDirectories: 0,
          scannedFiles: 0,
          gamesAdded: 0,
          versionsAdded: 0,
          skippedExisting: 0,
          errors: [],
        })}
        onUpdateConsoleSetting={async () => {}}
        onApplyXeniaDashboardConfig={onApply}
      />
    );

    fireEvent.click(screen.getByRole('tab', { name: /Emulador & Verificações/i }));
    expect(screen.getByText(/Auditoria Pré-Boot da Dashboard Xbox 360/i)).toBeInTheDocument();
    expect(screen.getByText(/Blades · v2\.0\.1888\.0/i)).toBeInTheDocument();
    expect(screen.getByText(/Access violation \(read\) at 0x0000000100000008/i)).toBeInTheDocument();
    expect(screen.getByText(/Interceptado pela Game Bar/i)).toBeInTheDocument();

    // Must require explicit ConfirmDialog confirmation before modifying .toml
    fireEvent.click(screen.getByRole('button', { name: /Aplicar Ajustes Recomendados no \.toml/i }));
    expect(onApply).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: /Criar Backup \.bak e Aplicar/i }));
    await waitFor(() => expect(onApply).toHaveBeenCalledWith(true, true));
    expect(screen.getByText(/Backup criado em:/i)).toBeInTheDocument();

    // Settings tab must default Xbox 360 Guide button mode to native_console
    fireEvent.click(screen.getByRole('tab', { name: /Configurações do Console/i }));
    const guideSelect = screen.getByLabelText(/Botão Xbox \(Guide\) durante a sessão/i) as HTMLSelectElement;
    expect(guideSelect.value).toBe('native_console');
  });
});

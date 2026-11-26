import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { ActiveSessionSnapshot } from '../types/domain';
import { ConsoleBootCurtain } from './ConsoleBootCurtain';

const baseSession: ActiveSessionSnapshot = {
  phase: 'launching',
  sessionId: null,
  target: { kind: 'system_boot', consoleSlug: 'ps3' },
  consoleSlug: 'ps3',
  gameId: null,
  gameTitle: 'PlayStation 3',
  emulatorSlug: 'rpcs3',
  pid: 4242,
  startedAt: '2026-11-26T09:30:00Z',
  lastHeartbeatAt: '2026-11-26T09:30:00Z',
  elapsedSeconds: 0,
};

describe('ConsoleBootCurtain (seamless console entry & return transition)', () => {
  it('renders nothing when session phase is idle', () => {
    const { container } = render(
      <ConsoleBootCurtain
        session={{ ...baseSession, phase: 'idle' }}
        handoffComplete={false}
        onStopSession={async () => {}}
      />
    );
    expect(container.firstChild).toBeNull();
  });

  it('transitions cleanly across launching, handoff-complete resume veil, and exiting states', async () => {
    const onResume = vi.fn().mockResolvedValue(undefined);
    const onStop = vi.fn().mockResolvedValue(undefined);

    const { rerender } = render(
      <ConsoleBootCurtain
        session={baseSession}
        consoleName="PlayStation 3"
        playerName="Player 1"
        handoffComplete={false}
        onResumeConsole={onResume}
        onStopSession={onStop}
      />
    );

    expect(screen.getByRole('status', { name: 'Sessão ativa do emulador' })).toBeInTheDocument();
    expect(screen.getByText(/Preparando ambiente do PlayStation 3/i)).toBeInTheDocument();
    expect(screen.getByText(/PID 4242/i)).toBeInTheDocument();

    // Once handoff completes and user switches back, shows Retomar Console + Encerrar Sessão
    rerender(
      <ConsoleBootCurtain
        session={{ ...baseSession, phase: 'running', elapsedSeconds: 95 }}
        consoleName="PlayStation 3"
        playerName="Player 1"
        handoffComplete
        onResumeConsole={onResume}
        onStopSession={onStop}
      />
    );
    expect(screen.getByText(/PlayStation 3 em execução/i)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /Retomar Console/i }));
    await waitFor(() => expect(onResume).toHaveBeenCalledTimes(1));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Encerrar Sessão/i })).not.toBeDisabled()
    );
    fireEvent.click(screen.getByRole('button', { name: /Encerrar Sessão/i }));
    await waitFor(() => expect(onStop).toHaveBeenCalledTimes(1));

    // On exit, shows seamless return curtain
    rerender(
      <ConsoleBootCurtain
        session={{ ...baseSession, phase: 'exiting' }}
        consoleName="PlayStation 3"
        handoffComplete={false}
        onResumeConsole={onResume}
        onStopSession={onStop}
      />
    );
    expect(screen.getByText(/Retornando ao Universal Console Hub/i)).toBeInTheDocument();
  });

  it('renders honest Xbox 360 direct game and optional dash.xex partial dashboard copy', () => {
    const { rerender } = render(
      <ConsoleBootCurtain
        session={{
          ...baseSession,
          phase: 'running',
          target: { kind: 'system_boot', consoleSlug: 'xbox360' },
          consoleSlug: 'xbox360',
          emulatorSlug: 'xenia-canary',
          gameTitle: 'Dashboard Parcial Xbox 360 (dash.xex)',
        }}
        consoleName="Xbox 360"
        handoffComplete={false}
        onStopSession={async () => {}}
      />
    );

    expect(screen.getByText('Xbox 360')).toBeInTheDocument();
    expect(screen.getByText(/Iniciando dashboard parcial \(dash\.xex\)/i)).toBeInTheDocument();
    expect(screen.getByText(/Botão Xbox dedicado ao Guide nativo do Xbox 360/i)).toBeInTheDocument();
    expect(screen.getByText(/XENIA CANARY · PID 4242/i)).toBeInTheDocument();

    rerender(
      <ConsoleBootCurtain
        session={{
          ...baseSession,
          phase: 'running',
          target: { kind: 'direct_game_boot', consoleSlug: 'xbox360', gameId: 'g-halo3', gameVersionId: null },
          consoleSlug: 'xbox360',
          emulatorSlug: 'xenia-canary',
          gameId: 'g-halo3',
          gameTitle: 'Halo 3',
        }}
        consoleName="Xbox 360"
        handoffComplete={false}
        onStopSession={async () => {}}
      />
    );

    expect(screen.getByRole('heading', { name: 'Halo 3' })).toBeInTheDocument();
    expect(screen.getByText(/Transferindo vídeo e controle para o jogo/i)).toBeInTheDocument();
  });

  it('renders controller-navigable Hub Session Guide Overlay with real profile, dashboard return, and game switcher', async () => {
    const onResume = vi.fn().mockResolvedValue(undefined);
    const onSwitchToGame = vi.fn().mockResolvedValue(undefined);
    const onSwitchToDashboard = vi.fn().mockResolvedValue(undefined);
    const onStop = vi.fn().mockResolvedValue(undefined);

    render(
      <ConsoleBootCurtain
        session={{
          ...baseSession,
          phase: 'running',
          target: {
            kind: 'direct_game_boot',
            consoleSlug: 'xbox360',
            gameId: 'g-halo3',
            gameVersionId: null,
          },
          consoleSlug: 'xbox360',
          emulatorSlug: 'xenia-canary',
          gameId: 'g-halo3',
          gameTitle: 'Halo 3',
          elapsedSeconds: 120,
        }}
        consoleName="Xbox 360"
        nativeUserName="clemson rpg"
        canBootDashboard
        consoleGames={[
          {
            id: 'g-halo3',
            consoleId: 'console-xbox360',
            consoleSlug: 'xbox360',
            canonicalKey: 'serial:4D5307E6',
            title: 'Halo 3',
            description: '',
            developer: null,
            publisher: null,
            releaseYear: 2007,
            genre: null,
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
          {
            id: 'g-forza4',
            consoleId: 'console-xbox360',
            consoleSlug: 'xbox360',
            canonicalKey: 'serial:4D530910',
            title: 'Forza Motorsport 4',
            description: '',
            developer: null,
            publisher: null,
            releaseYear: 2011,
            genre: null,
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
        ]}
        handoffComplete
        guideOverlayOpen
        onResumeConsole={onResume}
        onSwitchToGame={onSwitchToGame}
        onSwitchToDashboard={onSwitchToDashboard}
        onStopSession={onStop}
      />
    );

    expect(screen.getByText(/Painel de Sessão do Hub · Halo 3/i)).toBeInTheDocument();
    expect(screen.getByText('clemson rpg')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Voltar para Dashboard \(dash\.xex\)/i }));
    await waitFor(() => expect(onSwitchToDashboard).toHaveBeenCalledTimes(1));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Forza Motorsport 4/i })).not.toBeDisabled()
    );

    fireEvent.click(screen.getByRole('button', { name: /Forza Motorsport 4/i }));
    await waitFor(() => expect(onSwitchToGame).toHaveBeenCalledWith('g-forza4'));
  });
});

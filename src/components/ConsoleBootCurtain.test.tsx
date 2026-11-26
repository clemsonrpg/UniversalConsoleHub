import { fireEvent, render, screen } from '@testing-library/react';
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

  it('transitions cleanly across launching, handoff-complete resume veil, and exiting states', () => {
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
    expect(onResume).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole('button', { name: /Encerrar Sessão/i }));
    expect(onStop).toHaveBeenCalledTimes(1);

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
});

import { useEffect, useState, type CSSProperties } from 'react';
import { Clock, Play, Square, User } from 'lucide-react';
import { resolveCoverAssetUrl } from '../api/tauriClient';
import { ConsoleArtwork, getPlatformVisualMeta } from './ConsoleArtwork';
import { GameCoverArt } from './GameCoverArt';
import type { ActiveSessionSnapshot } from '../types/domain';
import styles from './ConsoleBootCurtain.module.css';

function formatClock(totalSeconds: number): string {
  const safe = Math.max(0, Math.floor(totalSeconds));
  const h = Math.floor(safe / 3600);
  const m = Math.floor((safe % 3600) / 60);
  const s = safe % 60;
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

export interface ConsoleBootCurtainProps {
  session: ActiveSessionSnapshot;
  consoleName?: string;
  gameCoverPath?: string | null;
  playerName?: string;
  handoffComplete: boolean;
  onResumeConsole?: () => Promise<void>;
  onStopSession: () => Promise<void>;
}

/**
 * Seamless full-screen obsidian transition curtain bridging Universal Console Hub and real
 * native console execution (eliminating raw Windows desktop flashes and emulator chrome).
 * 100% original Universal Console Hub aesthetic — never fabricates proprietary OS boot screens.
 */
export function ConsoleBootCurtain({
  session,
  consoleName,
  gameCoverPath = null,
  playerName,
  handoffComplete,
  onResumeConsole,
  onStopSession,
}: ConsoleBootCurtainProps) {
  const [stopping, setStopping] = useState(false);
  const [resuming, setResuming] = useState(false);
  const [tickSeconds, setTickSeconds] = useState(session.elapsedSeconds);

  useEffect(() => {
    setTickSeconds(session.elapsedSeconds);
    if (session.phase !== 'running') return;
    const id = window.setInterval(() => {
      setTickSeconds((prev) => prev + 1);
    }, 1000);
    return () => window.clearInterval(id);
  }, [session.phase, session.elapsedSeconds, session.startedAt]);

  useEffect(() => {
    if (session.phase === 'idle') {
      setStopping(false);
      setResuming(false);
    }
  }, [session.phase]);

  if (session.phase === 'idle') return null;

  const slug = session.consoleSlug ?? 'ps3';
  const meta = getPlatformVisualMeta(slug);
  const isSystemBoot = session.target?.kind === 'system_boot' || !session.gameId;
  const fallbackConsoleNames: Record<string, string> = {
    ps3: 'PlayStation 3',
    ps2: 'PlayStation 2',
    wii: 'Nintendo Wii',
    xbox: 'Xbox Original',
    xbox360: 'Xbox 360',
    ps4: 'PlayStation 4',
  };
  const resolvedConsoleName = consoleName ?? fallbackConsoleNames[slug] ?? slug.toUpperCase();
  const displayTitle = isSystemBoot
    ? resolvedConsoleName
    : session.gameTitle ?? resolvedConsoleName;
  const coverUrl = !isSystemBoot ? resolveCoverAssetUrl(gameCoverPath) : null;
  const formattedEmulatorLabel = session.emulatorSlug
    ? session.emulatorSlug.replace(/-/g, ' ').toUpperCase()
    : 'CONSOLE';

  const isExiting = session.phase === 'exiting';
  const isPausedOverlay = session.phase === 'running' && handoffComplete;

  const statusHeadline = isExiting
    ? 'Retornando ao Universal Console Hub...'
    : isPausedOverlay
      ? `${displayTitle} em execução`
      : session.phase === 'launching'
        ? `Preparando ambiente do ${resolvedConsoleName}...`
        : isSystemBoot
          ? slug === 'xbox360'
            ? 'Iniciando dashboard parcial (dash.xex) em tela cheia...'
            : 'Iniciando sistema original em tela cheia...'
          : 'Transferindo vídeo e controle para o jogo...';

  const statusSubcopy = isExiting
    ? 'Sincronizando perfil, tempo de jogo e troféus automaticamente.'
    : isPausedOverlay
      ? 'O console continua em execução em segundo plano. Retome ou encerre a sessão com segurança.'
      : 'Segure View + Menu (2s) no controle ou feche o console a qualquer momento para retornar ao Hub.';

  const handleStop = async () => {
    setStopping(true);
    try {
      await onStopSession();
    } finally {
      setStopping(false);
    }
  };

  const handleResume = async () => {
    if (!onResumeConsole) return;
    setResuming(true);
    try {
      await onResumeConsole();
    } finally {
      setResuming(false);
    }
  };

  return (
    <section
      className={styles.curtain}
      style={
        {
          '--boot-accent': meta.accentHex,
          '--boot-glow': meta.glowRgba,
        } as CSSProperties
      }
      role="status"
      aria-live="polite"
      aria-label="Sessão ativa do emulador"
      data-focus-scope="modal"
    >
      {coverUrl ? (
        <div
          className={styles.coverBackdrop}
          style={{ backgroundImage: `url("${coverUrl}")` }}
          aria-hidden="true"
        />
      ) : null}
      <div className={styles.ambientGlow} aria-hidden="true" />
      <div className={styles.vignette} aria-hidden="true" />

      <div className={styles.centerStage}>
        <div className={styles.visualFrame} aria-hidden="true">
          {!isSystemBoot ? (
            <div className={styles.gamePosterFrame}>
              <GameCoverArt
                title={displayTitle}
                consoleSlug={slug}
                coverPath={gameCoverPath}
                decorativeFallback={false}
              />
            </div>
          ) : (
            <div className={styles.hardwareFrame}>
              <ConsoleArtwork slug={slug} variant="hero" />
            </div>
          )}
        </div>

        <div className={styles.copyBlock}>
          <span className={styles.platformEyebrow}>
            <span className={styles.pulseDot} aria-hidden="true" />
            <span>
              {isSystemBoot ? `${meta.shortCode} · ${meta.eraTag}` : `${resolvedConsoleName}`}
            </span>
          </span>

          <h2 className={styles.headline}>{displayTitle}</h2>
          <p className={styles.statusText}>{statusHeadline}</p>
          <p className={styles.subcopy}>{statusSubcopy}</p>

          {!isPausedOverlay ? (
            <div className={styles.beamTrack} aria-hidden="true">
              <div className={styles.beamFill} />
            </div>
          ) : (
            <div className={styles.sessionStats}>
              {playerName ? (
                <span className={styles.statChip}>
                  <User size={13} aria-hidden="true" />
                  {playerName}
                </span>
              ) : null}
              <span className={styles.statChip}>
                <Clock size={13} aria-hidden="true" />
                {formatClock(tickSeconds)}
              </span>
            </div>
          )}

          <div className={styles.actions}>
            {isPausedOverlay && onResumeConsole ? (
              <button
                type="button"
                className={styles.btnPrimary}
                data-focus-default="true"
                disabled={resuming || stopping}
                onClick={() => void handleResume()}
              >
                <Play size={15} fill="currentColor" aria-hidden="true" />
                <span>{resuming ? 'Retomando...' : 'Retomar Console'}</span>
              </button>
            ) : null}

            <button
              type="button"
              className={styles.btnStop}
              data-focus-default={!isPausedOverlay ? 'true' : undefined}
              disabled={stopping || isExiting || session.phase === 'launching'}
              onClick={() => void handleStop()}
            >
              <Square size={13} aria-hidden="true" />
              <span>{stopping ? 'Encerrando...' : 'Encerrar Sessão'}</span>
            </button>
          </div>
        </div>
      </div>

      <footer className={styles.footnote}>
        <span>Universal Console Hub · Transição direta em tela cheia</span>
        <span>
          {formattedEmulatorLabel}
          {session.pid ? ` · PID ${session.pid}` : ''}
          {session.phase === 'running' ? ` · ${formatClock(tickSeconds)}` : ''}
        </span>
      </footer>
    </section>
  );
}

import { useEffect, useState, type CSSProperties } from 'react';
import { Clock, Gamepad2, Play, Square, Tv, User } from 'lucide-react';
import { resolveCoverAssetUrl } from '../api/tauriClient';
import { ConsoleArtwork, getPlatformVisualMeta } from './ConsoleArtwork';
import { GameCoverArt } from './GameCoverArt';
import type { ActiveSessionSnapshot, GameRecord } from '../types/domain';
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
  nativeUserName?: string | null;
  nativeUserAvatarPath?: string | null;
  xboxLiveGamerscore?: number | null;
  xboxLiveGoldActive?: boolean;
  consoleGames?: GameRecord[];
  canBootDashboard?: boolean;
  handoffComplete: boolean;
  guideOverlayOpen?: boolean;
  onResumeConsole?: () => Promise<void>;
  onSwitchToGame?: (gameId: string) => Promise<void>;
  onSwitchToDashboard?: () => Promise<void>;
  onStopSession: () => Promise<void>;
}

/**
 * Seamless full-screen obsidian transition curtain & controller-navigable Universal Console Hub
 * session overlay bridging Hub and real native console execution.
 * 100% original Universal Console Hub aesthetic — never fabricates proprietary OS boot screens or Guides.
 */
export function ConsoleBootCurtain({
  session,
  consoleName,
  gameCoverPath = null,
  playerName,
  nativeUserName = null,
  nativeUserAvatarPath = null,
  xboxLiveGamerscore = null,
  xboxLiveGoldActive = false,
  consoleGames = [],
  canBootDashboard = false,
  handoffComplete,
  guideOverlayOpen = false,
  onResumeConsole,
  onSwitchToGame,
  onSwitchToDashboard,
  onStopSession,
}: ConsoleBootCurtainProps) {
  const [stopping, setStopping] = useState(false);
  const [resuming, setResuming] = useState(false);
  const [switchingTarget, setSwitchingTarget] = useState<string | null>(null);
  const [switchError, setSwitchError] = useState<string | null>(null);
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
      setSwitchingTarget(null);
      setSwitchError(null);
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
  const nativeAvatarUrl = resolveCoverAssetUrl(nativeUserAvatarPath);
  const displayProfileLabel = nativeUserName ?? playerName ?? null;
  const formattedEmulatorLabel = session.emulatorSlug
    ? session.emulatorSlug.replace(/-/g, ' ').toUpperCase()
    : 'CONSOLE';

  const isExiting = session.phase === 'exiting';
  const isPausedOverlay = session.phase === 'running' && (handoffComplete || guideOverlayOpen);
  const availableSwitchGames = consoleGames
    .filter((g) => g.installState !== 'missing_files' && g.id !== session.gameId)
    .slice(0, 6);
  const isBusyAction = stopping || resuming || switchingTarget !== null;

  const statusHeadline = isExiting
    ? isSystemBoot
      ? 'Desligando console e retornando ao Universal Console Hub...'
      : 'Retornando ao Universal Console Hub...'
    : guideOverlayOpen
      ? `Painel de Sessão do Hub · ${displayTitle}`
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
    ? 'Salvando estado do console e sincronizando perfil, tempo de jogo e troféus automaticamente.'
    : isPausedOverlay
      ? slug === 'xbox360'
        ? 'Controle do Universal Console Hub ativo sem interromper o console. Pressione B ou Retomar Console para voltar ao Xbox 360.'
        : 'Controle do Universal Console Hub ativo sem interromper o emulador. Use o botão Xbox Guide ou B para retomar, troque de título pelo controle ou encerre a sessão.'
      : slug === 'xbox360'
        ? 'Preparando shaders e sistema em tela cheia. Botão Xbox dedicado ao Guide nativo do Xbox 360 — desligue pelo próprio console para voltar ao Hub (ou segure View + Menu por 2s).'
        : 'Pressione o botão Xbox Guide no controle para abrir o painel de sessão ou segure View + Menu (2s) para retornar ao Hub.';

  const handleStop = async () => {
    setSwitchError(null);
    setStopping(true);
    try {
      await onStopSession();
    } finally {
      setStopping(false);
    }
  };

  const handleResume = async () => {
    if (!onResumeConsole) return;
    setSwitchError(null);
    setResuming(true);
    try {
      await onResumeConsole();
    } finally {
      setResuming(false);
    }
  };

  const handleSwitchGame = async (gameId: string) => {
    if (!onSwitchToGame) return;
    setSwitchError(null);
    setSwitchingTarget(gameId);
    try {
      await onSwitchToGame(gameId);
    } catch (err) {
      setSwitchError(String(err));
    } finally {
      setSwitchingTarget(null);
    }
  };

  const handleSwitchDashboard = async () => {
    if (!onSwitchToDashboard) return;
    setSwitchError(null);
    setSwitchingTarget('__dashboard__');
    try {
      await onSwitchToDashboard();
    } catch (err) {
      setSwitchError(String(err));
    } finally {
      setSwitchingTarget(null);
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
              {guideOverlayOpen
                ? `PAINEL DE SESSÃO · ${resolvedConsoleName.toUpperCase()}`
                : isSystemBoot
                  ? `${meta.shortCode} · ${meta.eraTag}`
                  : `${resolvedConsoleName}`}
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
              {displayProfileLabel ? (
                <span className={styles.statChip}>
                  {nativeAvatarUrl ? (
                    <img
                      src={nativeAvatarUrl}
                      alt=""
                      className={styles.statAvatar}
                    />
                  ) : (
                    <User size={13} aria-hidden="true" />
                  )}
                  <span>{displayProfileLabel}</span>
                </span>
              ) : null}
              {slug === 'xbox360' && xboxLiveGamerscore !== null ? (
                <span className={styles.statChip}>
                  <span>{xboxLiveGamerscore}G</span>
                  {xboxLiveGoldActive ? <span>· Gold Virtual</span> : null}
                </span>
              ) : null}
              <span className={styles.statChip}>
                <Clock size={13} aria-hidden="true" />
                {formatClock(tickSeconds)}
              </span>
            </div>
          )}

          {switchError ? (
            <div className={styles.switchError} role="alert">
              {switchError}
            </div>
          ) : null}

          <div className={styles.actions}>
            {isPausedOverlay && onResumeConsole ? (
              <button
                type="button"
                className={styles.btnPrimary}
                data-focus-default="true"
                disabled={isBusyAction}
                onClick={() => void handleResume()}
              >
                <Play size={15} fill="currentColor" aria-hidden="true" />
                <span>{resuming ? 'Retomando...' : 'Retomar Console'}</span>
              </button>
            ) : null}

            {isPausedOverlay && !isSystemBoot && canBootDashboard && onSwitchToDashboard ? (
              <button
                type="button"
                className={styles.btnSecondary}
                disabled={isBusyAction}
                onClick={() => void handleSwitchDashboard()}
              >
                <Tv size={14} aria-hidden="true" />
                <span>
                  {switchingTarget === '__dashboard__'
                    ? 'Alternando...'
                    : slug === 'xbox360'
                      ? 'Voltar para Dashboard (dash.xex)'
                      : 'Voltar para Sistema Original'}
                </span>
              </button>
            ) : null}

            <button
              type="button"
              className={styles.btnStop}
              data-focus-default={!isPausedOverlay ? 'true' : undefined}
              disabled={isBusyAction || isExiting || session.phase === 'launching'}
              onClick={() => void handleStop()}
            >
              <Square size={13} aria-hidden="true" />
              <span>{stopping ? 'Encerrando...' : 'Encerrar Sessão'}</span>
            </button>
          </div>

          {isPausedOverlay && onSwitchToGame && availableSwitchGames.length > 0 ? (
            <div className={styles.switcherPanel} aria-label={`Jogos de ${resolvedConsoleName}`}>
              <div className={styles.switcherHeader}>
                <Gamepad2 size={14} aria-hidden="true" />
                <span>
                  {isSystemBoot
                    ? `Iniciar jogo do ${resolvedConsoleName} pelo controle`
                    : `Trocar para outro título do ${resolvedConsoleName}`}
                </span>
              </div>
              <div className={styles.switcherList}>
                {availableSwitchGames.map((game) => (
                  <button
                    key={game.id}
                    type="button"
                    className={styles.switcherItem}
                    disabled={isBusyAction}
                    onClick={() => void handleSwitchGame(game.id)}
                  >
                    <span className={styles.switcherTitle}>{game.title}</span>
                    <span className={styles.switcherAction}>
                      {switchingTarget === game.id ? 'Iniciando...' : 'Iniciar'}
                    </span>
                  </button>
                ))}
              </div>
            </div>
          ) : null}
        </div>
      </div>

      <footer className={styles.footnote}>
        <span>Universal Console Hub · Painel auxiliar do Hub (não substitui o sistema original)</span>
        <span>
          {formattedEmulatorLabel}
          {session.pid ? ` · PID ${session.pid}` : ''}
          {session.phase === 'running' ? ` · ${formatClock(tickSeconds)}` : ''}
        </span>
      </footer>
    </section>
  );
}

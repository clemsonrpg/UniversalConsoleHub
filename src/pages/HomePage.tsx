import { useMemo, useState } from 'react';
import { Play, Sliders, Star } from 'lucide-react';
import { resolveCoverAssetUrl } from '../api/tauriClient';
import { ConsoleArtwork, getPlatformVisualMeta } from '../components/ConsoleArtwork';
import { GameCoverArt } from '../components/GameCoverArt';
import type { HubSectionId } from '../hooks/useHubNavigation';
import type { ActiveSessionSnapshot, ConsoleRecord, GameRecord, HubBootstrapDto } from '../types/domain';
import { formatIntegrationStage, formatPlaytime } from '../utils/formatters';
import homeStyles from './HomePage.module.css';

export interface HomePageProps {
  data: HubBootstrapDto;
  rpcs3Ready?: boolean;
  activeSession?: ActiveSessionSnapshot | null;
  onNavigate: (section: HubSectionId) => void;
  onSelectConsole: (slug: string) => void;
  onOpenGame?: (gameId: string) => void;
  onLaunchGame?: (gameId: string) => Promise<void>;
}

export function HomePage({
  data,
  rpcs3Ready = false,
  activeSession,
  onNavigate,
  onSelectConsole,
  onOpenGame,
  onLaunchGame,
}: HomePageProps) {
  const sessionBusy = Boolean(activeSession && activeSession.phase !== 'idle');

  const recentGames = useMemo<GameRecord[]>(() => {
    return [...data.games]
      .sort((a, b) => {
        if (a.lastPlayedAt && b.lastPlayedAt) return b.lastPlayedAt.localeCompare(a.lastPlayedAt);
        if (a.lastPlayedAt) return -1;
        if (b.lastPlayedAt) return 1;
        return b.totalPlaytimeSeconds - a.totalPlaytimeSeconds;
      })
      .slice(0, 8);
  }, [data.games]);

  const favoriteGames = useMemo<GameRecord[]>(
    () => data.games.filter((g) => g.isFavorite).slice(0, 8),
    [data.games]
  );

  const defaultHeroGame = useMemo<GameRecord | null>(() => {
    const withLastPlayed = recentGames.find((g) => g.lastPlayedAt !== null);
    return withLastPlayed ?? favoriteGames[0] ?? recentGames[0] ?? null;
  }, [recentGames, favoriteGames]);

  // Dynamic contextual stage spotlight: hovering/focusing any game or console updates the stage!
  const [hoveredGameId, setHoveredGameId] = useState<string | null>(null);
  const [hoveredConsoleSlug, setHoveredConsoleSlug] = useState<string>('ps3');

  const heroGame = useMemo<GameRecord | null>(() => {
    if (hoveredGameId) {
      const found = data.games.find((g) => g.id === hoveredGameId);
      if (found) return found;
    }
    return defaultHeroGame;
  }, [data.games, hoveredGameId, defaultHeroGame]);

  const featuredConsole = useMemo<ConsoleRecord>(() => {
    return (
      data.consoles.find((c) => c.slug === hoveredConsoleSlug) ??
      data.consoles.find((c) => c.slug === 'ps3') ??
      data.consoles[0]!
    );
  }, [data.consoles, hoveredConsoleSlug]);

  const heroCoverUrl = heroGame ? resolveCoverAssetUrl(heroGame.coverPath) : null;
  const heroCanPlay = Boolean(
    heroGame &&
      heroGame.consoleSlug === 'ps3' &&
      rpcs3Ready &&
      heroGame.installState !== 'missing_files' &&
      onLaunchGame
  );

  const gamesPerConsole = useMemo(() => {
    const map = new Map<string, number>();
    for (const g of data.games) {
      map.set(g.consoleSlug, (map.get(g.consoleSlug) ?? 0) + 1);
    }
    return map;
  }, [data.games]);

  const lastPlayedPerConsole = useMemo(() => {
    const map = new Map<string, string>();
    for (const g of data.games) {
      if (!g.lastPlayedAt) continue;
      const existing = map.get(g.consoleSlug);
      if (!existing || g.lastPlayedAt > existing) {
        map.set(g.consoleSlug, g.lastPlayedAt);
      }
    }
    return map;
  }, [data.games]);

  const activePlatformMeta = getPlatformVisualMeta(heroGame?.consoleSlug ?? featuredConsole.slug);
  const readiness = data.rpcs3Inspection.readiness;

  const myLibraryShelf = favoriteGames.length > 0 ? favoriteGames : recentGames;

  return (
    <div className={homeStyles.page}>
      {/* Screen-reader accessible landmark title without visual admin header clutter */}
      <h1 className="srOnly">Visão Geral do Hub</h1>

      {/* ===== 1. FULL-BLEED CINEMATIC HERO STAGE ===== */}
      <section className={homeStyles.heroStage} aria-label="Destaque principal do Hub">
        {heroCoverUrl ? (
          <div
            className={homeStyles.heroBackdropArt}
            style={{ backgroundImage: `url("${heroCoverUrl}")` }}
            aria-hidden="true"
          />
        ) : (
          <div
            className={homeStyles.heroAmbientGlow}
            style={{
              background: `radial-gradient(ellipse 68% 72% at 72% 40%, ${activePlatformMeta.glowRgba}, transparent 70%), linear-gradient(160deg, #0b1324 0%, var(--bg-canvas) 78%)`,
            }}
            aria-hidden="true"
          />
        )}
        <div className={homeStyles.heroScrim} aria-hidden="true" />

        <div className={homeStyles.heroInner}>
          {heroGame ? (
            <>
              <div className={homeStyles.heroCopy}>
                <span className={homeStyles.heroPlatformPill}>
                  <span
                    className={homeStyles.heroDot}
                    style={{ background: activePlatformMeta.accentHex }}
                    aria-hidden="true"
                  />
                  <span>
                    {data.consoles.find((c) => c.slug === heroGame.consoleSlug)?.name ??
                      heroGame.consoleSlug.toUpperCase()}
                    {heroGame.lastPlayedAt ? ' · Em andamento' : ' · Na sua biblioteca'}
                  </span>
                </span>

                <h2 className={homeStyles.heroTitle}>{heroGame.title}</h2>

                <p className={homeStyles.heroMeta}>
                  {[
                    heroGame.developer,
                    heroGame.releaseYear,
                    `Tempo jogado: ${formatPlaytime(heroGame.totalPlaytimeSeconds)}`,
                    `${heroGame.completionPercent}% concluído`,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                </p>

                <div className={homeStyles.heroActions}>
                  {heroCanPlay && onLaunchGame ? (
                    <button
                      type="button"
                      className={homeStyles.ctaPlay}
                      data-focus-default="true"
                      data-focus-id="home-hero-primary"
                      disabled={sessionBusy}
                      onClick={() => void onLaunchGame(heroGame.id)}
                    >
                      <Play size={17} fill="currentColor" aria-hidden="true" />
                      <span>Jogar</span>
                    </button>
                  ) : (
                    <button
                      type="button"
                      className={homeStyles.ctaPlay}
                      data-focus-default="true"
                      data-focus-id="home-hero-primary"
                      onClick={() => onSelectConsole(heroGame.consoleSlug)}
                    >
                      <Play size={17} fill="currentColor" aria-hidden="true" />
                      <span>Entrar no PlayStation 3</span>
                    </button>
                  )}

                  {onOpenGame ? (
                    <button
                      type="button"
                      className={homeStyles.ctaGhost}
                      onClick={() => onOpenGame(heroGame.id)}
                    >
                      Detalhes do Jogo
                    </button>
                  ) : null}

                  <button
                    type="button"
                    className={homeStyles.ctaGhost}
                    onClick={() => onNavigate('library')}
                  >
                    Explorar Catálogo
                  </button>
                </div>
              </div>

              <div className={homeStyles.heroVisual}>
                <div className={homeStyles.heroPoster}>
                  <GameCoverArt
                    title={heroGame.title}
                    consoleSlug={heroGame.consoleSlug}
                    coverPath={heroGame.coverPath}
                    releaseYear={heroGame.releaseYear}
                    developer={heroGame.developer}
                    decorativeFallback={false}
                  />
                </div>
              </div>
            </>
          ) : (
            <>
              {/* Honest, Studio-Grade Empty Library Showcase — ZERO fake games, ZERO admin text */}
              <div className={homeStyles.heroCopy}>
                <span className={homeStyles.heroPlatformPill}>
                  <span
                    className={homeStyles.heroDot}
                    style={{ background: activePlatformMeta.accentHex }}
                    aria-hidden="true"
                  />
                  <span>
                    {featuredConsole.name} ·{' '}
                    {featuredConsole.slug === 'ps3' && rpcs3Ready
                      ? 'RPCS3 configurado'
                      : formatIntegrationStage(featuredConsole.phaseStatus)}
                  </span>
                </span>

                <h2 className={homeStyles.heroTitle}>{featuredConsole.name}</h2>

                <p className={homeStyles.heroMeta}>
                  {featuredConsole.slug === 'ps3'
                    ? rpcs3Ready
                      ? 'Emulador RPCS3 pronto. Entre no ambiente do PlayStation 3 para abrir o XMB original ou sincronizar seus jogos instalados.'
                      : 'Aponte seu executável RPCS3 e sincronize sua biblioteca local de PlayStation 3 para começar a jogar.'
                    : `${featuredConsole.manufacturer} · ${featuredConsole.releaseYear}. Acesse o perfil do console para configurar diretórios e explorar capacidades.`}
                </p>

                <div className={homeStyles.heroActions}>
                  <button
                    type="button"
                    className={homeStyles.ctaPlay}
                    data-focus-default="true"
                    data-focus-id="home-hero-primary"
                    onClick={() => onSelectConsole(featuredConsole.slug)}
                  >
                    <Play size={16} fill="currentColor" aria-hidden="true" />
                    <span>
                      {featuredConsole.slug === 'ps3'
                        ? 'Entrar no PlayStation 3'
                        : `Entrar em ${featuredConsole.name}`}
                    </span>
                  </button>

                  <button
                    type="button"
                    className={homeStyles.ctaGhost}
                    onClick={() => onNavigate('emulators')}
                  >
                    <Sliders size={15} aria-hidden="true" />
                    <span>Configurar Emuladores</span>
                  </button>

                  <button
                    type="button"
                    className={homeStyles.ctaGhost}
                    onClick={() => onNavigate('library')}
                  >
                    Importar Jogos
                  </button>
                </div>

                {featuredConsole.slug === 'ps3' && readiness ? (
                  <div className={homeStyles.readinessInline} aria-label="Prontidão PlayStation 3">
                    <span className={homeStyles.readinessStep}>
                      <span
                        className={
                          readiness.firmwarePackageValidated
                            ? homeStyles.dotOk
                            : homeStyles.dotPending
                        }
                      />
                      Firmware
                    </span>
                    <span className={homeStyles.readinessStep}>
                      <span
                        className={
                          readiness.systemFilesPresent ? homeStyles.dotOk : homeStyles.dotPending
                        }
                      />
                      Arquivos XMB
                    </span>
                    <span className={homeStyles.readinessStep}>
                      <span
                        className={
                          readiness.commandBuildable ? homeStyles.dotOk : homeStyles.dotPending
                        }
                      />
                      Comando seguro
                    </span>
                    <span className={homeStyles.readinessStep}>
                      <span
                        className={
                          readiness.xmbRuntimeConfirmed ? homeStyles.dotOk : homeStyles.dotPending
                        }
                      />
                      {readiness.xmbRuntimeConfirmed
                        ? 'XMB confirmado em execução'
                        : 'XMB pendente de execução'}
                    </span>
                  </div>
                ) : null}
              </div>

              <div className={homeStyles.heroVisual}>
                <div className={homeStyles.heroConsoleStage}>
                  <ConsoleArtwork slug={featuredConsole.slug} variant="hero" showWordmark />
                </div>
              </div>
            </>
          )}
        </div>
      </section>

      {/* ===== 2. UNBOXED GAMING SHELVES ===== */}
      <div className={homeStyles.stageBody}>
        {/* Continuar jogando — ONLY when real games exist */}
        {recentGames.length > 0 ? (
          <section className={homeStyles.shelfBlock} aria-label="Continuar jogando">
            <div className={homeStyles.shelfHeader}>
              <h2 className={homeStyles.shelfTitle}>Continuar jogando</h2>
              <button
                type="button"
                className={homeStyles.shelfAction}
                onClick={() => onNavigate('library')}
              >
                Ver todos os jogos
              </button>
            </div>

            <div className={homeStyles.posterRail}>
              {recentGames.map((game) => {
                const canPlay =
                  game.consoleSlug === 'ps3' &&
                  rpcs3Ready &&
                  game.installState !== 'missing_files' &&
                  Boolean(onLaunchGame);
                return (
                  <article
                    key={game.id}
                    className={homeStyles.posterTile}
                    data-focus-card="true"
                    onMouseEnter={() => setHoveredGameId(game.id)}
                    onFocus={() => setHoveredGameId(game.id)}
                  >
                    <div className={homeStyles.posterMedia}>
                      <button
                        type="button"
                        className={homeStyles.posterMediaBtn}
                        onClick={() => onOpenGame?.(game.id)}
                        aria-label={`Abrir ${game.title}`}
                      >
                        <GameCoverArt
                          title={game.title}
                          consoleSlug={game.consoleSlug}
                          coverPath={game.coverPath}
                          releaseYear={game.releaseYear}
                          developer={game.developer}
                        />
                        <div className={homeStyles.posterScrim} aria-hidden="true" />
                        <span className={homeStyles.posterBadge}>
                          {game.consoleSlug.toUpperCase()}
                        </span>
                        <div className={homeStyles.posterOverlayInfo}>
                          <h3 className={homeStyles.posterName}>{game.title}</h3>
                          <span className={homeStyles.posterSub}>
                            {formatPlaytime(game.totalPlaytimeSeconds)} · {game.completionPercent}%
                          </span>
                        </div>
                      </button>
                    </div>
                    <div className={homeStyles.posterProgress} aria-hidden="true">
                      <div
                        className={homeStyles.posterProgressFill}
                        style={{ width: `${game.completionPercent}%` }}
                      />
                    </div>
                    <div className={homeStyles.posterQuickBar} data-focus-ignore="true">
                      {canPlay && onLaunchGame ? (
                        <button
                          type="button"
                          tabIndex={-1}
                          data-focus-ignore="true"
                          className={`${homeStyles.posterQuickBtn} ${homeStyles.posterQuickBtnPrimary}`}
                          disabled={sessionBusy}
                          onClick={() => void onLaunchGame(game.id)}
                        >
                          Jogar
                        </button>
                      ) : null}
                      {onOpenGame ? (
                        <button
                          type="button"
                          tabIndex={-1}
                          data-focus-ignore="true"
                          className={homeStyles.posterQuickBtn}
                          onClick={() => onOpenGame(game.id)}
                        >
                          Detalhes
                        </button>
                      ) : null}
                    </div>
                  </article>
                );
              })}
            </div>
          </section>
        ) : null}

        {/* Minha biblioteca — Favorites / Collection highlight when real games exist */}
        {myLibraryShelf.length > 0 && favoriteGames.length > 0 ? (
          <section className={homeStyles.shelfBlock} aria-label="Minha biblioteca">
            <div className={homeStyles.shelfHeader}>
              <h2 className={homeStyles.shelfTitle}>
                <Star
                  size={17}
                  aria-hidden="true"
                  style={{ marginRight: 8, verticalAlign: 'middle', color: '#eab308' }}
                />
                Favoritos da biblioteca
              </h2>
            </div>

            <div className={homeStyles.posterRail}>
              {favoriteGames.map((game) => (
                <article
                  key={`fav-${game.id}`}
                  className={homeStyles.posterTile}
                  data-focus-card="true"
                  onMouseEnter={() => setHoveredGameId(game.id)}
                  onFocus={() => setHoveredGameId(game.id)}
                >
                  <div className={homeStyles.posterMedia}>
                    <button
                      type="button"
                      className={homeStyles.posterMediaBtn}
                      onClick={() => onOpenGame?.(game.id)}
                      aria-label={`Abrir favorito ${game.title}`}
                    >
                      <GameCoverArt
                        title={game.title}
                        consoleSlug={game.consoleSlug}
                        coverPath={game.coverPath}
                        releaseYear={game.releaseYear}
                        developer={game.developer}
                      />
                      <div className={homeStyles.posterScrim} aria-hidden="true" />
                      <span className={homeStyles.posterBadge}>
                        {game.consoleSlug.toUpperCase()}
                      </span>
                      <div className={homeStyles.posterOverlayInfo}>
                        <h3 className={homeStyles.posterName}>{game.title}</h3>
                        <span className={homeStyles.posterSub}>
                          {formatPlaytime(game.totalPlaytimeSeconds)}
                        </span>
                      </div>
                    </button>
                  </div>
                </article>
              ))}
            </div>
          </section>
        ) : null}

        {/* ===== 3. MEUS CONSOLES — STUDIO HARDWARE SHOWCASE ===== */}
        <section className={homeStyles.shelfBlock} aria-label="Meus consoles">
          <div className={homeStyles.shelfHeader}>
            <h2 className={homeStyles.shelfTitle}>Meus consoles</h2>
            <button
              type="button"
              className={homeStyles.shelfAction}
              onClick={() => onNavigate('consoles')}
            >
              Ver Coleção
            </button>
          </div>

          <div className={homeStyles.consoleGrid}>
            {data.consoles.map((c) => {
              const count = gamesPerConsole.get(c.slug) ?? 0;
              const emu = data.emulators.find((e) => e.consoleSlug === c.slug);
              const configured = Boolean(emu?.executablePath);
              const lastPlayed = lastPlayedPerConsole.get(c.slug);

              return (
                <button
                  key={c.id}
                  type="button"
                  className={homeStyles.consoleBanner}
                  data-focus-card="true"
                  onMouseEnter={() => setHoveredConsoleSlug(c.slug)}
                  onFocus={() => setHoveredConsoleSlug(c.slug)}
                  onClick={() => onSelectConsole(c.slug)}
                >
                  <div className={homeStyles.consoleBannerArt}>
                    <ConsoleArtwork slug={c.slug} variant="card" />
                  </div>
                  <div className={homeStyles.consoleBannerScrim} aria-hidden="true" />

                  <div className={homeStyles.consoleBannerTop}>
                    <span
                      className={`${homeStyles.consoleStatusBadge} ${
                        configured ? homeStyles.consoleStatusReady : ''
                      }`}
                    >
                      {configured
                        ? `${emu?.name ?? 'Emulador'} pronto`
                        : formatIntegrationStage(c.phaseStatus)}
                    </span>
                  </div>

                  <div className={homeStyles.consoleBannerBottom}>
                    <div>
                      <h3 className={homeStyles.consoleBannerName}>{c.name}</h3>
                      <div className={homeStyles.consoleBannerSub}>
                        {emu?.name ?? c.manufacturer}
                        {lastPlayed ? ` · Última sessão: ${lastPlayed.slice(0, 10)}` : ''}
                      </div>
                    </div>
                    <span className={homeStyles.consoleCount}>
                      {count} {count === 1 ? 'jogo' : 'jogos'}
                    </span>
                  </div>
                </button>
              );
            })}
          </div>
        </section>

        {/* ===== 4. SECONDARY QUIET FOOTER STRIP (Unobtrusive Activity + Inline Stats) ===== */}
        <section className={homeStyles.quietFooter} aria-label="Atividade recente e resumo">
          <div>
            <h3 className={homeStyles.quietHeading}>Atividade recente</h3>
            {data.recentActivity.length === 0 ? (
              <div className={homeStyles.activityCompactItem}>
                <span>Nenhuma sessão ou sincronização registrada ainda.</span>
              </div>
            ) : (
              <ul className={homeStyles.activityCompactList}>
                {data.recentActivity.slice(0, 4).map((entry) => (
                  <li key={entry.id} className={homeStyles.activityCompactItem}>
                    <span>{entry.summary}</span>
                    <span className={homeStyles.activityTime}>
                      {entry.occurredAt.slice(0, 16).replace('T', ' ')}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </div>

          <div>
            <h3 className={homeStyles.quietHeading}>Resumo do perfil</h3>
            <div className={homeStyles.inlineStats}>
              <div className={homeStyles.inlineStatItem}>
                <span className={homeStyles.inlineStatVal}>{data.statistics.gamesRegistered}</span>
                <span className={homeStyles.inlineStatLbl}>Jogos</span>
              </div>
              <div className={homeStyles.inlineStatItem}>
                <span className={homeStyles.inlineStatVal}>
                  {formatPlaytime(data.statistics.totalPlaytimeSeconds)}
                </span>
                <span className={homeStyles.inlineStatLbl}>Tempo jogado</span>
              </div>
              <div className={homeStyles.inlineStatItem}>
                <span className={homeStyles.inlineStatVal}>
                  {data.statistics.unlockedTrophies}
                  {data.statistics.totalTrophies > 0 ? ` / ${data.statistics.totalTrophies}` : ''}
                </span>
                <span className={homeStyles.inlineStatLbl}>Troféus</span>
              </div>
              <div className={homeStyles.inlineStatItem}>
                <span className={homeStyles.inlineStatVal}>{data.consoles.length}</span>
                <span className={homeStyles.inlineStatLbl}>Consoles</span>
              </div>
            </div>
          </div>
        </section>
      </div>
    </div>
  );
}

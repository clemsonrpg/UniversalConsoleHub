import { useMemo, useState, type CSSProperties } from 'react';
import { ChevronRight, Layers, Play, Power, Sliders, Star } from 'lucide-react';
import { resolveCoverAssetUrl } from '../api/tauriClient';
import { CapabilityBadge } from '../components/CapabilityBadge';
import { ConsoleArtwork, getPlatformVisualMeta } from '../components/ConsoleArtwork';
import { GameCoverArt } from '../components/GameCoverArt';
import type { HubSectionId } from '../hooks/useHubNavigation';
import type {
  ActiveSessionSnapshot,
  ConsoleRecord,
  GameRecord,
  HubBootstrapDto,
} from '../types/domain';
import { formatIntegrationStage, formatPlaytime } from '../utils/formatters';
import homeStyles from './HomePage.module.css';

export interface HomePageProps {
  data: HubBootstrapDto;
  rpcs3Ready?: boolean;
  ps3XmbReady?: boolean;
  readyConsoleSlugs?: ReadonlySet<string>;
  systemBootReadySlugs?: ReadonlySet<string>;
  activeSession?: ActiveSessionSnapshot | null;
  onNavigate: (section: HubSectionId) => void;
  onSelectConsole: (slug: string) => void;
  onLaunchConsoleSystem?: (consoleSlug: string) => Promise<void>;
  onOpenGame?: (gameId: string) => void;
  onLaunchGame?: (gameId: string) => Promise<void>;
}

export function HomePage({
  data,
  rpcs3Ready = false,
  ps3XmbReady = false,
  readyConsoleSlugs,
  systemBootReadySlugs,
  activeSession,
  onNavigate,
  onSelectConsole,
  onLaunchConsoleSystem,
  onOpenGame,
  onLaunchGame,
}: HomePageProps) {
  const sessionBusy = Boolean(activeSession && activeSession.phase !== 'idle');
  const effectiveReadySlugs = useMemo(() => {
    const next = new Set<string>(readyConsoleSlugs ?? []);
    if (rpcs3Ready) next.add('ps3');
    return next;
  }, [readyConsoleSlugs, rpcs3Ready]);
  const effectiveSystemBootSlugs = useMemo(() => {
    const next = new Set<string>(systemBootReadySlugs ?? []);
    if (ps3XmbReady) next.add('ps3');
    return next;
  }, [systemBootReadySlugs, ps3XmbReady]);

  // Section B — Continuar jogando: ONLY games with real recorded sessions (`lastPlayedAt !== null`)
  const playedGames = useMemo<GameRecord[]>(() => {
    return data.games
      .filter((g) => g.lastPlayedAt !== null)
      .sort((a, b) => (b.lastPlayedAt ?? '').localeCompare(a.lastPlayedAt ?? ''))
      .slice(0, 8);
  }, [data.games]);

  const favoriteGames = useMemo<GameRecord[]>(
    () => data.games.filter((g) => g.isFavorite),
    [data.games]
  );

  // Section C — Minha biblioteca shelf filter (real local games only)
  const [libraryFilter, setLibraryFilter] = useState<'all' | 'favorites' | string>('all');

  const consolesWithGames = useMemo(() => {
    const slugs = new Set(data.games.map((g) => g.consoleSlug));
    return data.consoles.filter((c) => slugs.has(c.slug));
  }, [data.consoles, data.games]);

  const libraryShelfGames = useMemo<GameRecord[]>(() => {
    let pool = data.games;
    if (libraryFilter === 'favorites') {
      pool = favoriteGames;
    } else if (libraryFilter !== 'all') {
      pool = data.games.filter((g) => g.consoleSlug === libraryFilter);
    }
    return [...pool]
      .sort((a, b) => {
        if (a.isFavorite !== b.isFavorite) return a.isFavorite ? -1 : 1;
        if (b.totalPlaytimeSeconds !== a.totalPlaytimeSeconds) {
          return b.totalPlaytimeSeconds - a.totalPlaytimeSeconds;
        }
        return a.title.localeCompare(b.title);
      })
      .slice(0, 10);
  }, [data.games, favoriteGames, libraryFilter]);

  const defaultHeroGame = useMemo<GameRecord | null>(() => {
    return playedGames[0] ?? favoriteGames[0] ?? data.games[0] ?? null;
  }, [playedGames, favoriteGames, data.games]);

  // Dynamic contextual stage spotlight:
  // - With games: defaults to most recent/favorite game; updates when focusing/hovering any game tile.
  // - Empty library: defaults to `null` (Multi-Console Hub Ecosystem — NEVER single-console PS3 bias!),
  //   and dynamically adapts when hovering/focusing any console tile below.
  const [hoveredGameId, setHoveredGameId] = useState<string | null>(null);
  const [focusedConsoleSlug, setFocusedConsoleSlug] = useState<string | null>(null);

  const heroGame = useMemo<GameRecord | null>(() => {
    if (hoveredGameId) {
      const found = data.games.find((g) => g.id === hoveredGameId);
      if (found) return found;
    }
    return defaultHeroGame;
  }, [data.games, hoveredGameId, defaultHeroGame]);

  const focusedConsole = useMemo<ConsoleRecord | null>(() => {
    if (!focusedConsoleSlug) return null;
    return data.consoles.find((c) => c.slug === focusedConsoleSlug) ?? null;
  }, [data.consoles, focusedConsoleSlug]);

  const priorityConsole = useMemo<ConsoleRecord>(() => {
    return data.consoles.find((c) => c.slug === 'ps3') ?? data.consoles[0]!;
  }, [data.consoles]);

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

  const configuredCount = useMemo(
    () => data.emulators.filter((e) => Boolean(e.executablePath)).length,
    [data.emulators]
  );

  const heroCoverUrl = heroGame ? resolveCoverAssetUrl(heroGame.coverPath) : null;
  const heroCanPlay = Boolean(
    heroGame &&
      effectiveReadySlugs.has(heroGame.consoleSlug) &&
      heroGame.installState !== 'missing_files' &&
      onLaunchGame
  );

  const activePlatformMeta = heroGame
    ? getPlatformVisualMeta(heroGame.consoleSlug)
    : focusedConsole
      ? getPlatformVisualMeta(focusedConsole.slug)
      : null;

  const readiness = data.rpcs3Inspection.readiness;

  const heroAmbientBackground = activePlatformMeta
    ? `radial-gradient(ellipse 68% 76% at 72% 36%, ${activePlatformMeta.glowRgba}, transparent 72%), linear-gradient(160deg, #0b1324 0%, var(--bg-canvas) 82%)`
    : `radial-gradient(ellipse 46% 72% at 24% 26%, rgba(37, 99, 235, 0.30), transparent 70%), radial-gradient(ellipse 42% 68% at 62% 28%, rgba(56, 189, 248, 0.22), transparent 68%), radial-gradient(ellipse 46% 72% at 88% 42%, rgba(16, 185, 129, 0.26), transparent 70%), linear-gradient(162deg, #0a1222 0%, var(--bg-canvas) 84%)`;

  const focusedEmulator = focusedConsole
    ? data.emulators.find((e) => e.consoleSlug === focusedConsole.slug) ?? null
    : null;
  const focusedConfigured = Boolean(focusedEmulator?.executablePath);

  return (
    <div className={homeStyles.page}>
      <h1 className="srOnly">Visão Geral do Hub</h1>

      {/* ===== A. DYNAMIC MULTI-CONSOLE / GAME HERO STAGE ===== */}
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
            style={{ background: heroAmbientBackground }}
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
                    style={{ background: activePlatformMeta?.accentHex }}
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
                      <Play size={16} fill="currentColor" aria-hidden="true" />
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
                      <Play size={16} fill="currentColor" aria-hidden="true" />
                      <span>
                        {heroGame.consoleSlug === 'ps3'
                          ? 'Entrar no PlayStation 3'
                          : `Entrar em ${data.consoles.find((c) => c.slug === heroGame.consoleSlug)?.name ?? heroGame.consoleSlug.toUpperCase()}`}
                      </span>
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
          ) : focusedConsole ? (
            <>
              {/* Dynamic Console Preview when hovering/focusing a console card (ZERO repeated SVG!) */}
              <div className={homeStyles.heroCopy}>
                <span className={homeStyles.heroPlatformPill}>
                  <span
                    className={homeStyles.heroDot}
                    style={{ background: activePlatformMeta?.accentHex }}
                    aria-hidden="true"
                  />
                  <span>
                    {focusedConsole.manufacturer} · {focusedConsole.releaseYear} ·{' '}
                    {focusedConfigured
                      ? `${focusedEmulator?.name ?? 'Emulador'} configurado`
                      : formatIntegrationStage(focusedConsole.phaseStatus)}
                  </span>
                </span>

                <h2 className={homeStyles.heroTitle}>{focusedConsole.name}</h2>

                <p className={homeStyles.heroMeta}>
                  {focusedConsole.slug === 'ps3' && rpcs3Ready
                    ? 'Emulador RPCS3 configurado. Acesse o ambiente do console para abrir o XMB original ou sincronizar seus jogos locais.'
                    : focusedConsole.slug === 'xbox360' && effectiveSystemBootSlugs.has('xbox360')
                      ? 'Xenia Canary e dash.xex (Dashboard Parcial) validados localmente. Inicie o dashboard parcial diretamente ou entre no ambiente do Xbox 360 para seus jogos.'
                      : focusedConsole.slug === 'xbox360' && effectiveReadySlugs.has('xbox360')
                        ? 'Emulador Xenia Canary configurado. Acesse o ambiente do Xbox 360 para escanear jogos (.xex, .iso, .zar, GOD/XBLA) ou jogar diretamente.'
                        : focusedConsole.notes}
                </p>

                <div className={homeStyles.heroActions}>
                  {focusedConsole.slug === 'ps3' &&
                  effectiveSystemBootSlugs.has('ps3') &&
                  onLaunchConsoleSystem ? (
                    <>
                      <button
                        type="button"
                        className={homeStyles.ctaPlay}
                        data-focus-default="true"
                        data-focus-id="home-hero-primary"
                        disabled={sessionBusy}
                        onClick={() => void onLaunchConsoleSystem('ps3')}
                      >
                        <Power size={15} aria-hidden="true" />
                        <span>Ligar PlayStation 3</span>
                      </button>
                      <button
                        type="button"
                        className={homeStyles.ctaGhost}
                        onClick={() => onSelectConsole('ps3')}
                      >
                        <span>Entrar no PlayStation 3</span>
                      </button>
                    </>
                  ) : focusedConsole.slug === 'xbox360' &&
                    effectiveSystemBootSlugs.has('xbox360') &&
                    onLaunchConsoleSystem ? (
                    <>
                      <button
                        type="button"
                        className={homeStyles.ctaPlay}
                        data-focus-default="true"
                        data-focus-id="home-hero-primary"
                        disabled={sessionBusy}
                        title="Iniciar Dashboard Parcial (PARTIAL_DASHBOARD) via dash.xex validado localmente"
                        onClick={() => void onLaunchConsoleSystem('xbox360')}
                      >
                        <Power size={15} aria-hidden="true" />
                        <span>Ligar Xbox 360 (dash.xex)</span>
                      </button>
                      <button
                        type="button"
                        className={homeStyles.ctaGhost}
                        onClick={() => onSelectConsole('xbox360')}
                      >
                        <span>Entrar em Xbox 360</span>
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className={homeStyles.ctaPlay}
                      data-focus-default="true"
                      data-focus-id="home-hero-primary"
                      onClick={() => onSelectConsole(focusedConsole.slug)}
                    >
                      <Play size={16} fill="currentColor" aria-hidden="true" />
                      <span>
                        {focusedConsole.slug === 'ps3'
                          ? 'Entrar no PlayStation 3'
                          : `Entrar em ${focusedConsole.name}`}
                      </span>
                    </button>
                  )}

                  <button
                    type="button"
                    className={homeStyles.ctaGhost}
                    onClick={() => onNavigate('emulators')}
                  >
                    <Sliders size={14} aria-hidden="true" />
                    <span>Configurar Emuladores</span>
                  </button>

                  <button
                    type="button"
                    className={homeStyles.ctaGhost}
                    onClick={() => setFocusedConsoleSlug(null)}
                  >
                    Visão Multi-Console
                  </button>
                </div>
              </div>

              <div className={homeStyles.heroVisual}>
                <div
                  className={homeStyles.heroEcosystemPanel}
                  style={
                    {
                      '--panel-accent': activePlatformMeta?.accentHex ?? '#3b82f6',
                    } as CSSProperties
                  }
                >
                  <div className={homeStyles.panelHeader}>
                    <span className={homeStyles.panelEyebrow}>
                      {activePlatformMeta?.eraTag ?? 'Plataforma'}
                    </span>
                    <span className={homeStyles.panelBadge}>
                      {gamesPerConsole.get(focusedConsole.slug) ?? 0} jogos
                    </span>
                  </div>

                  <div className={homeStyles.panelSpecsGrid}>
                    <div className={homeStyles.panelSpecCell}>
                      <span className={homeStyles.panelSpecLbl}>Emulador</span>
                      <span className={homeStyles.panelSpecVal}>
                        {focusedEmulator?.name ?? 'Planejado (Fase 5)'}
                      </span>
                    </div>
                    <div className={homeStyles.panelSpecCell}>
                      <span className={homeStyles.panelSpecLbl}>Integração</span>
                      <span className={homeStyles.panelSpecVal}>
                        {focusedConfigured
                          ? 'Pronto para uso'
                          : formatIntegrationStage(focusedConsole.phaseStatus)}
                      </span>
                    </div>
                  </div>

                  <div className={homeStyles.panelCaps}>
                    {focusedConsole.capabilities.supportedStates.map((st) => (
                      <CapabilityBadge key={st} state={st} />
                    ))}
                  </div>

                  {focusedConsole.slug === 'ps3' && readiness ? (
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
                        XMB
                      </span>
                      <span className={homeStyles.readinessStep}>
                        <span
                          className={
                            readiness.xmbRuntimeConfirmed ? homeStyles.dotOk : homeStyles.dotPending
                          }
                        />
                        {readiness.xmbRuntimeConfirmed ? 'Confirmado' : 'Execução pendente'}
                      </span>
                    </div>
                  ) : null}
                </div>
              </div>
            </>
          ) : (
            <>
              {/* Default Empty-Library Stage: True Multi-Console Hub Identity (NOT PS3-only!) */}
              <div className={homeStyles.heroCopy}>
                <span className={homeStyles.heroPlatformPill}>
                  <Layers size={13} aria-hidden="true" />
                  <span>
                    Ecossistema Multi-Console · {data.consoles.length} gerações ·{' '}
                    {configuredCount > 0
                      ? `${configuredCount} ${configuredCount === 1 ? 'emulador pronto' : 'emuladores prontos'}`
                      : 'Pronto para configurar'}
                  </span>
                </span>

                <h2 className={homeStyles.heroTitle}>Universal Console Hub</h2>

                <p className={homeStyles.heroMeta}>
                  Todas as suas gerações de consoles reunidas em uma central única. Escolha uma
                  plataforma abaixo, configure seus emuladores ou sincronize diretórios locais para
                  montar sua biblioteca com capas e sessões reais.
                </p>

                <div className={homeStyles.heroActions}>
                  {priorityConsole.slug === 'ps3' && ps3XmbReady && onLaunchConsoleSystem ? (
                    <>
                      <button
                        type="button"
                        className={homeStyles.ctaPlay}
                        data-focus-default="true"
                        data-focus-id="home-hero-primary"
                        disabled={sessionBusy}
                        onClick={() => void onLaunchConsoleSystem('ps3')}
                      >
                        <Power size={15} aria-hidden="true" />
                        <span>Ligar PlayStation 3</span>
                      </button>

                      <button
                        type="button"
                        className={homeStyles.ctaGhost}
                        onClick={() => onSelectConsole('ps3')}
                      >
                        <span>Entrar no PlayStation 3</span>
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className={homeStyles.ctaPlay}
                      data-focus-default="true"
                      data-focus-id="home-hero-primary"
                      onClick={() => onSelectConsole(priorityConsole.slug)}
                    >
                      <Play size={15} fill="currentColor" aria-hidden="true" />
                      <span>
                        {priorityConsole.slug === 'ps3'
                          ? 'Entrar no PlayStation 3'
                          : `Entrar em ${priorityConsole.name}`}
                      </span>
                    </button>
                  )}

                  <button
                    type="button"
                    className={homeStyles.ctaGhost}
                    onClick={() => onNavigate('emulators')}
                  >
                    <Sliders size={14} aria-hidden="true" />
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
              </div>

              <div className={homeStyles.heroVisual}>
                <div className={homeStyles.heroEcosystemPanel}>
                  <div className={homeStyles.panelHeader}>
                    <span className={homeStyles.panelEyebrow}>Gerações integradas</span>
                    <span className={homeStyles.panelBadge}>
                      {configuredCount} / {data.consoles.length} ativos
                    </span>
                  </div>

                  <div className={homeStyles.platformMatrix}>
                    {data.consoles.map((c) => {
                      const meta = getPlatformVisualMeta(c.slug);
                      const emu = data.emulators.find((e) => e.consoleSlug === c.slug);
                      const ready = Boolean(emu?.executablePath);
                      return (
                        <button
                          key={c.slug}
                          type="button"
                          className={homeStyles.platformChip}
                          onMouseEnter={() => setFocusedConsoleSlug(c.slug)}
                          onClick={() => onSelectConsole(c.slug)}
                        >
                          <span
                            className={homeStyles.platformChipDot}
                            style={{ background: ready ? '#22c55e' : meta.accentHex }}
                            aria-hidden="true"
                          />
                          <span className={homeStyles.platformChipCode}>{meta.shortCode}</span>
                          <span className={homeStyles.platformChipSub}>
                            {ready ? emu?.name ?? 'Pronto' : `${c.generation}ª Gen`}
                          </span>
                        </button>
                      );
                    })}
                  </div>

                  {readiness ? (
                    <div className={homeStyles.readinessInline} aria-label="Prontidão PlayStation 3">
                      <span className={homeStyles.readinessLabel}>PS3 / RPCS3:</span>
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
                            readiness.xmbRuntimeConfirmed ? homeStyles.dotOk : homeStyles.dotPending
                          }
                        />
                        {readiness.xmbRuntimeConfirmed ? 'XMB confirmado' : 'XMB pendente'}
                      </span>
                    </div>
                  ) : (
                    <div className={homeStyles.panelHint}>
                      Passe o cursor ou navegue pelo controle em um console abaixo para abrir seu
                      ambiente.
                    </div>
                  )}
                </div>
              </div>
            </>
          )}
        </div>
      </section>

      {/* ===== CONTENT SHELVES BELOW HERO ===== */}
      <div className={homeStyles.stageBody}>
        {/* B. Continuar jogando — ONLY rendered when real played sessions exist */}
        {playedGames.length > 0 ? (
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
              {playedGames.map((game) => {
                const canPlay =
                  effectiveReadySlugs.has(game.consoleSlug) &&
                  game.installState !== 'missing_files' &&
                  Boolean(onLaunchGame);
                return (
                  <article
                    key={game.id}
                    tabIndex={0}
                    className={homeStyles.posterTile}
                    data-focus-card="true"
                    onMouseEnter={() => setHoveredGameId(game.id)}
                    onFocus={() => setHoveredGameId(game.id)}
                    onClick={() => onOpenGame?.(game.id)}
                  >
                    <div className={homeStyles.posterMedia}>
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
                          {game.lastPlayedAt ? ` · ${game.lastPlayedAt.slice(0, 10)}` : ''}
                        </span>
                      </div>
                      <div
                        className={homeStyles.posterHoverActions}
                        data-focus-ignore="true"
                        onClick={(e) => e.stopPropagation()}
                      >
                        {canPlay && onLaunchGame ? (
                          <button
                            type="button"
                            tabIndex={-1}
                            data-focus-ignore="true"
                            className={`${homeStyles.posterPillBtn} ${homeStyles.posterPillBtnPlay}`}
                            disabled={sessionBusy}
                            onClick={() => void onLaunchGame(game.id)}
                          >
                            <Play size={12} fill="currentColor" aria-hidden="true" />
                            <span>Jogar</span>
                          </button>
                        ) : null}
                        {onOpenGame ? (
                          <button
                            type="button"
                            tabIndex={-1}
                            data-focus-ignore="true"
                            data-gamepad-primary="true"
                            className={homeStyles.posterPillBtn}
                            onClick={() => onOpenGame(game.id)}
                          >
                            Detalhes
                          </button>
                        ) : null}
                      </div>
                    </div>
                    <div className={homeStyles.posterProgress} aria-hidden="true">
                      <div
                        className={homeStyles.posterProgressFill}
                        style={{ width: `${game.completionPercent}%` }}
                      />
                    </div>
                  </article>
                );
              })}
            </div>
          </section>
        ) : null}

        {/* C. Minha biblioteca — Shown when real cataloged games exist */}
        {data.games.length > 0 ? (
          <section className={homeStyles.shelfBlock} aria-label="Minha biblioteca">
            <div className={homeStyles.shelfHeader}>
              <div className={homeStyles.shelfHeaderLeft}>
                <h2 className={homeStyles.shelfTitle}>Minha biblioteca</h2>
                <div className={homeStyles.shelfFilterRow}>
                  <button
                    type="button"
                    className={`${homeStyles.shelfChip} ${
                      libraryFilter === 'all' ? homeStyles.shelfChipActive : ''
                    }`}
                    onClick={() => setLibraryFilter('all')}
                  >
                    Todos ({data.games.length})
                  </button>
                  {favoriteGames.length > 0 ? (
                    <button
                      type="button"
                      className={`${homeStyles.shelfChip} ${
                        libraryFilter === 'favorites' ? homeStyles.shelfChipActive : ''
                      }`}
                      onClick={() => setLibraryFilter('favorites')}
                    >
                      <Star size={11} fill="currentColor" aria-hidden="true" />
                      <span>Favoritos ({favoriteGames.length})</span>
                    </button>
                  ) : null}
                  {consolesWithGames.length > 1
                    ? consolesWithGames.map((c) => (
                        <button
                          key={c.slug}
                          type="button"
                          className={`${homeStyles.shelfChip} ${
                            libraryFilter === c.slug ? homeStyles.shelfChipActive : ''
                          }`}
                          onClick={() => setLibraryFilter(c.slug)}
                        >
                          {c.name}
                        </button>
                      ))
                    : null}
                </div>
              </div>

              <button
                type="button"
                className={homeStyles.shelfAction}
                onClick={() => onNavigate('library')}
              >
                Explorar tudo →
              </button>
            </div>

            <div className={homeStyles.posterRail}>
              {libraryShelfGames.map((game) => (
                <article
                  key={`lib-${game.id}`}
                  tabIndex={0}
                  className={homeStyles.posterTile}
                  data-focus-card="true"
                  onMouseEnter={() => setHoveredGameId(game.id)}
                  onFocus={() => setHoveredGameId(game.id)}
                  onClick={() => onOpenGame?.(game.id)}
                >
                  <div className={homeStyles.posterMedia}>
                    <GameCoverArt
                      title={game.title}
                      consoleSlug={game.consoleSlug}
                      coverPath={game.coverPath}
                      releaseYear={game.releaseYear}
                      developer={game.developer}
                    />
                    <div className={homeStyles.posterScrim} aria-hidden="true" />
                    <span className={homeStyles.posterBadge}>{game.consoleSlug.toUpperCase()}</span>
                    {game.isFavorite ? (
                      <span className={homeStyles.posterFavDot} aria-label="Favorito">
                        <Star size={11} fill="#eab308" color="#eab308" aria-hidden="true" />
                      </span>
                    ) : null}
                    <div className={homeStyles.posterOverlayInfo}>
                      <h3 className={homeStyles.posterName}>{game.title}</h3>
                      <span className={homeStyles.posterSub}>
                        {formatPlaytime(game.totalPlaytimeSeconds)} · {game.completionPercent}%
                      </span>
                    </div>
                    {onOpenGame ? (
                      <button
                        type="button"
                        tabIndex={-1}
                        data-focus-ignore="true"
                        data-gamepad-primary="true"
                        className="srOnly"
                        onClick={(e) => {
                          e.stopPropagation();
                          onOpenGame(game.id);
                        }}
                      >
                        Abrir {game.title}
                      </button>
                    ) : null}
                  </div>
                  <div className={homeStyles.posterProgress} aria-hidden="true">
                    <div
                      className={homeStyles.posterProgressFill}
                      style={{ width: `${game.completionPercent}%` }}
                    />
                  </div>
                </article>
              ))}
            </div>
          </section>
        ) : null}

        {/* D. Meus consoles — Compact, Expressive, Differentiated Hardware Showcase */}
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
              const meta = getPlatformVisualMeta(c.slug);
              const isSelected = focusedConsoleSlug === c.slug;
              const canBootSeamless =
                effectiveSystemBootSlugs.has(c.slug) && Boolean(onLaunchConsoleSystem);

              const handlePrimaryCardAction = () => {
                if (canBootSeamless && onLaunchConsoleSystem && !sessionBusy) {
                  void onLaunchConsoleSystem(c.slug);
                } else {
                  onSelectConsole(c.slug);
                }
              };

              return (
                <article
                  key={c.id}
                  tabIndex={0}
                  className={`${homeStyles.consoleBanner} ${
                    isSelected ? homeStyles.consoleBannerActive : ''
                  }`}
                  style={{ '--platform-accent': meta.accentHex } as CSSProperties}
                  data-focus-card="true"
                  onMouseEnter={() => {
                    if (data.games.length === 0) setFocusedConsoleSlug(c.slug);
                  }}
                  onFocus={() => {
                    if (data.games.length === 0) setFocusedConsoleSlug(c.slug);
                  }}
                  onClick={handlePrimaryCardAction}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      handlePrimaryCardAction();
                    }
                  }}
                >
                  <div className={homeStyles.consoleBannerArt}>
                    <ConsoleArtwork slug={c.slug} variant="compact" />
                  </div>
                  <div className={homeStyles.consoleBannerScrim} aria-hidden="true" />
                  <div className={homeStyles.consoleAccentBar} aria-hidden="true" />

                  <div className={homeStyles.consoleBannerTop}>
                    <span
                      className={`${homeStyles.consoleStatusBadge} ${
                        configured ? homeStyles.consoleStatusReady : ''
                      }`}
                    >
                      {canBootSeamless
                        ? c.slug === 'xbox360'
                          ? 'dash.xex pronto'
                          : 'Pronto para ligar'
                        : configured
                          ? `${emu?.name ?? 'Emulador'} pronto`
                          : formatIntegrationStage(c.phaseStatus)}
                    </span>
                    <span className={homeStyles.consoleCountBadge}>
                      {count} {count === 1 ? 'jogo' : 'jogos'}
                    </span>
                  </div>

                  <div className={homeStyles.consoleBannerBottom}>
                    <div className={homeStyles.consoleBannerMeta}>
                      <h3 className={homeStyles.consoleBannerName}>{c.name}</h3>
                      <div className={homeStyles.consoleBannerSub}>
                        {emu?.name ?? c.manufacturer}
                        {lastPlayed ? ` · ${lastPlayed.slice(0, 10)}` : ` · ${c.releaseYear}`}
                      </div>
                    </div>
                    <div
                      className={homeStyles.consoleCardCues}
                      data-focus-ignore="true"
                      onClick={(e) => e.stopPropagation()}
                    >
                      {canBootSeamless ? (
                        <>
                          <button
                            type="button"
                            tabIndex={-1}
                            data-focus-ignore="true"
                            data-gamepad-secondary="true"
                            className={homeStyles.consoleProfilePill}
                            onClick={() => onSelectConsole(c.slug)}
                          >
                            Perfil
                          </button>
                          <button
                            type="button"
                            tabIndex={-1}
                            data-focus-ignore="true"
                            data-gamepad-primary="true"
                            className={`${homeStyles.consoleEnterCue} ${homeStyles.consoleEnterCueReady}`}
                            disabled={sessionBusy}
                            title={
                              c.slug === 'xbox360'
                                ? 'Iniciar Dashboard Parcial Xbox 360 (dash.xex) via Xenia Canary'
                                : `Ligar ${c.name}`
                            }
                            onClick={handlePrimaryCardAction}
                          >
                            <Power size={11} aria-hidden="true" />
                            <span>Ligar</span>
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          tabIndex={-1}
                          data-focus-ignore="true"
                          data-gamepad-primary="true"
                          className={homeStyles.consoleEnterCue}
                          onClick={handlePrimaryCardAction}
                        >
                          <span>{configured ? 'Abrir' : 'Perfil'}</span>
                          <ChevronRight size={13} aria-hidden="true" />
                        </button>
                      )}
                    </div>
                  </div>
                </article>
              );
            })}
          </div>
        </section>

        {/* E. Atividade recente — Compact Secondary Strip */}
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

import { memo, useMemo, useState } from 'react';
import { LayoutGrid, List, Play, Search, Star } from 'lucide-react';
import { resolveCoverAssetUrl } from '../api/tauriClient';
import { getPlatformVisualMeta } from '../components/ConsoleArtwork';
import { GameCoverArt } from '../components/GameCoverArt';
import type { ActiveSessionSnapshot, ConsoleRecord, GameRecord } from '../types/domain';
import { formatGameAvailability, formatPlaytime } from '../utils/formatters';
import libStyles from './LibraryPage.module.css';
import styles from './Pages.module.css';

export interface LibraryPageProps {
  consoles: ConsoleRecord[];
  games: GameRecord[];
  rpcs3Ready?: boolean;
  readyConsoleSlugs?: ReadonlySet<string>;
  defaultView?: 'grid' | 'list';
  activeSession?: ActiveSessionSnapshot | null;
  onToggleFavorite: (gameId: string) => Promise<void>;
  onOpenGame?: (gameId: string) => void;
  onSelectConsole?: (consoleSlug: string) => void;
  onLaunchGame?: (gameId: string) => Promise<void>;
}

type SortKey = 'title' | 'recent' | 'playtime' | 'completion';
type AvailabilityFilter = 'all' | 'available' | 'missing';

interface LibraryCardProps {
  game: GameRecord;
  viewMode: 'grid' | 'list';
  selected: boolean;
  canPlayPs3: boolean;
  sessionBusy: boolean;
  launching: boolean;
  onSelectSpotlight: (gameId: string) => void;
  onOpenGame?: (gameId: string) => void;
  onToggleFavorite: (gameId: string) => void;
  onLaunch: (gameId: string) => void;
}

const LibraryGameItem = memo(function LibraryGameItem({
  game,
  viewMode,
  selected,
  canPlayPs3,
  sessionBusy,
  launching,
  onSelectSpotlight,
  onOpenGame,
  onToggleFavorite,
  onLaunch,
}: LibraryCardProps) {
  const isMissing = game.installState === 'missing_files';

  if (viewMode === 'list') {
    return (
      <li
        tabIndex={0}
        className={`${libStyles.visualRow} ${selected ? libStyles.visualRowSelected : ''}`}
        data-focus-card="true"
        onMouseEnter={() => onSelectSpotlight(game.id)}
        onFocus={() => onSelectSpotlight(game.id)}
      >
        <div className={libStyles.listLead}>
          <div className={libStyles.listThumb}>
            <GameCoverArt
              title={game.title}
              consoleSlug={game.consoleSlug}
              coverPath={game.coverPath}
              releaseYear={game.releaseYear}
              developer={game.developer}
            />
          </div>
          <div style={{ minWidth: 0 }}>
            <div className={libStyles.cardTitle}>{game.title}</div>
            <div className={libStyles.cardMeta}>
              {game.consoleSlug.toUpperCase()} · {formatPlaytime(game.totalPlaytimeSeconds)} ·{' '}
              {game.completionPercent}%
              {isMissing ? ` · ${formatGameAvailability(game.installState)}` : ''}
            </div>
          </div>
        </div>
        <div className={libStyles.listRowActions} data-focus-ignore="true">
          {canPlayPs3 ? (
            <button
              type="button"
              tabIndex={-1}
              data-focus-ignore="true"
              className={`${libStyles.cardActionBtn} ${libStyles.cardActionPlay}`}
              disabled={sessionBusy || launching}
              onClick={() => onLaunch(game.id)}
            >
              <Play size={13} fill="currentColor" aria-hidden="true" />
              {launching ? 'Iniciando...' : 'Jogar'}
            </button>
          ) : null}
          {onOpenGame ? (
            <button
              type="button"
              tabIndex={-1}
              data-focus-ignore="true"
              data-gamepad-primary="true"
              className={libStyles.cardActionBtn}
              onClick={() => onOpenGame(game.id)}
            >
              Detalhes
            </button>
          ) : null}
          <button
            type="button"
            tabIndex={-1}
            data-focus-ignore="true"
            className={`${libStyles.cardActionBtn} ${libStyles.cardActionIcon}`}
            aria-pressed={game.isFavorite}
            aria-label={
              game.isFavorite ? `Remover ${game.title} dos favoritos` : `Favoritar ${game.title}`
            }
            data-gamepad-secondary="true"
            onClick={() => onToggleFavorite(game.id)}
          >
            <Star
              size={14}
              aria-hidden="true"
              fill={game.isFavorite ? '#eab308' : 'none'}
              color={game.isFavorite ? '#eab308' : 'currentColor'}
            />
          </button>
        </div>
      </li>
    );
  }

  // Pure 2:3 Poster Cover Tile (Steam Big Picture / Playnite style — zero permanent chunky footer!)
  return (
    <article
      tabIndex={0}
      className={`${libStyles.gameCard} ${selected ? libStyles.gameCardSelected : ''}`}
      data-focus-card="true"
      onMouseEnter={() => onSelectSpotlight(game.id)}
      onFocus={() => onSelectSpotlight(game.id)}
      onClick={() => onOpenGame?.(game.id)}
    >
      <div className={libStyles.coverSlot}>
        <GameCoverArt
          title={game.title}
          consoleSlug={game.consoleSlug}
          coverPath={game.coverPath}
          releaseYear={game.releaseYear}
          developer={game.developer}
        />
        <div className={libStyles.coverScrim} aria-hidden="true" />
        <span className={libStyles.coverConsoleBadge}>{game.consoleSlug.toUpperCase()}</span>

        {isMissing ? (
          <span className={libStyles.coverMissingBadge}>
            {formatGameAvailability(game.installState)}
          </span>
        ) : game.isFavorite ? (
          <span className={libStyles.coverFavBadge} aria-label="Favorito">
            <Star size={11} fill="#eab308" color="#eab308" aria-hidden="true" />
          </span>
        ) : null}

        {/* Glass hover/focus quick actions — hidden at rest for pure poster elegance */}
        <div
          className={libStyles.coverHoverActions}
          data-focus-ignore="true"
          onClick={(e) => e.stopPropagation()}
        >
          {canPlayPs3 ? (
            <button
              type="button"
              tabIndex={-1}
              data-focus-ignore="true"
              className={`${libStyles.hoverPillBtn} ${libStyles.hoverPillPlay}`}
              disabled={sessionBusy || launching}
              onClick={() => onLaunch(game.id)}
            >
              <Play size={12} fill="currentColor" aria-hidden="true" />
              <span>{launching ? '...' : 'Jogar'}</span>
            </button>
          ) : null}
          {onOpenGame ? (
            <button
              type="button"
              tabIndex={-1}
              data-focus-ignore="true"
              data-gamepad-primary="true"
              className={libStyles.hoverPillBtn}
              onClick={() => onOpenGame(game.id)}
            >
              Detalhes
            </button>
          ) : null}
          <button
            type="button"
            tabIndex={-1}
            data-focus-ignore="true"
            className={`${libStyles.hoverPillBtn} ${libStyles.hoverPillIcon}`}
            aria-pressed={game.isFavorite}
            aria-label={
              game.isFavorite ? `Remover ${game.title} dos favoritos` : `Favoritar ${game.title}`
            }
            data-gamepad-secondary="true"
            onClick={() => onToggleFavorite(game.id)}
          >
            <Star
              size={12}
              aria-hidden="true"
              fill={game.isFavorite ? '#eab308' : 'none'}
              color={game.isFavorite ? '#eab308' : 'currentColor'}
            />
          </button>
        </div>

        <div className={libStyles.coverBottomTitle}>
          <h3 className={libStyles.cardTitle} title={game.title}>
            {game.title}
          </h3>
          <div className={libStyles.cardMeta}>
            {formatPlaytime(game.totalPlaytimeSeconds)} · {game.completionPercent}%
          </div>
        </div>

        <div className={libStyles.progressTrack} aria-hidden="true">
          <div
            className={libStyles.progressFill}
            style={{ width: `${game.completionPercent}%` }}
          />
        </div>
      </div>
    </article>
  );
});

export function LibraryPage({
  consoles,
  games,
  rpcs3Ready = false,
  readyConsoleSlugs,
  defaultView = 'grid',
  activeSession,
  onToggleFavorite,
  onOpenGame,
  onSelectConsole,
  onLaunchGame,
}: LibraryPageProps) {
  const [search, setSearch] = useState('');
  const [consoleFilter, setConsoleFilter] = useState('all');
  const [genreFilter, setGenreFilter] = useState('all');
  const [availabilityFilter, setAvailabilityFilter] = useState<AvailabilityFilter>('all');
  const [sortBy, setSortBy] = useState<SortKey>('title');
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [viewMode, setViewMode] = useState<'grid' | 'list'>(defaultView);
  const [selectedGameId, setSelectedGameId] = useState<string | null>(null);
  const [launchingId, setLaunchingId] = useState<string | null>(null);
  const [launchError, setLaunchError] = useState<string | null>(null);

  const sessionBusy = Boolean(activeSession && activeSession.phase !== 'idle');
  const effectiveReadySlugs = useMemo(() => {
    const next = new Set<string>(readyConsoleSlugs ?? []);
    if (rpcs3Ready) next.add('ps3');
    return next;
  }, [readyConsoleSlugs, rpcs3Ready]);

  const favoritesCount = useMemo(() => games.filter((g) => g.isFavorite).length, [games]);
  const countsByConsole = useMemo(() => {
    const map = new Map<string, number>();
    for (const g of games) {
      map.set(g.consoleSlug, (map.get(g.consoleSlug) ?? 0) + 1);
    }
    return map;
  }, [games]);

  const availableGenres = useMemo(() => {
    const set = new Set<string>();
    for (const g of games) {
      if (g.genre && g.genre.trim().length > 0) set.add(g.genre.trim());
    }
    return Array.from(set).sort((a, b) => a.localeCompare(b));
  }, [games]);

  const filteredGames = useMemo(() => {
    const term = search.trim().toLowerCase();
    const list = games.filter((g) => {
      if (consoleFilter !== 'all' && g.consoleSlug !== consoleFilter) return false;
      if (genreFilter !== 'all' && (g.genre ?? '').trim() !== genreFilter) return false;
      if (favoritesOnly && !g.isFavorite) return false;
      if (availabilityFilter === 'available' && g.installState === 'missing_files') return false;
      if (availabilityFilter === 'missing' && g.installState !== 'missing_files') return false;
      if (
        term &&
        !g.title.toLowerCase().includes(term) &&
        !g.canonicalKey.toLowerCase().includes(term)
      ) {
        return false;
      }
      return true;
    });

    return list.sort((a, b) => {
      if (sortBy === 'recent') {
        if (a.lastPlayedAt && b.lastPlayedAt) return b.lastPlayedAt.localeCompare(a.lastPlayedAt);
        if (a.lastPlayedAt) return -1;
        if (b.lastPlayedAt) return 1;
        return a.title.localeCompare(b.title);
      }
      if (sortBy === 'playtime') return b.totalPlaytimeSeconds - a.totalPlaytimeSeconds;
      if (sortBy === 'completion') return b.completionPercent - a.completionPercent;
      return a.title.localeCompare(b.title);
    });
  }, [games, search, consoleFilter, genreFilter, favoritesOnly, availabilityFilter, sortBy]);

  const activeGame = useMemo<GameRecord | null>(() => {
    if (selectedGameId) {
      const found = filteredGames.find((g) => g.id === selectedGameId);
      if (found) return found;
    }
    return filteredGames[0] ?? null;
  }, [filteredGames, selectedGameId]);

  const activeCoverUrl = activeGame ? resolveCoverAssetUrl(activeGame.coverPath) : null;
  const activeVisual = getPlatformVisualMeta(activeGame?.consoleSlug ?? 'ps3');
  const activeCanPlay = Boolean(
    activeGame &&
      effectiveReadySlugs.has(activeGame.consoleSlug) &&
      activeGame.installState !== 'missing_files' &&
      onLaunchGame
  );

  const handleLaunch = async (gameId: string) => {
    if (!onLaunchGame) return;
    setLaunchingId(gameId);
    setLaunchError(null);
    try {
      await onLaunchGame(gameId);
    } catch (err) {
      setLaunchError(String(err));
    } finally {
      setLaunchingId(null);
    }
  };

  return (
    <div className={libStyles.page}>
      {/* ===== 1. COMPACT FULL-BLEED CONTEXTUAL SPOTLIGHT ===== */}
      <section className={libStyles.spotlight} aria-label="Destaque da seleção da biblioteca">
        {activeCoverUrl ? (
          <div
            className={libStyles.spotlightBackdrop}
            style={{ backgroundImage: `url("${activeCoverUrl}")` }}
            aria-hidden="true"
          />
        ) : (
          <div
            className={libStyles.spotlightGlow}
            style={{
              background: `radial-gradient(ellipse 65% 75% at 72% 35%, ${activeVisual.glowRgba}, transparent 72%), linear-gradient(160deg, #0b1322 0%, var(--bg-canvas) 82%)`,
            }}
            aria-hidden="true"
          />
        )}
        <div className={libStyles.spotlightScrim} aria-hidden="true" />

        <div className={libStyles.spotlightInner}>
          <div className={libStyles.spotlightCopy}>
            <h1 className={libStyles.pageTitle}>Biblioteca Universal</h1>
            {activeGame ? (
              <>
                <h2 className={libStyles.selectedTitle}>{activeGame.title}</h2>
                <div className={libStyles.selectedMeta}>
                  {[
                    consoles.find((c) => c.slug === activeGame.consoleSlug)?.name ??
                      activeGame.consoleSlug.toUpperCase(),
                    activeGame.developer,
                    activeGame.releaseYear,
                    formatPlaytime(activeGame.totalPlaytimeSeconds),
                    `${activeGame.completionPercent}% concluído`,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                </div>
                <div className={libStyles.spotlightActions}>
                  {activeCanPlay ? (
                    <button
                      type="button"
                      className={libStyles.btnPlay}
                      disabled={sessionBusy || launchingId === activeGame.id}
                      onClick={() => void handleLaunch(activeGame.id)}
                    >
                      <Play size={15} fill="currentColor" aria-hidden="true" />
                      <span>Jogar Agora</span>
                    </button>
                  ) : null}
                  {onOpenGame ? (
                    <button
                      type="button"
                      className={libStyles.btnGhost}
                      onClick={() => onOpenGame(activeGame.id)}
                    >
                      Abrir Detalhes
                    </button>
                  ) : null}
                  <button
                    type="button"
                    className={libStyles.btnGhost}
                    onClick={() => void onToggleFavorite(activeGame.id)}
                  >
                    <Star
                      size={14}
                      aria-hidden="true"
                      fill={activeGame.isFavorite ? '#eab308' : 'none'}
                      color={activeGame.isFavorite ? '#eab308' : 'currentColor'}
                    />
                    <span>{activeGame.isFavorite ? 'Nos Favoritos' : 'Favoritar'}</span>
                  </button>
                </div>
              </>
            ) : (
              <>
                <h2 className={libStyles.selectedTitle}>Sua coleção multi-console</h2>
                <div className={libStyles.selectedMeta}>
                  Catálogo sincronizado automaticamente pelas pastas locais e perfis reais dos seus
                  emuladores.
                </div>
              </>
            )}
          </div>

          {activeGame ? (
            <div className={libStyles.spotlightPoster}>
              <GameCoverArt
                title={activeGame.title}
                consoleSlug={activeGame.consoleSlug}
                coverPath={activeGame.coverPath}
                releaseYear={activeGame.releaseYear}
                developer={activeGame.developer}
              />
            </div>
          ) : null}
        </div>
      </section>

      {/* ===== 2. STEAM BIG PICTURE STYLE COLLECTION TABS + POSTER GRID ===== */}
      <div className={libStyles.body}>
        <div className={libStyles.collectionBar}>
          <div className={libStyles.collectionTabs} role="group" aria-label="Coleções da biblioteca">
            <button
              type="button"
              className={`${libStyles.colTab} ${
                consoleFilter === 'all' && !favoritesOnly ? libStyles.colTabActive : ''
              }`}
              onClick={() => {
                setConsoleFilter('all');
                setFavoritesOnly(false);
              }}
            >
              <span>Todos os Jogos</span>
              <span className={libStyles.colTabCount}>{games.length}</span>
            </button>

            <button
              type="button"
              className={`${libStyles.colTab} ${favoritesOnly ? libStyles.colTabActive : ''}`}
              data-focus-default="true"
              onClick={() => setFavoritesOnly((prev) => !prev)}
            >
              <Star
                size={12}
                aria-hidden="true"
                fill={favoritesOnly ? 'currentColor' : 'none'}
              />
              <span>Favoritos</span>
              <span className={libStyles.colTabCount}>{favoritesCount}</span>
            </button>

            {consoles
              .filter((c) => (countsByConsole.get(c.slug) ?? 0) > 0)
              .map((c) => (
                <button
                  key={c.slug}
                  type="button"
                  className={`${libStyles.colTab} ${
                    consoleFilter === c.slug && !favoritesOnly ? libStyles.colTabActive : ''
                  }`}
                  onClick={() => {
                    setFavoritesOnly(false);
                    setConsoleFilter((prev) => (prev === c.slug ? 'all' : c.slug));
                  }}
                >
                  <span>{c.name}</span>
                  <span className={libStyles.colTabCount}>
                    {countsByConsole.get(c.slug) ?? 0}
                  </span>
                </button>
              ))}
          </div>

          <div className={libStyles.viewSwitch} role="group" aria-label="Modo de exibição">
            <button
              type="button"
              className={`${libStyles.viewBtn} ${viewMode === 'grid' ? libStyles.viewBtnActive : ''}`}
              aria-pressed={viewMode === 'grid'}
              onClick={() => setViewMode('grid')}
            >
              <LayoutGrid size={13} aria-hidden="true" />
              <span>Grade de Capas</span>
            </button>
            <button
              type="button"
              className={`${libStyles.viewBtn} ${viewMode === 'list' ? libStyles.viewBtnActive : ''}`}
              aria-pressed={viewMode === 'list'}
              onClick={() => setViewMode('list')}
            >
              <List size={13} aria-hidden="true" />
              <span>Lista</span>
            </button>
          </div>
        </div>

        <div className={libStyles.ribbon}>
          <div className={libStyles.ribbonLeft}>
            <span className={libStyles.countLabel}>Jogos Descobertos ({filteredGames.length})</span>
            {(
              [
                ['all', 'Todos'],
                ['available', 'Disponíveis'],
                ['missing', 'Ausentes'],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                className={`${libStyles.catChip} ${
                  availabilityFilter === key ? libStyles.catChipActive : ''
                }`}
                onClick={() => setAvailabilityFilter(key)}
              >
                {label}
              </button>
            ))}
          </div>

          <div className={libStyles.ribbonRight}>
            <div className={libStyles.searchWrap}>
              <Search size={13} className={libStyles.searchIcon} aria-hidden="true" />
              <input
                aria-label="Buscar jogos"
                className={libStyles.controlInput}
                placeholder="Buscar título ou serial..."
                value={search}
                onChange={(e) => setSearch(e.target.value)}
              />
            </div>

            <select
              aria-label="Filtrar por console"
              className={libStyles.controlSelect}
              value={consoleFilter}
              onChange={(e) => setConsoleFilter(e.target.value)}
            >
              <option value="all">Todos os consoles</option>
              {consoles.map((c) => (
                <option key={c.slug} value={c.slug}>
                  {c.name}
                </option>
              ))}
            </select>

            <select
              aria-label="Ordenar jogos"
              className={libStyles.controlSelect}
              value={sortBy}
              onChange={(e) => setSortBy(e.target.value as SortKey)}
            >
              <option value="title">Título (A–Z)</option>
              <option value="recent">Recentes</option>
              <option value="playtime">Tempo jogado</option>
              <option value="completion">Conclusão</option>
            </select>

            {availableGenres.length > 0 ? (
              <select
                aria-label="Filtrar por categoria"
                className={libStyles.controlSelect}
                value={genreFilter}
                onChange={(e) => setGenreFilter(e.target.value)}
              >
                <option value="all">Todas as categorias</option>
                {availableGenres.map((genre) => (
                  <option key={genre} value={genre}>
                    {genre}
                  </option>
                ))}
              </select>
            ) : null}
          </div>
        </div>

        {/* Quiet inline auto-discovery console shortcuts */}
        <div className={libStyles.discoveryStrip}>
          <span>
            Descoberta e Sincronização Automática: abra um console para escanear diretórios.
          </span>
          {onSelectConsole ? (
            <div className={libStyles.discoveryShortcuts}>
              {consoles.map((c) => (
                <button
                  key={c.slug}
                  type="button"
                  className={libStyles.consoleShortcutPill}
                  onClick={() => onSelectConsole(c.slug)}
                >
                  Abrir Perfil {c.name}
                </button>
              ))}
            </div>
          ) : null}
        </div>

        {launchError ? (
          <div role="alert" className={`${styles.banner} ${styles.bannerError}`}>
            {launchError}
          </div>
        ) : null}

        {filteredGames.length === 0 ? (
          <div className={libStyles.emptyStage}>
            <h3 className={libStyles.emptyTitle}>Nenhum jogo encontrado nesta seleção</h3>
            <p className={libStyles.emptyText}>
              Configure suas pastas locais ou sincronize um emulador no perfil do console para
              catalogar capas, metadados reais e sessões automaticamente.
            </p>
            {onSelectConsole ? (
              <button
                type="button"
                className={libStyles.btnPlay}
                onClick={() => onSelectConsole('ps3')}
              >
                Sincronizar PlayStation 3
              </button>
            ) : null}
          </div>
        ) : viewMode === 'grid' ? (
          <div className={libStyles.coverGrid}>
            {filteredGames.map((g) => {
              const canPlayGame =
                effectiveReadySlugs.has(g.consoleSlug) &&
                g.installState !== 'missing_files' &&
                Boolean(onLaunchGame);
              return (
                <LibraryGameItem
                  key={g.id}
                  game={g}
                  viewMode="grid"
                  selected={activeGame?.id === g.id}
                  canPlayPs3={canPlayGame}
                  sessionBusy={sessionBusy}
                  launching={launchingId === g.id}
                  onSelectSpotlight={setSelectedGameId}
                  onOpenGame={onOpenGame}
                  onToggleFavorite={(id) => void onToggleFavorite(id)}
                  onLaunch={(id) => void handleLaunch(id)}
                />
              );
            })}
          </div>
        ) : (
          <ul className={libStyles.visualList}>
            {filteredGames.map((g) => {
              const canPlayGame =
                effectiveReadySlugs.has(g.consoleSlug) &&
                g.installState !== 'missing_files' &&
                Boolean(onLaunchGame);
              return (
                <LibraryGameItem
                  key={g.id}
                  game={g}
                  viewMode="list"
                  selected={activeGame?.id === g.id}
                  canPlayPs3={canPlayGame}
                  sessionBusy={sessionBusy}
                  launching={launchingId === g.id}
                  onSelectSpotlight={setSelectedGameId}
                  onOpenGame={onOpenGame}
                  onToggleFavorite={(id) => void onToggleFavorite(id)}
                  onLaunch={(id) => void handleLaunch(id)}
                />
              );
            })}
          </ul>
        )}
      </div>
    </div>
  );
}

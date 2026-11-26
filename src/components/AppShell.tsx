import { useEffect, useState, type ReactNode } from 'react';
import {
  BarChart3,
  Cpu,
  Gamepad2,
  Home,
  Library,
  Maximize2,
  Minimize2,
  Palette,
  Settings,
  SlidersHorizontal,
  Trophy,
  User,
} from 'lucide-react';
import type { HubSectionId } from '../hooks/useHubNavigation';
import { useInput } from '../input/InputProvider';
import { useTheme } from '../themes/ThemeProvider';
import { ControllerActionBar } from './ControllerActionBar';
import styles from './AppShell.module.css';

export interface AppShellProps {
  activeSection: HubSectionId;
  onSelectSection: (section: HubSectionId) => void;
  profileDisplayName: string;
  profileHandle: string;
  transportKind: 'tauri' | 'injected_test';
  showActionBar?: boolean;
  fullBleed?: boolean;
  children: ReactNode;
}

const PRIMARY_NAV_ITEMS: Array<{
  id: HubSectionId;
  shortLabel: string;
  accessibleName: string;
  Icon: typeof Home;
}> = [
  { id: 'home', shortLabel: 'Início', accessibleName: 'Início', Icon: Home },
  { id: 'consoles', shortLabel: 'Consoles', accessibleName: 'Consoles', Icon: Gamepad2 },
  { id: 'library', shortLabel: 'Biblioteca', accessibleName: 'Biblioteca', Icon: Library },
  { id: 'trophies', shortLabel: 'Troféus', accessibleName: 'Central de Troféus', Icon: Trophy },
];

const SECONDARY_ICON_ITEMS: Array<{
  id: HubSectionId;
  label: string;
  Icon: typeof Home;
}> = [
  { id: 'statistics', label: 'Estatísticas', Icon: BarChart3 },
  { id: 'themes', label: 'Temas', Icon: Palette },
  { id: 'emulators', label: 'Emuladores & Firmware', Icon: Cpu },
  { id: 'settings', label: 'Configurações', Icon: Settings },
];

const ALL_NAV_ITEMS: Array<{ id: HubSectionId; label: string; Icon: typeof Home }> = [
  { id: 'home', label: 'Início', Icon: Home },
  { id: 'consoles', label: 'Consoles', Icon: Gamepad2 },
  { id: 'library', label: 'Biblioteca', Icon: Library },
  { id: 'profile', label: 'Perfil Universal', Icon: User },
  { id: 'statistics', label: 'Estatísticas', Icon: BarChart3 },
  { id: 'trophies', label: 'Central de Troféus', Icon: Trophy },
  { id: 'themes', label: 'Temas', Icon: Palette },
  { id: 'emulators', label: 'Emuladores & Firmware', Icon: Cpu },
  { id: 'settings', label: 'Configurações', Icon: Settings },
];

function useLiveClock(enabled: boolean): string {
  const [time, setTime] = useState(() =>
    new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
  );
  useEffect(() => {
    if (!enabled) return;
    const id = window.setInterval(() => {
      setTime(new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }));
    }, 30000);
    return () => window.clearInterval(id);
  }, [enabled]);
  return time;
}

export function AppShell({
  activeSection,
  onSelectSection,
  profileDisplayName,
  profileHandle,
  transportKind,
  showActionBar = true,
  fullBleed = false,
  children,
}: AppShellProps) {
  const { effectiveTheme, previewTheme, activeOverrides, applyPreview, cancelPreview } = useTheme();
  const { displayMode, toggleDisplayMode, setQuickMenuOpen, glyphFor } = useInput();

  const shellLayout = effectiveTheme.manifest.layout.shell;
  const showClock =
    activeOverrides['showClock'] !== undefined
      ? activeOverrides['showClock'] === 'true'
      : effectiveTheme.manifest.components.showClock;
  const clockStr = useLiveClock(showClock);

  const initials = (profileDisplayName.trim()[0] ?? 'P').toUpperCase();
  const isTestTransport = transportKind === 'injected_test';

  const renderUtilityControls = () => (
    <div className={styles.utilityRow}>
      {isTestTransport ? (
        <span className={styles.testTransportPill}>Transporte: Transporte de Teste UI</span>
      ) : null}
      {showClock ? (
        <span className={styles.clock} aria-label="Relógio local">
          {clockStr}
        </span>
      ) : null}
      <button
        type="button"
        className={styles.utilityBtn}
        onClick={() => void toggleDisplayMode()}
        aria-label={
          displayMode === 'fullscreen'
            ? 'Alternar para Modo Desktop'
            : 'Alternar para Modo Fullscreen'
        }
      >
        {displayMode === 'fullscreen' ? (
          <Minimize2 size={14} aria-hidden="true" />
        ) : (
          <Maximize2 size={14} aria-hidden="true" />
        )}
        <span>{displayMode === 'fullscreen' ? 'Desktop' : 'Modo TV'}</span>
      </button>
      <button
        type="button"
        className={styles.utilityBtn}
        onClick={() => setQuickMenuOpen(true)}
        aria-label="Abrir Menu Rápido"
      >
        <SlidersHorizontal size={14} aria-hidden="true" />
        <span>Menu ({glyphFor('quick_menu')})</span>
      </button>
    </div>
  );

  const renderPreviewBanner = () =>
    previewTheme ? (
      <div className={styles.previewBanner} role="status" aria-live="polite">
        <span>
          <strong>Prévia de tema ativa:</strong> {previewTheme.manifest.name} (layout:{' '}
          {previewTheme.manifest.layout.shell})
        </span>
        <div className={styles.previewActions}>
          <button
            type="button"
            className={styles.previewApplyBtn}
            onClick={() => void applyPreview()}
          >
            Aplicar Tema
          </button>
          <button
            type="button"
            className={styles.previewCancelBtn}
            onClick={() => cancelPreview()}
          >
            Cancelar Prévia
          </button>
        </div>
      </div>
    ) : null;

  const renderContentColumn = () => (
    <div className={styles.contentColumn}>
      {renderPreviewBanner()}
      <main
        className={`${styles.main} ${fullBleed ? styles.mainFullBleed : ''}`}
        data-focus-scope="main"
      >
        {children}
      </main>
      {showActionBar ? <ControllerActionBar /> : null}
    </div>
  );

  // 1. Console Classic — 7th-Gen Horizontal Blades Header with LB/RB Bumper Hints
  if (shellLayout === 'topbar_blades') {
    return (
      <div className={styles.shell}>
        <header
          className={styles.bladesHeader}
          aria-label="Navegação principal do Hub"
          data-focus-scope="nav"
        >
          <div className={styles.bladesTopStrip}>
            <div className={styles.brand}>
              <span className={styles.emblemMark} aria-hidden="true">
                UCH
              </span>
              <div>
                <span className={styles.brandTitle}>Universal Console Hub</span>
                <div className={styles.brandSub}>
                  {profileDisplayName} (@{profileHandle})
                </div>
              </div>
            </div>
            {renderUtilityControls()}
          </div>
          <nav aria-label="Seções" className={styles.bladesNavRow}>
            <span className={styles.bumperHint} aria-hidden="true">
              {glyphFor('prev_tab')}
            </span>
            {ALL_NAV_ITEMS.map(({ id, label, Icon }) => {
              const isActive = activeSection === id;
              return (
                <button
                  key={id}
                  type="button"
                  className={`${styles.bladeBtn} ${isActive ? styles.bladeBtnActive : ''}`}
                  aria-current={isActive ? 'page' : undefined}
                  data-focus-id={`nav-${id}`}
                  onClick={() => onSelectSection(id)}
                >
                  <Icon size={15} aria-hidden="true" />
                  <span>{label}</span>
                </button>
              );
            })}
            <span className={styles.bumperHint} aria-hidden="true">
              {glyphFor('next_tab')}
            </span>
          </nav>
        </header>
        {renderContentColumn()}
      </div>
    );
  }

  // 2. Minimal — Clean Centered Floating Pill Dock
  if (shellLayout === 'minimal_dock') {
    return (
      <div className={styles.shell}>
        <header
          className={styles.dockHeader}
          aria-label="Navegação principal do Hub"
          data-focus-scope="nav"
        >
          <div className={styles.brand}>
            <span className={styles.brandTitle}>Universal Console Hub</span>
          </div>
          <nav aria-label="Seções" className={styles.dockNav}>
            {ALL_NAV_ITEMS.map(({ id, label, Icon }) => {
              const isActive = activeSection === id;
              return (
                <button
                  key={id}
                  type="button"
                  className={`${styles.dockBtn} ${isActive ? styles.dockBtnActive : ''}`}
                  aria-current={isActive ? 'page' : undefined}
                  data-focus-id={`nav-${id}`}
                  onClick={() => onSelectSection(id)}
                >
                  <Icon size={14} aria-hidden="true" />
                  <span>{label}</span>
                </button>
              );
            })}
          </nav>
          {renderUtilityControls()}
        </header>
        {renderContentColumn()}
      </div>
    );
  }

  // 3. XMB Inspired — Elevated Horizontal Category Crossbar over Procedural Sapphire Horizon
  if (shellLayout === 'xmb_crossbar') {
    return (
      <div className={styles.shell}>
        <header
          className={styles.xmbHeader}
          aria-label="Navegação principal do Hub"
          data-focus-scope="nav"
        >
          <div className={styles.xmbStatusRow}>
            <span>
              <strong>Universal Console Hub</strong> · {profileDisplayName}
            </span>
            {renderUtilityControls()}
          </div>
          <nav aria-label="Seções" className={styles.xmbCrossbar}>
            {ALL_NAV_ITEMS.map(({ id, label, Icon }) => {
              const isActive = activeSection === id;
              return (
                <button
                  key={id}
                  type="button"
                  className={`${styles.xmbCatBtn} ${isActive ? styles.xmbCatBtnActive : ''}`}
                  aria-current={isActive ? 'page' : undefined}
                  data-focus-id={`nav-${id}`}
                  onClick={() => onSelectSection(id)}
                >
                  <Icon size={21} aria-hidden="true" />
                  <span>{label}</span>
                </button>
              );
            })}
          </nav>
        </header>
        {renderContentColumn()}
      </div>
    );
  }

  // 4. Collapsible Icon Rail (for custom theme packages opting into 'sidebar')
  if (shellLayout === 'sidebar') {
    return (
      <div className={`${styles.shell} ${styles.shellSidebar}`}>
        <aside
          className={styles.rail}
          aria-label="Navegação principal do Hub"
          data-focus-scope="nav"
        >
          <div className={styles.brand}>
            <span className={styles.emblemMark} aria-hidden="true">
              UCH
            </span>
            <span className={`${styles.brandTitle} ${styles.railLabel}`}>Console Hub</span>
          </div>

          <nav aria-label="Seções">
            <ul className={styles.navList}>
              {ALL_NAV_ITEMS.map(({ id, label, Icon }) => {
                const isActive = activeSection === id;
                return (
                  <li key={id}>
                    <button
                      type="button"
                      className={`${styles.navButton} ${isActive ? styles.navButtonActive : ''}`}
                      aria-current={isActive ? 'page' : undefined}
                      aria-label={label}
                      title={label}
                      data-focus-id={`nav-${id}`}
                      onClick={() => onSelectSection(id)}
                    >
                      <Icon size={18} aria-hidden="true" style={{ flexShrink: 0 }} />
                      <span className={styles.railLabel}>{label}</span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </nav>
          {isTestTransport ? (
            <span className={styles.testTransportPill}>Transporte: Transporte de Teste UI</span>
          ) : null}
        </aside>
        {renderContentColumn()}
      </div>
    );
  }

  // 5. Universal Modern (Default — 'cinema_hud'): Floating Translucent Gaming HUD (NO admin sidebar!)
  return (
    <div className={styles.shell}>
      <header
        className={styles.cinemaHeader}
        aria-label="Navegação principal do Hub"
        data-focus-scope="nav"
      >
        <div className={styles.cinemaLeft}>
          <button
            type="button"
            className={styles.emblemBtn}
            onClick={() => onSelectSection('home')}
            title="Ir para Início"
          >
            <span className={styles.emblemMark} aria-hidden="true">
              UCH
            </span>
            <span className={styles.emblemText}>Universal Console Hub</span>
          </button>

          <nav aria-label="Seções" className={styles.primaryNav}>
            {PRIMARY_NAV_ITEMS.map(({ id, shortLabel, accessibleName, Icon }) => {
              const isActive = activeSection === id;
              return (
                <button
                  key={id}
                  type="button"
                  className={`${styles.cinemaTab} ${isActive ? styles.cinemaTabActive : ''}`}
                  aria-current={isActive ? 'page' : undefined}
                  aria-label={accessibleName}
                  data-focus-id={`nav-${id}`}
                  onClick={() => onSelectSection(id)}
                >
                  <Icon size={16} aria-hidden="true" />
                  <span>{shortLabel}</span>
                </button>
              );
            })}
          </nav>
        </div>

        <div className={styles.cinemaRight}>
          {isTestTransport ? (
            <span className={styles.testTransportPill}>Transporte: Transporte de Teste UI</span>
          ) : null}

          {SECONDARY_ICON_ITEMS.map(({ id, label, Icon }) => {
            const isActive = activeSection === id;
            return (
              <button
                key={id}
                type="button"
                className={`${styles.hudIconBtn} ${isActive ? styles.hudIconBtnActive : ''}`}
                aria-current={isActive ? 'page' : undefined}
                aria-label={label}
                title={label}
                data-focus-id={`nav-${id}`}
                onClick={() => onSelectSection(id)}
              >
                <Icon size={17} aria-hidden="true" />
              </button>
            );
          })}

          <button
            type="button"
            className={styles.hudIconBtn}
            onClick={() => void toggleDisplayMode()}
            aria-label={
              displayMode === 'fullscreen'
                ? 'Alternar para Modo Desktop'
                : 'Alternar para Modo Fullscreen'
            }
            title={displayMode === 'fullscreen' ? 'Modo Desktop (F11)' : 'Modo Fullscreen TV (F11)'}
          >
            {displayMode === 'fullscreen' ? (
              <Minimize2 size={16} aria-hidden="true" />
            ) : (
              <Maximize2 size={16} aria-hidden="true" />
            )}
          </button>

          <button
            type="button"
            className={styles.hudIconBtn}
            onClick={() => setQuickMenuOpen(true)}
            aria-label="Abrir Menu Rápido"
            title={`Menu Rápido (${glyphFor('quick_menu')})`}
          >
            <SlidersHorizontal size={16} aria-hidden="true" />
          </button>

          {showClock ? (
            <span className={styles.clockQuiet} aria-label="Relógio local">
              {clockStr}
            </span>
          ) : null}

          <button
            type="button"
            className={styles.profilePill}
            aria-label="Perfil Universal"
            title={`Perfil Universal — ${profileDisplayName} (@${profileHandle})`}
            data-focus-id="nav-profile"
            onClick={() => onSelectSection('profile')}
          >
            <span className={styles.profileAvatar} aria-hidden="true">
              {initials}
            </span>
            <span>{profileDisplayName}</span>
          </button>
        </div>
      </header>

      {renderContentColumn()}
    </div>
  );
}

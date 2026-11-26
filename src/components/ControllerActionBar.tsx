import { Gamepad2 } from 'lucide-react';
import type { HubSectionId } from '../hooks/useHubNavigation';
import { useInput } from '../input/InputProvider';
import styles from './ControllerActionBar.module.css';

export interface ControllerActionBarProps {
  activeSection?: HubSectionId;
  hasDetailView?: boolean;
  hasGames?: boolean;
}

export function ControllerActionBar({
  activeSection = 'home',
  hasDetailView = false,
  hasGames = false,
}: ControllerActionBarProps) {
  const {
    connectedGamepads,
    displayMode,
    glyphFor,
    activeGlyphFamily,
    dispatchAction,
    setQuickMenuOpen,
    toggleDisplayMode,
  } = useInput();
  const primaryPad = connectedGamepads[0] ?? null;

  // Context-sensitive confirm & secondary prompts tailored to the current screen!
  const confirmLabel =
    hasDetailView
      ? 'Confirmar'
      : activeSection === 'library'
        ? 'Abrir Jogo'
        : activeSection === 'consoles'
          ? 'Entrar no Console'
          : activeSection === 'themes'
            ? 'Aplicar Tema'
            : hasGames && activeSection === 'home'
              ? 'Jogar / Abrir'
              : 'Selecionar';

  const showFavoriteHint = (activeSection === 'library' && hasGames) || hasDetailView;
  const showPageJump = activeSection === 'library' && hasGames;
  const showBack = hasDetailView || activeSection !== 'home';

  return (
    <footer
      className={styles.bar}
      aria-label="Atalhos de controle e teclado"
      data-focus-ignore="true"
    >
      <div className={styles.hints}>
        <button
          type="button"
          tabIndex={-1}
          data-focus-ignore="true"
          className={styles.cmdBtn}
          aria-label="Atalho do controle: Confirmar"
          onClick={() => dispatchAction('confirm', 'keyboard')}
          title="Executar elemento em foco"
        >
          <span className={styles.glyph}>{glyphFor('confirm')}</span>
          <span>{confirmLabel}</span>
        </button>

        {showBack ? (
          <button
            type="button"
            tabIndex={-1}
            data-focus-ignore="true"
            className={styles.cmdBtn}
            aria-label="Atalho do controle: Retornar"
            onClick={() => dispatchAction('back', 'keyboard')}
            title="Voltar ou fechar diálogo"
          >
            <span className={styles.glyph}>{glyphFor('back')}</span>
            <span>Voltar</span>
          </button>
        ) : null}

        {showFavoriteHint ? (
          <button
            type="button"
            tabIndex={-1}
            data-focus-ignore="true"
            className={styles.cmdBtn}
            aria-label="Atalho do controle: Favoritar"
            onClick={() => dispatchAction('secondary', 'keyboard')}
            title="Alternar favorito no jogo em foco"
          >
            <span className={styles.glyph}>{glyphFor('secondary')}</span>
            <span>Favoritar</span>
          </button>
        ) : null}

        {showPageJump ? (
          <button
            type="button"
            tabIndex={-1}
            data-focus-ignore="true"
            className={styles.cmdBtn}
            aria-label="Atalho do controle: Próxima página"
            onClick={() => dispatchAction('page_next', 'keyboard')}
            title="Avançar lista rapidamente"
          >
            <span className={styles.glyph}>
              {glyphFor('page_prev')}/{glyphFor('page_next')}
            </span>
            <span>Página</span>
          </button>
        ) : null}

        <button
          type="button"
          tabIndex={-1}
          data-focus-ignore="true"
          className={styles.cmdBtn}
          aria-label="Atalho do controle: Próxima seção"
          onClick={() => dispatchAction('next_tab', 'keyboard')}
          title="Alternar abas ou seções"
        >
          <span className={styles.glyph}>
            {glyphFor('prev_tab')}/{glyphFor('next_tab')}
          </span>
          <span>Seções</span>
        </button>

        <button
          type="button"
          tabIndex={-1}
          data-focus-ignore="true"
          className={styles.cmdBtn}
          aria-label="Atalho do controle: Menu Rápido"
          onClick={() => setQuickMenuOpen(true)}
          title="Abrir Menu Rápido do Hub"
        >
          <span className={styles.glyph}>{glyphFor('quick_menu')}</span>
          <span>Menu Rápido</span>
        </button>

        <button
          type="button"
          tabIndex={-1}
          data-focus-ignore="true"
          className={styles.cmdBtn}
          aria-label={
            displayMode === 'fullscreen'
              ? 'Atalho do controle: Modo Desktop'
              : 'Atalho do controle: Modo TV'
          }
          onClick={() => void toggleDisplayMode()}
          title="Alternar entre Modo Desktop e Fullscreen TV"
        >
          <span className={styles.glyph}>{glyphFor('toggle_mode')}</span>
          <span>{displayMode === 'fullscreen' ? 'Modo Desktop' : 'Modo TV'}</span>
        </button>
      </div>

      <div className={styles.status} aria-live="polite">
        <Gamepad2 size={14} aria-hidden="true" />
        <span
          className={primaryPad ? styles.dotConnected : styles.dotIdle}
          aria-hidden="true"
        />
        <span>
          {primaryPad
            ? `${primaryPad.name} (${activeGlyphFamily.toUpperCase()})`
            : 'Teclado / Controle pronto'}
        </span>
      </div>
    </footer>
  );
}

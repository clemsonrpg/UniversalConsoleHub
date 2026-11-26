import { Gamepad2 } from 'lucide-react';
import { useInput } from '../input/InputProvider';
import styles from './ControllerActionBar.module.css';

export function ControllerActionBar() {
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
          <span>Confirmar</span>
        </button>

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

        <button
          type="button"
          tabIndex={-1}
          data-focus-ignore="true"
          className={styles.cmdBtn}
          aria-label="Atalho do controle: Seção anterior"
          onClick={() => dispatchAction('prev_tab', 'keyboard')}
          title="Aba ou seção anterior"
        >
          <span className={styles.glyph}>{glyphFor('prev_tab')}</span>
          <span>Anterior</span>
        </button>

        <button
          type="button"
          tabIndex={-1}
          data-focus-ignore="true"
          className={styles.cmdBtn}
          aria-label="Atalho do controle: Próxima seção"
          onClick={() => dispatchAction('next_tab', 'keyboard')}
          title="Próxima aba ou seção"
        >
          <span className={styles.glyph}>{glyphFor('next_tab')}</span>
          <span>Próxima</span>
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

import type { CSSProperties } from 'react';
import type { ConsoleRecord } from '../types/domain';
import { formatIntegrationStage } from '../utils/formatters';
import { CapabilityBadge } from './CapabilityBadge';
import { ConsoleArtwork, getPlatformVisualMeta } from './ConsoleArtwork';
import styles from './ConsoleCard.module.css';

export interface ConsoleCardProps {
  consoleRecord: ConsoleRecord;
  emulatorName?: string;
  emulatorConfigured?: boolean;
  gamesCount?: number;
  lastActivityAt?: string | null;
  onSelect: (slug: string) => void;
}

export function ConsoleCard({
  consoleRecord,
  emulatorName,
  emulatorConfigured = false,
  gamesCount = 0,
  lastActivityAt = null,
  onSelect,
}: ConsoleCardProps) {
  const supportsAuthentic =
    consoleRecord.capabilities.supportedStates.includes('FULL_SYSTEM_BOOT') &&
    consoleRecord.capabilities.supportedStates.includes('ORIGINAL_DASHBOARD');

  const meta = getPlatformVisualMeta(consoleRecord.slug);

  return (
    <button
      type="button"
      className={styles.card}
      style={{ '--platform-accent': meta.accentHex } as CSSProperties}
      data-focus-card="true"
      data-focus-id={`console-card-${consoleRecord.slug}`}
      onClick={() => onSelect(consoleRecord.slug)}
      aria-label={`Abrir detalhes de ${consoleRecord.name}`}
    >
      <div className={styles.artBanner}>
        <ConsoleArtwork slug={consoleRecord.slug} variant="card" showWordmark />
        <div className={styles.artScrim} aria-hidden="true" />
        <div className={styles.bannerBadges}>
          <span className={`${styles.phaseTag} ${emulatorConfigured ? styles.configuredTag : ''}`}>
            {emulatorConfigured
              ? `${emulatorName ?? 'Emulador'} pronto`
              : formatIntegrationStage(consoleRecord.phaseStatus)}
          </span>
          <span className={styles.phaseTag}>
            {gamesCount} {gamesCount === 1 ? 'jogo' : 'jogos'}
          </span>
        </div>
      </div>

      <div className={styles.body}>
        <div className={styles.headerRow}>
          <div>
            <h3 className={styles.name}>{consoleRecord.name}</h3>
            <div className={styles.meta}>
              {consoleRecord.manufacturer} · {consoleRecord.releaseYear}
              {emulatorName ? ` · ${emulatorName}` : ''}
            </div>
          </div>
        </div>

        <div className={styles.statsRow}>
          <div className={styles.statItem}>
            <span>Ambiente</span>
            <span className={styles.statValue}>
              {supportsAuthentic ? 'Sistema Original + Direto' : 'Ambiente Integrado'}
            </span>
          </div>
          <div className={styles.statItem}>
            <span>Última atividade</span>
            <span className={styles.statValue}>{lastActivityAt ?? 'Sem sessões ainda'}</span>
          </div>
        </div>

        <div className={styles.badges}>
          {consoleRecord.capabilities.supportedStates.map((state) => (
            <CapabilityBadge key={state} state={state} />
          ))}
        </div>

        <p className={styles.notes}>{consoleRecord.notes}</p>
      </div>
    </button>
  );
}

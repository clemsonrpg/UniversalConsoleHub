import type { CSSProperties } from 'react';
import { resolveCoverAssetUrl } from '../api/tauriClient';
import { getPlatformVisualMeta } from './ConsoleArtwork';
import styles from './GameCoverArt.module.css';

export interface GameCoverArtProps {
  title: string;
  consoleSlug: string;
  coverPath: string | null;
  releaseYear?: number | null;
  developer?: string | null;
  /** Set true when the card already displays the title cleanly below, avoiding duplicate accessible text */
  decorativeFallback?: boolean;
  className?: string;
}

export function GameCoverArt({
  title,
  consoleSlug,
  coverPath,
  releaseYear = null,
  developer = null,
  decorativeFallback = true,
  className = '',
}: GameCoverArtProps) {
  const coverUrl = resolveCoverAssetUrl(coverPath);
  const visual = getPlatformVisualMeta(consoleSlug);

  if (coverUrl) {
    return (
      <div className={`${styles.frame} ${className}`}>
        <img src={coverUrl} alt={`Capa de ${title}`} className={styles.img} loading="lazy" />
      </div>
    );
  }

  const customVars = {
    '--cover-accent': visual.accentHex,
    '--cover-glow': visual.glowRgba,
  } as CSSProperties;

  return (
    <div
      className={`${styles.frame} ${className}`}
      style={customVars}
      aria-hidden={decorativeFallback ? 'true' : undefined}
    >
      <div className={styles.fallbackCanvas} />
      <span className={styles.spineStripe} />
      <div className={styles.fallbackInner}>
        <span className={styles.fallbackPlatform}>{visual.shortCode}</span>
        <div>
          <div className={styles.fallbackTitle}>{decorativeFallback ? visual.shortCode : title}</div>
          {developer || releaseYear ? (
            <div className={styles.fallbackMeta}>
              {[developer, releaseYear].filter(Boolean).join(' · ')}
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}

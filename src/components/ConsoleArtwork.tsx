import styles from './ConsoleArtwork.module.css';

export interface PlatformVisualMeta {
  slug: string;
  accentHex: string;
  glowRgba: string;
  shortCode: string;
  eraTag: string;
}

const PLATFORM_META: Record<string, PlatformVisualMeta> = {
  ps3: {
    slug: 'ps3',
    accentHex: '#3b82f6',
    glowRgba: 'rgba(37, 99, 235, 0.44)',
    shortCode: 'PS3',
    eraTag: '7ª Geração · Cell Broadband',
  },
  ps2: {
    slug: 'ps2',
    accentHex: '#06b6d4',
    glowRgba: 'rgba(37, 99, 235, 0.42)',
    shortCode: 'PS2',
    eraTag: '6ª Geração · Emotion Engine',
  },
  wii: {
    slug: 'wii',
    accentHex: '#38bdf8',
    glowRgba: 'rgba(56, 189, 248, 0.40)',
    shortCode: 'Wii',
    eraTag: '7ª Geração · Motion Console',
  },
  xbox: {
    slug: 'xbox',
    accentHex: '#22c55e',
    glowRgba: 'rgba(22, 163, 74, 0.44)',
    shortCode: 'XBOX',
    eraTag: '6ª Geração · DirectX Hardware',
  },
  xbox360: {
    slug: 'xbox360',
    accentHex: '#10b981',
    glowRgba: 'rgba(16, 185, 129, 0.42)',
    shortCode: '360',
    eraTag: '7ª Geração · Xenon',
  },
  ps4: {
    slug: 'ps4',
    accentHex: '#60a5fa',
    glowRgba: 'rgba(59, 130, 246, 0.46)',
    shortCode: 'PS4',
    eraTag: '8ª Geração · x86-64',
  },
};

export function getPlatformVisualMeta(slug: string): PlatformVisualMeta {
  return (
    PLATFORM_META[slug] ?? {
      slug,
      accentHex: '#60a5fa',
      glowRgba: 'rgba(96, 165, 250, 0.30)',
      shortCode: slug.slice(0, 3).toUpperCase(),
      eraTag: 'Console',
    }
  );
}

export interface ConsoleArtworkProps {
  slug: string;
  variant?: 'card' | 'compact' | 'hero';
  showWordmark?: boolean;
  className?: string;
}

/**
 * Original architectural hardware illustrations inspired by iconic console industrial design.
 * Contains zero proprietary/trademarked vendor logos or extracted firmware assets.
 */
export function ConsoleArtwork({
  slug,
  variant = 'card',
  showWordmark = false,
  className = '',
}: ConsoleArtworkProps) {
  const toneClass =
    slug === 'ps3'
      ? styles.ps3
      : slug === 'ps2'
        ? styles.ps2
        : slug === 'wii'
          ? styles.wii
          : slug === 'xbox'
            ? styles.xbox
            : slug === 'xbox360'
              ? styles.xbox360
              : slug === 'ps4'
                ? styles.ps4
                : styles.generic;

  const meta = getPlatformVisualMeta(slug);
  const svgClass = `${styles.svg} ${
    variant === 'hero' ? styles.svgHero : variant === 'compact' ? styles.svgCompact : ''
  }`;

  return (
    <div className={`${styles.stage} ${toneClass} ${className}`} aria-hidden="true">
      <div className={styles.halo} />
      <div className={styles.sheen} />
      <div className={styles.floorLine} />

      {slug === 'ps3' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id={`ps3Body-${variant}`} x1="20" y1="20" x2="340" y2="170" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#314261" />
              <stop offset="45%" stopColor="#141c2b" />
              <stop offset="100%" stopColor="#070a11" />
            </linearGradient>
            <linearGradient id={`ps3Chrome-${variant}`} x1="56" y1="54" x2="306" y2="54" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#94a3b8" stopOpacity="0.3" />
              <stop offset="50%" stopColor="#f8fafc" stopOpacity="0.95" />
              <stop offset="100%" stopColor="#94a3b8" stopOpacity="0.3" />
            </linearGradient>
          </defs>
          <path
            d="M34 72 C90 34, 270 34, 326 72 L336 136 C337 147, 328 154, 316 154 L44 154 C32 154, 23 147, 24 136 Z"
            fill={`url(#ps3Body-${variant})`}
            stroke="rgba(191,219,254,0.34)"
            strokeWidth="1.5"
          />
          <path
            d="M48 78 C102 48, 258 48, 312 78"
            stroke={`url(#ps3Chrome-${variant})`}
            strokeWidth="3.5"
            strokeLinecap="round"
          />
          <path
            d="M66 62 C132 43, 228 43, 294 62"
            stroke="rgba(255,255,255,0.28)"
            strokeWidth="1.4"
            strokeLinecap="round"
          />
          <rect x="42" y="112" width="276" height="12" rx="6" fill="#04060b" />
          <rect x="74" y="116" width="144" height="4" rx="2" fill="#3b82f6" />
          <rect x="92" y="117" width="108" height="2" rx="1" fill="#93c5fd" />
          <circle cx="272" cy="118" r="3.5" fill="#22c55e" />
          <circle cx="290" cy="118" r="3" fill="#60a5fa" />
          {/* Companion minimalist controller accent shadow */}
          <ellipse cx="180" cy="166" rx="146" ry="8" fill="rgba(59,130,246,0.28)" />
        </svg>
      ) : null}

      {slug === 'ps2' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id={`ps2Body-${variant}`} x1="34" y1="36" x2="326" y2="150" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#24324a" />
              <stop offset="100%" stopColor="#080d18" />
            </linearGradient>
            <linearGradient id={`ps2Bar-${variant}`} x1="34" y1="102" x2="326" y2="102" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#06b6d4" />
              <stop offset="50%" stopColor="#3b82f6" />
              <stop offset="100%" stopColor="#1d4ed8" />
            </linearGradient>
          </defs>
          <rect x="34" y="44" width="292" height="58" rx="4" fill={`url(#ps2Body-${variant})`} stroke="rgba(147,197,253,0.3)" strokeWidth="1.5" />
          <rect x="52" y="106" width="256" height="36" rx="3" fill="#090f1d" stroke="rgba(148,163,184,0.24)" strokeWidth="1.2" />
          {/* Iconic ventilation grooves */}
          <line x1="48" y1="56" x2="212" y2="56" stroke="rgba(255,255,255,0.14)" strokeWidth="2.5" />
          <line x1="48" y1="67" x2="212" y2="67" stroke="rgba(255,255,255,0.14)" strokeWidth="2.5" />
          <line x1="48" y1="78" x2="212" y2="78" stroke="rgba(255,255,255,0.14)" strokeWidth="2.5" />
          <line x1="48" y1="89" x2="212" y2="89" stroke="rgba(255,255,255,0.14)" strokeWidth="2.5" />
          {/* Iconic cyan-cobalt separator beam */}
          <rect x="34" y="101" width="292" height="5" fill={`url(#ps2Bar-${variant})`} />
          {/* Disc tray + dual memory card slots */}
          <rect x="228" y="56" width="84" height="28" rx="2" fill="#0d172e" stroke="rgba(56,189,248,0.5)" strokeWidth="1.2" />
          <rect x="74" y="116" width="46" height="10" rx="2" fill="#04070e" stroke="rgba(148,163,184,0.2)" />
          <rect x="132" y="116" width="46" height="10" rx="2" fill="#04070e" stroke="rgba(148,163,184,0.2)" />
          <circle cx="288" cy="124" r="3.5" fill="#22c55e" />
          <circle cx="270" cy="124" r="3.5" fill="#38bdf8" />
          <ellipse cx="180" cy="158" rx="138" ry="7" fill="rgba(56,189,248,0.28)" />
        </svg>
      ) : null}

      {slug === 'wii' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id={`wiiBody-${variant}`} x1="110" y1="14" x2="245" y2="168" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#ffffff" />
              <stop offset="55%" stopColor="#e2e8f0" />
              <stop offset="100%" stopColor="#94a3b8" />
            </linearGradient>
          </defs>
          {/* Tilted silver pedestal */}
          <path d="M98 152 L252 152 L238 166 L112 166 Z" fill="#64748b" stroke="rgba(255,255,255,0.4)" strokeWidth="1.2" />
          {/* Main pearl-white angled console */}
          <g transform="skewX(-8) translate(16, 0)">
            <rect
              x="122"
              y="18"
              width="82"
              height="136"
              rx="7"
              fill={`url(#wiiBody-${variant})`}
              stroke="rgba(255,255,255,0.85)"
              strokeWidth="1.6"
            />
            {/* Glowing cyan optical slot */}
            <rect x="182" y="32" width="7" height="98" rx="3.5" fill="#0284c7" />
            <rect x="184" y="34" width="3" height="94" rx="1.5" fill="#e0f2fe" />
            {/* Front door groove & round buttons */}
            <rect x="134" y="76" width="34" height="58" rx="3" fill="rgba(148,163,184,0.22)" stroke="rgba(100,116,139,0.3)" />
            <circle cx="144" cy="40" r="5" fill="#f8fafc" stroke="#64748b" strokeWidth="1.2" />
            <circle cx="144" cy="56" r="3.5" fill="#f8fafc" stroke="#64748b" strokeWidth="1.1" />
          </g>
          {/* Minimalist motion remote silhouette beside stand */}
          <rect x="242" y="54" width="26" height="96" rx="6" fill="#f1f5f9" stroke="rgba(255,255,255,0.7)" strokeWidth="1.2" />
          <path d="M255 72 V84 M249 78 H261" stroke="#64748b" strokeWidth="2.5" strokeLinecap="round" />
          <circle cx="255" cy="98" r="5" fill="#cbd5e1" stroke="#64748b" />
          <circle cx="255" cy="136" r="2.2" fill="#38bdf8" />
          <ellipse cx="180" cy="170" rx="112" ry="7" fill="rgba(56,189,248,0.34)" />
        </svg>
      ) : null}

      {slug === 'xbox' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id={`xbBody-${variant}`} x1="30" y1="30" x2="330" y2="156" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#243329" />
              <stop offset="50%" stopColor="#101812" />
              <stop offset="100%" stopColor="#060907" />
            </linearGradient>
          </defs>
          <rect x="32" y="42" width="296" height="102" rx="12" fill={`url(#xbBody-${variant})`} stroke="rgba(74,222,128,0.4)" strokeWidth="1.6" />
          {/* Sculpted diagonal X channels */}
          <path d="M52 50 L308 136 M308 50 L52 136" stroke="rgba(255,255,255,0.1)" strokeWidth="18" strokeLinecap="round" />
          <path d="M52 50 L308 136 M308 50 L52 136" stroke="rgba(34,197,94,0.16)" strokeWidth="3" strokeLinecap="round" />
          {/* Glowing Emerald Center Jewel */}
          <circle cx="180" cy="93" r="27" fill="#052e16" stroke="#22c55e" strokeWidth="2.8" />
          <circle cx="180" cy="93" r="17" fill="#16a34a" opacity="0.82" />
          <path d="M170 83 L190 103 M190 83 L170 103" stroke="#ecfdf5" strokeWidth="3.5" strokeLinecap="round" />
          {/* 4 Controller Ports */}
          <rect x="58" y="130" width="42" height="7" rx="2.5" fill="#020503" stroke="rgba(74,222,128,0.22)" />
          <rect x="112" y="130" width="42" height="7" rx="2.5" fill="#020503" stroke="rgba(74,222,128,0.22)" />
          <rect x="206" y="130" width="42" height="7" rx="2.5" fill="#020503" stroke="rgba(74,222,128,0.22)" />
          <rect x="260" y="130" width="42" height="7" rx="2.5" fill="#020503" stroke="rgba(74,222,128,0.22)" />
          <ellipse cx="180" cy="160" rx="142" ry="8" fill="rgba(34,197,94,0.3)" />
        </svg>
      ) : null}

      {slug === 'xbox360' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id={`x360Body-${variant}`} x1="36" y1="38" x2="324" y2="148" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#354642" />
              <stop offset="48%" stopColor="#1b2624" />
              <stop offset="100%" stopColor="#0b1110" />
            </linearGradient>
          </defs>
          {/* Iconic pinched concave silhouette */}
          <path
            d="M38 48 Q180 68 322 48 L330 140 Q180 120 30 140 Z"
            fill={`url(#x360Body-${variant})`}
            stroke="rgba(52,211,153,0.45)"
            strokeWidth="1.6"
          />
          {/* Brushed chrome disc tray */}
          <rect x="60" y="74" width="136" height="18" rx="5" fill="#0d1514" stroke="rgba(226,232,240,0.5)" strokeWidth="1.3" />
          <rect x="64" y="98" width="66" height="6" rx="3" fill="rgba(255,255,255,0.12)" />
          {/* Luminous Ring of Light */}
          <circle cx="266" cy="95" r="24" fill="#07120e" stroke="rgba(16,185,129,0.28)" strokeWidth="3.5" />
          <path d="M266 71 A24 24 0 0 1 290 95" stroke="#4ade80" strokeWidth="4.8" strokeLinecap="round" />
          <path d="M266 71 A24 24 0 0 0 242 95" stroke="#10b981" strokeWidth="3" strokeLinecap="round" opacity="0.55" />
          <circle cx="266" cy="95" r="9" fill="#10b981" />
          <circle cx="266" cy="95" r="4" fill="#ecfdf5" />
          <ellipse cx="180" cy="158" rx="142" ry="8" fill="rgba(16,185,129,0.32)" />
        </svg>
      ) : null}

      {slug === 'ps4' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id={`ps4Top-${variant}`} x1="40" y1="44" x2="320" y2="108" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#2f3f5c" />
              <stop offset="100%" stopColor="#101828" />
            </linearGradient>
            <linearGradient id={`ps4Light-${variant}`} x1="44" y1="98" x2="312" y2="98" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#93c5fd" />
              <stop offset="50%" stopColor="#3b82f6" />
              <stop offset="100%" stopColor="#1d4ed8" stopOpacity="0.25" />
            </linearGradient>
          </defs>
          <path d="M56 48 L330 48 L312 95 L38 95 Z" fill={`url(#ps4Top-${variant})`} stroke="rgba(191,219,254,0.34)" strokeWidth="1.4" />
          <path d="M56 48 L158 48 L140 95 L38 95 Z" fill="rgba(255,255,255,0.08)" />
          {/* Razor luminous cobalt light strip */}
          <path d="M40 98 L310 98" stroke={`url(#ps4Light-${variant})`} strokeWidth="5" strokeLinecap="round" />
          <path d="M44 98 L210 98" stroke="#dbeafe" strokeWidth="1.5" strokeLinecap="round" opacity="0.85" />
          <path d="M40 103 L310 103 L294 144 L26 144 Z" fill="#090e1a" stroke="rgba(148,163,184,0.24)" strokeWidth="1.3" />
          <ellipse cx="176" cy="160" rx="144" ry="7" fill="rgba(59,130,246,0.32)" />
        </svg>
      ) : null}

      {!['ps3', 'ps2', 'wii', 'xbox', 'xbox360', 'ps4'].includes(slug) ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <rect x="44" y="54" width="272" height="84" rx="12" fill="#131b29" stroke="rgba(148,163,184,0.3)" strokeWidth="1.5" />
          <rect x="68" y="92" width="140" height="6" rx="3" fill="#3b82f6" />
          <circle cx="282" cy="95" r="8" fill="#22c55e" />
        </svg>
      ) : null}

      {showWordmark ? (
        <span className={styles.wordmark}>
          {meta.shortCode} · {meta.eraTag}
        </span>
      ) : null}
    </div>
  );
}

/**
 * Multi-generation hardware panorama showcased on the Hub Home when no single game is selected,
 * giving immediate identity as a Multi-Console Ecosystem rather than a single-emulator launcher.
 */
export function MultiConsolePanorama({
  consoles,
}: {
  consoles: Array<{ slug: string; name: string }>;
}) {
  const showcase = consoles.slice(0, 6);
  return (
    <div className={styles.panorama} aria-hidden="true">
      <div className={styles.panoramaGlow} />
      <div className={styles.panoramaGrid}>
        {showcase.map((c) => (
          <div key={c.slug} className={styles.panoramaTile}>
            <ConsoleArtwork slug={c.slug} variant="compact" />
            <span className={styles.panoramaTag}>{c.name}</span>
          </div>
        ))}
      </div>
    </div>
  );
}

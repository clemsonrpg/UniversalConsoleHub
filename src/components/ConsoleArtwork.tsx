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
    glowRgba: 'rgba(37, 99, 235, 0.36)',
    shortCode: 'PS3',
    eraTag: '7ª Geração · Cell Broadband',
  },
  ps2: {
    slug: 'ps2',
    accentHex: '#2563eb',
    glowRgba: 'rgba(37, 99, 235, 0.32)',
    shortCode: 'PS2',
    eraTag: '6ª Geração · Emotion Engine',
  },
  wii: {
    slug: 'wii',
    accentHex: '#38bdf8',
    glowRgba: 'rgba(56, 189, 248, 0.32)',
    shortCode: 'Wii',
    eraTag: '7ª Geração · Motion Console',
  },
  xbox: {
    slug: 'xbox',
    accentHex: '#22c55e',
    glowRgba: 'rgba(22, 163, 74, 0.34)',
    shortCode: 'XBOX',
    eraTag: '6ª Geração · DirectX Hardware',
  },
  xbox360: {
    slug: 'xbox360',
    accentHex: '#10b981',
    glowRgba: 'rgba(16, 185, 129, 0.34)',
    shortCode: '360',
    eraTag: '7ª Geração · Xenon Architecture',
  },
  ps4: {
    slug: 'ps4',
    accentHex: '#60a5fa',
    glowRgba: 'rgba(59, 130, 246, 0.36)',
    shortCode: 'PS4',
    eraTag: '8ª Geração · x86-64',
  },
};

export function getPlatformVisualMeta(slug: string): PlatformVisualMeta {
  return (
    PLATFORM_META[slug] ?? {
      slug,
      accentHex: '#60a5fa',
      glowRgba: 'rgba(96, 165, 250, 0.25)',
      shortCode: slug.slice(0, 3).toUpperCase(),
      eraTag: 'Console',
    }
  );
}

export interface ConsoleArtworkProps {
  slug: string;
  variant?: 'card' | 'hero';
  showWordmark?: boolean;
  className?: string;
}

/**
 * Original architectural hardware silhouettes inspired by console industrial design.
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
  const svgClass = `${styles.svg} ${variant === 'hero' ? styles.svgHero : ''}`;

  return (
    <div className={`${styles.stage} ${toneClass} ${className}`} aria-hidden="true">
      <div className={styles.halo} />
      <div className={styles.gridMesh} />

      {slug === 'ps3' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id="ps3Body" x1="20" y1="20" x2="340" y2="170" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#263248" />
              <stop offset="48%" stopColor="#121824" />
              <stop offset="100%" stopColor="#080b12" />
            </linearGradient>
            <linearGradient id="ps3Chrome" x1="60" y1="54" x2="310" y2="54" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#64748b" stopOpacity="0.3" />
              <stop offset="50%" stopColor="#e2e8f0" stopOpacity="0.85" />
              <stop offset="100%" stopColor="#64748b" stopOpacity="0.3" />
            </linearGradient>
          </defs>
          {/* Curved monolithic chassis */}
          <path
            d="M36 74 C92 38, 268 38, 324 74 L334 138 C335 148, 326 154, 314 154 L46 154 C34 154, 25 148, 26 138 Z"
            fill="url(#ps3Body)"
            stroke="rgba(148,163,184,0.28)"
            strokeWidth="1.5"
          />
          {/* Brushed silver trim ridge */}
          <path
            d="M52 79 C104 52, 256 52, 308 79"
            stroke="url(#ps3Chrome)"
            strokeWidth="3"
            strokeLinecap="round"
          />
          {/* Optical disc slot & lower deck shadow */}
          <rect x="44" y="114" width="272" height="10" rx="5" fill="#05070c" />
          <rect x="76" y="117" width="136" height="3.5" rx="1.75" fill="#3b82f6" opacity="0.92" />
          {/* Power & eject LEDs */}
          <circle cx="274" cy="119" r="3" fill="#22c55e" />
          <circle cx="290" cy="119" r="2.5" fill="#60a5fa" />
          {/* Gloss reflection arc */}
          <path
            d="M66 64 C130 47, 224 47, 290 64"
            stroke="rgba(255,255,255,0.22)"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
          {/* Pedestal reflection */}
          <ellipse cx="180" cy="164" rx="142" ry="7" fill="rgba(59,130,246,0.18)" />
        </svg>
      ) : null}

      {slug === 'ps2' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id="ps2Body" x1="40" y1="30" x2="320" y2="160" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#1e293b" />
              <stop offset="100%" stopColor="#080c14" />
            </linearGradient>
          </defs>
          {/* Classic stepped monolithic horizontal slab */}
          <rect x="34" y="50" width="292" height="58" rx="4" fill="url(#ps2Body)" stroke="rgba(148,163,184,0.25)" strokeWidth="1.5" />
          <rect x="48" y="108" width="264" height="34" rx="3" fill="#0a0f1a" stroke="rgba(148,163,184,0.18)" strokeWidth="1.2" />
          {/* Cooling ribs */}
          <line x1="46" y1="64" x2="220" y2="64" stroke="rgba(255,255,255,0.09)" strokeWidth="2" />
          <line x1="46" y1="74" x2="220" y2="74" stroke="rgba(255,255,255,0.09)" strokeWidth="2" />
          <line x1="46" y1="84" x2="220" y2="84" stroke="rgba(255,255,255,0.09)" strokeWidth="2" />
          <line x1="46" y1="94" x2="220" y2="94" stroke="rgba(255,255,255,0.09)" strokeWidth="2" />
          {/* Cobalt accent stripe */}
          <rect x="34" y="104" width="292" height="4" fill="#2563eb" />
          {/* Disc tray + status LEDs */}
          <rect x="234" y="62" width="76" height="24" rx="2" fill="#0f172a" stroke="rgba(59,130,246,0.4)" />
          <circle cx="298" cy="124" r="3" fill="#22c55e" />
          <circle cx="282" cy="124" r="3" fill="#38bdf8" />
          <ellipse cx="180" cy="156" rx="132" ry="6" fill="rgba(37,99,235,0.22)" />
        </svg>
      ) : null}

      {slug === 'wii' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id="wiiBody" x1="120" y1="18" x2="240" y2="168" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#f1f5f9" />
              <stop offset="65%" stopColor="#cbd5e1" />
              <stop offset="100%" stopColor="#94a3b8" />
            </linearGradient>
          </defs>
          {/* Silver angled stand */}
          <path d="M112 152 L248 152 L236 164 L124 164 Z" fill="#475569" stroke="rgba(255,255,255,0.25)" />
          {/* Tilted sleek white vertical tower */}
          <g transform="skewX(-7) translate(16, 0)">
            <rect
              x="132"
              y="22"
              width="78"
              height="132"
              rx="6"
              fill="url(#wiiBody)"
              stroke="rgba(255,255,255,0.65)"
              strokeWidth="1.5"
            />
            {/* Signature glowing ice-blue optical disc slot */}
            <rect x="190" y="36" width="5" height="92" rx="2.5" fill="#0ea5e9" />
            <rect x="191.5" y="38" width="2" height="88" rx="1" fill="#e0f2fe" />
            {/* Minimalist power / reset / eject buttons */}
            <circle cx="152" cy="44" r="4.5" fill="#e2e8f0" stroke="#64748b" strokeWidth="1" />
            <circle cx="152" cy="60" r="3.2" fill="#e2e8f0" stroke="#64748b" strokeWidth="1" />
            <circle cx="152" cy="114" r="4.5" fill="#e2e8f0" stroke="#64748b" strokeWidth="1" />
          </g>
          <ellipse cx="180" cy="168" rx="96" ry="6" fill="rgba(56,189,248,0.28)" />
        </svg>
      ) : null}

      {slug === 'xbox' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id="xbBody" x1="30" y1="32" x2="330" y2="156" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#1e2822" />
              <stop offset="55%" stopColor="#0f1511" />
              <stop offset="100%" stopColor="#070a08" />
            </linearGradient>
          </defs>
          {/* Heavy sculpted X-embossed industrial chassis */}
          <rect x="34" y="46" width="292" height="98" rx="10" fill="url(#xbBody)" stroke="rgba(74,222,128,0.26)" strokeWidth="1.5" />
          {/* Bold embossed X diagonal ribs */}
          <path d="M56 54 L304 136 M304 54 L56 136" stroke="rgba(255,255,255,0.08)" strokeWidth="16" strokeLinecap="round" />
          {/* Emerald center jewel */}
          <circle cx="180" cy="95" r="24" fill="#052e16" stroke="#22c55e" strokeWidth="2.5" />
          <circle cx="180" cy="95" r="14" fill="#16a34a" opacity="0.72" />
          <path d="M172 87 L188 103 M188 87 L172 103" stroke="#dcfce7" strokeWidth="3" strokeLinecap="round" />
          {/* Front ports strip */}
          <rect x="64" y="132" width="38" height="6" rx="2" fill="#020403" />
          <rect x="114" y="132" width="38" height="6" rx="2" fill="#020403" />
          <rect x="208" y="132" width="38" height="6" rx="2" fill="#020403" />
          <rect x="258" y="132" width="38" height="6" rx="2" fill="#020403" />
          <ellipse cx="180" cy="158" rx="134" ry="7" fill="rgba(34,197,94,0.22)" />
        </svg>
      ) : null}

      {slug === 'xbox360' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id="x360Body" x1="36" y1="42" x2="324" y2="148" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#263330" />
              <stop offset="50%" stopColor="#161f1d" />
              <stop offset="100%" stopColor="#0a0f0e" />
            </linearGradient>
          </defs>
          {/* Concave sculpted 360 profile */}
          <path
            d="M42 54 Q180 68 318 54 L326 138 Q180 124 34 138 Z"
            fill="url(#x360Body)"
            stroke="rgba(16,185,129,0.34)"
            strokeWidth="1.5"
          />
          {/* Chrome disc tray */}
          <rect x="66" y="76" width="126" height="16" rx="4" fill="#0b1110" stroke="rgba(226,232,240,0.38)" strokeWidth="1.2" />
          {/* Signature glowing Ring of Light */}
          <circle cx="268" cy="95" r="20" fill="#08120f" stroke="rgba(16,185,129,0.25)" strokeWidth="3" />
          <path d="M268 75 A20 20 0 0 1 288 95" stroke="#22c55e" strokeWidth="4" strokeLinecap="round" />
          <path d="M268 75 A20 20 0 0 0 248 95" stroke="#10b981" strokeWidth="2.5" strokeLinecap="round" opacity="0.5" />
          <circle cx="268" cy="95" r="7" fill="#10b981" opacity="0.85" />
          <ellipse cx="180" cy="154" rx="136" ry="7" fill="rgba(16,185,129,0.24)" />
        </svg>
      ) : null}

      {slug === 'ps4' ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <defs>
            <linearGradient id="ps4Top" x1="40" y1="44" x2="320" y2="112" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#263144" />
              <stop offset="100%" stopColor="#0e141f" />
            </linearGradient>
            <linearGradient id="ps4Light" x1="52" y1="98" x2="314" y2="98" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#60a5fa" />
              <stop offset="55%" stopColor="#3b82f6" />
              <stop offset="100%" stopColor="#1d4ed8" stopOpacity="0.25" />
            </linearGradient>
          </defs>
          {/* Upper slanted architectural slab */}
          <path d="M56 54 L326 54 L310 96 L40 96 Z" fill="url(#ps4Top)" stroke="rgba(148,163,184,0.28)" strokeWidth="1.3" />
          {/* Luminous signature cobalt light bar */}
          <path d="M44 98 L308 98" stroke="url(#ps4Light)" strokeWidth="4" strokeLinecap="round" />
          {/* Lower matte slab */}
          <path d="M44 103 L308 103 L294 140 L30 140 Z" fill="#090d16" stroke="rgba(148,163,184,0.2)" strokeWidth="1.2" />
          {/* Gloss half-panel accent */}
          <path d="M56 54 L154 54 L138 96 L40 96 Z" fill="rgba(255,255,255,0.06)" />
          <ellipse cx="176" cy="156" rx="138" ry="6" fill="rgba(59,130,246,0.26)" />
        </svg>
      ) : null}

      {!['ps3', 'ps2', 'wii', 'xbox', 'xbox360', 'ps4'].includes(slug) ? (
        <svg viewBox="0 0 360 190" className={svgClass} fill="none">
          <rect x="44" y="54" width="272" height="84" rx="12" fill="#131b29" stroke="rgba(148,163,184,0.3)" strokeWidth="1.5" />
          <rect x="68" y="92" width="140" height="6" rx="3" fill="#3b82f6" />
          <circle cx="282" cy="95" r="8" fill="#22c55e" />
        </svg>
      ) : null}

      {showWordmark ? <span className={styles.wordmark}>{meta.shortCode} · {meta.eraTag}</span> : null}
    </div>
  );
}

import { useId } from 'react';

export interface XboxAvatarAppearance {
  bodyType: string;
  skinTone: string;
  hairStyle: string;
  hairColor: string;
  eyeStyle: string;
  eyeColor: string;
  facialHair: string;
  outfitStyle: string;
  outfitColor: string;
  bottomStyle: string;
  bottomColor: string;
  accessory: string;
  accessoryColor: string;
  expression: string;
  backdropTheme: string;
}

export const DEFAULT_XBOX_AVATAR: XboxAvatarAppearance = {
  bodyType: 'standard',
  skinTone: '#D8A47F',
  hairStyle: 'short_crop',
  hairColor: '#2B211A',
  eyeStyle: 'classic',
  eyeColor: '#2F6F4E',
  facialHair: 'none',
  outfitStyle: 'hoodie',
  outfitColor: '#107C10',
  bottomStyle: 'jeans',
  bottomColor: '#26323D',
  accessory: 'none',
  accessoryColor: '#52B043',
  expression: 'smile',
  backdropTheme: 'nxe_green',
};

interface XboxAvatarRendererProps {
  avatar: XboxAvatarAppearance;
  variant?: 'full' | 'bust';
  className?: string;
  title?: string;
}

function safeHex(raw: string | undefined, fallback: string): string {
  const s = (raw ?? '').trim();
  return /^#[0-9A-Fa-f]{6}$/.test(s) ? s : fallback;
}

function darkenHex(hex: string, factor = 0.72): string {
  const clean = safeHex(hex, '#222222').slice(1);
  const r = Math.max(0, Math.min(255, Math.round(parseInt(clean.slice(0, 2), 16) * factor)));
  const g = Math.max(0, Math.min(255, Math.round(parseInt(clean.slice(2, 4), 16) * factor)));
  const b = Math.max(0, Math.min(255, Math.round(parseInt(clean.slice(4, 6), 16) * factor)));
  return `#${r.toString(16).padStart(2, '0')}${g.toString(16).padStart(2, '0')}${b
    .toString(16)
    .padStart(2, '0')}`;
}

function lightenHex(hex: string, amount = 0.2): string {
  const clean = safeHex(hex, '#444444').slice(1);
  const mix = (v: number) => Math.max(0, Math.min(255, Math.round(v + (255 - v) * amount)));
  const r = mix(parseInt(clean.slice(0, 2), 16));
  const g = mix(parseInt(clean.slice(2, 4), 16));
  const b = mix(parseInt(clean.slice(4, 6), 16));
  return `#${r.toString(16).padStart(2, '0')}${g.toString(16).padStart(2, '0')}${b
    .toString(16)
    .padStart(2, '0')}`;
}

export function XboxAvatarRenderer({
  avatar,
  variant = 'full',
  className,
  title = 'Avatar Universal Xbox 360',
}: XboxAvatarRendererProps) {
  const uid = useId().replace(/:/g, '');
  const skin = safeHex(avatar.skinTone, '#D8A47F');
  const skinShadow = darkenHex(skin, 0.84);
  const hair = safeHex(avatar.hairColor, '#2B211A');
  const hairHighlight = lightenHex(hair, 0.18);
  const eyeColor = safeHex(avatar.eyeColor, '#2F6F4E');
  const outfit = safeHex(avatar.outfitColor, '#107C10');
  const outfitDark = darkenHex(outfit, 0.7);
  const outfitLight = lightenHex(outfit, 0.18);
  const bottom = safeHex(avatar.bottomColor, '#26323D');
  const bottomDark = darkenHex(bottom, 0.72);
  const accColor = safeHex(avatar.accessoryColor, '#52B043');
  const accDark = darkenHex(accColor, 0.7);

  // Body geometry variations
  const bodyScale = (() => {
    switch (avatar.bodyType) {
      case 'athletic':
        return { shoulderW: 44, waistW: 30, torsoH: 74, headY: 84, headR: 34, legTop: 196 };
      case 'compact':
        return { shoulderW: 36, waistW: 32, torsoH: 64, headY: 96, headR: 36, legTop: 198 };
      case 'tall':
        return { shoulderW: 38, waistW: 29, torsoH: 80, headY: 74, headR: 32, legTop: 192 };
      default:
        return { shoulderW: 39, waistW: 31, torsoH: 72, headY: 86, headR: 34, legTop: 196 };
    }
  })();

  const cx = 110;
  const torsoTop = bodyScale.headY + bodyScale.headR + 6;
  const torsoBottom = torsoTop + bodyScale.torsoH;
  const viewBox = variant === 'bust' ? '26 24 168 168' : '0 0 220 296';

  const backdropConfig = (() => {
    switch (avatar.backdropTheme) {
      case 'metro_slate':
        return { bg1: '#161d24', bg2: '#0f1419', accent: '#3aa0e8', floor: '#1d262f' };
      case 'gold_vip':
        return { bg1: '#2b220d', bg2: '#141007', accent: '#d4a017', floor: '#281f0b' };
      case 'blades_silver':
        return { bg1: '#262d33', bg2: '#15191d', accent: '#9bb0c1', floor: '#232a30' };
      case 'obsidian_grid':
        return { bg1: '#12151a', bg2: '#090b0e', accent: '#52b043', floor: '#171c22' };
      default:
        return { bg1: '#112a14', bg2: '#0b140d', accent: '#52b043', floor: '#142d17' };
    }
  })();

  const renderHairBack = () => {
    const y = bodyScale.headY;
    const r = bodyScale.headR;
    if (avatar.hairStyle === 'long_wave') {
      return (
        <path
          d={`M ${cx - r - 6} ${y - 6} C ${cx - r - 14} ${y + 30}, ${cx - r - 8} ${y + 62}, ${cx - 18} ${y + 68} L ${cx + 18} ${y + 68} C ${cx + r + 8} ${y + 62}, ${cx + r + 14} ${y + 30}, ${cx + r + 6} ${y - 6} Z`}
          fill={hair}
        />
      );
    }
    if (avatar.hairStyle === 'ponytail') {
      return (
        <g>
          <ellipse cx={cx + r + 7} cy={y + 8} rx={11} ry={22} transform={`rotate(-14 ${cx + r + 7} ${y + 8})`} fill={hair} />
          <circle cx={cx + r + 2} cy={y - 7} r={5} fill={accColor} />
        </g>
      );
    }
    return null;
  };

  const renderHairFront = () => {
    const y = bodyScale.headY;
    const r = bodyScale.headR;
    switch (avatar.hairStyle) {
      case 'none':
        return null;
      case 'buzz':
        return (
          <path
            d={`M ${cx - r + 2} ${y - 8} A ${r} ${r} 0 0 1 ${cx + r - 2} ${y - 8} Q ${cx} ${y - 20} ${cx - r + 2} ${y - 8} Z`}
            fill={hair}
            opacity={0.85}
          />
        );
      case 'spiky':
        return (
          <path
            d={`M ${cx - r - 2} ${y - 4} L ${cx - r + 4} ${y - r - 4} L ${cx - 14} ${y - r + 4} L ${cx - 2} ${y - r - 14} L ${cx + 10} ${y - r + 2} L ${cx + 24} ${y - r - 8} L ${cx + r + 2} ${y - 4} Q ${cx} ${y - 20} ${cx - r - 2} ${y - 4} Z`}
            fill={hair}
          />
        );
      case 'mohawk':
        return (
          <path
            d={`M ${cx - 11} ${y - r + 6} L ${cx - 8} ${y - r - 18} L ${cx} ${y - r - 12} L ${cx + 8} ${y - r - 18} L ${cx + 11} ${y - r + 6} Z`}
            fill={hair}
          />
        );
      case 'curly':
        return (
          <g fill={hair}>
            <circle cx={cx - 24} cy={y - 20} r={14} />
            <circle cx={cx - 8} cy={y - 29} r={15} />
            <circle cx={cx + 10} cy={y - 29} r={15} />
            <circle cx={cx + 25} cy={y - 20} r={14} />
            <circle cx={cx - 31} cy={y - 6} r={10} />
            <circle cx={cx + 31} cy={y - 6} r={10} />
          </g>
        );
      case 'long_wave':
        return (
          <path
            d={`M ${cx - r - 3} ${y + 2} C ${cx - r - 2} ${y - r - 10}, ${cx + r + 2} ${y - r - 10}, ${cx + r + 3} ${y + 2} C ${cx + 20} ${y - 14}, ${cx - 20} ${y - 14}, ${cx - r - 3} ${y + 2} Z`}
            fill={hair}
          />
        );
      case 'ponytail':
      default:
        // short_crop / ponytail crown
        return (
          <g>
            <path
              d={`M ${cx - r - 1} ${y - 4} C ${cx - r} ${y - r - 10}, ${cx + r} ${y - r - 10}, ${cx + r + 1} ${y - 4} Q ${cx + 14} ${y - 18} ${cx} ${y - 15} Q ${cx - 16} ${y - 19} ${cx - r - 1} ${y - 4} Z`}
              fill={hair}
            />
            <path
              d={`M ${cx - 14} ${y - r + 4} Q ${cx} ${y - r - 2} ${cx + 16} ${y - r + 6}`}
              stroke={hairHighlight}
              strokeWidth={3}
              strokeLinecap="round"
              fill="none"
              opacity={0.45}
            />
          </g>
        );
    }
  };

  const renderEyes = () => {
    const y = bodyScale.headY + 1;
    const leftX = cx - 12;
    const rightX = cx + 12;
    const eyeRy = avatar.eyeStyle === 'wide' ? 6 : avatar.eyeStyle === 'relaxed' ? 3.2 : 4.5;
    const browSlope = avatar.eyeStyle === 'sharp' ? 3 : avatar.eyeStyle === 'relaxed' ? -1 : 0;

    return (
      <g>
        {/* Eyebrows */}
        <path
          d={`M ${leftX - 7} ${y - 10 - browSlope} Q ${leftX} ${y - 13} ${leftX + 7} ${y - 9 + browSlope}`}
          stroke={darkenHex(hair, 0.8)}
          strokeWidth={2.8}
          strokeLinecap="round"
          fill="none"
        />
        <path
          d={`M ${rightX - 7} ${y - 9 + browSlope} Q ${rightX} ${y - 13} ${rightX + 7} ${y - 10 - browSlope}`}
          stroke={darkenHex(hair, 0.8)}
          strokeWidth={2.8}
          strokeLinecap="round"
          fill="none"
        />
        {/* Sclera + Iris + Highlight */}
        {[leftX, rightX].map((ex) => (
          <g key={ex}>
            <ellipse cx={ex} cy={y} rx={5.6} ry={eyeRy} fill="#F7FAFC" />
            <circle cx={ex} cy={y} r={Math.min(3.5, eyeRy)} fill={eyeColor} />
            <circle cx={ex} cy={y} r={1.8} fill="#101418" />
            <circle cx={ex + 1.4} cy={y - 1.3} r={1.1} fill="#FFFFFF" />
          </g>
        ))}
        {/* Subtle nose */}
        <path
          d={`M ${cx} ${y + 4} L ${cx - 2} ${y + 11} Q ${cx} ${y + 13} ${cx + 2} ${y + 11}`}
          stroke={skinShadow}
          strokeWidth={1.8}
          strokeLinecap="round"
          fill="none"
        />
      </g>
    );
  };

  const renderFacialHair = () => {
    const y = bodyScale.headY + 14;
    switch (avatar.facialHair) {
      case 'stubble':
        return (
          <path
            d={`M ${cx - 22} ${y + 2} Q ${cx} ${y + 26} ${cx + 22} ${y + 2} Q ${cx} ${y + 18} ${cx - 22} ${y + 2} Z`}
            fill={hair}
            opacity={0.32}
          />
        );
      case 'mustache':
        return (
          <path
            d={`M ${cx - 12} ${y + 3} Q ${cx - 5} ${y - 2} ${cx} ${y + 2} Q ${cx + 5} ${y - 2} ${cx + 12} ${y + 3} Q ${cx} ${y + 6} ${cx - 12} ${y + 3} Z`}
            fill={hair}
          />
        );
      case 'goatee':
        return (
          <path
            d={`M ${cx - 10} ${y + 5} Q ${cx} ${y + 24} ${cx + 10} ${y + 5} Q ${cx} ${y + 13} ${cx - 10} ${y + 5} Z`}
            fill={hair}
            opacity={0.9}
          />
        );
      case 'full_beard':
        return (
          <path
            d={`M ${cx - 28} ${y - 4} C ${cx - 26} ${y + 24}, ${cx - 10} ${y + 28}, ${cx} ${y + 28} C ${cx + 10} ${y + 28}, ${cx + 26} ${y + 24}, ${cx + 28} ${y - 4} Q ${cx + 18} ${y + 12} ${cx} ${y + 10} Q ${cx - 18} ${y + 12} ${cx - 28} ${y - 4} Z`}
            fill={hair}
            opacity={0.92}
          />
        );
      default:
        return null;
    }
  };

  const renderExpression = () => {
    const y = bodyScale.headY + 18;
    switch (avatar.expression) {
      case 'cheer':
        return (
          <path
            d={`M ${cx - 11} ${y - 1} Q ${cx} ${y + 12} ${cx + 11} ${y - 1} Z`}
            fill="#FFFFFF"
            stroke="#3B2320"
            strokeWidth={1.6}
          />
        );
      case 'confident':
        return (
          <path
            d={`M ${cx - 9} ${y + 2} Q ${cx + 2} ${y + 6} ${cx + 11} ${y - 2}`}
            stroke="#3B2320"
            strokeWidth={2.4}
            strokeLinecap="round"
            fill="none"
          />
        );
      case 'focused':
        return (
          <line
            x1={cx - 8}
            y1={y + 2}
            x2={cx + 8}
            y2={y + 2}
            stroke="#3B2320"
            strokeWidth={2.3}
            strokeLinecap="round"
          />
        );
      default:
        return (
          <path
            d={`M ${cx - 10} ${y} Q ${cx} ${y + 8} ${cx + 10} ${y}`}
            stroke="#3B2320"
            strokeWidth={2.4}
            strokeLinecap="round"
            fill="none"
          />
        );
    }
  };

  const renderAccessory = () => {
    const y = bodyScale.headY;
    const r = bodyScale.headR;
    switch (avatar.accessory) {
      case 'glasses':
        return (
          <g stroke={accColor} strokeWidth={2.5} fill="rgba(215, 240, 255, 0.18)">
            <rect x={cx - 22} y={y - 6} width={18} height={13} rx={3} />
            <rect x={cx + 4} y={y - 6} width={18} height={13} rx={3} />
            <line x1={cx - 4} y1={y} x2={cx + 4} y2={y} />
          </g>
        );
      case 'sunglasses':
        return (
          <g stroke={accDark} strokeWidth={2} fill="#111820">
            <rect x={cx - 23} y={y - 6} width={19} height={13} rx={4} />
            <rect x={cx + 4} y={y - 6} width={19} height={13} rx={4} />
            <line x1={cx - 4} y1={y - 1} x2={cx + 4} y2={y - 1} strokeWidth={2.6} />
            <line x1={cx - 19} y1={y - 3} x2={cx - 11} y2={y + 3} stroke={accColor} strokeWidth={1.6} opacity={0.7} />
            <line x1={cx + 8} y1={y - 3} x2={cx + 16} y2={y + 3} stroke={accColor} strokeWidth={1.6} opacity={0.7} />
          </g>
        );
      case 'headset':
        return (
          <g>
            {/* Xbox 360 Headset headband */}
            <path
              d={`M ${cx - r - 4} ${y + 2} A ${r + 4} ${r + 4} 0 0 1 ${cx + r + 4} ${y + 2}`}
              fill="none"
              stroke="#20262C"
              strokeWidth={5}
            />
            <rect x={cx - r - 9} y={y - 8} width={10} height={22} rx={4} fill="#181D22" stroke={accColor} strokeWidth={2} />
            <rect x={cx + r - 1} y={y - 8} width={10} height={22} rx={4} fill="#181D22" stroke={accColor} strokeWidth={2} />
            {/* Boom microphone */}
            <path
              d={`M ${cx - r - 4} ${y + 10} Q ${cx - 26} ${y + 24} ${cx - 6} ${y + 21}`}
              fill="none"
              stroke="#2B333B"
              strokeWidth={3}
              strokeLinecap="round"
            />
            <circle cx={cx - 5} cy={y + 21} r={3.2} fill={accColor} />
          </g>
        );
      case 'cap':
        return (
          <g>
            <path
              d={`M ${cx - r - 2} ${y - 12} A ${r + 2} ${r - 4} 0 0 1 ${cx + r + 2} ${y - 12} Z`}
              fill={accColor}
              stroke={accDark}
              strokeWidth={2}
            />
            <path
              d={`M ${cx - r - 4} ${y - 12} Q ${cx + 8} ${y - 20} ${cx + r + 14} ${y - 10} Q ${cx + 4} ${y - 6} ${cx - r - 4} ${y - 12} Z`}
              fill={accDark}
            />
          </g>
        );
      case 'beanie':
        return (
          <g>
            <path
              d={`M ${cx - r - 2} ${y - 10} C ${cx - r} ${y - r - 14}, ${cx + r} ${y - r - 14}, ${cx + r + 2} ${y - 10} Z`}
              fill={accColor}
            />
            <rect x={cx - r - 3} y={y - 16} width={(r + 3) * 2} height={10} rx={4} fill={accDark} />
          </g>
        );
      case 'gold_crown':
        return (
          <g>
            <path
              d={`M ${cx - 24} ${y - r + 2} L ${cx - 27} ${y - r - 22} L ${cx - 10} ${y - r - 9} L ${cx} ${y - r - 26} L ${cx + 10} ${y - r - 9} L ${cx + 27} ${y - r - 22} L ${cx + 24} ${y - r + 2} Z`}
              fill="#D4A017"
              stroke="#F3CF65"
              strokeWidth={2}
            />
            <circle cx={cx} cy={y - r - 6} r={3.5} fill="#52B043" />
            <circle cx={cx - 14} cy={y - r - 4} r={2.5} fill="#FFFFFF" />
            <circle cx={cx + 14} cy={y - r - 4} r={2.5} fill="#FFFFFF" />
          </g>
        );
      default:
        return null;
    }
  };

  const renderOutfitDetails = () => {
    const sw = bodyScale.shoulderW;
    const ww = bodyScale.waistW;
    switch (avatar.outfitStyle) {
      case 'jacket':
        return (
          <g>
            <polygon
              points={`${cx - 10},${torsoTop} ${cx + 10},${torsoTop} ${cx + 7},${torsoBottom} ${cx - 7},${torsoBottom}`}
              fill="#E8EEF2"
            />
            <line x1={cx} y1={torsoTop} x2={cx} y2={torsoBottom} stroke={outfitDark} strokeWidth={2} />
            <polygon
              points={`${cx - 15},${torsoTop} ${cx - 8},${torsoTop + 22} ${cx - 20},${torsoTop + 16}`}
              fill={outfitLight}
            />
            <polygon
              points={`${cx + 15},${torsoTop} ${cx + 8},${torsoTop + 22} ${cx + 20},${torsoTop + 16}`}
              fill={outfitLight}
            />
          </g>
        );
      case 'jersey':
        return (
          <g>
            <path
              d={`M ${cx - 14} ${torsoTop} L ${cx} ${torsoTop + 15} L ${cx + 14} ${torsoTop}`}
              fill="none"
              stroke="#FFFFFF"
              strokeWidth={3.2}
            />
            <line x1={cx - sw + 6} y1={torsoTop + 14} x2={cx - sw + 14} y2={torsoTop + 14} stroke="#FFFFFF" strokeWidth={3} />
            <line x1={cx + sw - 14} y1={torsoTop + 14} x2={cx + sw - 6} y2={torsoTop + 14} stroke="#FFFFFF" strokeWidth={3} />
            <text
              x={cx}
              y={torsoTop + 44}
              textAnchor="middle"
              fill="#FFFFFF"
              fontSize="20"
              fontWeight="800"
              fontFamily="Segoe UI, sans-serif"
            >
              360
            </text>
          </g>
        );
      case 'visor_suit':
        return (
          <g>
            <path
              d={`M ${cx - sw + 8} ${torsoTop + 12} L ${cx} ${torsoTop + 28} L ${cx + sw - 8} ${torsoTop + 12} L ${cx + ww - 4} ${torsoBottom - 10} L ${cx - ww + 4} ${torsoBottom - 10} Z`}
              fill={outfitDark}
              stroke={accColor}
              strokeWidth={2}
            />
            <circle cx={cx} cy={torsoTop + 38} r={7} fill="#0F1418" stroke={accColor} strokeWidth={2.5} />
            <circle cx={cx} cy={torsoTop + 38} r={3} fill={accColor} />
          </g>
        );
      case 'retro_polo':
        return (
          <g>
            <polygon points={`${cx - 14},${torsoTop} ${cx},${torsoTop + 12} ${cx - 16},${torsoTop + 14}`} fill={outfitLight} />
            <polygon points={`${cx + 14},${torsoTop} ${cx},${torsoTop + 12} ${cx + 16},${torsoTop + 14}`} fill={outfitLight} />
            <line x1={cx} y1={torsoTop + 12} x2={cx} y2={torsoTop + 28} stroke={outfitDark} strokeWidth={2} />
            <circle cx={cx} cy={torsoTop + 18} r={1.8} fill="#FFFFFF" />
            <circle cx={cx} cy={torsoTop + 25} r={1.8} fill="#FFFFFF" />
          </g>
        );
      case 'tee':
        return (
          <g>
            <circle cx={cx} cy={torsoTop + 34} r={11} fill="none" stroke={outfitLight} strokeWidth={2.4} opacity={0.85} />
            <path
              d={`M ${cx - 6} ${torsoTop + 28} L ${cx + 6} ${torsoTop + 40} M ${cx + 6} ${torsoTop + 28} L ${cx - 6} ${torsoTop + 40}`}
              stroke={outfitLight}
              strokeWidth={2.2}
              opacity={0.85}
            />
          </g>
        );
      default:
        // hoodie
        return (
          <g>
            <path
              d={`M ${cx - 16} ${torsoTop} Q ${cx} ${torsoTop + 14} ${cx + 16} ${torsoTop}`}
              fill="none"
              stroke={outfitDark}
              strokeWidth={4}
            />
            <line x1={cx - 7} y1={torsoTop + 8} x2={cx - 7} y2={torsoTop + 28} stroke="#EBF2F7" strokeWidth={2.2} strokeLinecap="round" />
            <line x1={cx + 7} y1={torsoTop + 8} x2={cx + 7} y2={torsoTop + 28} stroke="#EBF2F7" strokeWidth={2.2} strokeLinecap="round" />
            <rect
              x={cx - ww + 8}
              y={torsoBottom - 22}
              width={(ww - 8) * 2}
              height={16}
              rx={5}
              fill={outfitDark}
              opacity={0.65}
            />
          </g>
        );
    }
  };

  return (
    <svg
      viewBox={viewBox}
      className={className}
      role="img"
      aria-label={title}
      xmlns="http://www.w3.org/2000/svg"
    >
      <defs>
        <linearGradient id={`bg-${uid}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={backdropConfig.bg1} />
          <stop offset="100%" stopColor={backdropConfig.bg2} />
        </linearGradient>
      </defs>

      {/* Backdrop */}
      <rect x={0} y={0} width={220} height={296} fill={`url(#bg-${uid})`} />
      <circle cx={cx} cy={104} r={86} fill={backdropConfig.accent} opacity={0.11} />
      <path
        d="M 0 210 Q 110 184 220 210 L 220 296 L 0 296 Z"
        fill={backdropConfig.floor}
      />
      <ellipse cx={cx} cy={272} rx={48} ry={9} fill="#000000" opacity={0.38} />

      {/* Legs & Bottoms (visible in full variant) */}
      <g>
        <rect
          x={cx - bodyScale.waistW + 3}
          y={bodyScale.legTop - 4}
          width={bodyScale.waistW - 5}
          height={72}
          rx={8}
          fill={bottom}
        />
        <rect
          x={cx + 2}
          y={bodyScale.legTop - 4}
          width={bodyScale.waistW - 5}
          height={72}
          rx={8}
          fill={bottom}
        />
        {avatar.bottomStyle === 'cargo' && (
          <>
            <rect x={cx - bodyScale.waistW + 2} y={bodyScale.legTop + 18} width={10} height={14} rx={2} fill={bottomDark} />
            <rect x={cx + bodyScale.waistW - 12} y={bodyScale.legTop + 18} width={10} height={14} rx={2} fill={bottomDark} />
          </>
        )}
        {avatar.bottomStyle === 'athletic' && (
          <>
            <line x1={cx - bodyScale.waistW + 6} y1={bodyScale.legTop} x2={cx - bodyScale.waistW + 6} y2={bodyScale.legTop + 66} stroke="#FFFFFF" strokeWidth={2.5} opacity={0.75} />
            <line x1={cx + bodyScale.waistW - 6} y1={bodyScale.legTop} x2={cx + bodyScale.waistW - 6} y2={bodyScale.legTop + 66} stroke="#FFFFFF" strokeWidth={2.5} opacity={0.75} />
          </>
        )}
        {avatar.bottomStyle === 'tactical' && (
          <>
            <rect x={cx - bodyScale.waistW + 6} y={bodyScale.legTop + 26} width={18} height={12} rx={3} fill={bottomDark} />
            <rect x={cx + 5} y={bodyScale.legTop + 26} width={18} height={12} rx={3} fill={bottomDark} />
          </>
        )}
        {/* Shoes */}
        <rect x={cx - bodyScale.waistW} y={260} width={30} height={13} rx={6} fill="#14191F" stroke={outfit} strokeWidth={1.5} />
        <rect x={cx + 1} y={260} width={30} height={13} rx={6} fill="#14191F" stroke={outfit} strokeWidth={1.5} />
      </g>

      {/* Arms */}
      <g>
        <path
          d={`M ${cx - bodyScale.shoulderW + 2} ${torsoTop + 8} Q ${cx - bodyScale.shoulderW - 14} ${torsoTop + 38} ${cx - bodyScale.shoulderW - 6} ${torsoBottom + 6}`}
          stroke={outfit}
          strokeWidth={17}
          strokeLinecap="round"
          fill="none"
        />
        <path
          d={`M ${cx + bodyScale.shoulderW - 2} ${torsoTop + 8} Q ${cx + bodyScale.shoulderW + 14} ${torsoTop + 38} ${cx + bodyScale.shoulderW + 6} ${torsoBottom + 6}`}
          stroke={outfit}
          strokeWidth={17}
          strokeLinecap="round"
          fill="none"
        />
        {/* Hands */}
        <circle cx={cx - bodyScale.shoulderW - 6} cy={torsoBottom + 10} r={8.5} fill={skin} />
        <circle cx={cx + bodyScale.shoulderW + 6} cy={torsoBottom + 10} r={8.5} fill={skin} />
      </g>

      {/* Torso / Outfit */}
      <path
        d={`M ${cx - bodyScale.shoulderW} ${torsoTop + 10} Q ${cx - bodyScale.shoulderW} ${torsoTop} ${cx - 18} ${torsoTop} L ${cx + 18} ${torsoTop} Q ${cx + bodyScale.shoulderW} ${torsoTop} ${cx + bodyScale.shoulderW} ${torsoTop + 10} L ${cx + bodyScale.waistW} ${torsoBottom} L ${cx - bodyScale.waistW} ${torsoBottom} Z`}
        fill={outfit}
      />
      {renderOutfitDetails()}

      {/* Neck */}
      <rect x={cx - 10} y={bodyScale.headY + bodyScale.headR - 6} width={20} height={18} rx={6} fill={skinShadow} />

      {/* Back Hair Layer */}
      {renderHairBack()}

      {/* Ears */}
      <circle cx={cx - bodyScale.headR} cy={bodyScale.headY + 4} r={7.5} fill={skin} />
      <circle cx={cx + bodyScale.headR} cy={bodyScale.headY + 4} r={7.5} fill={skin} />

      {/* Head */}
      <circle cx={cx} cy={bodyScale.headY} r={bodyScale.headR} fill={skin} />

      {/* Facial Hair, Eyes, Mouth */}
      {renderFacialHair()}
      {renderEyes()}
      {renderExpression()}

      {/* Front Hair & Accessory */}
      {renderHairFront()}
      {renderAccessory()}
    </svg>
  );
}

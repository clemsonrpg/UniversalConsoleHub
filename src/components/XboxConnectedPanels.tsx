import { useEffect, useMemo, useState, type FormEvent } from 'react';
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  Copy,
  Download,
  Eye,
  EyeOff,
  FolderOpen,
  Globe,
  KeyRound,
  Link2,
  Pause,
  Play,
  Plus,
  Radio,
  RefreshCw,
  Search,
  Server,
  Shield,
  ShoppingBag,
  Sparkles,
  Tv,
  UserPlus,
  Wifi,
  WifiOff,
  XCircle,
} from 'lucide-react';
import { pickFile } from '../api/dialogClient';
import {
  DEFAULT_XBOX_AVATAR,
  XboxAvatarRenderer,
  type XboxAvatarAppearance,
} from './XboxAvatarRenderer';
import type {
  ConnectedFeatureMatrixItem,
  ConnectedFeatureStatus,
  FieldTestReport,
  IssuedXboxAuthTokenDto,
  MarketplaceContentType,
  MarketplaceItemRecord,
  NetworkDiagnosticReport,
  NetworkLayerProbe,
  PairXboxLanPeerRequest,
  RegisterMarketplaceItemRequest,
  SaveXboxAvatarRequest,
  SaveXboxPrivacyRequest,
  UniversalLiveConnectivityMode,
  UniversalLiveNetworkConfig,
  UniversalLiveNetworkScope,
  XboxAchievementComparisonDto,
  XboxAuthSessionRecord,
  XboxAvatarProfileRecord,
  XboxDownloadRecord,
  XboxFriendRequestRecord,
  XboxLanNetworkOverviewDto,
  XboxLiveProfile,
  XboxNetworkStatusDto,
  XboxProfilePrivacyRecord,
} from '../types/domain';
import styles from '../pages/UniversalXboxLivePage.module.css';

const SKIN_SWATCHES = ['#F5D0B5', '#E8B896', '#D8A47F', '#C68642', '#8D5524', '#5C3818'];
const COLOR_SWATCHES = [
  '#107C10',
  '#52B043',
  '#D4A017',
  '#1F5DAA',
  '#A62626',
  '#26323D',
  '#1B1F24',
  '#ECEFF2',
];

const CONTENT_TYPE_LABELS: Record<MarketplaceContentType, string> = {
  avatar_item: 'Item de Avatar',
  theme: 'Tema do Hub',
  title_update: 'Title Update (TU)',
  dlc: 'DLC',
  game: 'Jogo / Homebrew',
  addon: 'Complemento',
  system_content: 'Conteúdo de Sistema',
};

const DOWNLOAD_STATUS_LABELS: Record<string, string> = {
  queued: 'Na Fila',
  downloading: 'Baixando',
  paused: 'Pausado',
  verifying: 'Verificando SHA-256',
  completed: 'Concluído (Verificado)',
  installed: 'Instalado',
  failed: 'Falhou',
  cancelled: 'Cancelado',
};

const CONNECTED_STATUS_BADGE: Record<ConnectedFeatureStatus, string> = {
  native_xenia: styles.badgeGreen ?? '',
  hub_integration: styles.badgeGreen ?? '',
  app_only: styles.badgeSlate ?? '',
  simulated_local: styles.badgeAmber ?? '',
  blocked_by_xenia: styles.badgeRed ?? '',
  planned_not_implemented: styles.badgeSlate ?? '',
};

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

// =============================================================================
// 1. INTERACTIVE AVATAR EDITOR + NATIVE AVATAREDITOR.XEX LAUNCH
// =============================================================================

export interface XboxAvatarEditorPanelProps {
  activeProfile: XboxLiveProfile | null;
  avatar: XboxAvatarProfileRecord | null;
  busy: boolean;
  sessionBusy: boolean;
  onSaveAvatar: (request: SaveXboxAvatarRequest) => Promise<void>;
  onLaunchNativeAvatarEditor: () => Promise<void>;
}

export function XboxAvatarEditorPanel({
  activeProfile,
  avatar,
  busy,
  sessionBusy,
  onSaveAvatar,
  onLaunchNativeAvatarEditor,
}: XboxAvatarEditorPanelProps) {
  const [loadedProfileId, setLoadedProfileId] = useState<string | null>(null);
  const [draft, setDraft] = useState<XboxAvatarAppearance>(DEFAULT_XBOX_AVATAR);

  if (avatar && loadedProfileId !== `${avatar.profileId}:${avatar.updatedAt}`) {
    setLoadedProfileId(`${avatar.profileId}:${avatar.updatedAt}`);
    setDraft({
      bodyType: avatar.bodyType,
      skinTone: avatar.skinTone,
      hairStyle: avatar.hairStyle,
      hairColor: avatar.hairColor,
      eyeStyle: avatar.eyeStyle,
      eyeColor: avatar.eyeColor,
      facialHair: avatar.facialHair,
      outfitStyle: avatar.outfitStyle,
      outfitColor: avatar.outfitColor,
      bottomStyle: avatar.bottomStyle,
      bottomColor: avatar.bottomColor,
      accessory: avatar.accessory,
      accessoryColor: avatar.accessoryColor,
      expression: avatar.expression,
      backdropTheme: avatar.backdropTheme,
    });
  }

  if (!activeProfile) {
    return (
      <section className={styles.tile}>
        <h2 className={styles.tileTitle}>Editor de Avatar Universal Xbox 360</h2>
        <p className={styles.muted}>Crie ou selecione um perfil Xbox 360 para personalizar seu Avatar.</p>
      </section>
    );
  }

  const updateField = <K extends keyof XboxAvatarAppearance>(
    key: K,
    value: XboxAvatarAppearance[K]
  ) => {
    setDraft((prev) => ({ ...prev, [key]: value }));
  };

  const unlocked = avatar?.unlockedItems ?? [];

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    await onSaveAvatar({
      profileId: activeProfile.id,
      ...draft,
    });
  };

  return (
    <div className={styles.gridTwo}>
      <section className={styles.tile}>
        <h2 className={styles.tileTitle}>
          <Sparkles size={15} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
          Palco Interativo do Avatar — {activeProfile.gamertag}
        </h2>
        <div
          style={{
            display: 'flex',
            justifyContent: 'center',
            background: '#0d1115',
            border: '1px solid #2d363e',
            padding: 12,
          }}
        >
          <XboxAvatarRenderer
            avatar={draft}
            variant="full"
            title={`Avatar de ${activeProfile.gamertag}`}
            className={styles.avatarStageSvg}
          />
        </div>

        <div className={styles.profileCard}>
          <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
            <strong>Editor Nativo do Console (AvatarEditor.xex)</strong>
            <span
              className={
                avatar?.nativeAvatarEditorPath ? styles.badgeGreen : styles.badgeSlate
              }
            >
              {avatar?.nativeAvatarEditorPath ? 'Detectado no Xenia' : 'Não detectado'}
            </span>
          </div>
          <p className={styles.muted}>
            {avatar?.nativeAvatarEditorPath
              ? `Binário legal validado em ${avatar.nativeAvatarEditorPath} (AvatarAssetPack: ${
                  avatar.nativeAvatarPackDetected ? 'OK' : 'ausente'
                }). Você pode abrir o editor autêntico do console no Xenia com o perfil ativo montado no slot 0.`
              : 'Editor visual do Hub ativo e salvo em SQLite v6. Para abrir o editor nativo do Xbox 360, forneça seu dump legal de AvatarEditor.xex e AvatarAssetPack.toc em systems/17559/.'}
          </p>
          <div className={styles.rowActions}>
            <button
              type="button"
              className={styles.btnXbox}
              disabled={!avatar?.nativeAvatarEditorPath || busy || sessionBusy}
              onClick={() => void onLaunchNativeAvatarEditor()}
            >
              <Tv size={14} aria-hidden="true" />
              <span>Abrir AvatarEditor.xex Nativo no Xenia</span>
            </button>
          </div>
        </div>

        <div className={styles.profileCard}>
          <strong>Itens Desbloqueados no Marketplace ({unlocked.length})</strong>
          {unlocked.length === 0 ? (
            <p className={styles.muted}>
              Baixe e instale pacotes de Avatar na aba Marketplace (ex.: Traje Visor NXE ou Coroa
              Virtual Gold) para desbloquear itens extras aqui.
            </p>
          ) : (
            <div className={styles.rowActions}>
              {unlocked.map((slug) => (
                <span key={slug} className={styles.badgeGreen}>
                  ✓ {slug}
                </span>
              ))}
            </div>
          )}
        </div>
      </section>

      <section className={styles.tile}>
        <h2 className={`${styles.tileTitle} ${styles.tileTitleGold}`}>
          Personalizar Aparência, Roupas & Acessórios
        </h2>
        <form className={styles.formStack} onSubmit={(e) => void handleSubmit(e)}>
          <div className={styles.fieldRow}>
            <label className={styles.label}>
              Tipo de Corpo
              <select
                className={styles.select}
                value={draft.bodyType}
                onChange={(e) => updateField('bodyType', e.target.value)}
              >
                <option value="standard">Padrão</option>
                <option value="athletic">Atlético</option>
                <option value="compact">Compacto</option>
                <option value="tall">Alto</option>
              </select>
            </label>
            <label className={styles.label}>
              Expressão Facial
              <select
                className={styles.select}
                value={draft.expression}
                onChange={(e) => updateField('expression', e.target.value)}
              >
                <option value="smile">Sorriso</option>
                <option value="confident">Confiante</option>
                <option value="focused">Focado</option>
                <option value="cheer">Comemorando</option>
              </select>
            </label>
          </div>

          <div className={styles.label}>
            <span>Tom de Pele ({draft.skinTone})</span>
            <div className={styles.rowActions}>
              {SKIN_SWATCHES.map((hex) => (
                <button
                  key={hex}
                  type="button"
                  aria-label={`Tom de pele ${hex}`}
                  onClick={() => updateField('skinTone', hex)}
                  style={{
                    width: 28,
                    height: 28,
                    background: hex,
                    border: draft.skinTone.toUpperCase() === hex ? '2px solid #77d957' : '1px solid #3c464f',
                    cursor: 'pointer',
                  }}
                />
              ))}
            </div>
          </div>

          <div className={styles.fieldRow}>
            <label className={styles.label}>
              Estilo de Cabelo
              <select
                className={styles.select}
                value={draft.hairStyle}
                onChange={(e) => updateField('hairStyle', e.target.value)}
              >
                <option value="short_crop">Curto Clássico</option>
                <option value="spiky">Espetado NXE</option>
                <option value="long_wave">Longo Ondulado</option>
                <option value="mohawk">Moicano</option>
                <option value="curly">Cacheado</option>
                <option value="ponytail">Rabo de Cavalo</option>
                <option value="buzz">Raspado</option>
                <option value="none">Sem Cabelo</option>
              </select>
            </label>
            <label className={styles.label}>
              Cor do Cabelo
              <input
                type="color"
                className={styles.input}
                value={draft.hairColor}
                onChange={(e) => updateField('hairColor', e.target.value.toUpperCase())}
              />
            </label>
          </div>

          <div className={styles.fieldRow}>
            <label className={styles.label}>
              Olhos
              <select
                className={styles.select}
                value={draft.eyeStyle}
                onChange={(e) => updateField('eyeStyle', e.target.value)}
              >
                <option value="classic">Clássico</option>
                <option value="sharp">Determinado</option>
                <option value="wide">Expressivo</option>
                <option value="relaxed">Relaxado</option>
              </select>
            </label>
            <label className={styles.label}>
              Barba / Bigode
              <select
                className={styles.select}
                value={draft.facialHair}
                onChange={(e) => updateField('facialHair', e.target.value)}
              >
                <option value="none">Liso</option>
                <option value="stubble">Por Fazer</option>
                <option value="mustache">Bigode</option>
                <option value="goatee">Cavanhaque</option>
                <option value="full_beard">Barba Completa</option>
              </select>
            </label>
          </div>

          <div className={styles.fieldRow}>
            <label className={styles.label}>
              Roupa Superior
              <select
                className={styles.select}
                value={draft.outfitStyle}
                onChange={(e) => updateField('outfitStyle', e.target.value)}
              >
                <option value="hoodie">Moletom Xbox</option>
                <option value="jacket">Jaqueta Urbana</option>
                <option value="jersey">Camisa 360</option>
                <option value="tee">Camiseta Clássica</option>
                <option value="visor_suit">
                  Traje Visor NXE {unlocked.includes('visor_suit') ? '★' : '(Marketplace)'}
                </option>
                <option value="retro_polo">Polo Retrô</option>
              </select>
            </label>
            <label className={styles.label}>
              Cor da Roupa
              <div className={styles.rowActions}>
                {COLOR_SWATCHES.map((hex) => (
                  <button
                    key={`out-${hex}`}
                    type="button"
                    aria-label={`Cor roupa ${hex}`}
                    onClick={() => updateField('outfitColor', hex)}
                    style={{
                      width: 24,
                      height: 24,
                      background: hex,
                      border:
                        draft.outfitColor.toUpperCase() === hex
                          ? '2px solid #ffffff'
                          : '1px solid #3c464f',
                      cursor: 'pointer',
                    }}
                  />
                ))}
              </div>
            </label>
          </div>

          <div className={styles.fieldRow}>
            <label className={styles.label}>
              Calça / Parte Inferior
              <select
                className={styles.select}
                value={draft.bottomStyle}
                onChange={(e) => updateField('bottomStyle', e.target.value)}
              >
                <option value="jeans">Jeans</option>
                <option value="cargo">Cargo</option>
                <option value="athletic">Esportiva</option>
                <option value="tactical">Tática</option>
              </select>
            </label>
            <label className={styles.label}>
              Acessório
              <select
                className={styles.select}
                value={draft.accessory}
                onChange={(e) => updateField('accessory', e.target.value)}
              >
                <option value="none">Nenhum</option>
                <option value="headset">Headset Xbox 360</option>
                <option value="glasses">Óculos</option>
                <option value="sunglasses">Óculos Escuros</option>
                <option value="cap">Boné</option>
                <option value="beanie">Gorro</option>
                <option value="gold_crown">
                  Coroa Gold {unlocked.includes('gold_crown') ? '★' : '(Marketplace)'}
                </option>
              </select>
            </label>
          </div>

          <div className={styles.fieldRow}>
            <label className={styles.label}>
              Cenário do Cartão
              <select
                className={styles.select}
                value={draft.backdropTheme}
                onChange={(e) => updateField('backdropTheme', e.target.value)}
              >
                <option value="nxe_green">NXE Verde Clássico</option>
                <option value="metro_slate">Metro 17559 Grafite</option>
                <option value="gold_vip">Gold Virtual VIP</option>
                <option value="blades_silver">Blades Prata</option>
                <option value="obsidian_grid">Obsidian Tactical</option>
              </select>
            </label>
            <label className={styles.label}>
              Cor do Acessório
              <input
                type="color"
                className={styles.input}
                value={draft.accessoryColor}
                onChange={(e) => updateField('accessoryColor', e.target.value.toUpperCase())}
              />
            </label>
          </div>

          <div className={styles.rowActions}>
            <button type="submit" className={styles.btnXbox} disabled={busy}>
              <Sparkles size={14} aria-hidden="true" />
              <span>Salvar Avatar no Perfil</span>
            </button>
            <button
              type="button"
              className={styles.btnSlate}
              disabled={busy}
              onClick={() => setDraft(DEFAULT_XBOX_AVATAR)}
            >
              Restaurar Padrão
            </button>
          </div>
        </form>
      </section>
    </div>
  );
}

// =============================================================================
// 2. 4-LAYER REAL NETWORK DIAGNOSTICS, CROSS-PC LAN/INTERNET, AUTH & LOGS
// =============================================================================

const NETWORK_SCOPE_LABELS: Record<UniversalLiveNetworkScope, string> = {
  local_loopback: 'Loopback Local (127.0.0.1)',
  same_lan: 'Mesma Rede Local (LAN)',
  internet_relay: 'Internet via Relay UDP (UCHR)',
};

const NAT_CLASSIFICATION_LABELS: Record<string, string> = {
  loopback_only: 'Somente Loopback Local',
  lan_private: 'Rede Local Privada (LAN)',
  public_open_or_cone: 'Aberto / Cone (porta preservada)',
  public_symmetric_or_pat: 'Estrito / Simétrico (PAT — porta alterada)',
  unreachable: 'Inacessível / Sem resposta',
};

const FIELD_TEST_VERDICT_LABELS: Record<string, { label: string; kind: 'ok' | 'warn' | 'err' }> = {
  pass_internet_ready: { label: 'APROVADO · Pronto para Internet (Relay + HMAC)', kind: 'ok' },
  pass_lan_ready: { label: 'APROVADO · Pronto para Rede Local (LAN)', kind: 'ok' },
  pass_local_loopback_only: { label: 'PARCIAL · Somente Loopback Local', kind: 'warn' },
  degraded_action_required: { label: 'DEGRADADO · Ação Necessária', kind: 'err' },
};

const LAN_TRUST_LABELS: Record<string, string> = {
  paired: 'Pareado',
  discovered: 'Descoberto',
  pairing_pending_in: 'Pareamento Recebido',
  pairing_pending_out: 'Pareamento Enviado',
  revoked: 'Revogado',
};

const WINDOWS_FIREWALL_PORTS: ReadonlyArray<{ port: number; protocol: 'UDP' | 'TCP'; label: string }> = [
  { port: 1000, protocol: 'UDP', label: 'QNet / VDP (Minecraft, CoD)' },
  { port: 3074, protocol: 'UDP', label: 'System Link Principal' },
  { port: 3174, protocol: 'UDP', label: 'System Link Secundária' },
  { port: 36091, protocol: 'TCP', label: 'Sync Peer Hub (LAN/Internet)' },
  { port: 36092, protocol: 'UDP', label: 'Descoberta LAN (Multicast)' },
  { port: 36093, protocol: 'UDP', label: 'UDP Relay (UCHR)' },
];

const FIELD_TEST_PS_COMMAND =
  'powershell -ExecutionPolicy Bypass -File scripts/uch_field_test_multiplayer.ps1 -PeerHost <IP_DO_OUTRO_PC>';

function extractPortFromUrlOrHost(raw: string | null | undefined): number | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const match = /:(\d{1,5})(?:\/|$)/.exec(trimmed);
  if (!match || !match[1]) return null;
  const port = Number.parseInt(match[1], 10);
  return Number.isFinite(port) && port > 0 && port <= 65535 ? port : null;
}

export interface XboxNetworkAndApiPanelProps {
  activeProfile: XboxLiveProfile | null;
  network: XboxNetworkStatusDto | null;
  authSessions: XboxAuthSessionRecord[];
  privacy: XboxProfilePrivacyRecord | null;
  lanOverview?: XboxLanNetworkOverviewDto | null;
  networkConfig?: UniversalLiveNetworkConfig | null;
  networkDiagnostics?: NetworkDiagnosticReport | null;
  fieldTestReport?: FieldTestReport | null;
  busy: boolean;
  onProbeNetwork: () => Promise<void>;
  onIssueAuthToken: (
    profileId: string,
    deviceLabel: string
  ) => Promise<IssuedXboxAuthTokenDto>;
  onRevokeAuthToken: (sessionId: string) => Promise<void>;
  onSavePrivacy: (request: SaveXboxPrivacyRequest) => Promise<void>;
  onRotateLanPairingCode?: () => Promise<void>;
  onPairLanPeer?: (request: PairXboxLanPeerRequest) => Promise<void>;
  onRevokeLanPeer?: (peerInstallationId: string) => Promise<void>;
  onReconcileLanPeers?: () => Promise<void>;
  onSaveNetworkConfig?: (config: UniversalLiveNetworkConfig) => Promise<void>;
  onRunNetworkDiagnostics?: () => Promise<void>;
  onRunNetworkFieldTest?: () => Promise<void>;
}

export function XboxNetworkAndApiPanel({
  activeProfile,
  network,
  authSessions,
  privacy,
  lanOverview = null,
  networkConfig = null,
  networkDiagnostics = null,
  fieldTestReport = null,
  busy,
  onProbeNetwork,
  onIssueAuthToken,
  onRevokeAuthToken,
  onSavePrivacy,
  onRotateLanPairingCode,
  onPairLanPeer,
  onRevokeLanPeer,
  onReconcileLanPeers,
  onSaveNetworkConfig,
  onRunNetworkDiagnostics,
  onRunNetworkFieldTest,
}: XboxNetworkAndApiPanelProps) {
  const [deviceLabel, setDeviceLabel] = useState('Cliente Local / Xenia Netplay');
  const [freshToken, setFreshToken] = useState<string | null>(null);

  // Cross-PC LAN & Internet Pairing state
  const [revealLocalPin, setRevealLocalPin] = useState(false);
  const [peerEndpointInput, setPeerEndpointInput] = useState('');
  const [peerPinInput, setPeerPinInput] = useState('');

  // Relay & Internet access config state
  const [connectivityMode, setConnectivityMode] = useState<UniversalLiveConnectivityMode>('auto');
  const [publicRelayInput, setPublicRelayInput] = useState('');
  const [publicHubInput, setPublicHubInput] = useState('');
  const [copiedCommand, setCopiedCommand] = useState(false);

  useEffect(() => {
    if (!networkConfig) return;
    setConnectivityMode(networkConfig.connectivityMode);
    setPublicRelayInput(networkConfig.publicRelayEndpoint);
    setPublicHubInput(networkConfig.publicHubEndpoint);
  }, [networkConfig]);

  const [loadedPrivKey, setLoadedPrivKey] = useState<string | null>(null);
  const [onlineVis, setOnlineVis] = useState('everyone');
  const [friendsVis, setFriendsVis] = useState('friends_only');
  const [achVis, setAchVis] = useState('everyone');
  const [msgVis, setMsgVis] = useState('everyone');
  const [allowInvites, setAllowInvites] = useState(true);
  const [networkMode, setNetworkMode] = useState('connected_hub');
  const [preferredEndpoint, setPreferredEndpoint] = useState('');

  if (privacy && loadedPrivKey !== `${privacy.profileId}:${privacy.updatedAt}`) {
    setLoadedPrivKey(`${privacy.profileId}:${privacy.updatedAt}`);
    setOnlineVis(privacy.onlineStatusVisibility);
    setFriendsVis(privacy.friendsListVisibility);
    setAchVis(privacy.achievementsVisibility);
    setMsgVis(privacy.allowMessagesFrom);
    setAllowInvites(privacy.allowSessionInvites);
    setNetworkMode(privacy.networkMode);
    setPreferredEndpoint(privacy.preferredEndpoint);
  }

  const layers: NetworkLayerProbe[] = network
    ? [network.hostInternet, network.xeniaProcess, network.hubLocalApi, network.peerLan]
    : [];

  const activeDiag: NetworkDiagnosticReport | null =
    fieldTestReport?.diagnostics ?? networkDiagnostics;

  const portConflicts = useMemo(() => {
    const conflicts: string[] = [];
    const boundApiPort = extractPortFromUrlOrHost(network?.localApiBaseUrl);
    if (boundApiPort !== null && boundApiPort !== 36090) {
      conflicts.push(`API Local vinculada na porta ${boundApiPort} (padrão: 36090)`);
    }
    const boundLanPort = lanOverview?.identity.lanHttpPort;
    if (boundLanPort !== undefined && boundLanPort > 0 && boundLanPort !== 36091) {
      conflicts.push(`Servidor Peer LAN vinculado na porta TCP ${boundLanPort} (padrão: 36091)`);
    }
    const localRelayEp =
      activeDiag && !activeDiag.configuredPublicRelay
        ? activeDiag.relayProbe.testedEndpoint ?? activeDiag.effectiveRelayEndpoint
        : null;
    const boundRelayPort = extractPortFromUrlOrHost(localRelayEp);
    if (boundRelayPort !== null && boundRelayPort !== 36093) {
      conflicts.push(`UDP Relay local vinculado na porta UDP ${boundRelayPort} (padrão: 36093)`);
    }
    return conflicts;
  }, [network?.localApiBaseUrl, lanOverview?.identity.lanHttpPort, activeDiag]);

  const udpPortMap = useMemo(() => {
    const map = new Map<number, { status: string; detail: string }>();
    for (const item of activeDiag?.udpPorts ?? []) {
      map.set(item.port, { status: item.status, detail: item.detail });
    }
    return map;
  }, [activeDiag]);

  const handleIssueToken = async (e: FormEvent) => {
    e.preventDefault();
    if (!activeProfile) return;
    const issued = await onIssueAuthToken(activeProfile.id, deviceLabel);
    setFreshToken(issued.bearerToken);
  };

  const handlePairPeerSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!onPairLanPeer) return;
    const trimmedEp = peerEndpointInput.trim();
    const trimmedPin = peerPinInput.trim();
    if (!trimmedEp || !trimmedPin) return;
    await onPairLanPeer({
      peerIp: trimmedEp,
      peerPort: null,
      pairingCode: trimmedPin,
    });
    setPeerPinInput('');
  };

  const handleSaveNetworkConfigSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!onSaveNetworkConfig) return;
    await onSaveNetworkConfig({
      connectivityMode,
      publicRelayEndpoint: publicRelayInput.trim(),
      publicHubEndpoint: publicHubInput.trim(),
    });
  };

  const handleCopyFieldTestCommand = async () => {
    try {
      if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(FIELD_TEST_PS_COMMAND);
        setCopiedCommand(true);
        setTimeout(() => setCopiedCommand(false), 2500);
      }
    } catch {
      // Clipboard may be unavailable in headless test environments
    }
  };

  const handleSavePrivacy = async (e: FormEvent) => {
    e.preventDefault();
    if (!activeProfile) return;
    await onSavePrivacy({
      profileId: activeProfile.id,
      onlineStatusVisibility: onlineVis,
      friendsListVisibility: friendsVis,
      achievementsVisibility: achVis,
      allowMessagesFrom: msgVis,
      allowSessionInvites: allowInvites,
      networkMode,
      preferredEndpoint,
    });
  };

  return (
    <>
      <section className={styles.tile}>
        <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
          <h2 className={styles.tileTitle}>
            <Globe size={15} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
            Diagnóstico Real de Conectividade (4 Camadas Independentes)
          </h2>
          <button
            type="button"
            className={styles.btnXbox}
            disabled={busy}
            onClick={() => void onProbeNetwork()}
          >
            <RefreshCw size={14} aria-hidden="true" />
            <span>Testar Conectividade Real</span>
          </button>
        </div>

        <div className={styles.bannerNotice}>
          <strong>Infraestrutura Própria Independente:</strong> o Universal Console Hub nunca se
          conecta à Xbox Live oficial da Microsoft e nunca solicita login Microsoft. Cada uma das 4
          camadas abaixo é verificada separadamente — uma camada online jamais é apresentada como se
          todas estivessem ativas.
        </div>

        <div className={styles.gridTwo}>
          {layers.map((probe) => (
            <article key={probe.layer} className={styles.profileCard}>
              <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                <strong>{probe.title}</strong>
                <span className={probe.connected ? styles.badgeGreen : styles.badgeAmber}>
                  {probe.connected ? (
                    <Wifi size={12} style={{ marginRight: 4, verticalAlign: 'middle' }} />
                  ) : (
                    <WifiOff size={12} style={{ marginRight: 4, verticalAlign: 'middle' }} />
                  )}
                  {probe.statusLabel}
                </span>
              </div>
              {probe.endpoint ? (
                <div className={`${styles.muted} ${styles.mono}`}>
                  Endpoint: {probe.endpoint}
                  {probe.latencyMs !== null ? ` · ${probe.latencyMs}ms` : ''}
                </div>
              ) : null}
              <p className={styles.muted}>{probe.detail}</p>
            </article>
          ))}
        </div>
      </section>

      <div className={styles.gridTwo}>
        <section className={styles.tile} aria-label="Pareamento entre Computadores LAN e Internet">
          <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
            <h2 className={styles.tileTitle}>
              <Link2 size={15} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
              Pareamento entre Computadores (LAN &amp; Internet)
            </h2>
            <span className={lanOverview?.lanServerRunning ? styles.badgeGreen : styles.badgeSlate}>
              {lanOverview?.lanServerRunning ? 'Servidor Peer Ativo' : 'Servidor Peer Inativo'}
            </span>
          </div>

          <div className={styles.profileCard}>
            <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
              <div>
                <div className={styles.muted}>IP Local &amp; Porta Peer</div>
                <div className={styles.mono} style={{ fontSize: 13 }}>
                  {lanOverview?.identity.localLanIp ?? '127.0.0.1'}:
                  {lanOverview?.identity.lanHttpPort ?? 36091}
                  {' · '}System Link UDP {lanOverview?.identity.systemLinkPort ?? 3074}
                </div>
              </div>
              <span className={lanOverview?.discoveryRunning ? styles.badgeGreen : styles.badgeSlate}>
                {lanOverview?.discoveryRunning ? 'Descoberta LAN OK' : 'Descoberta Offline'}
              </span>
            </div>

            <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
              <div>
                <div className={styles.muted}>PIN Local de Pareamento (6 dígitos)</div>
                <div className={styles.mono} style={{ fontSize: 15, letterSpacing: '0.16em' }}>
                  {revealLocalPin
                    ? (lanOverview?.identity.pairingCode ?? '------')
                    : '••••••'}
                </div>
                {lanOverview?.identity.pairingCodeExpiresAt ? (
                  <div className={styles.muted} style={{ fontSize: 11 }}>
                    Expira em: {lanOverview.identity.pairingCodeExpiresAt}
                  </div>
                ) : null}
              </div>
              <div className={styles.rowActions}>
                <button
                  type="button"
                  className={styles.btnSlate}
                  aria-pressed={revealLocalPin}
                  disabled={!lanOverview}
                  onClick={() => setRevealLocalPin((prev) => !prev)}
                >
                  {revealLocalPin ? (
                    <EyeOff size={14} aria-hidden="true" />
                  ) : (
                    <Eye size={14} aria-hidden="true" />
                  )}
                  <span>{revealLocalPin ? 'Ocultar PIN' : 'Mostrar PIN'}</span>
                </button>
                {onRotateLanPairingCode ? (
                  <button
                    type="button"
                    className={styles.btnSlate}
                    disabled={busy}
                    onClick={() => void onRotateLanPairingCode()}
                  >
                    <RefreshCw size={14} aria-hidden="true" />
                    <span>Gerar Novo PIN</span>
                  </button>
                ) : null}
              </div>
            </div>
          </div>

          <form className={styles.formStack} onSubmit={(e) => void handlePairPeerSubmit(e)}>
            <div className={styles.fieldRow}>
              <label className={styles.label}>
                Endereço do PC Remoto (IP, host:porta, http/https)
                <input
                  className={`${styles.input} ${styles.mono}`}
                  required
                  placeholder="192.168.1.42 ou https://hub.exemplo.com"
                  value={peerEndpointInput}
                  onChange={(e) => setPeerEndpointInput(e.target.value)}
                />
              </label>
              <label className={styles.label}>
                PIN do PC Remoto (6 dígitos)
                <input
                  className={`${styles.input} ${styles.mono}`}
                  required
                  maxLength={6}
                  inputMode="numeric"
                  autoComplete="off"
                  placeholder="000000"
                  value={peerPinInput}
                  onChange={(e) => setPeerPinInput(e.target.value.replace(/\D/g, '').slice(0, 6))}
                />
              </label>
            </div>
            <div className={styles.rowActions}>
              <button
                type="submit"
                className={styles.btnXbox}
                disabled={busy || !onPairLanPeer || peerEndpointInput.trim().length === 0 || peerPinInput.trim().length !== 6}
              >
                <Link2 size={14} aria-hidden="true" />
                <span>Parear PC</span>
              </button>
              {onReconcileLanPeers ? (
                <button
                  type="button"
                  className={styles.btnSlate}
                  disabled={busy}
                  onClick={() => void onReconcileLanPeers()}
                >
                  <RefreshCw size={14} aria-hidden="true" />
                  <span>Sincronizar Peers</span>
                </button>
              ) : null}
            </div>
          </form>

          <div className={styles.listStack}>
            {!lanOverview || lanOverview.peers.length === 0 ? (
              <p className={styles.muted}>
                Nenhum computador pareado ou descoberto na rede ainda.
              </p>
            ) : (
              lanOverview.peers.map((peer) => {
                const endpointLabel =
                  peer.lastIp.startsWith('http://') || peer.lastIp.startsWith('https://')
                    ? peer.lastIp
                    : `${peer.lastIp}:${peer.lanHttpPort}`;
                return (
                  <article key={peer.installationId} className={styles.profileCard}>
                    <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                      <div>
                        <strong>{peer.displayName}</strong>{' '}
                        <span className={`${styles.muted} ${styles.mono}`}>{endpointLabel}</span>
                        <div className={styles.muted}>
                          {peer.activeGamertag ? `Gamertag: ${peer.activeGamertag} · ` : ''}
                          Visto em: {peer.lastSeenAt}
                        </div>
                      </div>
                      <div className={styles.rowActions}>
                        <span className={peer.isOnline ? styles.badgeGreen : styles.badgeSlate}>
                          {peer.isOnline ? 'Online' : 'Offline'}
                        </span>
                        <span
                          className={
                            peer.trustStatus === 'paired'
                              ? styles.badgeGreen
                              : peer.trustStatus === 'revoked'
                                ? styles.badgeRed
                                : styles.badgeAmber
                          }
                        >
                          {LAN_TRUST_LABELS[peer.trustStatus] ?? peer.trustStatus}
                        </span>
                        {peer.trustStatus === 'paired' && onRevokeLanPeer ? (
                          <button
                            type="button"
                            className={styles.btnDanger}
                            disabled={busy}
                            onClick={() => void onRevokeLanPeer(peer.installationId)}
                          >
                            Revogar
                          </button>
                        ) : null}
                      </div>
                    </div>
                  </article>
                );
              })
            )}
          </div>
        </section>

        <section className={styles.tile} aria-label="Configuração de Relay e Acesso via Internet">
          <h2 className={`${styles.tileTitle} ${styles.tileTitleGold}`}>
            <Server size={15} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
            Configuração de Relay &amp; Acesso via Internet
          </h2>

          <form className={styles.formStack} onSubmit={(e) => void handleSaveNetworkConfigSubmit(e)}>
            <label className={styles.label}>
              Modo de Conectividade Multiplayer
              <select
                className={styles.select}
                value={connectivityMode}
                onChange={(e) =>
                  setConnectivityMode(e.target.value as UniversalLiveConnectivityMode)
                }
              >
                <option value="auto">Automático (LAN direta + Relay Internet se configurado)</option>
                <option value="lan">Somente Rede Local (LAN / System Link)</option>
                <option value="internet_relay">Internet via Relay UDP (UCHR)</option>
                <option value="local_only">Somente Local (Loopback 127.0.0.1)</option>
              </select>
            </label>

            <label className={styles.label}>
              Public Relay Endpoint (opcional · host:36093)
              <input
                className={`${styles.input} ${styles.mono}`}
                placeholder="Ex.: relay.seudominio.com:36093"
                value={publicRelayInput}
                onChange={(e) => setPublicRelayInput(e.target.value)}
              />
            </label>

            <label className={styles.label}>
              Public Hub Endpoint (opcional · https://...)
              <input
                className={`${styles.input} ${styles.mono}`}
                placeholder="Ex.: https://hub.seudominio.com"
                value={publicHubInput}
                onChange={(e) => setPublicHubInput(e.target.value)}
              />
            </label>

            <div>
              <button
                type="submit"
                className={styles.btnGold}
                disabled={busy || !onSaveNetworkConfig}
              >
                <Radio size={14} aria-hidden="true" />
                <span>Salvar Configuração</span>
              </button>
            </div>
          </form>

          <div className={styles.bannerNotice}>
            <div>
              <strong>Sem Xbox Live Oficial (officialMicrosoftLive: false):</strong> toda a rede
              multiplayer roda exclusivamente nos seus próprios Hubs e Relay UDP autohospedado —
              nenhum servidor da Microsoft é contatado.
            </div>
            <div style={{ marginTop: 6 }}>
              <strong>Chat de Voz Nativo (XHV):</strong> não é emulado pelo Xenia Canary. Para
              conversa por voz em grupos e partidas, utilize um aplicativo externo como{' '}
              <strong>Discord</strong> ou <strong>Mumble</strong>.
            </div>
          </div>
        </section>
      </div>

      <section className={styles.tile} aria-label="Diagnóstico de Rede, Portas e Field Test">
        <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
          <h2 className={styles.tileTitle}>
            <Activity size={15} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
            Diagnóstico de Rede, Portas &amp; Field Test
          </h2>
          <div className={styles.rowActions}>
            <button
              type="button"
              className={styles.btnSlate}
              disabled={busy || !onRunNetworkDiagnostics}
              onClick={() => void onRunNetworkDiagnostics?.()}
            >
              <RefreshCw size={14} aria-hidden="true" />
              <span>Executar Diagnóstico</span>
            </button>
            <button
              type="button"
              className={styles.btnXbox}
              disabled={busy || !onRunNetworkFieldTest}
              onClick={() => void onRunNetworkFieldTest?.()}
            >
              <Activity size={14} aria-hidden="true" />
              <span>Rodar Field Test (Relay + HMAC)</span>
            </button>
          </div>
        </div>

        {portConflicts.length > 0 ? (
          <div className={styles.bannerErr} role="alert">
            <AlertTriangle size={14} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
            <strong>Aviso de conflito de porta padrão:</strong> {portConflicts.join(' · ')}
          </div>
        ) : null}

        {activeDiag ? (
          <div className={styles.profileCard}>
            <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
              <div className={styles.rowActions}>
                <span className={styles.badgeSlate}>
                  Escopo: {NETWORK_SCOPE_LABELS[activeDiag.scope] ?? activeDiag.scope}
                </span>
                <span className={activeDiag.summaryReadyForLan ? styles.badgeGreen : styles.badgeAmber}>
                  {activeDiag.summaryReadyForLan ? 'LAN Pronta' : 'LAN Pendente'}
                </span>
                <span className={activeDiag.summaryReadyForInternet ? styles.badgeGreen : styles.badgeSlate}>
                  {activeDiag.summaryReadyForInternet ? 'Internet Relay Pronto' : 'Internet Não Confirmada'}
                </span>
              </div>
              {fieldTestReport ? (
                <span
                  className={
                    FIELD_TEST_VERDICT_LABELS[fieldTestReport.overallVerdict]?.kind === 'ok'
                      ? styles.badgeGreen
                      : FIELD_TEST_VERDICT_LABELS[fieldTestReport.overallVerdict]?.kind === 'warn'
                        ? styles.badgeAmber
                        : styles.badgeRed
                  }
                >
                  {FIELD_TEST_VERDICT_LABELS[fieldTestReport.overallVerdict]?.label ??
                    fieldTestReport.overallVerdict}
                </span>
              ) : null}
            </div>

            <div className={styles.gridTwo}>
              <div>
                <div className={styles.muted}>Classificação NAT &amp; Relay UCHR</div>
                <div style={{ fontSize: 13 }}>
                  <strong>
                    {NAT_CLASSIFICATION_LABELS[activeDiag.relayProbe.natClassification] ??
                      activeDiag.relayProbe.natClassification}
                  </strong>
                  {activeDiag.relayProbe.rttMs !== null
                    ? ` · RTT ${activeDiag.relayProbe.rttMs} ms`
                    : ''}
                </div>
                <div className={`${styles.muted} ${styles.mono}`} style={{ fontSize: 11 }}>
                  Relay efetivo: {activeDiag.effectiveRelayEndpoint ?? 'indisponível'} (
                  {activeDiag.effectiveRelaySource})
                  {activeDiag.relayProbe.reflexiveAddr
                    ? ` · Reflexivo: ${activeDiag.relayProbe.reflexiveAddr}`
                    : ''}
                </div>
              </div>

              <div>
                <div className={styles.muted}>Eco Bidirecional Relay &amp; Peers HMAC</div>
                {fieldTestReport?.relayBidirectionalEcho ? (
                  <div style={{ fontSize: 13 }}>
                    <strong>
                      {fieldTestReport.relayBidirectionalEcho.packetsReceived}/
                      {fieldTestReport.relayBidirectionalEcho.packetsSent} pacotes
                    </strong>{' '}
                    ({fieldTestReport.relayBidirectionalEcho.packetLossPercent.toFixed(1)}% perda
                    {fieldTestReport.relayBidirectionalEcho.avgRttMs !== null
                      ? `, média ${fieldTestReport.relayBidirectionalEcho.avgRttMs} ms`
                      : ''}
                    )
                  </div>
                ) : (
                  <div className={styles.muted} style={{ fontSize: 12 }}>
                    Execute o Field Test para medir eco bidirecional A↔B (4/4) no Relay UDP.
                  </div>
                )}
                <div className={styles.muted} style={{ fontSize: 11 }}>
                  Peers pareados verificados:{' '}
                  {activeDiag.peerProbes.filter((p) => p.healthOk && p.hmacVerified).length}/
                  {activeDiag.peerProbes.length} · officialMicrosoftLive:{' '}
                  {String(activeDiag.officialMicrosoftLive)}
                </div>
              </div>
            </div>

            {fieldTestReport && fieldTestReport.checks.length > 0 ? (
              <div className={styles.listStack}>
                {fieldTestReport.checks.map((chk) => (
                  <div
                    key={`${chk.name}-${chk.scope}`}
                    className={styles.rowActions}
                    style={{ justifyContent: 'space-between', fontSize: 12 }}
                  >
                    <span className={styles.mono}>
                      {chk.passed ? '✓' : '✗'} {chk.name}
                    </span>
                    <span className={styles.muted}>
                      {chk.detail}
                      {chk.latencyMs !== null ? ` (${chk.latencyMs} ms)` : ''}
                    </span>
                  </div>
                ))}
              </div>
            ) : null}

            {activeDiag.guidance.length > 0 ? (
              <div className={styles.listStack}>
                {activeDiag.guidance.map((g) => (
                  <div key={`${g.category}-${g.title}`} className={styles.bannerNotice}>
                    <strong>{g.title}:</strong> {g.detail}
                    {g.commandHint ? (
                      <div className={styles.mono} style={{ fontSize: 11, marginTop: 4 }}>
                        {g.commandHint}
                      </div>
                    ) : null}
                  </div>
                ))}
              </div>
            ) : null}
          </div>
        ) : (
          <p className={styles.muted}>
            Clique em <strong>Executar Diagnóstico</strong> para sondar portas, NAT e Relay UDP, ou{' '}
            <strong>Rodar Field Test (Relay + HMAC)</strong> para validar eco bidirecional e peers
            pareados.
          </p>
        )}

        <div className={styles.profileCard}>
          <div style={{ fontSize: 12, fontWeight: 700, color: '#dbe4ec' }}>
            Portas do Firewall do Windows (Multiplayer entre 2 PCs)
          </div>
          <div className={styles.rowActions}>
            {WINDOWS_FIREWALL_PORTS.map((fp) => {
              const probe = udpPortMap.get(fp.port);
              const badgeCls =
                probe?.status === 'permission_denied' || probe?.status === 'error'
                  ? styles.badgeRed
                  : probe?.status === 'in_use_by_active_service' || probe?.status === 'available'
                    ? styles.badgeGreen
                    : styles.badgeSlate;
              return (
                <span
                  key={`${fp.protocol}-${fp.port}`}
                  className={badgeCls}
                  title={probe ? `${fp.label} — ${probe.detail}` : fp.label}
                >
                  {fp.port}/{fp.protocol}
                </span>
              );
            })}
          </div>
          <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
            <code className={styles.mono} style={{ fontSize: 11, wordBreak: 'break-all' }}>
              {FIELD_TEST_PS_COMMAND}
            </code>
            <button
              type="button"
              className={styles.btnSlate}
              onClick={() => void handleCopyFieldTestCommand()}
            >
              <Copy size={13} aria-hidden="true" />
              <span>{copiedCommand ? 'Copiado!' : 'Copiar Comando'}</span>
            </button>
          </div>
        </div>
      </section>

      <div className={styles.gridTwo}>
        <section className={styles.tile}>
          <h2 className={`${styles.tileTitle} ${styles.tileTitleGold}`}>
            <KeyRound size={15} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
            Autenticação Própria do Hub (Tokens Bearer SHA-256)
          </h2>
          <p className={styles.muted}>
            Emita tokens locais para autenticar chamadas na API local{' '}
            <code className={styles.mono}>
              {network?.localApiBaseUrl ?? 'http://127.0.0.1:36090'}/api/v1/auth/verify
            </code>
            . Somente o hash SHA-256 fica salvo no banco SQLite.
          </p>

          {freshToken ? (
            <div className={styles.bannerOk}>
              <strong>Token emitido (exibido uma única vez):</strong>
              <div className={styles.mono} style={{ marginTop: 4, wordBreak: 'break-all' }}>
                Authorization: Bearer {freshToken}
              </div>
            </div>
          ) : null}

          {activeProfile ? (
            <form className={styles.formStack} onSubmit={(e) => void handleIssueToken(e)}>
              <label className={styles.label}>
                Identificação do Dispositivo / Cliente Local
                <input
                  className={styles.input}
                  required
                  value={deviceLabel}
                  onChange={(e) => setDeviceLabel(e.target.value)}
                />
              </label>
              <div>
                <button type="submit" className={styles.btnGold} disabled={busy}>
                  <KeyRound size={14} aria-hidden="true" />
                  <span>Emitir Token Local do Hub</span>
                </button>
              </div>
            </form>
          ) : null}

          <div className={styles.listStack}>
            {authSessions.length === 0 ? (
              <p className={styles.muted}>Nenhuma sessão autenticada emitida para este perfil.</p>
            ) : (
              authSessions.map((s) => (
                <article key={s.id} className={styles.profileCard}>
                  <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                    <div>
                      <strong>{s.deviceLabel}</strong>{' '}
                      <span className={`${styles.muted} ${styles.mono}`}>{s.tokenPrefix}…</span>
                      <div className={styles.muted}>
                        Expira em: {s.expiresAt}
                        {s.lastUsedAt ? ` · Último uso: ${s.lastUsedAt}` : ''}
                      </div>
                    </div>
                    {s.isRevoked ? (
                      <span className={styles.badgeRed}>Revogado</span>
                    ) : (
                      <button
                        type="button"
                        className={styles.btnDanger}
                        disabled={busy}
                        onClick={() => void onRevokeAuthToken(s.id)}
                      >
                        Revogar
                      </button>
                    )}
                  </div>
                </article>
              ))
            )}
          </div>
        </section>

        <section className={styles.tile}>
          <h2 className={styles.tileTitle}>Privacidade & Configuração de Rede do Perfil</h2>
          {activeProfile ? (
            <form className={styles.formStack} onSubmit={(e) => void handleSavePrivacy(e)}>
              <div className={styles.fieldRow}>
                <label className={styles.label}>
                  Visibilidade do Status Online
                  <select
                    className={styles.select}
                    value={onlineVis}
                    onChange={(e) => setOnlineVis(e.target.value)}
                  >
                    <option value="everyone">Todos</option>
                    <option value="friends_only">Apenas Amigos</option>
                    <option value="nobody">Oculto</option>
                  </select>
                </label>
                <label className={styles.label}>
                  Visibilidade de Conquistas
                  <select
                    className={styles.select}
                    value={achVis}
                    onChange={(e) => setAchVis(e.target.value)}
                  >
                    <option value="everyone">Todos</option>
                    <option value="friends_only">Apenas Amigos</option>
                    <option value="nobody">Privado</option>
                  </select>
                </label>
              </div>
              <div className={styles.fieldRow}>
                <label className={styles.label}>
                  Lista de Amigos
                  <select
                    className={styles.select}
                    value={friendsVis}
                    onChange={(e) => setFriendsVis(e.target.value)}
                  >
                    <option value="everyone">Todos</option>
                    <option value="friends_only">Apenas Amigos</option>
                    <option value="nobody">Oculta</option>
                  </select>
                </label>
                <label className={styles.label}>
                  Mensagens Permitidas de
                  <select
                    className={styles.select}
                    value={msgVis}
                    onChange={(e) => setMsgVis(e.target.value)}
                  >
                    <option value="everyone">Todos</option>
                    <option value="friends_only">Apenas Amigos</option>
                    <option value="nobody">Ninguém</option>
                  </select>
                </label>
              </div>
              <div className={styles.fieldRow}>
                <label className={styles.label}>
                  Modo de Rede do Perfil
                  <select
                    className={styles.select}
                    value={networkMode}
                    onChange={(e) => setNetworkMode(e.target.value)}
                  >
                    <option value="connected_hub">Conectado ao Ecossistema Local do Hub</option>
                    <option value="lan_bridge">Ponte LAN / Xenia Netplay (api_address)</option>
                    <option value="offline_only">Somente Offline</option>
                  </select>
                </label>
                <label className={styles.label}>
                  Endpoint Preferido (opcional)
                  <input
                    className={`${styles.input} ${styles.mono}`}
                    placeholder="http://127.0.0.1:36090"
                    value={preferredEndpoint}
                    onChange={(e) => setPreferredEndpoint(e.target.value)}
                  />
                </label>
              </div>
              <label className={styles.checkboxRow}>
                <input
                  type="checkbox"
                  checked={allowInvites}
                  onChange={(e) => setAllowInvites(e.target.checked)}
                />
                <span>Permitir convites de sessões e grupos locais</span>
              </label>
              <div>
                <button type="submit" className={styles.btnXbox} disabled={busy}>
                  Salvar Privacidade & Rede
                </button>
              </div>
            </form>
          ) : null}
        </section>
      </div>

      <section className={styles.tile}>
        <h2 className={styles.tileTitle}>
          Logs Reais de Comunicação HTTP & Rede ({network?.recentLogs.length ?? 0})
        </h2>
        {!network || network.recentLogs.length === 0 ? (
          <p className={styles.muted}>Nenhum log registrado ainda.</p>
        ) : (
          <div className={styles.listStack}>
            {network.recentLogs.slice(0, 15).map((log) => (
              <div
                key={log.id}
                className={styles.profileCard}
                style={{ padding: '8px 12px', gap: 4 }}
              >
                <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                  <span className={styles.mono} style={{ fontSize: 12 }}>
                    [{log.layer}] {log.method} {log.endpoint}
                  </span>
                  <div className={styles.rowActions}>
                    <span className={log.outcome === 'ok' ? styles.badgeGreen : styles.badgeAmber}>
                      {log.statusCode ?? log.outcome}
                    </span>
                    {log.latencyMs !== null ? (
                      <span className={styles.badgeSlate}>{log.latencyMs}ms</span>
                    ) : null}
                  </div>
                </div>
                <div className={styles.muted} style={{ fontSize: 11 }}>
                  {log.timestamp} — {log.detail}
                </div>
              </div>
            ))}
          </div>
        )}
      </section>
    </>
  );
}

// =============================================================================
// 3. UNIVERSAL MARKETPLACE & RESUMABLE DOWNLOAD / VERIFY / INSTALL ENGINE
// =============================================================================

export interface XboxMarketplacePanelProps {
  activeProfile: XboxLiveProfile | null;
  items: MarketplaceItemRecord[];
  downloads: XboxDownloadRecord[];
  busy: boolean;
  onAcquireItem: (profileId: string, itemId: string) => Promise<void>;
  onStartDownload: (profileId: string, itemId: string) => Promise<void>;
  onPauseDownload: (downloadId: string) => Promise<void>;
  onResumeDownload: (downloadId: string) => Promise<void>;
  onCancelDownload: (downloadId: string) => Promise<void>;
  onInstallDownload: (downloadId: string) => Promise<void>;
  onRegisterItem: (request: RegisterMarketplaceItemRequest) => Promise<void>;
}

export function XboxMarketplacePanel({
  activeProfile,
  items,
  downloads,
  busy,
  onAcquireItem,
  onStartDownload,
  onPauseDownload,
  onResumeDownload,
  onCancelDownload,
  onInstallDownload,
  onRegisterItem,
}: XboxMarketplacePanelProps) {
  const [typeFilter, setTypeFilter] = useState<'all' | MarketplaceContentType>('all');
  const [searchQuery, setSearchQuery] = useState('');

  // Register User-Authorized Content Form
  const [regSlug, setRegSlug] = useState('');
  const [regTitle, setRegTitle] = useState('');
  const [regType, setRegType] = useState<MarketplaceContentType>('title_update');
  const [regTargetKind, setRegTargetKind] = useState('xenia_title_update');
  const [regTitleId, setRegTitleId] = useState('584111F7');
  const [regVersion, setRegVersion] = useState('1.0.0');
  const [regUrl, setRegUrl] = useState('');
  const [regSha, setRegSha] = useState('');

  const filteredItems = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return items.filter((item) => {
      if (typeFilter !== 'all' && item.contentType !== typeFilter) return false;
      if (!q) return true;
      return (
        item.title.toLowerCase().includes(q) ||
        item.subtitle.toLowerCase().includes(q) ||
        item.description.toLowerCase().includes(q) ||
        item.category.toLowerCase().includes(q)
      );
    });
  }, [items, typeFilter, searchQuery]);

  const handlePickAuthorizedFile = async () => {
    const picked = await pickFile({
      title: 'Selecionar pacote legal / homebrew / Title Update / tema JSON',
    });
    if (picked) setRegUrl(picked);
  };

  const handleRegisterSubmit = async (e: FormEvent) => {
    e.preventDefault();
    await onRegisterItem({
      slug: regSlug,
      title: regTitle,
      contentType: regType,
      titleIdHex: regTitleId.trim() || null,
      version: regVersion.trim() || '1.0.0',
      sha256Expected: regSha.trim() || null,
      downloadUrl: regUrl,
      installTargetKind: regTargetKind,
    });
    setRegSlug('');
    setRegTitle('');
    setRegUrl('');
    setRegSha('');
  };

  return (
    <>
      <section className={styles.tile}>
        <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
          <h2 className={styles.tileTitle}>
            <ShoppingBag size={15} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
            Marketplace Universal ({filteredItems.length} itens legais / autorizados)
          </h2>
          <div className={styles.rowActions}>
            <Search size={14} aria-hidden="true" />
            <input
              className={styles.input}
              placeholder="Buscar no Marketplace..."
              aria-label="Buscar no Marketplace"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
            />
          </div>
        </div>

        <div className={styles.bannerNotice}>
          Catálogo local próprio com verificação obrigatória de integridade <strong>SHA-256</strong>{' '}
          e backup <strong>.bak</strong> antes de qualquer gravação no Xenia. Nunca distribui ROMs,
          ISOs, DLCs comerciais ou arquivos proprietários da Microsoft.
        </div>

        <div className={styles.rowActions}>
          {(
            [
              ['all', 'Todos'],
              ['avatar_item', 'Avatares'],
              ['theme', 'Temas'],
              ['title_update', 'Title Updates'],
              ['dlc', 'DLCs'],
              ['game', 'Jogos / Homebrew'],
              ['addon', 'Complementos'],
              ['system_content', 'Sistema'],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              className={typeFilter === id ? styles.btnXbox : styles.btnSlate}
              onClick={() => setTypeFilter(id)}
            >
              {label}
            </button>
          ))}
        </div>

        <div className={styles.gridTwo}>
          {filteredItems.map((item) => (
            <article key={item.id} className={styles.profileCard}>
              <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                <div>
                  <strong>{item.title}</strong>
                  <div className={styles.muted}>{item.subtitle || item.publisher}</div>
                </div>
                <div className={styles.rowActions}>
                  <span className={styles.badgeSlate}>
                    {CONTENT_TYPE_LABELS[item.contentType]}
                  </span>
                  {item.installedVersion ? (
                    <span className={styles.badgeGreen}>Instalado v{item.installedVersion}</span>
                  ) : item.ownedByActiveProfile ? (
                    <span className={styles.badgeAmber}>Na Biblioteca</span>
                  ) : null}
                </div>
              </div>
              <p className={styles.muted}>{item.description}</p>
              <div className={styles.muted} style={{ fontSize: 12 }}>
                Versão {item.version} · {formatBytes(item.fileSizeBytes)} · {item.priceLabel}
                {item.titleIdHex ? ` · TitleID ${item.titleIdHex}` : ''}
              </div>
              {item.xeniaCompatibilityNote ? (
                <div className={styles.muted} style={{ fontSize: 11 }}>
                  Compatibilidade: {item.xeniaCompatibilityNote}
                </div>
              ) : null}
              {activeProfile ? (
                <div className={styles.rowActions}>
                  {!item.ownedByActiveProfile ? (
                    <button
                      type="button"
                      className={styles.btnSlate}
                      disabled={busy}
                      onClick={() => void onAcquireItem(activeProfile.id, item.id)}
                    >
                      Adquirir na Conta
                    </button>
                  ) : null}
                  <button
                    type="button"
                    className={styles.btnXbox}
                    disabled={busy}
                    onClick={() => void onStartDownload(activeProfile.id, item.id)}
                  >
                    <Download size={14} aria-hidden="true" />
                    <span>Baixar & Verificar</span>
                  </button>
                </div>
              ) : null}
            </article>
          ))}
        </div>
      </section>

      <div className={styles.gridTwo}>
        <section className={styles.tile}>
          <h2 className={`${styles.tileTitle} ${styles.tileTitleGold}`}>
            Fila & Histórico de Downloads ({downloads.length})
          </h2>
          {downloads.length === 0 ? (
            <p className={styles.muted}>
              Nenhum download iniciado ainda. Escolha um item acima para testar download HTTP
              resumível, verificação SHA-256 e instalação segura.
            </p>
          ) : (
            <div className={styles.listStack}>
              {downloads.map((dl) => (
                <article key={dl.id} className={styles.profileCard}>
                  <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                    <strong>{dl.title}</strong>
                    <span
                      className={
                        dl.status === 'installed' || dl.status === 'completed'
                          ? styles.badgeGreen
                          : dl.status === 'failed'
                            ? styles.badgeRed
                            : styles.badgeAmber
                      }
                    >
                      {DOWNLOAD_STATUS_LABELS[dl.status] ?? dl.status}
                    </span>
                  </div>
                  <div className={styles.progressTrack}>
                    <div
                      className={styles.progressFill}
                      style={{ width: `${dl.progressPercent}%` }}
                    />
                  </div>
                  <div className={styles.muted} style={{ fontSize: 12 }}>
                    {formatBytes(dl.bytesDownloaded)} / {formatBytes(dl.totalBytes)} (
                    {dl.progressPercent}%)
                    {dl.integrityVerified ? (
                      <span style={{ color: '#8ee580', marginLeft: 8 }}>
                        <CheckCircle2 size={12} style={{ verticalAlign: 'middle', marginRight: 3 }} />
                        SHA-256 Verificado
                      </span>
                    ) : null}
                  </div>
                  {dl.installedPath ? (
                    <div className={`${styles.muted} ${styles.mono}`} style={{ fontSize: 11 }}>
                      Instalado em: {dl.installedPath}
                    </div>
                  ) : null}
                  {dl.backupPath ? (
                    <div className={`${styles.muted} ${styles.mono}`} style={{ fontSize: 11 }}>
                      Backup .bak preservado: {dl.backupPath}
                    </div>
                  ) : null}
                  {dl.errorMessage ? (
                    <div style={{ color: '#f59c9c', fontSize: 12 }}>{dl.errorMessage}</div>
                  ) : null}
                  <div className={styles.rowActions}>
                    {dl.status === 'downloading' ? (
                      <button
                        type="button"
                        className={styles.btnSlate}
                        disabled={busy}
                        onClick={() => void onPauseDownload(dl.id)}
                      >
                        <Pause size={13} aria-hidden="true" />
                        <span>Pausar</span>
                      </button>
                    ) : null}
                    {dl.status === 'paused' || dl.status === 'failed' ? (
                      <button
                        type="button"
                        className={styles.btnXbox}
                        disabled={busy}
                        onClick={() => void onResumeDownload(dl.id)}
                      >
                        <Play size={13} aria-hidden="true" />
                        <span>Retomar</span>
                      </button>
                    ) : null}
                    {dl.status === 'completed' && dl.integrityVerified ? (
                      <button
                        type="button"
                        className={styles.btnGold}
                        disabled={busy}
                        onClick={() => void onInstallDownload(dl.id)}
                      >
                        <CheckCircle2 size={13} aria-hidden="true" />
                        <span>Instalar Conteúdo Verificado</span>
                      </button>
                    ) : null}
                    {dl.status !== 'installed' && dl.status !== 'cancelled' ? (
                      <button
                        type="button"
                        className={styles.btnDanger}
                        disabled={busy}
                        onClick={() => void onCancelDownload(dl.id)}
                      >
                        <XCircle size={13} aria-hidden="true" />
                        <span>Cancelar</span>
                      </button>
                    ) : null}
                  </div>
                </article>
              ))}
            </div>
          )}
        </section>

        <section className={styles.tile}>
          <h2 className={styles.tileTitle}>Registrar Conteúdo Legal / Autorizado</h2>
          <p className={styles.muted}>
            Registre arquivos legais locais (Title Updates, DLCs, Homebrew XEX, Temas JSON) ou uma
            URL HTTP própria para baixar, validar SHA-256 e instalar com proteção `.bak`.
          </p>
          <form className={styles.formStack} onSubmit={(e) => void handleRegisterSubmit(e)}>
            <div className={styles.fieldRow}>
              <label className={styles.label}>
                Identificador (slug)
                <input
                  className={`${styles.input} ${styles.mono}`}
                  required
                  placeholder="meu-tu-legal"
                  value={regSlug}
                  onChange={(e) => setRegSlug(e.target.value)}
                />
              </label>
              <label className={styles.label}>
                Título
                <input
                  className={styles.input}
                  required
                  placeholder="Ex.: Title Update v2 (Legal)"
                  value={regTitle}
                  onChange={(e) => setRegTitle(e.target.value)}
                />
              </label>
            </div>
            <div className={styles.fieldRow}>
              <label className={styles.label}>
                Categoria Marketplace
                <select
                  className={styles.select}
                  value={regType}
                  onChange={(e) => setRegType(e.target.value as MarketplaceContentType)}
                >
                  <option value="title_update">Title Update (TU)</option>
                  <option value="dlc">DLC</option>
                  <option value="game">Jogo / Homebrew</option>
                  <option value="theme">Tema do Hub</option>
                  <option value="avatar_item">Item de Avatar</option>
                  <option value="addon">Complemento</option>
                  <option value="system_content">Conteúdo de Sistema</option>
                </select>
              </label>
              <label className={styles.label}>
                Destino da Instalação
                <select
                  className={styles.select}
                  value={regTargetKind}
                  onChange={(e) => setRegTargetKind(e.target.value)}
                >
                  <option value="xenia_title_update">Xenia TU (000B0000 com .bak)</option>
                  <option value="xenia_content_package">Xenia DLC (00000002 com .bak)</option>
                  <option value="xenia_game_folder">Xenia Jogo (00007000 com .bak)</option>
                  <option value="hub_theme_package">Tema do Hub (ThemePackageService)</option>
                  <option value="hub_avatar_item">Guarda-roupa de Avatar do Hub</option>
                  <option value="metadata_only">Somente Verificação Local</option>
                </select>
              </label>
            </div>
            <div className={styles.fieldRow}>
              <label className={styles.label}>
                Title ID (8 hex, obrigatório p/ Xenia)
                <input
                  className={`${styles.input} ${styles.mono}`}
                  maxLength={8}
                  value={regTitleId}
                  onChange={(e) => setRegTitleId(e.target.value)}
                />
              </label>
              <label className={styles.label}>
                Versão
                <input
                  className={styles.input}
                  value={regVersion}
                  onChange={(e) => setRegVersion(e.target.value)}
                />
              </label>
            </div>
            <label className={styles.label}>
              Arquivo Local ou URL HTTP Autorizada
              <div className={styles.rowActions}>
                <input
                  className={styles.input}
                  style={{ flex: 1 }}
                  required
                  placeholder="C:\MeusArquivos\update.bin ou http://127.0.0.1:..."
                  value={regUrl}
                  onChange={(e) => setRegUrl(e.target.value)}
                />
                <button
                  type="button"
                  className={styles.btnSlate}
                  onClick={() => void handlePickAuthorizedFile()}
                >
                  <FolderOpen size={14} aria-hidden="true" />
                  <span>Arquivo</span>
                </button>
              </div>
            </label>
            <label className={styles.label}>
              SHA-256 Esperado (opcional — calculado automaticamente p/ arquivos locais)
              <input
                className={`${styles.input} ${styles.mono}`}
                placeholder="64 caracteres hexadecimais..."
                value={regSha}
                onChange={(e) => setRegSha(e.target.value)}
              />
            </label>
            <div>
              <button type="submit" className={styles.btnXbox} disabled={busy}>
                <Plus size={14} aria-hidden="true" />
                <span>Registrar no Marketplace</span>
              </button>
            </div>
          </form>
        </section>
      </div>
    </>
  );
}

// =============================================================================
// 4. FRIEND REQUESTS & HEAD-TO-HEAD ACHIEVEMENT COMPARISON
// =============================================================================

export interface XboxFriendRequestsPanelProps {
  activeProfile: XboxLiveProfile | null;
  otherProfiles: XboxLiveProfile[];
  requests: XboxFriendRequestRecord[];
  busy: boolean;
  onSendRequest: (senderId: string, recipientId: string, message: string) => Promise<void>;
  onRespondRequest: (
    requestId: string,
    actorId: string,
    action: 'accept' | 'decline' | 'cancel'
  ) => Promise<void>;
}

export function XboxFriendRequestsPanel({
  activeProfile,
  otherProfiles,
  requests,
  busy,
  onSendRequest,
  onRespondRequest,
}: XboxFriendRequestsPanelProps) {
  const [targetId, setTargetId] = useState('');
  const [msg, setMsg] = useState('');

  if (!activeProfile) return null;

  const effectiveTarget = targetId || otherProfiles[0]?.id || '';

  const handleSend = async (e: FormEvent) => {
    e.preventDefault();
    if (!effectiveTarget) return;
    await onSendRequest(activeProfile.id, effectiveTarget, msg);
    setMsg('');
  };

  return (
    <section className={styles.tile}>
      <h2 className={styles.tileTitle}>
        <UserPlus size={15} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
        Pedidos de Amizade ({requests.filter((r) => r.status === 'pending').length} pendentes)
      </h2>

      {otherProfiles.length > 0 ? (
        <form className={styles.formStack} onSubmit={(e) => void handleSend(e)}>
          <div className={styles.fieldRow}>
            <label className={styles.label}>
              Enviar Pedido para Perfil Local
              <select
                className={styles.select}
                value={effectiveTarget}
                onChange={(e) => setTargetId(e.target.value)}
              >
                {otherProfiles.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.gamertag} ({p.xuid})
                  </option>
                ))}
              </select>
            </label>
            <label className={styles.label}>
              Mensagem (opcional)
              <input
                className={styles.input}
                placeholder="Vamos jogar co-op!"
                value={msg}
                onChange={(e) => setMsg(e.target.value)}
              />
            </label>
          </div>
          <div>
            <button type="submit" className={styles.btnXbox} disabled={busy}>
              <UserPlus size={14} aria-hidden="true" />
              <span>Enviar Pedido de Amizade</span>
            </button>
          </div>
        </form>
      ) : (
        <p className={styles.muted}>
          Crie um segundo perfil Xbox 360 neste computador para enviar e aceitar pedidos de amizade
          mútuos.
        </p>
      )}

      {requests.length > 0 ? (
        <div className={styles.listStack}>
          {requests.map((r) => {
            const isIncoming = r.recipientProfileId === activeProfile.id;
            return (
              <article key={r.id} className={styles.profileCard}>
                <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                  <div>
                    <strong>
                      {isIncoming
                        ? `${r.senderGamertag} enviou um pedido`
                        : `Pedido enviado para ${r.recipientGamertag}`}
                    </strong>
                    {r.message ? <div className={styles.muted}>"{r.message}"</div> : null}
                  </div>
                  <span
                    className={
                      r.status === 'accepted'
                        ? styles.badgeGreen
                        : r.status === 'pending'
                          ? styles.badgeAmber
                          : styles.badgeSlate
                    }
                  >
                    {r.status}
                  </span>
                </div>
                {r.status === 'pending' ? (
                  <div className={styles.rowActions}>
                    {isIncoming ? (
                      <>
                        <button
                          type="button"
                          className={styles.btnXbox}
                          disabled={busy}
                          onClick={() => void onRespondRequest(r.id, activeProfile.id, 'accept')}
                        >
                          Aceitar (Amizade Mútua)
                        </button>
                        <button
                          type="button"
                          className={styles.btnDanger}
                          disabled={busy}
                          onClick={() => void onRespondRequest(r.id, activeProfile.id, 'decline')}
                        >
                          Recusar
                        </button>
                      </>
                    ) : (
                      <button
                        type="button"
                        className={styles.btnSlate}
                        disabled={busy}
                        onClick={() => void onRespondRequest(r.id, activeProfile.id, 'cancel')}
                      >
                        Cancelar Pedido
                      </button>
                    )}
                  </div>
                ) : null}
              </article>
            );
          })}
        </div>
      ) : null}
    </section>
  );
}

export interface XboxAchievementComparisonPanelProps {
  activeProfile: XboxLiveProfile | null;
  otherProfiles: XboxLiveProfile[];
  busy: boolean;
  onCompare: (profileAId: string, profileBId: string) => Promise<XboxAchievementComparisonDto>;
}

export function XboxAchievementComparisonPanel({
  activeProfile,
  otherProfiles,
  busy,
  onCompare,
}: XboxAchievementComparisonPanelProps) {
  const [compareTargetId, setCompareTargetId] = useState('');
  const [comparison, setComparison] = useState<XboxAchievementComparisonDto | null>(null);

  if (!activeProfile || otherProfiles.length === 0) return null;
  const effectiveTarget = compareTargetId || otherProfiles[0]?.id || '';

  return (
    <section className={styles.tile}>
      <h2 className={`${styles.tileTitle} ${styles.tileTitleGold}`}>
        Comparação de Conquistas & Gamerscore entre Perfis
      </h2>
      <div className={styles.rowActions}>
        <select
          className={styles.select}
          aria-label="Comparar conquistas com perfil"
          value={effectiveTarget}
          onChange={(e) => setCompareTargetId(e.target.value)}
        >
          {otherProfiles.map((p) => (
            <option key={p.id} value={p.id}>
              {p.gamertag} ({p.gamerscore}G)
            </option>
          ))}
        </select>
        <button
          type="button"
          className={styles.btnGold}
          disabled={busy || !effectiveTarget}
          onClick={() =>
            void onCompare(activeProfile.id, effectiveTarget).then(setComparison)
          }
        >
          Comparar Conquistas
        </button>
      </div>

      {comparison ? (
        <div className={styles.listStack}>
          <div className={styles.bannerOk}>
            <strong>{comparison.profileAGamertag}</strong> ({comparison.profileAGamerscore}G) vs{' '}
            <strong>{comparison.profileBGamertag}</strong> ({comparison.profileBGamerscore}G) ·{' '}
            {comparison.sharedTitlesCount} jogo(s) em comum · {comparison.entries.length} conquista(s)
            comparada(s)
          </div>
          {comparison.entries.slice(0, 20).map((row) => (
            <div
              key={`${row.titleIdHex}-${row.achievementId}-${row.origin}`}
              className={styles.profileCard}
              style={{ padding: '8px 12px' }}
            >
              <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                <div>
                  <strong>{row.name}</strong> · <span className={styles.muted}>{row.titleName}</span>
                </div>
                <div className={styles.rowActions}>
                  <span className={styles.badgeSlate}>{row.gamerscore}G</span>
                  <span className={row.profileAUnlocked ? styles.badgeGreen : styles.badgeSlate}>
                    {comparison.profileAGamertag}: {row.profileAUnlocked ? '✓' : '—'}
                  </span>
                  <span className={row.profileBUnlocked ? styles.badgeGreen : styles.badgeSlate}>
                    {comparison.profileBGamertag}: {row.profileBUnlocked ? '✓' : '—'}
                  </span>
                </div>
              </div>
            </div>
          ))}
        </div>
      ) : null}
    </section>
  );
}

// =============================================================================
// 5. EXACT 6-STATE HONEST CLASSIFICATION MATRIX
// =============================================================================

export function XboxConnectedFeatureMatrixPanel({
  items,
}: {
  items: ConnectedFeatureMatrixItem[];
}) {
  if (items.length === 0) return null;
  return (
    <section className={styles.tile}>
      <h2 className={styles.tileTitle}>
        <Shield size={15} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
        Classificação Técnica Honesta — Ecossistema Conectado (6 Estados)
      </h2>
      <div className={styles.listStack}>
        {items.map((item) => (
          <article key={item.key} className={styles.profileCard}>
            <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
              <strong>{item.title}</strong>
              <span className={CONNECTED_STATUS_BADGE[item.status]}>{item.statusLabel}</span>
            </div>
            <p className={styles.muted}>{item.detail}</p>
          </article>
        ))}
      </div>
    </section>
  );
}

import { useEffect, useMemo, useState, type FormEvent } from 'react';
import {
  Archive,
  Award,
  Check,
  Crown,
  Download,
  Gamepad2,
  Globe,
  Image as ImageIcon,
  Mail,
  Plus,
  Radio,
  RefreshCw,
  Send,
  Shield,
  ShoppingBag,
  Sparkles,
  Star,
  Trash2,
  Tv,
  Upload,
  UserCheck,
  Users,
  Wrench,
} from 'lucide-react';
import { pickFile } from '../api/dialogClient';
import { HubApiClient, resolveCoverAssetUrl, resolveHubTransport } from '../api/tauriClient';
import { ConfirmDialog } from '../components/ConfirmDialog';
import { DEFAULT_XBOX_AVATAR, XboxAvatarRenderer } from '../components/XboxAvatarRenderer';
import {
  XboxAchievementComparisonPanel,
  XboxAvatarEditorPanel,
  XboxConnectedFeatureMatrixPanel,
  XboxFriendRequestsPanel,
  XboxMarketplacePanel,
  XboxNetworkAndApiPanel,
} from '../components/XboxConnectedPanels';
import type {
  ActiveSessionSnapshot,
  AddXboxFriendRequest,
  CreateXboxProfileRequest,
  CreateXboxSessionRequest,
  FieldTestReport,
  IssuedXboxAuthTokenDto,
  LanInstallationIdentity,
  LanPeerRecord,
  NetworkDiagnosticReport,
  PairXboxLanPeerRequest,
  RecordManualXboxAchievementRequest,
  RegisterMarketplaceItemRequest,
  SaveXboxAvatarRequest,
  SaveXboxPrivacyRequest,
  SendXboxMessageRequest,
  UniversalLiveNetworkConfig,
  UpdateXboxProfileRequest,
  XboxAchievementComparisonDto,
  XboxConnectedEcosystemDto,
  XboxGamerZone,
  XboxLanNetworkOverviewDto,
  XboxLiveOverviewDto,
  XboxLiveProfileBackupReport,
  XboxLiveSyncReport,
  XboxMessageType,
  XboxPresenceState,
  XboxSessionMode,
  XboxSessionStatus,
  XboxSubscriptionState,
} from '../types/domain';
import styles from './UniversalXboxLivePage.module.css';

type XboxLiveTab =
  | 'profiles'
  | 'avatar'
  | 'network'
  | 'marketplace'
  | 'achievements'
  | 'social'
  | 'messages'
  | 'sessions'
  | 'services';

export interface UniversalXboxLivePageProps {
  overview: XboxLiveOverviewDto | null;
  connected?: XboxConnectedEcosystemDto | null;
  activeSession: ActiveSessionSnapshot;
  canLaunchXbox360: boolean;
  onRefresh: (selectedProfileId?: string | null) => Promise<void>;
  onSyncFromXenia: () => Promise<XboxLiveSyncReport>;
  onLaunchXbox360: () => Promise<void>;
  onCreateProfile: (request: CreateXboxProfileRequest) => Promise<void>;
  onUpdateProfile: (request: UpdateXboxProfileRequest) => Promise<void>;
  onSetProfileGamerpic: (profileId: string, imagePath: string) => Promise<void>;
  onSetActiveProfile: (profileId: string) => Promise<void>;
  onSetPrimaryProfile: (profileId: string) => Promise<void>;
  onDeleteProfile: (profileId: string) => Promise<void>;
  onSetSubscriptionState: (profileId: string, state: XboxSubscriptionState) => Promise<void>;
  onSetPresenceState: (
    profileId: string,
    state: XboxPresenceState,
    activityText: string
  ) => Promise<void>;
  onRecordManualAchievement: (request: RecordManualXboxAchievementRequest) => Promise<void>;
  onAddFriend: (request: AddXboxFriendRequest) => Promise<void>;
  onRemoveFriend: (ownerProfileId: string, friendId: string) => Promise<void>;
  onCreateGroup: (ownerProfileId: string, name: string, description: string) => Promise<void>;
  onDeleteGroup: (ownerProfileId: string, groupId: string) => Promise<void>;
  onSetGroupMembership: (
    ownerProfileId: string,
    groupId: string,
    friendId: string,
    isMember: boolean
  ) => Promise<void>;
  onSendMessage: (request: SendXboxMessageRequest) => Promise<void>;
  onMarkMessageRead: (profileId: string, messageId: string) => Promise<void>;
  onDeleteMessage: (profileId: string, messageId: string) => Promise<void>;
  onCreateSession: (request: CreateXboxSessionRequest) => Promise<void>;
  onJoinSession: (sessionId: string, profileId: string) => Promise<void>;
  onUpdateSessionStatus: (sessionId: string, status: XboxSessionStatus) => Promise<void>;
  onBackupProfile: (profileId: string) => Promise<XboxLiveProfileBackupReport>;
  onExportProfileJson: (profileId: string) => Promise<string>;
  onImportProfileJson: (rawJson: string) => Promise<void>;
  onProbeNetwork?: () => Promise<void>;
  onIssueAuthToken?: (profileId: string, deviceLabel: string) => Promise<IssuedXboxAuthTokenDto>;
  onRevokeAuthToken?: (sessionId: string) => Promise<void>;
  onSaveAvatar?: (request: SaveXboxAvatarRequest) => Promise<void>;
  onLaunchNativeAvatarEditor?: () => Promise<void>;
  onSavePrivacy?: (request: SaveXboxPrivacyRequest) => Promise<void>;
  onToggleFavoriteTitle?: (
    profileId: string,
    titleIdHex: string,
    gameId: string | null,
    titleName: string
  ) => Promise<boolean>;
  onSendFriendRequest?: (
    senderId: string,
    recipientId: string,
    message: string
  ) => Promise<void>;
  onRespondFriendRequest?: (
    requestId: string,
    actorId: string,
    action: 'accept' | 'decline' | 'cancel'
  ) => Promise<void>;
  onCompareAchievements?: (
    profileAId: string,
    profileBId: string
  ) => Promise<XboxAchievementComparisonDto>;
  onRegisterMarketplaceItem?: (request: RegisterMarketplaceItemRequest) => Promise<void>;
  onAcquireMarketplaceItem?: (profileId: string, itemId: string) => Promise<void>;
  onStartMarketplaceDownload?: (profileId: string, itemId: string) => Promise<void>;
  onPauseMarketplaceDownload?: (downloadId: string) => Promise<void>;
  onResumeMarketplaceDownload?: (downloadId: string) => Promise<void>;
  onCancelMarketplaceDownload?: (downloadId: string) => Promise<void>;
  onInstallMarketplaceDownload?: (downloadId: string) => Promise<void>;
  onLoadLanOverview?: (profileId?: string | null) => Promise<XboxLanNetworkOverviewDto>;
  onRotateLanPairingCode?: () => Promise<LanInstallationIdentity>;
  onPairLanPeer?: (request: PairXboxLanPeerRequest) => Promise<LanPeerRecord>;
  onRevokeLanPeer?: (peerInstallationId: string) => Promise<LanPeerRecord>;
  onReconcileLanPeers?: () => Promise<number>;
  onLoadNetworkConfig?: () => Promise<UniversalLiveNetworkConfig>;
  onSaveNetworkConfig?: (config: UniversalLiveNetworkConfig) => Promise<UniversalLiveNetworkConfig>;
  onRunNetworkDiagnostics?: () => Promise<NetworkDiagnosticReport>;
  onRunNetworkFieldTest?: () => Promise<FieldTestReport>;
}

const SUBSCRIPTION_LABELS: Record<XboxSubscriptionState, string> = {
  offline: 'Offline',
  local_account: 'Conta Local',
  virtual_gold_active: 'Gold Virtual Ativo (Local)',
  virtual_gold_inactive: 'Gold Virtual Inativo',
  services_unavailable: 'Serviços Indisponíveis',
};

const PRESENCE_LABELS: Record<XboxPresenceState, string> = {
  online: 'Online',
  offline: 'Offline',
  playing: 'Jogando',
  in_dashboard: 'Na Dashboard Xbox 360',
  away: 'Ausente',
};

const GAMER_ZONE_LABELS: Record<XboxGamerZone, string> = {
  recreation: 'Recreação',
  pro: 'Pro',
  family: 'Família',
  underground: 'Underground',
};

const SYNC_STATUS_LABELS: Record<string, string> = {
  synced_xenia: 'Sincronizado no Xenia',
  pending_xenia_provision: 'Pendente de provisionamento no Xenia',
  hub_only: 'Somente no Hub',
  missing_on_disk: 'Ausente no disco (histórico preservado)',
};

const CLASSIFICATION_META: Record<string, { label: string; cls: string }> = {
  implemented_tested: { label: 'Implementado e Testado', cls: styles.badgeGreen ?? '' },
  implemented_partial: { label: 'Implementado Parcialmente', cls: styles.badgeAmber ?? '' },
  simulated_local: { label: 'Ecossistema Local Independente', cls: styles.badgeAmber ?? '' },
  xenia_dependent: { label: 'Dependente de Suporte do Xenia', cls: styles.badgeSlate ?? '' },
  not_implemented: { label: 'Não Implementado (Limite Legal)', cls: styles.badgeRed ?? '' },
};

export function UniversalXboxLivePage(props: UniversalXboxLivePageProps) {
  const { overview, connected = null, activeSession, canLaunchXbox360 } = props;

  const [tab, setTab] = useState<XboxLiveTab>('profiles');
  const [heroShowAvatar, setHeroShowAvatar] = useState(false);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<{ kind: 'ok' | 'err'; text: string } | null>(null);
  const [pendingDeleteProfileId, setPendingDeleteProfileId] = useState<string | null>(null);

  // Create Profile Form
  const [newGamertag, setNewGamertag] = useState('');
  const [newMotto, setNewMotto] = useState('');
  const [newBio, setNewBio] = useState('');
  const [newZone, setNewZone] = useState<XboxGamerZone>('recreation');
  const [newSub, setNewSub] = useState<XboxSubscriptionState>('virtual_gold_active');
  const [provisionInXenia, setProvisionInXenia] = useState(true);

  // Edit Identity Form
  const activeProfile = overview?.activeProfile ?? null;
  const [editGamertag, setEditGamertag] = useState('');
  const [editMotto, setEditMotto] = useState('');
  const [editBio, setEditBio] = useState('');
  const [editZone, setEditZone] = useState<XboxGamerZone>('recreation');
  const [editingProfileId, setEditingProfileId] = useState<string | null>(null);

  // Sync edit fields cleanly when active profile switches
  if (activeProfile && editingProfileId !== activeProfile.id) {
    setEditingProfileId(activeProfile.id);
    setEditGamertag(activeProfile.gamertag);
    setEditMotto(activeProfile.motto);
    setEditBio(activeProfile.bio);
    setEditZone(activeProfile.gamerZone);
  }

  // Export/Import JSON
  const [exportedJson, setExportedJson] = useState('');
  const [importJsonInput, setImportJsonInput] = useState('');

  // Achievements Filter + Optional Manual Hub Record Form
  const [selectedTitleFilter, setSelectedTitleFilter] = useState<string>('all');
  const [manualTitleId, setManualTitleId] = useState('584111F7');
  const [manualTitleName, setManualTitleName] = useState('');
  const [manualAchName, setManualAchName] = useState('');
  const [manualAchDesc, setManualAchDesc] = useState('');
  const [manualAchGs, setManualAchGs] = useState('20');

  // Friends & Groups
  const [friendGamertag, setFriendGamertag] = useState('');
  const [friendXuid, setFriendXuid] = useState('');
  const [friendNotes, setFriendNotes] = useState('');
  const [groupName, setGroupName] = useState('');
  const [groupDesc, setGroupDesc] = useState('');

  // Messages
  const [msgRecipientId, setMsgRecipientId] = useState('');
  const [msgType, setMsgType] = useState<XboxMessageType>('text');
  const [msgSubject, setMsgSubject] = useState('');
  const [msgBody, setMsgBody] = useState('');

  // Sessions
  const [sessGameTitle, setSessGameTitle] = useState('');
  const [sessTitleId, setSessTitleId] = useState('');
  const [sessMode, setSessMode] = useState<XboxSessionMode>('local_party');
  const [sessMaxPlayers, setSessMaxPlayers] = useState('4');
  const [sessNotes, setSessNotes] = useState('');

  // Cross-PC LAN, Internet Relay & Diagnostics state (loaded lazily on 'network' tab)
  const [lanOverview, setLanOverview] = useState<XboxLanNetworkOverviewDto | null>(null);
  const [networkConfig, setNetworkConfig] = useState<UniversalLiveNetworkConfig | null>(null);
  const [networkDiagnostics, setNetworkDiagnostics] = useState<NetworkDiagnosticReport | null>(null);
  const [fieldTestReport, setFieldTestReport] = useState<FieldTestReport | null>(null);

  const directHubClient = useMemo(() => {
    try {
      return new HubApiClient(resolveHubTransport());
    } catch {
      return null;
    }
  }, []);

  useEffect(() => {
    if (tab !== 'network') return;
    let cancelled = false;
    const loadLanAndConfig = async () => {
      try {
        const lanPromise = props.onLoadLanOverview
          ? props.onLoadLanOverview(activeProfile?.id ?? null)
          : directHubClient?.getXboxLanOverview(activeProfile?.id ?? null);
        const cfgPromise = props.onLoadNetworkConfig
          ? props.onLoadNetworkConfig()
          : directHubClient?.getUniversalLiveNetworkConfig();
        const [lanRes, cfgRes] = await Promise.all([lanPromise, cfgPromise]);
        if (cancelled) return;
        if (lanRes) setLanOverview(lanRes);
        if (cfgRes) setNetworkConfig(cfgRes);
      } catch {
        // Non-fatal: keep existing 4-layer network panel usable even if LAN subsystem is unavailable
      }
    };
    void loadLanAndConfig();
    return () => {
      cancelled = true;
    };
  }, [tab, activeProfile?.id, directHubClient, props.onLoadLanOverview, props.onLoadNetworkConfig]);

  const refreshLanState = async () => {
    const lanRes = props.onLoadLanOverview
      ? await props.onLoadLanOverview(activeProfile?.id ?? null)
      : directHubClient
        ? await directHubClient.getXboxLanOverview(activeProfile?.id ?? null)
        : null;
    if (lanRes) setLanOverview(lanRes);
  };

  const runAction = async (fn: () => Promise<string | void>) => {
    setBusy(true);
    setFeedback(null);
    try {
      const msg = await fn();
      if (msg) setFeedback({ kind: 'ok', text: msg });
    } catch (err) {
      setFeedback({ kind: 'err', text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  const filteredAchievements = useMemo(() => {
    if (!overview) return [];
    if (selectedTitleFilter === 'all') return overview.achievements;
    return overview.achievements.filter((a) => a.titleIdHex === selectedTitleFilter);
  }, [overview, selectedTitleFilter]);

  const otherLocalProfiles = useMemo(() => {
    if (!overview || !activeProfile) return [];
    return overview.profiles.filter((p) => p.id !== activeProfile.id);
  }, [overview, activeProfile]);

  const isGoldActive = activeProfile?.subscriptionState === 'virtual_gold_active';
  const sessionBusy = activeSession.phase !== 'idle';

  const handleCreateProfileSubmit = async (e: FormEvent) => {
    e.preventDefault();
    await runAction(async () => {
      await props.onCreateProfile({
        gamertag: newGamertag,
        motto: newMotto,
        bio: newBio,
        gamerZone: newZone,
        subscriptionState: newSub,
        provisionInXenia,
        setActive: true,
        setPrimary: (overview?.profiles.length ?? 0) === 0,
      });
      setNewGamertag('');
      setNewMotto('');
      setNewBio('');
      return 'Perfil Universal Xbox Live criado e ativado para o próximo boot do Xbox 360.';
    });
  };

  const handleUpdateIdentitySubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!activeProfile) return;
    await runAction(async () => {
      await props.onUpdateProfile({
        profileId: activeProfile.id,
        gamertag: editGamertag,
        motto: editMotto,
        bio: editBio,
        gamerZone: editZone,
      });
      return 'Identidade do Cartão de Jogador atualizada no banco local.';
    });
  };

  const handlePickGamerpic = async () => {
    if (!activeProfile) return;
    const picked = await pickFile({
      title: 'Selecionar imagem de perfil (Gamerpic PNG/JPG/WebP)',
      filters: [{ name: 'Imagens', extensions: ['png', 'jpg', 'jpeg', 'webp'] }],
    });
    if (!picked) return;
    await runAction(async () => {
      await props.onSetProfileGamerpic(activeProfile.id, picked);
      return 'Gamerpic importada com segurança no CoverCache local.';
    });
  };

  const handleRecordManualSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!activeProfile) return;
    await runAction(async () => {
      await props.onRecordManualAchievement({
        profileId: activeProfile.id,
        titleIdHex: manualTitleId,
        titleName: manualTitleName || `Xbox 360 ${manualTitleId}`,
        name: manualAchName,
        description: manualAchDesc,
        gamerscore: Number.parseInt(manualAchGs, 10) || 0,
        isSecret: false,
      });
      setManualAchName('');
      setManualAchDesc('');
      return 'Conquista registrada explicitamente como Registro Manual do Hub (nunca disfarçada de desbloqueio nativo).';
    });
  };

  const handleAddFriendSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!activeProfile) return;
    await runAction(async () => {
      await props.onAddFriend({
        ownerProfileId: activeProfile.id,
        friendGamertag,
        friendXuid: friendXuid.trim() || null,
        notes: friendNotes,
      });
      setFriendGamertag('');
      setFriendXuid('');
      setFriendNotes('');
      return 'Amigo adicionado à lista local deste perfil.';
    });
  };

  const handleCreateGroupSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!activeProfile) return;
    await runAction(async () => {
      await props.onCreateGroup(activeProfile.id, groupName, groupDesc);
      setGroupName('');
      setGroupDesc('');
      return 'Grupo local de jogadores criado.';
    });
  };

  const handleSendMessageSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!activeProfile) return;
    const targetId = msgRecipientId || otherLocalProfiles[0]?.id || activeProfile.id;
    await runAction(async () => {
      await props.onSendMessage({
        senderProfileId: activeProfile.id,
        recipientProfileId: targetId,
        subject: msgSubject || 'Mensagem Local',
        body: msgBody,
        messageType: msgType,
      });
      setMsgSubject('');
      setMsgBody('');
      return 'Mensagem local entregue na caixa do destinatário.';
    });
  };

  const handleCreateSessionSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!activeProfile) return;
    await runAction(async () => {
      await props.onCreateSession({
        hostProfileId: activeProfile.id,
        titleIdHex: sessTitleId.trim() || null,
        gameTitle: sessGameTitle,
        sessionMode: sessMode,
        maxPlayers: Number.parseInt(sessMaxPlayers, 10) || 4,
        notes: sessNotes,
      });
      setSessGameTitle('');
      setSessNotes('');
      return 'Sessão local Universal Xbox Live criada.';
    });
  };

  if (!overview) {
    return (
      <div className={styles.page}>
        <section className={styles.tile}>
          <h1 className={styles.tileTitle}>Universal Xbox Live</h1>
          <p className={styles.muted}>Carregando ecossistema local Xbox 360...</p>
        </section>
      </div>
    );
  }

  const presenceDotClass =
    activeProfile?.presenceState === 'playing'
      ? styles.presencePlaying
      : activeProfile?.presenceState === 'in_dashboard'
        ? styles.presenceDashboard
        : activeProfile?.presenceState === 'online'
          ? styles.presenceOnline
          : activeProfile?.presenceState === 'away'
            ? styles.presenceAway
            : '';

  const activeGamerpicUrl = resolveCoverAssetUrl(activeProfile?.gamerpicPath ?? null);
  const favoriteTitleIds = useMemo(
    () => new Set((connected?.favoriteTitles ?? []).map((f) => f.titleIdHex.toUpperCase())),
    [connected?.favoriteTitles]
  );

  return (
    <div className={styles.page}>
      {/* Gamercard Hero */}
      <section
        className={`${styles.gamercard} ${isGoldActive ? styles.gamercardGold : ''}`}
        aria-label="Gamercard Universal Xbox Live"
      >
        <div
          className={styles.gamerpicFrame}
          onClick={() => setHeroShowAvatar((v) => !v)}
          title="Clique para alternar entre Gamerpic e Avatar"
          style={{ cursor: 'pointer' }}
        >
          {activeGamerpicUrl && !heroShowAvatar ? (
            <img
              src={activeGamerpicUrl}
              alt={`Gamerpic de ${activeProfile?.gamertag ?? 'Jogador'}`}
              className={styles.gamerpicImg}
            />
          ) : connected?.avatar ? (
            <XboxAvatarRenderer
              avatar={connected.avatar}
              variant="bust"
              className={styles.avatarBustSvg}
              title={`Avatar de ${activeProfile?.gamertag ?? 'Jogador'}`}
            />
          ) : (
            <XboxAvatarRenderer
              avatar={DEFAULT_XBOX_AVATAR}
              variant="bust"
              className={styles.avatarBustSvg}
              title={`Avatar de ${activeProfile?.gamertag ?? 'Jogador'}`}
            />
          )}
        </div>

        <div className={styles.identityBlock}>
          <div className={styles.titleRow}>
            <h1 className={styles.gamertag}>
              {activeProfile ? activeProfile.gamertag : 'Universal Xbox Live'}
            </h1>
            {activeProfile ? (
              <>
                <span className={styles.xuidTag} title="Identificador Xbox 360 (XUID 64-bit)">
                  XUID {activeProfile.xuid}
                </span>
                <span
                  className={
                    isGoldActive
                      ? styles.goldRibbon
                      : activeProfile.subscriptionState === 'offline'
                        ? styles.offlineRibbon
                        : styles.silverRibbon
                  }
                >
                  {SUBSCRIPTION_LABELS[activeProfile.subscriptionState]}
                </span>
                {connected?.network.localApiRunning ? (
                  <span className={styles.badgeGreen}>
                    Servidor Local {connected.network.localApiBaseUrl ?? '127.0.0.1'}
                  </span>
                ) : null}
                {overview.netplayCapabilities.supportsUchLiveBridge ? (
                  <span
                    className={styles.badgeGreen}
                    title="Dashboard Metro 17559 e Xbox Guide comunicam diretamente com este servidor local"
                  >
                    In-Console Bridge Ativo
                  </span>
                ) : null}
              </>
            ) : null}
          </div>

          {activeProfile ? (
            <>
              <div className={styles.metaRow}>
                <span className={styles.presenceChip}>
                  <span className={`${styles.presenceDot} ${presenceDotClass}`} aria-hidden="true" />
                  <span>
                    {PRESENCE_LABELS[activeProfile.presenceState]}
                    {activeProfile.presenceActivityText
                      ? ` · ${activeProfile.presenceActivityText}`
                      : ''}
                  </span>
                </span>
                <span>Zona: {GAMER_ZONE_LABELS[activeProfile.gamerZone]}</span>
                <span className={styles.stars} aria-label={`Reputação ${activeProfile.reputationStars} de 5`}>
                  {'★'.repeat(activeProfile.reputationStars)}
                  {'☆'.repeat(Math.max(0, 5 - activeProfile.reputationStars))}
                </span>
                <span>{SYNC_STATUS_LABELS[activeProfile.nativeSyncStatus] ?? activeProfile.nativeSyncStatus}</span>
                <span>{activeProfile.saveCount} save(s) no HDD</span>
              </div>
              {activeProfile.motto ? <p className={styles.motto}>"{activeProfile.motto}"</p> : null}
              <p className={styles.muted}>
                Painel de Infraestrutura &amp; Servidor Local (Universal Xbox Live) — a experiência
                principal de uso acontece diretamente dentro da Dashboard Xbox 360 (Metro 17559) e
                do Xbox Guide usando o controle.
              </p>
            </>
          ) : (
            <p className={styles.muted}>
              Nenhum perfil Xbox 360 cadastrado ainda. Crie seu primeiro perfil ou sincronize direto
              do armazenamento do Xenia Canary.
            </p>
          )}
        </div>

        <div className={styles.gamerscoreBox}>
          {activeProfile ? (
            <>
              <div className={styles.gamerscoreReadout} aria-label={`Gamerscore ${activeProfile.gamerscore}G`}>
                <span className={styles.gamerscoreOrb} aria-hidden="true">
                  G
                </span>
                <span className={styles.gamerscoreValue}>{activeProfile.gamerscore}</span>
              </div>
              <div className={styles.gamerscoreBreakdown}>
                Nativo Xenia (GPD): <strong>{activeProfile.nativeGamerscore}G</strong>
                {activeProfile.hubManualGamerscore > 0
                  ? ` · Manual Hub: ${activeProfile.hubManualGamerscore}G`
                  : ''}
              </div>
            </>
          ) : null}

          <div className={styles.heroActions}>
            <button
              type="button"
              className={styles.btnXbox}
              data-focus-default="true"
              disabled={!canLaunchXbox360 || busy || sessionBusy}
              title={
                canLaunchXbox360
                  ? 'Iniciar Xbox 360 com o perfil selecionado no Slot 0'
                  : 'Configure o Xenia Canary e dash.xex para ligar a Dashboard Xbox 360'
              }
              onClick={() => void runAction(() => props.onLaunchXbox360())}
            >
              <Tv size={15} aria-hidden="true" />
              <span>Ligar Xbox 360</span>
            </button>
            <button
              type="button"
              className={styles.btnSlate}
              disabled={busy}
              onClick={() =>
                void runAction(async () => {
                  const rep = await props.onSyncFromXenia();
                  return `Sincronização Xenia concluída: ${rep.profilesSynced} perfil(is), ${rep.nativeAchievementsSynced} conquista(s) GPD lidas (${rep.nativeUnlocksDetected} novas).`;
                })
              }
            >
              <RefreshCw size={14} aria-hidden="true" />
              <span>Sincronizar Xenia / GPD</span>
            </button>
            {activeProfile ? (
              <button
                type="button"
                className={styles.btnSlate}
                disabled={busy}
                onClick={() => void handlePickGamerpic()}
              >
                <ImageIcon size={14} aria-hidden="true" />
                <span>Gamerpic</span>
              </button>
            ) : null}
          </div>
        </div>
      </section>

      {feedback ? (
        <div
          className={feedback.kind === 'ok' ? styles.bannerOk : styles.bannerErr}
          role={feedback.kind === 'err' ? 'alert' : 'status'}
        >
          {feedback.text}
        </div>
      ) : null}

      {/* Metro Horizontal Pivot Bar */}
      <nav className={styles.pivotBar} aria-label="Seções do Universal Xbox Live">
        {(
          [
            { id: 'profiles', label: `Perfis (${overview.profiles.length})`, Icon: UserCheck },
            { id: 'avatar', label: 'Avatar', Icon: Sparkles },
            { id: 'network', label: 'Rede & API', Icon: Globe },
            {
              id: 'marketplace',
              label: `Marketplace (${connected?.marketplaceItems.length ?? 0})`,
              Icon: ShoppingBag,
            },
            {
              id: 'achievements',
              label: `Conquistas & G (${overview.achievements.length})`,
              Icon: Award,
            },
            {
              id: 'social',
              label: `Amigos & Grupos (${overview.friends.length})`,
              Icon: Users,
            },
            {
              id: 'messages',
              label: `Mensagens (${overview.messages.filter((m) => !m.isRead && m.recipientProfileId === activeProfile?.id).length})`,
              Icon: Mail,
            },
            {
              id: 'sessions',
              label: `Sessões & LAN (${overview.sessions.filter((s) => s.status !== 'closed').length})`,
              Icon: Radio,
            },
            { id: 'services', label: 'Serviços & Xenia', Icon: Wrench },
          ] as const
        ).map(({ id, label, Icon }) => (
          <button
            key={id}
            type="button"
            className={`${styles.pivotBtn} ${tab === id ? styles.pivotBtnActive : ''}`}
            aria-current={tab === id ? 'page' : undefined}
            onClick={() => setTab(id)}
          >
            <Icon size={15} aria-hidden="true" />
            <span>{label}</span>
          </button>
        ))}
      </nav>

      {/* PIVOT 1: PROFILES, GAMERCARD, VIRTUAL GOLD & BACKUP */}
      {tab === 'avatar' ? (
        <XboxAvatarEditorPanel
          activeProfile={activeProfile}
          avatar={connected?.avatar ?? null}
          busy={busy}
          sessionBusy={sessionBusy}
          onSaveAvatar={async (req) => {
            if (!props.onSaveAvatar) return;
            await runAction(async () => {
              await props.onSaveAvatar!(req);
              return 'Avatar personalizado salvo no perfil Xbox 360.';
            });
          }}
          onLaunchNativeAvatarEditor={async () => {
            if (!props.onLaunchNativeAvatarEditor) return;
            await runAction(async () => {
              await props.onLaunchNativeAvatarEditor!();
              return 'AvatarEditor.xex nativo iniciado no Xenia Canary com seu perfil no Slot 0.';
            });
          }}
        />
      ) : null}

      {tab === 'network' ? (
        <XboxNetworkAndApiPanel
          activeProfile={activeProfile}
          network={connected?.network ?? null}
          authSessions={connected?.authSessions ?? []}
          privacy={connected?.privacy ?? null}
          lanOverview={lanOverview}
          networkConfig={networkConfig}
          networkDiagnostics={networkDiagnostics}
          fieldTestReport={fieldTestReport}
          busy={busy}
          onProbeNetwork={async () => {
            if (!props.onProbeNetwork) return;
            await runAction(async () => {
              await props.onProbeNetwork!();
              return 'Diagnóstico real das 4 camadas de rede concluído.';
            });
          }}
          onIssueAuthToken={async (profileId, deviceLabel) => {
            if (!props.onIssueAuthToken) {
              throw new Error('Emissão de token local indisponível.');
            }
            const issued = await props.onIssueAuthToken(profileId, deviceLabel);
            setFeedback({
              kind: 'ok',
              text: `Token Bearer local emitido (${issued.session.tokenPrefix}…) — armazenado somente como hash SHA-256.`,
            });
            return issued;
          }}
          onRevokeAuthToken={async (sessionId) => {
            if (!props.onRevokeAuthToken) return;
            await runAction(async () => {
              await props.onRevokeAuthToken!(sessionId);
              return 'Sessão de autenticação local revogada com sucesso.';
            });
          }}
          onSavePrivacy={async (req) => {
            if (!props.onSavePrivacy) return;
            await runAction(async () => {
              await props.onSavePrivacy!(req);
              return 'Preferências de privacidade e rede do perfil salvas.';
            });
          }}
          onRotateLanPairingCode={async () => {
            await runAction(async () => {
              const rotated = props.onRotateLanPairingCode
                ? await props.onRotateLanPairingCode()
                : directHubClient
                  ? await directHubClient.rotateXboxLanPairingCode()
                  : null;
              if (rotated) {
                setLanOverview((prev) => (prev ? { ...prev, identity: rotated } : prev));
              }
              await refreshLanState();
              return 'Novo PIN de pareamento de 6 dígitos gerado (mantido oculto até você clicar em Mostrar PIN).';
            });
          }}
          onPairLanPeer={async (req) => {
            await runAction(async () => {
              const paired = props.onPairLanPeer
                ? await props.onPairLanPeer(req)
                : directHubClient
                  ? await directHubClient.pairXboxLanPeer(req)
                  : null;
              await refreshLanState();
              return paired
                ? `Computador '${paired.displayName}' pareado com sucesso (autenticação HMAC mútua ativa).`
                : 'Pareamento solicitado.';
            });
          }}
          onRevokeLanPeer={async (peerInstallationId) => {
            await runAction(async () => {
              const revoked = props.onRevokeLanPeer
                ? await props.onRevokeLanPeer(peerInstallationId)
                : directHubClient
                  ? await directHubClient.revokeXboxLanPeer(peerInstallationId)
                  : null;
              await refreshLanState();
              return revoked
                ? `Acesso do computador '${revoked.displayName}' revogado com sucesso.`
                : 'Peer revogado.';
            });
          }}
          onReconcileLanPeers={async () => {
            await runAction(async () => {
              const count = props.onReconcileLanPeers
                ? await props.onReconcileLanPeers()
                : directHubClient
                  ? await directHubClient.reconcileXboxLanPeers()
                  : 0;
              await refreshLanState();
              return `Sincronização de peers concluída (${count} peer(s) reconciliado(s)).`;
            });
          }}
          onSaveNetworkConfig={async (cfg) => {
            await runAction(async () => {
              const saved = props.onSaveNetworkConfig
                ? await props.onSaveNetworkConfig(cfg)
                : directHubClient
                  ? await directHubClient.updateUniversalLiveNetworkConfig(cfg)
                  : cfg;
              setNetworkConfig(saved);
              return `Configuração de rede multiplayer salva (modo: ${saved.connectivityMode}).`;
            });
          }}
          onRunNetworkDiagnostics={async () => {
            await runAction(async () => {
              const report = props.onRunNetworkDiagnostics
                ? await props.onRunNetworkDiagnostics()
                : directHubClient
                  ? await directHubClient.runUniversalLiveNetworkDiagnostics()
                  : null;
              if (report) {
                setNetworkDiagnostics(report);
                setFieldTestReport(null);
              }
              return report
                ? `Diagnóstico de rede concluído (escopo: ${report.scope}, NAT: ${report.relayProbe.natClassification}).`
                : 'Diagnóstico indisponível.';
            });
          }}
          onRunNetworkFieldTest={async () => {
            await runAction(async () => {
              const report = props.onRunNetworkFieldTest
                ? await props.onRunNetworkFieldTest()
                : directHubClient
                  ? await directHubClient.runUniversalLiveNetworkFieldTest()
                  : null;
              if (report) {
                setFieldTestReport(report);
                setNetworkDiagnostics(report.diagnostics);
              }
              return report
                ? `Field Test concluído — veredito: ${report.overallVerdict} (escopo: ${report.scope}).`
                : 'Field Test indisponível.';
            });
          }}
        />
      ) : null}

      {tab === 'marketplace' ? (
        <XboxMarketplacePanel
          activeProfile={activeProfile}
          items={connected?.marketplaceItems ?? []}
          downloads={connected?.downloads ?? []}
          busy={busy}
          onAcquireItem={async (profileId, itemId) => {
            if (!props.onAcquireMarketplaceItem) return;
            await runAction(async () => {
              await props.onAcquireMarketplaceItem!(profileId, itemId);
              return 'Item adicionado à biblioteca do perfil.';
            });
          }}
          onStartDownload={async (profileId, itemId) => {
            if (!props.onStartMarketplaceDownload) return;
            await runAction(async () => {
              await props.onStartMarketplaceDownload!(profileId, itemId);
              return 'Download concluído e integridade SHA-256 verificada.';
            });
          }}
          onPauseDownload={async (downloadId) => {
            if (!props.onPauseMarketplaceDownload) return;
            await runAction(async () => {
              await props.onPauseMarketplaceDownload!(downloadId);
              return 'Download pausado.';
            });
          }}
          onResumeDownload={async (downloadId) => {
            if (!props.onResumeMarketplaceDownload) return;
            await runAction(async () => {
              await props.onResumeMarketplaceDownload!(downloadId);
              return 'Download retomado via HTTP Range e verificado.';
            });
          }}
          onCancelDownload={async (downloadId) => {
            if (!props.onCancelMarketplaceDownload) return;
            await runAction(async () => {
              await props.onCancelMarketplaceDownload!(downloadId);
              return 'Download cancelado e arquivo temporário removido.';
            });
          }}
          onInstallDownload={async (downloadId) => {
            if (!props.onInstallMarketplaceDownload) return;
            await runAction(async () => {
              await props.onInstallMarketplaceDownload!(downloadId);
              return 'Conteúdo verificado instalado com segurança.';
            });
          }}
          onRegisterItem={async (req) => {
            if (!props.onRegisterMarketplaceItem) return;
            await runAction(async () => {
              await props.onRegisterMarketplaceItem!(req);
              return 'Conteúdo legal/autorizado registrado no catálogo do Marketplace.';
            });
          }}
        />
      ) : null}

      {tab === 'profiles' ? (
        <>
          <section className={styles.tile}>
            <h2 className={styles.tileTitle}>Perfis Xbox 360 neste Computador</h2>
            <p className={styles.muted}>
              Selecionar um perfil como ativo grava automaticamente{' '}
              <code className={styles.mono}>logged_profile_slot_0_xuid</code> no{' '}
              <code className={styles.mono}>xenia-canary.config.toml</code> (sempre criando backup{' '}
              <code className={styles.mono}>.bak</code> antes) para que o Xbox Guide original carregue
              o jogador correto.
            </p>
            {overview.profiles.length === 0 ? (
              <p className={styles.muted}>
                Nenhum perfil encontrado ainda. Use o formulário abaixo para criar um perfil ou clique
                em "Sincronizar Xenia / GPD".
              </p>
            ) : (
              <div className={styles.gridThree}>
                {overview.profiles.map((prof) => {
                  const picUrl = resolveCoverAssetUrl(prof.gamerpicPath);
                  return (
                    <article
                      key={prof.id}
                      className={`${styles.profileCard} ${
                        prof.isActive ? styles.profileCardActive : ''
                      }`}
                    >
                      <div className={styles.profileCardHead}>
                        <div className={styles.miniPic}>
                          {picUrl ? (
                            <img src={picUrl} alt="" />
                          ) : (
                            <span>{prof.gamertag[0]?.toUpperCase() ?? 'X'}</span>
                          )}
                        </div>
                        <div style={{ minWidth: 0 }}>
                          <strong>{prof.gamertag}</strong>
                          <div className={`${styles.muted} ${styles.mono}`}>{prof.xuid}</div>
                          <div className={styles.muted}>
                            {prof.gamerscore}G · {prof.titlesPlayedCount} jogo(s) ·{' '}
                            {prof.achievementsUnlockedCount} conquista(s)
                          </div>
                        </div>
                      </div>

                      <div className={styles.rowActions}>
                        {prof.isActive ? (
                          <span className={styles.badgeGreen}>Ativo no Slot 0</span>
                        ) : null}
                        {prof.isPrimary ? <span className={styles.badgeAmber}>Principal</span> : null}
                        <span
                          className={
                            prof.subscriptionState === 'virtual_gold_active'
                              ? styles.badgeAmber
                              : styles.badgeSlate
                          }
                        >
                          {SUBSCRIPTION_LABELS[prof.subscriptionState]}
                        </span>
                      </div>

                      <div className={styles.rowActions}>
                        {!prof.isActive ? (
                          <button
                            type="button"
                            className={styles.btnXbox}
                            disabled={busy}
                            onClick={() =>
                              void runAction(async () => {
                                await props.onSetActiveProfile(prof.id);
                                return `Perfil '${prof.gamertag}' selecionado para o Xbox 360 (Slot 0).`;
                              })
                            }
                          >
                            <Check size={14} aria-hidden="true" />
                            <span>Ativar Perfil</span>
                          </button>
                        ) : null}
                        {!prof.isPrimary ? (
                          <button
                            type="button"
                            className={styles.btnSlate}
                            disabled={busy}
                            onClick={() =>
                              void runAction(async () => {
                                await props.onSetPrimaryProfile(prof.id);
                                return `'${prof.gamertag}' definido como perfil principal.`;
                              })
                            }
                          >
                            <Crown size={14} aria-hidden="true" />
                            <span>Principal</span>
                          </button>
                        ) : null}
                        <button
                          type="button"
                          className={styles.btnDanger}
                          disabled={busy}
                          onClick={() => setPendingDeleteProfileId(prof.id)}
                        >
                          <Trash2 size={14} aria-hidden="true" />
                          <span>Excluir</span>
                        </button>
                      </div>
                    </article>
                  );
                })}
              </div>
            )}
          </section>

          <div className={styles.gridTwo}>
            {/* Create New Profile */}
            <section className={styles.tile}>
              <h2 className={styles.tileTitle}>Criar Novo Perfil Xbox 360</h2>
              <form className={styles.formStack} onSubmit={(e) => void handleCreateProfileSubmit(e)}>
                <div className={styles.fieldRow}>
                  <label className={styles.label}>
                    Gamertag (1–15 caracteres ASCII)
                    <input
                      className={styles.input}
                      required
                      maxLength={15}
                      placeholder="Ex.: Spartan117"
                      value={newGamertag}
                      onChange={(e) => setNewGamertag(e.target.value)}
                    />
                  </label>
                  <label className={styles.label}>
                    Gamer Zone
                    <select
                      className={styles.select}
                      value={newZone}
                      onChange={(e) => setNewZone(e.target.value as XboxGamerZone)}
                    >
                      <option value="recreation">Recreação</option>
                      <option value="pro">Pro</option>
                      <option value="family">Família</option>
                      <option value="underground">Underground</option>
                    </select>
                  </label>
                </div>
                <div className={styles.fieldRow}>
                  <label className={styles.label}>
                    Lema (Motto)
                    <input
                      className={styles.input}
                      maxLength={32}
                      placeholder="Finish the Fight"
                      value={newMotto}
                      onChange={(e) => setNewMotto(e.target.value)}
                    />
                  </label>
                  <label className={styles.label}>
                    Assinatura Local Inicial
                    <select
                      className={styles.select}
                      value={newSub}
                      onChange={(e) => setNewSub(e.target.value as XboxSubscriptionState)}
                    >
                      <option value="virtual_gold_active">Gold Virtual Ativo (Local)</option>
                      <option value="local_account">Conta Local</option>
                      <option value="virtual_gold_inactive">Gold Virtual Inativo</option>
                      <option value="offline">Offline</option>
                    </select>
                  </label>
                </div>
                <label className={styles.label}>
                  Bio
                  <input
                    className={styles.input}
                    maxLength={140}
                    placeholder="Sobre o jogador..."
                    value={newBio}
                    onChange={(e) => setNewBio(e.target.value)}
                  />
                </label>
                <label className={styles.checkboxRow}>
                  <input
                    type="checkbox"
                    checked={provisionInXenia}
                    onChange={(e) => setProvisionInXenia(e.target.checked)}
                  />
                  <span>
                    Provisionar automaticamente no Xenia no próximo boot (
                    <code className={styles.mono}>--create_profile_gamertag</code>)
                  </span>
                </label>
                <div>
                  <button type="submit" className={styles.btnXbox} disabled={busy}>
                    <Plus size={15} aria-hidden="true" />
                    <span>Criar Perfil Xbox 360</span>
                  </button>
                </div>
              </form>
            </section>

            {/* Virtual Gold + Presence + Identity Edit */}
            <section className={styles.tile}>
              <h2 className={`${styles.tileTitle} ${styles.tileTitleGold}`}>
                Assinatura Gold Virtual & Presença Local
              </h2>
              {activeProfile ? (
                <>
                  <div className={styles.bannerNotice}>
                    <strong>Aviso transparente:</strong> A assinatura{' '}
                    <strong>Gold Virtual</strong> pertence exclusivamente ao ecossistema local
                    independente <strong>Universal Xbox Live</strong>. Ela não equivale nem acessa
                    servidores oficiais da Microsoft, mas habilita grupos locais, mensagens e sessões
                    sociais dentro do Hub.
                  </div>
                  <div className={styles.rowActions}>
                    {(
                      [
                        'virtual_gold_active',
                        'virtual_gold_inactive',
                        'local_account',
                        'offline',
                      ] as XboxSubscriptionState[]
                    ).map((st) => (
                      <button
                        key={st}
                        type="button"
                        className={
                          activeProfile.subscriptionState === st
                            ? st === 'virtual_gold_active'
                              ? styles.btnGold
                              : styles.btnXbox
                            : styles.btnSlate
                        }
                        disabled={busy}
                        onClick={() =>
                          void runAction(async () => {
                            await props.onSetSubscriptionState(activeProfile.id, st);
                            return `Assinatura local alterada para: ${SUBSCRIPTION_LABELS[st]}.`;
                          })
                        }
                      >
                        <span>{SUBSCRIPTION_LABELS[st]}</span>
                      </button>
                    ))}
                  </div>

                  <div className={styles.rowActions}>
                    <span className={styles.muted}>Presença manual (quando Xenia fechado):</span>
                    {(['online', 'away', 'offline'] as XboxPresenceState[]).map((pres) => (
                      <button
                        key={pres}
                        type="button"
                        className={
                          activeProfile.presenceState === pres ? styles.btnXbox : styles.btnSlate
                        }
                        disabled={busy || overview.liveSessionActive}
                        onClick={() =>
                          void runAction(async () => {
                            await props.onSetPresenceState(
                              activeProfile.id,
                              pres,
                              pres === 'away' ? 'Ausente no Hub' : ''
                            );
                            return `Presença atualizada para ${PRESENCE_LABELS[pres]}.`;
                          })
                        }
                      >
                        {PRESENCE_LABELS[pres]}
                      </button>
                    ))}
                  </div>

                  <form
                    className={styles.formStack}
                    onSubmit={(e) => void handleUpdateIdentitySubmit(e)}
                  >
                    <div className={styles.fieldRow}>
                      <label className={styles.label}>
                        Gamertag
                        <input
                          className={styles.input}
                          maxLength={15}
                          value={editGamertag}
                          onChange={(e) => setEditGamertag(e.target.value)}
                        />
                      </label>
                      <label className={styles.label}>
                        Gamer Zone
                        <select
                          className={styles.select}
                          value={editZone}
                          onChange={(e) => setEditZone(e.target.value as XboxGamerZone)}
                        >
                          <option value="recreation">Recreação</option>
                          <option value="pro">Pro</option>
                          <option value="family">Família</option>
                          <option value="underground">Underground</option>
                        </select>
                      </label>
                    </div>
                    <label className={styles.label}>
                      Lema (Motto)
                      <input
                        className={styles.input}
                        value={editMotto}
                        onChange={(e) => setEditMotto(e.target.value)}
                      />
                    </label>
                    <label className={styles.label}>
                      Bio & Identidade do Avatar
                      <input
                        className={styles.input}
                        value={editBio}
                        onChange={(e) => setEditBio(e.target.value)}
                      />
                    </label>
                    <div className={styles.muted}>
                      Avatares 3D:{' '}
                      {overview.netplayCapabilities.avatarAssetPackDetected ? (
                        <span className={styles.badgeGreen}>
                          AvatarAssetPack.toc detectado (edite o avatar 3D direto na Dashboard)
                        </span>
                      ) : (
                        <span className={styles.badgeSlate}>
                          Pacote 3D não detectado · usando Gamerpic & Cartão NXE/Metro
                        </span>
                      )}
                    </div>
                    <div>
                      <button type="submit" className={styles.btnSlate} disabled={busy}>
                        Salvar Identidade
                      </button>
                    </div>
                  </form>
                </>
              ) : (
                <p className={styles.muted}>Crie ou sincronize um perfil para editar identidade e Gold Virtual.</p>
              )}
            </section>
          </div>

          {/* Backup, Export & Import */}
          {activeProfile ? (
            <section className={styles.tile}>
              <h2 className={styles.tileTitle}>Backup, Exportação e Importação Segura</h2>
              <div className={styles.rowActions}>
                <button
                  type="button"
                  className={styles.btnSlate}
                  disabled={busy}
                  onClick={() =>
                    void runAction(async () => {
                      const rep = await props.onBackupProfile(activeProfile.id);
                      return `Backup criado em '${rep.backupDir}' (${rep.nativeFilesCopied} arquivo(s) nativos copiados + JSON portátil).`;
                    })
                  }
                >
                  <Archive size={14} aria-hidden="true" />
                  <span>Criar Backup do Perfil</span>
                </button>
                <button
                  type="button"
                  className={styles.btnSlate}
                  disabled={busy}
                  onClick={() =>
                    void runAction(async () => {
                      const json = await props.onExportProfileJson(activeProfile.id);
                      setExportedJson(json);
                      return 'JSON portátil do perfil gerado (sem chaves ou arquivos proprietários Microsoft).';
                    })
                  }
                >
                  <Download size={14} aria-hidden="true" />
                  <span>Exportar JSON</span>
                </button>
              </div>
              {exportedJson ? (
                <label className={styles.label}>
                  Exportação JSON do Perfil ({activeProfile.gamertag})
                  <textarea className={`${styles.textarea} ${styles.mono}`} readOnly value={exportedJson} />
                </label>
              ) : null}
              <label className={styles.label}>
                Importar Perfil Universal Xbox Live (cole o JSON exportado)
                <textarea
                  className={`${styles.textarea} ${styles.mono}`}
                  placeholder='{"schemaVersion": 1, "gamertag": "...", ...}'
                  value={importJsonInput}
                  onChange={(e) => setImportJsonInput(e.target.value)}
                />
              </label>
              <div>
                <button
                  type="button"
                  className={styles.btnXbox}
                  disabled={busy || importJsonInput.trim().length === 0}
                  onClick={() =>
                    void runAction(async () => {
                      await props.onImportProfileJson(importJsonInput);
                      setImportJsonInput('');
                      return 'Perfil importado com proteção contra colisão de XUID e Gamertag.';
                    })
                  }
                >
                  <Upload size={14} aria-hidden="true" />
                  <span>Importar JSON</span>
                </button>
              </div>
            </section>
          ) : null}
        </>
      ) : null}

      {/* PIVOT 2: ACHIEVEMENTS & GAMERSCORE */}
      {tab === 'achievements' ? (
        <>
          <section className={styles.tile}>
            <h2 className={styles.tileTitle}>Histórico de Jogos & Progresso por Título</h2>
            {overview.titles.length === 0 ? (
              <p className={styles.muted}>
                Nenhum título encontrado nos arquivos .gpd deste perfil. Inicie um jogo no Xbox 360 e
                clique em "Sincronizar Xenia / GPD".
              </p>
            ) : (
              <>
                <div className={styles.rowActions}>
                  <button
                    type="button"
                    className={selectedTitleFilter === 'all' ? styles.btnXbox : styles.btnSlate}
                    onClick={() => setSelectedTitleFilter('all')}
                  >
                    Todos os Jogos ({overview.achievements.length})
                  </button>
                  {overview.titles.map((t) => (
                    <button
                      key={t.id}
                      type="button"
                      className={
                        selectedTitleFilter === t.titleIdHex ? styles.btnXbox : styles.btnSlate
                      }
                      onClick={() => setSelectedTitleFilter(t.titleIdHex)}
                    >
                      {t.titleName} ({t.gamerscoreEarned}/{t.gamerscorePossible}G)
                    </button>
                  ))}
                </div>
                <div className={styles.gridThree}>
                  {overview.titles.map((t) => {
                    const pct =
                      t.achievementsTotal > 0
                        ? Math.min(100, Math.round((t.achievementsUnlocked * 100) / t.achievementsTotal))
                        : 0;
                    const iconUrl = resolveCoverAssetUrl(t.iconPath);
                    return (
                      <article key={t.id} className={styles.profileCard}>
                        <div className={styles.profileCardHead}>
                          <div className={styles.miniPic}>
                            {iconUrl ? (
                              <img src={iconUrl} alt="" />
                            ) : (
                              <Gamepad2 size={18} aria-hidden="true" />
                            )}
                          </div>
                          <div>
                            <strong>{t.titleName}</strong>
                            <div className={`${styles.muted} ${styles.mono}`}>
                              Title ID {t.titleIdHex}
                            </div>
                          </div>
                        </div>
                        <div className={styles.muted}>
                          {t.achievementsUnlocked}/{t.achievementsTotal} conquistas ·{' '}
                          <strong>
                            {t.gamerscoreEarned}/{t.gamerscorePossible}G
                          </strong>{' '}
                          ({pct}%)
                        </div>
                        <div className={styles.progressTrack}>
                          <div className={styles.progressFill} style={{ width: `${pct}%` }} />
                        </div>
                        {activeProfile && props.onToggleFavoriteTitle ? (
                          <div className={styles.rowActions}>
                            <button
                              type="button"
                              className={
                                favoriteTitleIds.has(t.titleIdHex.toUpperCase())
                                  ? styles.btnGold
                                  : styles.btnSlate
                              }
                              disabled={busy}
                              onClick={() =>
                                void runAction(async () => {
                                  const isFav = await props.onToggleFavoriteTitle!(
                                    activeProfile.id,
                                    t.titleIdHex,
                                    t.gameId,
                                    t.titleName
                                  );
                                  return isFav
                                    ? `'${t.titleName}' marcado como favorito deste perfil.`
                                    : `'${t.titleName}' removido dos favoritos deste perfil.`;
                                })
                              }
                            >
                              <Star size={13} aria-hidden="true" />
                              <span>
                                {favoriteTitleIds.has(t.titleIdHex.toUpperCase())
                                  ? 'Favorito'
                                  : 'Favoritar'}
                              </span>
                            </button>
                          </div>
                        ) : null}
                      </article>
                    );
                  })}
                </div>
              </>
            )}
          </section>

          <section className={styles.tile}>
            <h2 className={styles.tileTitle}>Conquistas Detectadas ({filteredAchievements.length})</h2>
            {filteredAchievements.length === 0 ? (
              <p className={styles.muted}>
                Nenhuma conquista listada neste filtro ainda. Conquistas reais aparecem
                automaticamente quando lidas dos arquivos <code className={styles.mono}>.gpd</code>{' '}
                do Xenia Canary.
              </p>
            ) : (
              <div className={styles.listStack}>
                {filteredAchievements.map((ach) => {
                  const iconUrl = resolveCoverAssetUrl(ach.iconPath);
                  const hiddenLocked = ach.isSecret && !ach.isUnlocked;
                  return (
                    <article
                      key={ach.id}
                      className={`${styles.achRow} ${
                        ach.isUnlocked ? styles.achUnlocked : styles.achLocked
                      }`}
                    >
                      <div className={styles.achIcon}>
                        {iconUrl ? (
                          <img src={iconUrl} alt="" />
                        ) : (
                          <Award size={20} aria-hidden="true" />
                        )}
                      </div>
                      <div>
                        <div className={styles.rowActions}>
                          <strong>{hiddenLocked ? 'Conquista Secreta' : ach.name}</strong>
                          <span
                            className={
                              ach.origin === 'emulator' ? styles.originNative : styles.originManual
                            }
                          >
                            {ach.origin === 'emulator'
                              ? 'Nativo Xenia (GPD)'
                              : 'Registro Manual do Hub'}
                          </span>
                          {ach.rarityLabel ? (
                            <span className={styles.badgeSlate}>{ach.rarityLabel}</span>
                          ) : null}
                        </div>
                        <p className={styles.muted}>
                          {ach.titleName} ·{' '}
                          {hiddenLocked
                            ? 'Continue jogando para revelar esta conquista secreta.'
                            : ach.isUnlocked
                              ? ach.description || ach.lockedDescription
                              : ach.lockedDescription || ach.description}
                        </p>
                        {ach.isUnlocked && ach.unlockedAt ? (
                          <p className={styles.muted}>Desbloqueada em: {ach.unlockedAt}</p>
                        ) : null}
                      </div>
                      <div style={{ textAlign: 'right' }}>
                        <strong>{ach.gamerscore}G</strong>
                        <div className={styles.muted}>
                          {ach.isUnlocked ? 'Desbloqueada' : 'Bloqueada'}
                        </div>
                      </div>
                    </article>
                  );
                })}
              </div>
            )}
          </section>

          {props.onCompareAchievements ? (
            <XboxAchievementComparisonPanel
              activeProfile={activeProfile}
              otherProfiles={otherLocalProfiles}
              busy={busy}
              onCompare={props.onCompareAchievements}
            />
          ) : null}

          {activeProfile ? (
            <section className={styles.tile}>
              <h2 className={styles.tileTitle}>Registro Manual Opcional do Hub</h2>
              <p className={styles.muted}>
                Para jogos cujo emulador ainda não grava .gpd compatível, você pode registrar
                opcionalmente uma conquista no Hub. Ela será sempre marcada de forma imutável como{' '}
                <strong>Registro Manual do Hub</strong> — nunca como conquista nativa do jogo.
              </p>
              <form className={styles.formStack} onSubmit={(e) => void handleRecordManualSubmit(e)}>
                <div className={styles.fieldRow}>
                  <label className={styles.label}>
                    Title ID (8 hex, ex.: 584111F7)
                    <input
                      className={`${styles.input} ${styles.mono}`}
                      required
                      maxLength={8}
                      value={manualTitleId}
                      onChange={(e) => setManualTitleId(e.target.value)}
                    />
                  </label>
                  <label className={styles.label}>
                    Nome do Jogo
                    <input
                      className={styles.input}
                      required
                      placeholder="Ex.: Halo 3"
                      value={manualTitleName}
                      onChange={(e) => setManualTitleName(e.target.value)}
                    />
                  </label>
                </div>
                <div className={styles.fieldRow}>
                  <label className={styles.label}>
                    Nome da Conquista
                    <input
                      className={styles.input}
                      required
                      placeholder="Ex.: Campanha Lendária"
                      value={manualAchName}
                      onChange={(e) => setManualAchName(e.target.value)}
                    />
                  </label>
                  <label className={styles.label}>
                    Gamerscore (0–1000G)
                    <input
                      className={styles.input}
                      type="number"
                      min={0}
                      max={1000}
                      required
                      value={manualAchGs}
                      onChange={(e) => setManualAchGs(e.target.value)}
                    />
                  </label>
                </div>
                <label className={styles.label}>
                  Descrição
                  <input
                    className={styles.input}
                    placeholder="Detalhes do objetivo concluído..."
                    value={manualAchDesc}
                    onChange={(e) => setManualAchDesc(e.target.value)}
                  />
                </label>
                <div>
                  <button type="submit" className={styles.btnSlate} disabled={busy}>
                    <Plus size={14} aria-hidden="true" />
                    <span>Registrar Conquista Manual do Hub</span>
                  </button>
                </div>
              </form>
            </section>
          ) : null}
        </>
      ) : null}

      {/* PIVOT 3: FRIENDS & LOCAL GROUPS */}
      {tab === 'social' ? (
        <div className={styles.gridTwo}>
          <section className={styles.tile}>
            <h2 className={styles.tileTitle}>Lista de Amigos ({overview.friends.length})</h2>
            {overview.friends.length === 0 ? (
              <p className={styles.muted}>
                Nenhum amigo adicionado neste perfil ainda. Adicione outros perfis locais deste PC ou
                jogadores da sua rede local.
              </p>
            ) : (
              <div className={styles.listStack}>
                {overview.friends.map((fr) => (
                  <article key={fr.id} className={styles.profileCard}>
                    <div className={styles.profileCardHead}>
                      <div className={styles.miniPic}>
                        <span>{fr.friendGamertag[0]?.toUpperCase() ?? 'F'}</span>
                      </div>
                      <div style={{ flex: 1 }}>
                        <div className={styles.rowActions}>
                          <strong>{fr.friendGamertag}</strong>
                          <span className={styles.badgeSlate}>{fr.gamerscore}G</span>
                          <span className={styles.badgeGreen}>
                            {PRESENCE_LABELS[fr.presenceState]}
                          </span>
                        </div>
                        <div className={`${styles.muted} ${styles.mono}`}>{fr.friendXuid}</div>
                        {fr.currentActivity ? (
                          <div className={styles.muted}>{fr.currentActivity}</div>
                        ) : null}
                        {fr.recentGames.length > 0 ? (
                          <div className={styles.muted}>
                            Jogos recentes: {fr.recentGames.join(', ')}
                          </div>
                        ) : null}
                      </div>
                      {activeProfile ? (
                        <button
                          type="button"
                          className={styles.btnDanger}
                          disabled={busy}
                          onClick={() =>
                            void runAction(async () => {
                              await props.onRemoveFriend(activeProfile.id, fr.id);
                              return `Amigo '${fr.friendGamertag}' removido.`;
                            })
                          }
                        >
                          <Trash2 size={14} aria-hidden="true" />
                        </button>
                      ) : null}
                    </div>
                  </article>
                ))}
              </div>
            )}

            {activeProfile ? (
              <form className={styles.formStack} onSubmit={(e) => void handleAddFriendSubmit(e)}>
                <h3 className={styles.tileTitle}>Adicionar Amigo</h3>
                {otherLocalProfiles.length > 0 ? (
                  <div className={styles.rowActions}>
                    <span className={styles.muted}>Perfis locais disponíveis:</span>
                    {otherLocalProfiles.map((op) => (
                      <button
                        key={op.id}
                        type="button"
                        className={styles.btnSlate}
                        onClick={() => {
                          setFriendGamertag(op.gamertag);
                          setFriendXuid(op.xuid);
                        }}
                      >
                        + {op.gamertag}
                      </button>
                    ))}
                  </div>
                ) : null}
                <div className={styles.fieldRow}>
                  <label className={styles.label}>
                    Gamertag do Amigo
                    <input
                      className={styles.input}
                      required
                      maxLength={15}
                      placeholder="Ex.: Arbiter360"
                      value={friendGamertag}
                      onChange={(e) => setFriendGamertag(e.target.value)}
                    />
                  </label>
                  <label className={styles.label}>
                    XUID (opcional — gerado automaticamente se vazio)
                    <input
                      className={`${styles.input} ${styles.mono}`}
                      maxLength={16}
                      placeholder="E0300000..."
                      value={friendXuid}
                      onChange={(e) => setFriendXuid(e.target.value)}
                    />
                  </label>
                </div>
                <label className={styles.label}>
                  Observações
                  <input
                    className={styles.input}
                    placeholder="Parceiro de co-op local..."
                    value={friendNotes}
                    onChange={(e) => setFriendNotes(e.target.value)}
                  />
                </label>
                <div>
                  <button type="submit" className={styles.btnXbox} disabled={busy}>
                    <Plus size={14} aria-hidden="true" />
                    <span>Adicionar Amigo</span>
                  </button>
                </div>
              </form>
            ) : null}
          </section>

          <section className={styles.tile}>
            <h2 className={`${styles.tileTitle} ${styles.tileTitleGold}`}>
              Grupos Locais de Jogadores ({overview.groups.length})
            </h2>
            {!isGoldActive && activeProfile ? (
              <div className={styles.bannerNotice}>
                Grupos locais exigem <strong>Gold Virtual Ativo</strong>.{' '}
                <button
                  type="button"
                  className={styles.btnGold}
                  style={{ marginLeft: 8 }}
                  onClick={() =>
                    void runAction(() =>
                      props.onSetSubscriptionState(activeProfile.id, 'virtual_gold_active')
                    )
                  }
                >
                  Ativar Gold Virtual Agora
                </button>
              </div>
            ) : null}

            <div className={styles.listStack}>
              {overview.groups.map((grp) => (
                <article key={grp.id} className={styles.profileCard}>
                  <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                    <div>
                      <strong>{grp.name}</strong>
                      {grp.description ? <p className={styles.muted}>{grp.description}</p> : null}
                    </div>
                    {activeProfile ? (
                      <button
                        type="button"
                        className={styles.btnDanger}
                        disabled={busy}
                        onClick={() =>
                          void runAction(() => props.onDeleteGroup(activeProfile.id, grp.id))
                        }
                      >
                        <Trash2 size={14} aria-hidden="true" />
                      </button>
                    ) : null}
                  </div>
                  {overview.friends.length > 0 && activeProfile ? (
                    <div className={styles.rowActions}>
                      {overview.friends.map((fr) => {
                        const isMem = grp.memberFriendIds.includes(fr.id);
                        return (
                          <label key={fr.id} className={styles.checkboxRow}>
                            <input
                              type="checkbox"
                              checked={isMem}
                              onChange={(e) =>
                                void runAction(() =>
                                  props.onSetGroupMembership(
                                    activeProfile.id,
                                    grp.id,
                                    fr.id,
                                    e.target.checked
                                  )
                                )
                              }
                            />
                            <span>{fr.friendGamertag}</span>
                          </label>
                        );
                      })}
                    </div>
                  ) : null}
                </article>
              ))}
            </div>

            {activeProfile ? (
              <form className={styles.formStack} onSubmit={(e) => void handleCreateGroupSubmit(e)}>
                <label className={styles.label}>
                  Nome do Grupo
                  <input
                    className={styles.input}
                    required
                    placeholder="Ex.: Esquadrão Co-op"
                    value={groupName}
                    onChange={(e) => setGroupName(e.target.value)}
                  />
                </label>
                <label className={styles.label}>
                  Descrição
                  <input
                    className={styles.input}
                    placeholder="Noites de Xbox 360"
                    value={groupDesc}
                    onChange={(e) => setGroupDesc(e.target.value)}
                  />
                </label>
                <div>
                  <button type="submit" className={styles.btnGold} disabled={busy || !isGoldActive}>
                    <Plus size={14} aria-hidden="true" />
                    <span>Criar Grupo Local</span>
                  </button>
                </div>
              </form>
            ) : null}
          </section>
        </div>
      ) : null}

      {tab === 'social' && props.onSendFriendRequest && props.onRespondFriendRequest ? (
        <XboxFriendRequestsPanel
          activeProfile={activeProfile}
          otherProfiles={otherLocalProfiles}
          requests={connected?.friendRequests ?? []}
          busy={busy}
          onSendRequest={async (senderId, recipientId, message) => {
            await runAction(async () => {
              await props.onSendFriendRequest!(senderId, recipientId, message);
              return 'Pedido de amizade enviado.';
            });
          }}
          onRespondRequest={async (requestId, actorId, action) => {
            await runAction(async () => {
              await props.onRespondFriendRequest!(requestId, actorId, action);
              return action === 'accept'
                ? 'Pedido aceito — amizade mútua criada nos dois perfis!'
                : 'Pedido atualizado.';
            });
          }}
        />
      ) : null}

      {/* PIVOT 4: LOCAL MESSAGES */}
      {tab === 'messages' ? (
        <div className={styles.gridTwo}>
          <section className={styles.tile}>
            <h2 className={styles.tileTitle}>Caixa de Mensagens Locais ({overview.messages.length})</h2>
            {overview.messages.length === 0 ? (
              <p className={styles.muted}>Nenhuma mensagem local recebida ou enviada neste perfil.</p>
            ) : (
              <div className={styles.listStack}>
                {overview.messages.map((msg) => (
                  <article key={msg.id} className={styles.profileCard}>
                    <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                      <div className={styles.rowActions}>
                        <strong>{msg.subject || 'Sem assunto'}</strong>
                        <span className={styles.badgeSlate}>{msg.messageType}</span>
                        {!msg.isRead && msg.recipientProfileId === activeProfile?.id ? (
                          <span className={styles.badgeGreen}>Nova</span>
                        ) : null}
                      </div>
                      <div className={styles.rowActions}>
                        {!msg.isRead && activeProfile && msg.recipientProfileId === activeProfile.id ? (
                          <button
                            type="button"
                            className={styles.btnSlate}
                            disabled={busy}
                            onClick={() =>
                              void runAction(() => props.onMarkMessageRead(activeProfile.id, msg.id))
                            }
                          >
                            Marcar lida
                          </button>
                        ) : null}
                        {activeProfile ? (
                          <button
                            type="button"
                            className={styles.btnDanger}
                            disabled={busy}
                            onClick={() =>
                              void runAction(() => props.onDeleteMessage(activeProfile.id, msg.id))
                            }
                          >
                            <Trash2 size={14} aria-hidden="true" />
                          </button>
                        ) : null}
                      </div>
                    </div>
                    <div className={styles.muted}>
                      De: <strong>{msg.senderGamertag}</strong> → Para:{' '}
                      <strong>{msg.recipientGamertag}</strong> · {msg.sentAt}
                    </div>
                    <p style={{ margin: 0, fontSize: 13 }}>{msg.body}</p>
                  </article>
                ))}
              </div>
            )}
          </section>

          <section className={styles.tile}>
            <h2 className={`${styles.tileTitle} ${styles.tileTitleGold}`}>
              Enviar Mensagem ou Convite Local
            </h2>
            {!isGoldActive && activeProfile ? (
              <div className={styles.bannerNotice}>
                Ative o <strong>Gold Virtual</strong> para enviar mensagens e convites locais entre
                perfis.
              </div>
            ) : null}
            {activeProfile ? (
              <form className={styles.formStack} onSubmit={(e) => void handleSendMessageSubmit(e)}>
                <div className={styles.fieldRow}>
                  <label className={styles.label}>
                    Destinatário (perfil local)
                    <select
                      className={styles.select}
                      value={msgRecipientId || otherLocalProfiles[0]?.id || activeProfile.id}
                      onChange={(e) => setMsgRecipientId(e.target.value)}
                    >
                      {overview.profiles.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.gamertag} ({p.xuid})
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className={styles.label}>
                    Tipo
                    <select
                      className={styles.select}
                      value={msgType}
                      onChange={(e) => setMsgType(e.target.value as XboxMessageType)}
                    >
                      <option value="text">Mensagem de Texto</option>
                      <option value="game_invite">Convite de Jogo</option>
                      <option value="party_invite">Convite de Grupo</option>
                    </select>
                  </label>
                </div>
                <label className={styles.label}>
                  Assunto
                  <input
                    className={styles.input}
                    placeholder="Ex.: Partida de Minecraft 360"
                    value={msgSubject}
                    onChange={(e) => setMsgSubject(e.target.value)}
                  />
                </label>
                <label className={styles.label}>
                  Mensagem
                  <textarea
                    className={styles.textarea}
                    required
                    placeholder="Escreva sua mensagem local..."
                    value={msgBody}
                    onChange={(e) => setMsgBody(e.target.value)}
                  />
                </label>
                <div>
                  <button type="submit" className={styles.btnGold} disabled={busy || !isGoldActive}>
                    <Send size={14} aria-hidden="true" />
                    <span>Enviar Mensagem Local</span>
                  </button>
                </div>
              </form>
            ) : null}
          </section>
        </div>
      ) : null}

      {/* PIVOT 5: SESSIONS & LOCAL LAN / NETPLAY */}
      {tab === 'sessions' ? (
        <div className={styles.gridTwo}>
          <section className={styles.tile}>
            <h2 className={styles.tileTitle}>Sessões Locais & Multiplayer</h2>
            <div className={styles.bannerNotice}>
              <strong>Detecção real do Xenia ({overview.netplayCapabilities.buildVariant}):</strong>{' '}
              {overview.netplayCapabilities.supportsNetplayApi
                ? `Fork Netplay detectado (api_address: ${overview.netplayCapabilities.apiAddress ?? 'configurável'}).`
                : 'Build atual sem `api_address` (fork Netplay ausente). Sessões de Grupo Local funcionam normalmente; System Link / XOnline Netplay em rede requer um build Xenia Canary Netplay compatível.'}
            </div>
            {overview.sessions.length === 0 ? (
              <p className={styles.muted}>Nenhuma sessão criada ainda.</p>
            ) : (
              <div className={styles.listStack}>
                {overview.sessions.map((s) => (
                  <article key={s.id} className={styles.profileCard}>
                    <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                      <div>
                        <strong>{s.gameTitle}</strong> ·{' '}
                        <span className={styles.mono}>{s.joinCode}</span>
                        <div className={styles.muted}>
                          Host: {s.hostGamertag} · Modo: {s.sessionMode} · Jogadores:{' '}
                          {s.participants.length}/{s.maxPlayers} ({s.participants.join(', ')})
                        </div>
                      </div>
                      <span
                        className={
                          s.status === 'open'
                            ? styles.badgeGreen
                            : s.status === 'in_game'
                              ? styles.badgeAmber
                              : styles.badgeSlate
                        }
                      >
                        {s.status}
                      </span>
                    </div>
                    {activeProfile && s.status !== 'closed' ? (
                      <div className={styles.rowActions}>
                        {!s.participants.includes(activeProfile.gamertag) ? (
                          <button
                            type="button"
                            className={styles.btnXbox}
                            disabled={busy || !isGoldActive}
                            onClick={() =>
                              void runAction(() => props.onJoinSession(s.id, activeProfile.id))
                            }
                          >
                            Entrar na Sessão
                          </button>
                        ) : null}
                        <button
                          type="button"
                          className={styles.btnSlate}
                          disabled={busy}
                          onClick={() =>
                            void runAction(() => props.onUpdateSessionStatus(s.id, 'in_game'))
                          }
                        >
                          Em Jogo
                        </button>
                        <button
                          type="button"
                          className={styles.btnDanger}
                          disabled={busy}
                          onClick={() =>
                            void runAction(() => props.onUpdateSessionStatus(s.id, 'closed'))
                          }
                        >
                          Encerrar
                        </button>
                      </div>
                    ) : null}
                  </article>
                ))}
              </div>
            )}
          </section>

          <section className={styles.tile}>
            <h2 className={`${styles.tileTitle} ${styles.tileTitleGold}`}>
              Criar Sessão Local / Party
            </h2>
            {activeProfile ? (
              <form className={styles.formStack} onSubmit={(e) => void handleCreateSessionSubmit(e)}>
                <label className={styles.label}>
                  Jogo
                  <input
                    className={styles.input}
                    required
                    placeholder="Ex.: Minecraft: Xbox 360 Edition"
                    value={sessGameTitle}
                    onChange={(e) => setSessGameTitle(e.target.value)}
                  />
                </label>
                <div className={styles.fieldRow}>
                  <label className={styles.label}>
                    Modo de Sessão
                    <select
                      className={styles.select}
                      value={sessMode}
                      onChange={(e) => setSessMode(e.target.value as XboxSessionMode)}
                    >
                      <option value="local_party">Grupo Local (Hub Party)</option>
                      <option
                        value="system_link_lan"
                        disabled={!overview.netplayCapabilities.supportsSystemLinkLan}
                      >
                        System Link LAN{' '}
                        {!overview.netplayCapabilities.supportsSystemLinkLan
                          ? '(requer fork Netplay)'
                          : ''}
                      </option>
                      <option
                        value="netplay_api"
                        disabled={!overview.netplayCapabilities.supportsNetplayApi}
                      >
                        Xenia Netplay API{' '}
                        {!overview.netplayCapabilities.supportsNetplayApi
                          ? '(requer fork Netplay)'
                          : ''}
                      </option>
                    </select>
                  </label>
                  <label className={styles.label}>
                    Máximo de Jogadores (2–16)
                    <input
                      className={styles.input}
                      type="number"
                      min={2}
                      max={16}
                      value={sessMaxPlayers}
                      onChange={(e) => setSessMaxPlayers(e.target.value)}
                    />
                  </label>
                </div>
                <div className={styles.fieldRow}>
                  <label className={styles.label}>
                    Title ID (opcional)
                    <input
                      className={`${styles.input} ${styles.mono}`}
                      maxLength={8}
                      placeholder="584111F7"
                      value={sessTitleId}
                      onChange={(e) => setSessTitleId(e.target.value)}
                    />
                  </label>
                  <label className={styles.label}>
                    Observações
                    <input
                      className={styles.input}
                      placeholder="Mapa / regras..."
                      value={sessNotes}
                      onChange={(e) => setSessNotes(e.target.value)}
                    />
                  </label>
                </div>
                <div>
                  <button type="submit" className={styles.btnGold} disabled={busy || !isGoldActive}>
                    <Radio size={14} aria-hidden="true" />
                    <span>Abrir Sessão</span>
                  </button>
                </div>
              </form>
            ) : null}
          </section>
        </div>
      ) : null}

      {/* PIVOT 6: XENIA INTEGRATION DIAGNOSTICS & HONEST CAPABILITY MATRIX */}
      {tab === 'services' ? (
        <>
          <section className={styles.tile}>
            <h2 className={styles.tileTitle}>Integração Xenia Canary, Guide LLE & Avatares</h2>
            <div className={styles.gridThree}>
              <article className={styles.profileCard}>
                <strong>Build Detectada</strong>
                <div className={styles.muted}>{overview.netplayCapabilities.buildVariant}</div>
                <span
                  className={
                    overview.netplayCapabilities.supportsNativeGuideLle
                      ? styles.badgeGreen
                      : styles.badgeAmber
                  }
                >
                  {overview.netplayCapabilities.supportsNativeGuideLle
                    ? 'Xbox Guide LLE (hud.xex) Suportado'
                    : 'Sem Guide LLE nativo'}
                </span>
              </article>
              <article className={styles.profileCard}>
                <strong>Perfil no Slot 0 (.toml)</strong>
                <div className={`${styles.muted} ${styles.mono}`}>
                  {overview.netplayCapabilities.configuredSlot0Xuid ?? 'Não definido'}
                </div>
                <div className={styles.muted}>
                  {overview.netplayCapabilities.configPath ?? 'xenia-canary.config.toml ausente'}
                </div>
              </article>
              <article className={styles.profileCard}>
                <strong>Avatares 3D & Netplay</strong>
                <div className={styles.rowActions}>
                  <span
                    className={
                      overview.netplayCapabilities.avatarAssetPackDetected
                        ? styles.badgeGreen
                        : styles.badgeSlate
                    }
                  >
                    {overview.netplayCapabilities.avatarAssetPackDetected
                      ? 'AvatarAssetPack OK'
                      : 'Sem AvatarAssetPack'}
                  </span>
                  <span
                    className={
                      overview.netplayCapabilities.supportsNetplayApi
                        ? styles.badgeGreen
                        : styles.badgeSlate
                    }
                  >
                    {overview.netplayCapabilities.supportsNetplayApi
                      ? 'Netplay API OK'
                      : 'Sem api_address'}
                  </span>
                </div>
              </article>
            </div>
            <ul style={{ margin: 0, paddingLeft: 18, fontSize: 13, color: '#c4cfd8' }}>
              {overview.netplayCapabilities.notes.map((n) => (
                <li key={n}>{n}</li>
              ))}
            </ul>
          </section>

          <XboxConnectedFeatureMatrixPanel items={connected?.featureMatrix ?? []} />

          <section className={styles.tile}>
            <h2 className={styles.tileTitle}>
              <Shield size={15} aria-hidden="true" style={{ marginRight: 6, verticalAlign: 'middle' }} />
              Matriz Honesta de Compatibilidade — Universal Xbox Live
            </h2>
            <div className={styles.listStack}>
              {overview.capabilityMatrix.map((item) => {
                const meta = CLASSIFICATION_META[item.classification] ?? {
                  label: item.classification,
                  cls: styles.badgeSlate,
                };
                return (
                  <article key={item.key} className={styles.profileCard}>
                    <div className={styles.rowActions} style={{ justifyContent: 'space-between' }}>
                      <strong>{item.label}</strong>
                      <div className={styles.rowActions}>
                        <span className={meta.cls}>{meta.label}</span>
                        <span className={styles.badgeSlate}>{item.status}</span>
                      </div>
                    </div>
                    <p className={styles.muted}>{item.detail}</p>
                  </article>
                );
              })}
            </div>
          </section>
        </>
      ) : null}

      <ConfirmDialog
        open={pendingDeleteProfileId !== null}
        title="Excluir Perfil Universal Xbox Live"
        confirmLabel="Excluir Perfil"
        danger
        onCancel={() => setPendingDeleteProfileId(null)}
        onConfirm={() => {
          const targetId = pendingDeleteProfileId;
          setPendingDeleteProfileId(null);
          if (!targetId) return;
          void runAction(async () => {
            await props.onDeleteProfile(targetId);
            return 'Perfil removido do banco do Hub (arquivos nativos do Xenia preservados).';
          });
        }}
      >
        <p style={{ margin: 0 }}>
          Esta ação remove o perfil, conquistas registradas no Hub, amigos e mensagens locais do
          banco SQLite. Os arquivos nativos no disco do Xenia Canary NÃO são apagados.
        </p>
      </ConfirmDialog>
    </div>
  );
}

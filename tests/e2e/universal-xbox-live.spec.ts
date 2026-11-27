import { expect, test } from '@playwright/test';

/**
 * LAYER 3 — UI E2E TESTS (Playwright + Injected Test Transport) — Universal Xbox Live
 *
 * Validates full UI workflow in Chromium (profile creation, switching & isolation, Virtual Gold,
 * native GPD vs manual Hub achievements, friends/groups, local messages, local party sessions,
 * and honest Xenia diagnostics) using `window.__UCH_TEST_TRANSPORT__`.
 * Does NOT replace Layer 2 real Rust/SQLite/XDBF integration tests or live standalone `.exe` checks.
 */

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const now = '2026-11-27T12:00:00Z';
    const profiles = [
      {
        id: 'uxl-1',
        xuid: 'E030000077AD8650',
        gamertag: 'HeroOriginal',
        motto: 'Xbox 360 Forever',
        bio: 'Perfil sincronizado do Xenia Guide LLE',
        gamerZone: 'pro',
        gamerpicPath: null,
        avatarStyleJson: '{}',
        avatarAssetPackDetected: true,
        gamerscore: 20,
        nativeGamerscore: 20,
        hubManualGamerscore: 0,
        reputationStars: 5,
        subscriptionState: 'local_account',
        presenceState: 'online',
        presenceActivityText: '',
        isPrimary: true,
        isActive: true,
        nativeSyncStatus: 'synced_xenia',
        nativeProfilePath: 'C:\\Xenia\\hdd\\Partition1\\Content\\E030000077AD8650' as string | null,
        linkedHubProfileId: 'profile-default',
        settingsJson: '{}',
        saveCount: 1,
        titlesPlayedCount: 1,
        achievementsUnlockedCount: 1,
        createdAt: now,
        updatedAt: now,
      },
    ];
    const titles = [
      {
        id: 't-1',
        profileId: 'uxl-1',
        titleIdHex: '584111F7',
        gameId: null,
        titleName: 'Minecraft',
        iconPath: null,
        achievementsUnlocked: 1,
        achievementsTotal: 2,
        gamerscoreEarned: 20,
        gamerscorePossible: 40,
        playtimeSeconds: 0,
        lastPlayedAt: now,
        sourceOrigin: 'emulator',
        updatedAt: now,
      },
    ];
    const achievements = [
      {
        id: 'a-1',
        profileId: 'uxl-1',
        titleIdHex: '584111F7',
        titleName: 'Minecraft',
        achievementId: 1,
        name: 'Taking Inventory',
        description: 'Open your inventory.',
        lockedDescription: 'Open your inventory.',
        gamerscore: 20,
        isSecret: false,
        isUnlocked: true,
        unlockedAt: now,
        iconPath: null,
        origin: 'emulator',
        rarityLabel: 'Incomum (≤30G)',
        updatedAt: now,
      },
    ];
    const friends: Array<Record<string, unknown>> = [];
    const groups: Array<Record<string, unknown>> = [];
    const messages: Array<Record<string, unknown>> = [];
    const sessions: Array<Record<string, unknown>> = [];
    const authSessions: Array<Record<string, unknown>> = [];
    const friendRequests: Array<Record<string, unknown>> = [];
    const downloads: Array<Record<string, unknown>> = [];
    const avatarState: Record<string, unknown> = {
      profileId: 'uxl-1',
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
      unlockedItems: [] as string[],
      nativeAvatarPackDetected: true,
      nativeAvatarEditorPath: 'C:\\Xenia\\systems\\17559\\AvatarEditor.xex',
      updatedAt: now,
    };
    const marketplaceItems: Array<Record<string, unknown>> = [
      {
        id: 'mkt-avatar-visor-nxe',
        slug: 'avatar-visor-nxe',
        title: 'Traje Visor NXE + Headset',
        subtitle: 'Desbloqueia Traje Visor e Headset',
        description: 'Pacote legal autoral do Hub.',
        publisher: 'Universal Console Hub',
        contentType: 'avatar_item',
        category: 'Avatares',
        titleIdHex: null,
        version: '1.0.0',
        priceLabel: 'Gratuito (Ecossistema Local)',
        isFree: true,
        fileSizeBytes: 312,
        sha256Expected: 'abc123',
        downloadUrl: 'hub://catalog/avatar-visor-nxe',
        coverPath: null,
        screenshots: [],
        xeniaCompatibilityNote: 'Avatar do Hub.',
        installTargetKind: 'hub_avatar_item',
        sourceOrigin: 'hub_catalog',
        payloadMetadataJson: '{}',
        ownedByActiveProfile: false,
        installedVersion: null,
        createdAt: now,
        updatedAt: now,
      },
    ];
    let seq = 10;

    const recompute = (pid: string) => {
      const prof = profiles.find((p) => p.id === pid);
      if (!prof) return;
      const unlocked = achievements.filter((a) => a.profileId === pid && a.isUnlocked);
      prof.nativeGamerscore = unlocked
        .filter((a) => a.origin === 'emulator')
        .reduce((s, a) => s + a.gamerscore, 0);
      prof.hubManualGamerscore = unlocked
        .filter((a) => a.origin === 'local')
        .reduce((s, a) => s + a.gamerscore, 0);
      prof.gamerscore = prof.nativeGamerscore + prof.hubManualGamerscore;
      prof.achievementsUnlockedCount = unlocked.length;
    };

    const bootstrap = {
      appName: 'Universal Console Hub',
      version: '0.1.0',
      phase: 1,
      profile: {
        id: 'profile-default',
        userId: 'user-default',
        username: 'player1',
        handle: 'player1',
        displayName: 'Player 1',
        avatarPath: null,
        bannerPath: null,
        bio: 'Perfil offline.',
        privacyLevel: 'private',
        createdAt: now,
        updatedAt: now,
      },
      statistics: {
        gamesRegistered: 0,
        gamesStarted: 0,
        gamesCompleted: 0,
        totalPlaytimeSeconds: 0,
        totalTrophies: 0,
        unlockedTrophies: 0,
        rareTrophies: 0,
      },
      consoles: [
        {
          id: 'console-xbox360',
          slug: 'xbox360',
          name: 'Xbox 360',
          manufacturer: 'Microsoft',
          generation: 7,
          releaseYear: 2005,
          phaseStatus: 'phase_5_live',
          notes: 'Xbox 360 via Xenia Guide LLE',
          capabilities: { supportedStates: ['DIRECT_GAME_ONLY', 'PARTIAL_DASHBOARD'], features: [] },
        },
      ],
      emulators: [
        {
          id: 'emu-xenia',
          slug: 'xenia-canary',
          name: 'Xenia Canary',
          consoleId: 'console-xbox360',
          consoleSlug: 'xbox360',
          executablePath: 'C:\\Xenia\\xenia_canary.exe',
          configPath: 'C:\\Xenia\\xenia-canary.config.toml',
          detectedVersion: 'canary_experimental@9090088',
          integrationPhase: 'phase_5_live',
          capabilities: { supportedStates: ['DIRECT_GAME_ONLY', 'PARTIAL_DASHBOARD'], features: [] },
        },
      ],
      games: [],
      achievementProviders: [],
      trophies: [],
      firmwareRecords: [],
      recentActivity: [],
      settings: {},
      rpcs3Inspection: { configured: false, installation: null, readiness: null, diagnostic: '' },
      emulatorInspections: {},
    };

    (window as unknown as { __UCH_TEST_TRANSPORT__: unknown }).__UCH_TEST_TRANSPORT__ = {
      kind: 'injected_test',
      async invoke(command: string, args?: Record<string, unknown>) {
        switch (command) {
          case 'get_hub_bootstrap':
            return structuredClone(bootstrap);
          case 'get_active_session':
            return {
              phase: 'idle',
              sessionId: null,
              target: null,
              consoleSlug: null,
              gameId: null,
              gameTitle: null,
              emulatorSlug: null,
              pid: null,
              startedAt: null,
              lastHeartbeatAt: null,
              elapsedSeconds: 0,
            };
          case 'list_installed_themes':
          case 'list_connected_gamepads':
            return [];
          case 'get_xbox_live_overview': {
            const selId = (args?.selectedProfileId as string | null) ?? null;
            const active =
              (selId ? profiles.find((p) => p.id === selId) : null) ??
              profiles.find((p) => p.isActive) ??
              profiles[0] ??
              null;
            const pid = active?.id ?? '';
            return structuredClone({
              profiles,
              activeProfile: active,
              titles: titles.filter((t) => t.profileId === pid),
              achievements: achievements.filter((a) => a.profileId === pid),
              friends: friends.filter((f) => f.ownerProfileId === pid),
              groups: groups.filter((g) => g.ownerProfileId === pid),
              messages: messages.filter(
                (m) => m.recipientProfileId === pid || m.senderProfileId === pid
              ),
              sessions,
              netplayCapabilities: {
                xeniaConfigured: true,
                buildVariant: 'Xenia Guide LLE',
                configPath: 'C:\\Xenia\\xenia-canary.config.toml',
                supportsNetplayApi: false,
                apiAddress: null,
                upnpEnabled: null,
                supportsSystemLinkLan: false,
                supportsNativeGuideLle: true,
                avatarAssetPackDetected: true,
                avatarAssetPackPath: 'C:\\Xenia\\systems\\17559\\_packages\\FFFE07DF00000002',
                configuredSlot0Xuid: active?.xuid ?? null,
                notes: ['Xenia Guide LLE detectado.', 'Sem api_address (fork Netplay ausente).'],
              },
              capabilityMatrix: [
                {
                  key: 'profiles_xuid',
                  label: 'Perfis Múltiplos, XUID Compatível e Seleção Automática',
                  classification: 'implemented_tested',
                  status: 'Operacional',
                  detail: 'Persistência SQLite v5.',
                },
                {
                  key: 'virtual_gold_social',
                  label: 'Gold Virtual, Amigos, Grupos, Mensagens e Presença Real',
                  classification: 'simulated_local',
                  status: 'Ecossistema Local Independente',
                  detail: 'Não representa Xbox Live Gold oficial da Microsoft.',
                },
              ],
              liveSessionActive: false,
              liveSessionLabel: null,
            });
          }
          case 'create_xbox_live_profile': {
            const req = args?.request as Record<string, unknown>;
            seq += 1;
            profiles.forEach((p) => {
              p.isActive = false;
            });
            const created = {
              id: `uxl-${seq}`,
              xuid: `E0300000${String(seq).padStart(8, '0')}`,
              gamertag: String(req.gamertag),
              motto: String(req.motto ?? ''),
              bio: String(req.bio ?? ''),
              gamerZone: String(req.gamerZone ?? 'recreation'),
              gamerpicPath: null,
              avatarStyleJson: '{}',
              avatarAssetPackDetected: true,
              gamerscore: 0,
              nativeGamerscore: 0,
              hubManualGamerscore: 0,
              reputationStars: 5,
              subscriptionState: String(req.subscriptionState ?? 'local_account'),
              presenceState: 'online',
              presenceActivityText: '',
              isPrimary: false,
              isActive: true,
              nativeSyncStatus: 'pending_xenia_provision',
              nativeProfilePath: null,
              linkedHubProfileId: 'profile-default',
              settingsJson: '{}',
              saveCount: 0,
              titlesPlayedCount: 0,
              achievementsUnlockedCount: 0,
              createdAt: now,
              updatedAt: now,
            };
            profiles.push(created);
            return structuredClone(created);
          }
          case 'set_active_xbox_live_profile': {
            const pid = String(args?.profileId ?? '');
            profiles.forEach((p) => {
              p.isActive = p.id === pid;
            });
            return structuredClone(profiles.find((p) => p.id === pid));
          }
          case 'set_xbox_live_subscription_state': {
            const prof = profiles.find((p) => p.id === args?.profileId);
            if (prof) prof.subscriptionState = String(args?.state);
            return structuredClone(prof);
          }
          case 'record_manual_xbox_achievement': {
            const req = args?.request as Record<string, unknown>;
            seq += 1;
            const rec = {
              id: `a-${seq}`,
              profileId: String(req.profileId),
              titleIdHex: String(req.titleIdHex).toUpperCase(),
              titleName: String(req.titleName),
              achievementId: 9000 + seq,
              name: String(req.name),
              description: String(req.description ?? ''),
              lockedDescription: String(req.description ?? ''),
              gamerscore: Number(req.gamerscore ?? 0),
              isSecret: false,
              isUnlocked: true,
              unlockedAt: now,
              iconPath: null,
              origin: 'local',
              rarityLabel: 'Registro Manual do Hub',
              updatedAt: now,
            };
            achievements.push(rec);
            recompute(rec.profileId);
            return structuredClone(rec);
          }
          case 'add_xbox_live_friend': {
            const req = args?.request as Record<string, unknown>;
            seq += 1;
            const fr = {
              id: `fr-${seq}`,
              ownerProfileId: String(req.ownerProfileId),
              friendProfileId: null,
              friendXuid: `E0300001${String(seq).padStart(8, '0')}`,
              friendGamertag: String(req.friendGamertag),
              gamerpicPath: null,
              gamerscore: 0,
              presenceState: 'online',
              currentActivity: '',
              recentGames: [],
              isFavorite: false,
              notes: String(req.notes ?? ''),
              addedAt: now,
            };
            friends.push(fr);
            return structuredClone(fr);
          }
          case 'create_xbox_live_session': {
            const req = args?.request as Record<string, unknown>;
            const host = profiles.find((p) => p.id === req.hostProfileId);
            seq += 1;
            const sess = {
              id: `sess-${seq}`,
              hostProfileId: String(req.hostProfileId),
              hostGamertag: host?.gamertag ?? 'Host',
              titleIdHex: (req.titleIdHex as string | null) ?? null,
              gameTitle: String(req.gameTitle),
              sessionMode: String(req.sessionMode),
              status: 'open',
              maxPlayers: Number(req.maxPlayers ?? 4),
              joinCode: `UXL-E2E${seq}`,
              endpointHint: '',
              participants: [host?.gamertag ?? 'Host'],
              notes: String(req.notes ?? ''),
              createdAt: now,
              updatedAt: now,
            };
            sessions.unshift(sess);
            return structuredClone(sess);
          }
          case 'get_xbox_connected_ecosystem': {
            const active = profiles.find((p) => p.isActive) ?? profiles[0] ?? null;
            return structuredClone({
              profileId: active?.id ?? null,
              network: {
                checkedAt: now,
                localApiBaseUrl: 'http://127.0.0.1:36090',
                localApiRunning: true,
                hostInternet: {
                  layer: 'host_internet',
                  title: '1. Internet no Computador',
                  connected: true,
                  statusLabel: 'Conectado',
                  endpoint: '1.1.1.1:53',
                  latencyMs: 10,
                  detail: 'Sonda TCP neutra (sem Microsoft).',
                },
                xeniaProcess: {
                  layer: 'xenia_process',
                  title: '2. Conectividade do Processo Xenia',
                  connected: false,
                  statusLabel: 'Limitado ao build Guide LLE',
                  endpoint: null,
                  latencyMs: null,
                  detail: 'XOnline requer fork Netplay.',
                },
                hubLocalApi: {
                  layer: 'hub_local_api',
                  title: '3. Serviços Próprios do Hub (API Local)',
                  connected: true,
                  statusLabel: 'Online (127.0.0.1)',
                  endpoint: 'http://127.0.0.1:36090/health',
                  latencyMs: 1,
                  detail: 'API HTTP/1.1 local ativa.',
                },
                peerLan: {
                  layer: 'peer_lan',
                  title: '4. Conectividade Entre Consoles / Usuários',
                  connected: false,
                  statusLabel: 'Apenas Grupo Local no Hub',
                  endpoint: 'http://127.0.0.1:36090/sessions',
                  latencyMs: null,
                  detail: 'Salas locais prontas.',
                },
                recentLogs: [],
              },
              authSessions,
              avatar: avatarState,
              privacy: {
                profileId: active?.id ?? 'uxl-1',
                onlineStatusVisibility: 'everyone',
                friendsListVisibility: 'friends_only',
                achievementsVisibility: 'everyone',
                allowMessagesFrom: 'everyone',
                allowSessionInvites: true,
                networkMode: 'connected_hub',
                preferredEndpoint: '',
                updatedAt: now,
              },
              favoriteTitles: [],
              friendRequests,
              marketplaceItems,
              downloads,
              featureMatrix: [
                {
                  key: 'native_dash',
                  title: 'Dashboard & Guide LLE',
                  status: 'native_xenia',
                  statusLabel: 'FUNCIONANDO NATIVAMENTE NO XENIA',
                  detail: 'Execução real.',
                },
                {
                  key: 'hub_api',
                  title: 'API Local & Downloads',
                  status: 'hub_integration',
                  statusLabel: 'FUNCIONANDO POR INTEGRAÇÃO COM O HUB',
                  detail: 'Loopback 127.0.0.1.',
                },
                {
                  key: 'xonline',
                  title: 'XOnline no Guide LLE',
                  status: 'blocked_by_xenia',
                  statusLabel: 'BLOQUEADO POR LIMITAÇÃO DO XENIA',
                  detail: 'Stub implemented in netplay.',
                },
              ],
            });
          }
          case 'probe_xbox_network_status':
            return { localApiRunning: true };
          case 'issue_xbox_auth_token': {
            seq += 1;
            const tok = `uch_xl_e2e_${seq}`;
            const sess = {
              id: `auth-${seq}`,
              profileId: String(args?.profileId ?? 'uxl-1'),
              tokenPrefix: tok.slice(0, 12),
              deviceLabel: String(args?.deviceLabel ?? 'E2E'),
              isRevoked: false,
              createdAt: now,
              lastUsedAt: null,
              expiresAt: '2026-12-27T12:00:00Z',
            };
            authSessions.unshift(sess);
            return structuredClone({ session: sess, bearerToken: tok });
          }
          case 'save_xbox_avatar_profile': {
            const req = args?.request as Record<string, unknown>;
            Object.assign(avatarState, req, { updatedAt: `2026-11-27T12:00:${seq++ % 60}Z` });
            return structuredClone(avatarState);
          }
          case 'start_marketplace_download': {
            seq += 1;
            const item = marketplaceItems[0]!;
            item.ownedByActiveProfile = true;
            const dl = {
              id: `dl-${seq}`,
              profileId: String(args?.profileId ?? 'uxl-1'),
              marketplaceItemId: item.id,
              title: item.title,
              contentType: item.contentType,
              sourceUrl: 'http://127.0.0.1:36090/api/v1/marketplace/files/avatar-visor-nxe',
              localTempPath: 'C:\\Downloads\\avatar-visor-nxe.verified',
              installedPath: null as string | null,
              backupPath: null,
              status: 'completed',
              bytesDownloaded: 312,
              totalBytes: 312,
              progressPercent: 100,
              expectedSha256: 'abc123',
              actualSha256: 'abc123',
              integrityVerified: true,
              errorMessage: null,
              startedAt: now,
              updatedAt: now,
              completedAt: now,
            };
            downloads.unshift(dl);
            return structuredClone(dl);
          }
          case 'install_marketplace_download': {
            const dl = downloads.find((d) => d.id === args?.downloadId);
            if (dl) {
              dl.status = 'installed';
              dl.installedPath = 'hub://avatar-wardrobe/avatar-visor-nxe';
              (avatarState.unlockedItems as string[]).push('visor_suit');
              marketplaceItems[0]!.installedVersion = '1.0.0';
            }
            return structuredClone(dl);
          }
          default:
            return null;
        }
      },
    };
  });
});

test('Universal Xbox Live UI E2E: profiles, switching isolation, Virtual Gold, achievements, friends & local sessions', async ({
  page,
}) => {
  await page.goto('/');

  await page.getByRole('button', { name: 'Universal Xbox Live' }).click();
  await expect(page.getByRole('heading', { name: 'HeroOriginal' })).toBeVisible();
  await expect(page.getByText('XUID E030000077AD8650')).toBeVisible();

  // Activate Virtual Gold on HeroOriginal
  await page.getByRole('button', { name: 'Gold Virtual Ativo (Local)' }).click();
  await expect(page.getByText(/Assinatura local alterada para: Gold Virtual Ativo/i)).toBeVisible();

  // Create second independent profile
  await page.getByPlaceholder('Ex.: Spartan117').fill('GuestHalo');
  await page.getByRole('button', { name: /Criar Perfil Xbox 360/i }).click();
  await expect(page.getByRole('heading', { name: 'GuestHalo' })).toBeVisible();

  // Verify isolation: GuestHalo has 0 achievements
  await page.getByRole('button', { name: /Conquistas & G/i }).click();
  await expect(page.getByText(/Nenhuma conquista listada neste filtro/i)).toBeVisible();

  // Switch back to HeroOriginal and confirm its native GPD achievement is preserved
  await page.getByRole('button', { name: /Perfis \(2\)/i }).click();
  await page.getByRole('button', { name: /Ativar Perfil/i }).first().click();
  await expect(page.getByRole('heading', { name: 'HeroOriginal' })).toBeVisible();

  await page.getByRole('button', { name: /Conquistas & G/i }).click();
  await expect(page.getByText('Taking Inventory')).toBeVisible();
  await expect(page.getByText('Nativo Xenia (GPD)').first()).toBeVisible();

  // Add a friend & create a local party session
  await page.getByRole('button', { name: /Amigos & Grupos/i }).click();
  await page.getByPlaceholder('Ex.: Arbiter360').fill('Arbiter360');
  await page.getByRole('button', { name: /Adicionar Amigo/i }).click();
  await expect(page.getByText('Arbiter360')).toBeVisible();

  await page.getByRole('button', { name: /Sessões & LAN/i }).click();
  await page.getByPlaceholder('Ex.: Minecraft: Xbox 360 Edition').fill('Minecraft: Xbox 360 Edition');
  await page.getByRole('button', { name: /Abrir Sessão/i }).click();
  await expect(page.getByText('Minecraft: Xbox 360 Edition')).toBeVisible();

  // Honest services & Xenia diagnostics tab
  await page.getByRole('button', { name: /Serviços & Xenia/i }).click();
  await expect(page.getByText(/Matriz Honesta de Compatibilidade/i)).toBeVisible();
  await expect(page.getByText('FUNCIONANDO NATIVAMENTE NO XENIA')).toBeVisible();
  await expect(page.getByText('BLOQUEADO POR LIMITAÇÃO DO XENIA')).toBeVisible();
  await expect(page.getByText('Xenia Guide LLE').first()).toBeVisible();

  // Connected Ecosystem: Interactive Avatar Editor
  await page.getByRole('button', { name: /^Avatar$/i }).click();
  await expect(page.getByText(/Palco Interativo do Avatar/i)).toBeVisible();
  await page.getByRole('button', { name: /Salvar Avatar no Perfil/i }).click();
  await expect(page.getByText(/Avatar personalizado salvo no perfil Xbox 360/i)).toBeVisible();

  // Connected Ecosystem: 4-Layer Real Network & Own Bearer Token Auth
  await page.getByRole('button', { name: /Rede & API/i }).click();
  await expect(page.getByText('1. Internet no Computador')).toBeVisible();
  await expect(page.getByText('3. Serviços Próprios do Hub (API Local)')).toBeVisible();
  await page.getByRole('button', { name: /Emitir Token Local do Hub/i }).click();
  await expect(page.getByText(/Authorization: Bearer uch_xl_/i)).toBeVisible();

  // Connected Ecosystem: Marketplace Download -> SHA-256 Verify -> Install
  await page.getByRole('button', { name: /Marketplace/i }).click();
  await expect(page.getByText('Traje Visor NXE + Headset')).toBeVisible();
  await page.getByRole('button', { name: /Baixar & Verificar/i }).first().click();
  await expect(page.getByText(/SHA-256 Verificado/i)).toBeVisible();
  await page.getByRole('button', { name: /Instalar Conteúdo Verificado/i }).click();
  await expect(page.getByText(/Conteúdo verificado instalado com segurança/i)).toBeVisible();
});

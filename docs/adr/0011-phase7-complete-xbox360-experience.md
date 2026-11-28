# ADR 0011 — Fase 7: Experiência Completa Xbox 360 Original (`2.0.17559.0`), Sistema de Avatar 3D Real e Módulos Sociais Universal Live

- **Status:** Aceito (em verificação final de runtime)
- **Data:** 2026-11-28
- **Fase:** Fase 7 — Complete Original Xbox 360 Experience
- **Depende de:** ADR 0003, ADR 0006, ADR 0007, ADR 0008, ADR 0009, ADR 0010 (`phase6-recovery-6b62b0d`)

---

## Contexto

Com a conclusão da Fase 6 (`6b62b0d`, protegida pela tag `phase6-recovery-6b62b0d`), o Universal Console Hub já substitui a infraestrutura de rede do Xbox 360 (`dash.xex`, `hud.xex`, `Xam.Community.xex` e jogos) pelo **Universal Live** local (`127.0.0.1`) e LAN (HMAC-SHA256), exibindo o Dashboard Metro 17559 online com 6 abas e zero dependência da Microsoft.

Contudo, a auditoria profunda da Fase 7 identificou três lacunas estruturais para atingir a experiência funcional mais completa possível usando os componentes originais de `2.0.17559.0`:

1. **Bloqueio acidental do `gamerprofile.xex` e `AvatarEditor.xex` (`584D07D1`):** o hook `kShowGamerCardUI` da Fase 4 interceptava **todas** as chamadas a `XamShowGamerCardUI`, impedindo que `Settings → Profile` abrisse o `gamerprofile.xex` original e seu botão **`Customize Avatar`** (que executa o **`AvatarEditor.xex` 3D real** usando o `AvatarAssetPack.toc` de `14,66 MB` / `1.103` ativos `STRB` já montado em `SystemAuxPartition`).
2. **Persistência e Sincronização de Avatar 3D, Party (até 8), Beacons, Bloqueio e XSession:** o banco SQLite v7 (`49` tabelas `STRICT`) não armazenava o manifesto binário real `0x63E83FFF` (`1000` bytes `X_AVATAR_METADATA`) salvo em `FFFE07D1.gpd`, o inventário de Avatar Awards / itens STFS `0x00009000`, Parties independentes de até 8 membros, Beacons/Activity Feed nem usuários bloqueados.
3. **Ausência de módulos sociais em `SystemUpdate_17559_USB.zip`:** a auditoria comprovou que `Guide.Friends.xex`, `Guide.Beacons.xex`, `Guide.ChatAndMessenger.xex` e `Xam.LiveMessenger.xex` **não** são distribuídos no pacote USB 17559 (apenas arquivos de localização delta `BDES v1`). Era necessário separar claramente Party (`RunPartyBlade`), Beacons (`RunBeaconsBlade`) e Sessões LAN (`RunSessionsBlade`), além de unificar os exports HLE de `xam_avatar.cc`, `xam_info.cc`, `xam_party.cc` e `xgi_app.cc`.

---

## Decisões Arquiteturais

### 1. Pass-Through Seletivo de `XamShowGamerCardUI` para o Usuário 0
- Quando `XamShowGamerCardUI` / `XamShowGamerCardUIForXUID` / `XamShowNuiGamerCardUIForXUID` é chamado para o próprio perfil do usuário 0 (`target_xuid == 0 || target_xuid == local_xuid || target_xuid == online_xuid`), `uch_live_bridge` traduz `online_xuid (0009...) → local_xuid (E030...)` e encaminha a chamada diretamente para o `xam.xex` LLE original.
- Resultado: `Settings → Profile` no Xbox Guide e `My Profile` no Metro 17559 abrem o **`gamerprofile.xex` autêntico**, habilitando `Edit Profile`, **`Customize Avatar` → `AvatarEditor.xex` (`584D07D1`)**, `Gamer Picture`, `Motto` e `Bio` sem nenhuma recriação artificial.
- Para perfis remotos (amigos/peers), o hook continua exibindo `RunProfileBlade` com dados reais do Universal Live. Adicionalmente, `RunProfileBlade` e `RunHubPortalBlade` oferecem acesso direto via `XamLaunchAvatarEditor` (ordinal LLE `0x7DB`).

### 2. Leitura Somente-Leitura do Manifesto Binário 3D (`0x63E83FFF`) e SQLite Migration v8 (`49 → 56` tabelas `STRICT`)
- Criada migração estritamente aditiva [`0008_phase7_avatar_party_beacons.sql`](file:///c:/Users/loure/OneDrive/Área%20de%20Trabalho/univesalconsolehub/src-tauri/src/infrastructure/db/sql/0008_phase7_avatar_party_beacons.sql) adicionando 7 tabelas `STRICT`:
  - `xbox_live_avatar_manifests` (manifesto binário exato de `1000` bytes / `2000` hex + `SHA-256` + `body_type_code` + `avatar_asset_pack_sha256`)
  - `xbox_live_avatar_inventory` (Avatar Awards `0xB0071` + pacotes STFS locais `0x00009000` + estado equipado)
  - `xbox_live_parties`, `xbox_live_party_members` (limite autêntico de **8 membros**, transferência de liderança, expulsão, saída), `xbox_live_party_invites`
  - `xbox_live_beacons_activity` (Beacons ativos + Feed de Atividade)
  - `xbox_live_blocked_users` (bloqueio/desbloqueio local)
- Implementado parser XDBF em modo **estritamente somente leitura** ([`universal_live_avatar.rs`](file:///c:/Users/loure/OneDrive/Área%20de%20Trabalho/univesalconsolehub/src-tauri/src/infrastructure/system/universal_live_avatar.rs)) — nunca modifica assinaturas de `FFFE07D1.gpd` ou `Account`.

### 3. Unificação de APIs HLE/LLE no Fork Xenia sem Stubs Falsos
- `xam_avatar.cc`: `XamUserValidateAvatarManifest` (`0x207`) valida rigorosamente ponteiro não-nulo e conteúdo não-zerado de `0x3E8` bytes (retornando `X_E_INVALIDARG` para buffers inválidos — nunca `S_OK` falso); `XamAvatarSetManifest` aciona sincronização assíncrona com `/api/v1/console/avatar/sync-gpd`.
- `xam_info.cc`: `XamQueryLiveHiveA/W` e `XamGetLiveHiveValueA/W` compartilham `ResolveLiveHiveValue(...)` com os hooks LLE de `uch_live_bridge.cc`.
- `xam_party.cc`: preserva `0x807D0003` (`XPARTY_E_NOT_IN_PARTY`) em `XamPartyGetUserList` para evitar gravação em layouts de struct binária XHV não verificados (zero risco de corrupção de memória de jogos), enquanto o gerenciamento completo de Party (8 membros) roda via `RunPartyBlade` + SQLite v8 + LAN HMAC.
- `xgi_app.cc`: `XSessionCreate/Delete/Start/End` (`0xB0010/11/14/15`) sincronizam estado de sessão real com `/api/v1/console/xsession/{create,state}`; `XUserAwardAvatarAssets` (`0xB0071`) grava o prêmio no inventário SQLite (`/api/v1/console/avatar/award`) e dispara toast nativo via `XNotifyQueueUI`.
- `uch_live_bridge.cc`: `XamSetUserPresetPresenceState` (`0x214`) sincroniza mudanças de status no Guide (`Preferences → Online Status`) com `/api/v1/console/presence`.

### 4. Transparência sobre Limitações Reais
- **Chat de Voz (XHV/VoIP):** continua explicitamente reportado como `voiceChatSupported: false` / `unavailable_in_xenia`, sem simulação.
- **Módulos Ausentes no USB 17559:** `RunFriendsBlade`, `RunPartyBlade`, `RunBeaconsBlade` e `RunMessagesBlade` declaram explicitamente tratar-se de módulos independentes do Universal Live (jamais imitando executáveis originais ausentes).
- **Zero Ativos Proprietários no Git:** apenas código, testes, metadados, hashes SHA-256, documentação e o patch fonte `docs/xenia-fork/uch_live_bridge.patch` são versionados.

---

## Consequências

- **Positivas:** Desbloqueia o `gamerprofile.xex` e o **`AvatarEditor.xex` 3D real** sobre `AvatarAssetPack.toc`, preserva 100% da Fase 6 (Metro 17559 online, LAN HMAC, System Link, isolamento Microsoft), amplia a camada social real (Party 8 max, Beacons, Bloqueio, Avatar Awards, XSession) e mantém compatibilidade integral de migração SQLite `v1 → v8`.
- **Compromissos:** Jogos que dependam exclusivamente do layout binário de áudio XHV da Party do Xbox 360 ainda não terão voz em tempo real até suporte XHV futuro no emulador.

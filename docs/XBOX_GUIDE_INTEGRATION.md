# Integração Completa do Xbox Guide 17559 (`hud.xex`) — Universal Console Hub

> **Fase 7 — Complete Original Xbox 360 Experience**  
> O Xbox Guide exibido dentro do Dashboard Metro 17559 e durante jogos é o **`hud.xex` + `huduiskin.xex` Retail 2.0.17559.0 original** executando via LLE em `xam.xex`. O Universal Console Hub nunca substitui o Guide original por clones React/HTML.

---

## 1. Arquitetura de Integração do Guide (`hud.xex` + `uch_live_bridge`)

A tabela abaixo documenta exatamente cada ação do Xbox Guide original (`hud.xex`), qual export `xam.xex` ela dispara e como a Fase 7 trata cada fluxo preservando a autenticidade máxima:

| Aba / Ação no Xbox Guide (`hud.xex`) | Export XAM Interceptado / Observado | Comportamento na Fase 7 | Classificação de Origem |
|---|---|---|---|
| **Indicador de Conectividade / Estado Online** | `XamUserGetSigninState`, `XamUserIsOnlineEnabled`, `XamUserGetXUID`, `XamUserGetSigninInfo`, `XMsgInProcessCall` (`XLiveBaseLogonGetHR`) | Sincronizado em tempo real com `XboxLiveConnectionState` do Hub (`127.0.0.1`). Exibe online/offline de forma coerente. | Original (`hud.xex`) + Infraestrutura Universal Live |
| **Settings → Profile** | `XamShowGamerCardUI` (`user 0`, próprio XUID) | **Pass-through nativo** (traduz `onlineXuid → localXuid`) diretamente para **`gamerprofile.xex`** original (`Edit Profile`, **`Customize Avatar` → `AvatarEditor.xex` 3D**, `Gamer Picture`, `Motto`, `Bio`). | **100% Original Retail (`gamerprofile.xex` + `AvatarEditor.xex`)** |
| **Settings → Preferences → Online Status** | `XamSetUserPresetPresenceState` (`0x214`) | Executa original + sincroniza imediatamente `Online / Busy / Away / Appear Offline` com `POST /api/v1/console/presence` e propaga para peers LAN pareados. | Original (`hud.xex`) + Sync Universal Live |
| **Friends** | `XamShowFriendsUI`, `XamShowFriendsUIp`, `XamShowFriendRequestUI`, `XamUserAreUsersFriends` | Abre `RunFriendsBlade` / `RunFriendRequestsBlade` via `XamShowMessageBoxUI`/`XamShowKeyboardUI` reais: lista amigos locais e LAN, presença, **Enviar Mensagem**, **Convidar para Party**, **Remover Amigo** e **Bloquear Usuário** (`/api/v1/console/friends/block`). | Módulo independente Universal Live (substitui `Guide.Friends.xex` ausente no USB 17559) |
| **Party** | `XamShowPartyUI`, `XamShowPartyInviteUI` | Abre **`RunPartyBlade`** dedicado (até **8 jogadores**, criar Party, convidar amigos locais/LAN, aceitar/recusar convites, transferir liderança, expulsar membro, sair). Declara explicitamente: *Chat de Voz (XHV/VoIP): indisponível no Xenia*. | Módulo independente Universal Live (SQLite v8 + LAN HMAC) |
| **Beacons & Activity** | `XamShowBeaconsUI` | Abre **`RunBeaconsBlade`** dedicado: visualizar Beacons ativos + Feed de Atividade (`avatar_updated`, `beacon`), ativar Beacon com mensagem via teclado virtual do Xbox 360 e limpar Beacon. | Módulo independente Universal Live (substitui `Guide.Beacons.xex` ausente no USB 17559) |
| **Messages / Quick Chat** | `XamShowMessagesUI`, `XamShowMessagesUIEx`, `XamShowMessageComposeUI`, `XamShowQuickChatUI` | Abre caixa de entrada e composição de texto via teclado virtual real (`vk.xex` / `XamShowKeyboardUI`), persistido em SQLite e sincronizado via LAN HMAC. | Módulo independente Universal Live (substitui `Guide.ChatAndMessenger.xex` ausente no USB 17559) |
| **Achievements** | `XamShowAchievementsUI` | Exibe conquistas reais lidas do GPD + sincronizadas com Hub SQLite e Gamerscore real/local separados com transparência. | Original GPD + Universal Live |
| **Marketplace / Downloads** | `XamShowMarketplaceUI`, `XamShowMarketplaceUIEx`, `XamShowMarketplaceDownloadItemsUI` | Catálogo local independente do Hub (`127.0.0.1`), downloads resumíveis com SHA-256 e instalação segura com backup prévio. | Módulo independente Universal Live |
| **Join Xbox Live (quando desconectado)** | `XamUserLogon`, `XamShowLiveSignupUI`, `XamShowLiveUpsellUIEx` | Autentica sessão Bearer local contra o Hub (eliminando erro Microsoft `d000000f`) e abre o Portal Universal Live. | Infraestrutura Universal Live |
| **Aba `social` do Metro 17559 (`dash.xex` / `soclua`)** | `XamUserReadProfileSettings[Ex]` (`0x219`/`0x22A`), `XamQueryLiveHiveA` (`UchSocialFriendCount`), `XamShowPartyInviteUI` (`Friends`), `XamShowPartyUI` (`Activity Feed`), `XamLaunchAvatarEditor` (`Avatar Store`) | Preserva integralmente a cena Retail 17559 (`socxzp`/`soclua`): renderiza Avatar 3D + Gamertag + Gamerscore + grade 3×3 (`MeSlotScene`), atualiza o badge numérico real no tile verde `Friends`, oculta o banner offline quando conectado e abre `RunFriendsBlade`, `RunBeaconsBlade` e `AvatarEditor.xex` diretamente pelo controle | **Original Retail (`dash.xex`) + Infraestrutura Universal Live (patch apenas em RAM)** |
| **Atalho Portal Universal Live (`LB+RB+Back`)** | `OpenHubPortal` | Menu unificado de acesso rápido: Perfil & Conquistas, Amigos & Pedidos, Party (8 max), Beacons & Atividade, Mensagens, Marketplace, **Editar Avatar 3D (`XamLaunchAvatarEditor` `0x7DB`)**, Sessões & Rede LAN. | Universal Live (UI nativa `xam.xex`) |

---

## 2. Notificações Nativas do Xbox 360 (`XNotifyQueueUI` `0x290`)

Todos os eventos em tempo real — login Universal Live, novo pedido de amizade, mensagem recebida, **convite de Party**, **Prêmio de Avatar (`XUserAwardAvatarAssets`)**, conquista desbloqueada e reconexão após queda do Hub — são entregues diretamente pelo componente nativo de toast do `hud.xex`/`xam.xex` (`XNotifyQueueUI` ordinal `0x290`), respeitando automaticamente a abertura de diálogos modais e reduzindo a cadência durante jogos ativos (`g_in_game`).

---

## 3. Segurança, Privacidade e Isolamento de Rede

- **Loopback Estrito:** `uch_live_bridge` rejeita qualquer URL fora de `127.0.0.1`, `localhost` ou `::1`.
- **Token Privado de Processo:** `UCH_LIVE_BRIDGE_TOKEN` trafega apenas via variável de ambiente privada (nunca em argumentos de linha de comando, nunca impresso em `xenia.log`).
- **Zero Chamadas Microsoft:** Nenhum módulo do Guide (`hud.xex`, `gamerprofile.xex`, `Xam.Community.xex`) envia tráfego para servidores oficiais da Microsoft; todas as requisições HTTP bloqueadas ou redirecionadas são contabilizadas em `/api/v1/console/network-audit`.

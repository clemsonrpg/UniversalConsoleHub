# Integração Completa do Xbox Guide 17559 (`hud.xex`) — Universal Console Hub

> **Fase 7 — Complete Original Xbox 360 Experience**  
> O Xbox Guide exibido dentro do Dashboard Metro 17559 e durante jogos é o **`hud.xex` + `huduiskin.xex` Retail 2.0.17559.0 original** executando via LLE em `xam.xex`. O Universal Console Hub nunca substitui o Guide original por clones React/HTML.

---

## 1. Arquitetura de Integração do Guide (`hud.xex` + `uch_live_bridge`)

A tabela abaixo documenta exatamente cada ação do Xbox Guide original (`hud.xex`), qual export `xam.xex` ela dispara e como a Fase 7 trata cada fluxo preservando a autenticidade máxima:

| Aba / Ação no Xbox Guide (`hud.xex`) | Export XAM Interceptado / Observado | Comportamento na Fase 7 | Classificação de Origem |
|---|---|---|---|
| **Indicador de Conectividade / Contadores Reais (`Amigos N`, `Mensagens M`, `GS Ⓖ`)** | `XamUserGetSigninState`, `XamUserIsOnlineEnabled`, `XamUserGetXUID`, `XamUserGetSigninInfo`, `XMsgInProcessCall` (`0x58003`, `0x58020`, `0x58024`), `XamEnumerate`, `XamUserReadProfileSettings` | Sincronizado em tempo real com o SQLite do Hub (`127.0.0.1`). Exibe `Amigos N 👤` e `Mensagens M ✉` diretamente dentro do **`hud.xex` (`Painel Xbox`)** e no cabeçalho `MiniGamerCardScene` (`👤 N  ✉ M  GS Ⓖ`) | Original (`hud.xex` + `dash.xex`) + Infraestrutura Universal Live |
| **Configurações → Perfil** | `XamShowGamerCardUI` (`user 0`, próprio XUID) | **Pass-through nativo** (traduz `onlineXuid → localXuid`) diretamente para **`gamerprofile.xex`** original (`Editar Perfil`, **`Personalizar Avatar` → `AvatarEditor.xex` 3D**, `Imagem de Jogador`, `Lema`, `Bio`). | **100% Original Retail (`gamerprofile.xex` + `AvatarEditor.xex`)** |
| **Configurações → Preferências → Status Online** | `XamSetUserPresetPresenceState` (`0x214`) | Executa original + sincroniza imediatamente `Online / Ocupado / Ausente / Aparecer Offline` com `POST /api/v1/console/presence` e propaga para peers LAN pareados. | Original (`hud.xex`) + Sync Universal Live |
| **Amigos (e Rede Local LAN)** | `XamShowFriendsUI`, `XamShowFriendsUIp`, `XamShowFriendRequestUI`, `XamUserAreUsersFriends`, `XMsgInProcessCall(0x58020)` + `XamEnumerate` | Abre `RunFriendsBlade` (`Amigos`) / `RunFriendRequestsBlade` via `XamShowMessageBoxUI`/`XamShowKeyboardUI` reais em PT-BR nativo (sem branding paralelo): lista amigos locais e LAN, presença, **Comparar Jogos / Conquistas** (`RunCompareAchievementsBlade` via `/api/v1/console/achievements/compare`), **Enviar Mensagem**, **Convidar p/ Party**, **Remover Amigo**, **Bloquear Usuário** e acesso integrado a **`Rede Local (LAN)`** (PIN 6 dígitos / Pareamento). | Módulo independente Universal Live (substitui `Guide.Friends.xex` ausente no USB 17559) |
| **Grupo (Party)** | `XamShowPartyUI`, `XamShowPartyInviteUI` | Abre **`RunPartyBlade`** (`Grupo (Party)`) dedicado (até **8 jogadores**, criar Grupo, convidar amigos locais/LAN, aceitar/recusar convites, transferir liderança, expulsar membro, sair). Declara explicitamente: *Chat de Voz (XHV/VoIP): indisponível no Xenia*. | Módulo independente Universal Live (SQLite v9 + LAN HMAC) |
| **Avisos & Atividades (Beacons)** | `XamShowBeaconsUI` | Abre **`RunBeaconsBlade`** (`Feed de Atividades`) dedicado: visualizar sinalizadores ativos + feed de atividades (`avatar_updated`, `beacon`, `achievement`), ativar sinalizador com mensagem via teclado virtual do Xbox 360 e limpar sinalizador. | Módulo independente Universal Live (substitui `Guide.Beacons.xex` ausente no USB 17559) |
| **Mensagens / Bate-papo** | `XamShowMessagesUI`, `XamShowMessagesUIEx`, `XamShowMessageComposeUI`, `XamShowQuickChatUI`, `XMsgInProcessCall(0x58024)` | Abre caixa de entrada (`Mensagens`) e composição de texto via teclado virtual real (`vk.xex` / `XamShowKeyboardUI`), persistido em SQLite, sincronizado via LAN HMAC e atualizando instantaneamente o contador `✉ M` ao marcar mensagens como lidas. | Módulo independente Universal Live (substitui `Guide.ChatAndMessenger.xex` ausente no USB 17559) |
| **Conquistas** | `XamShowAchievementsUI` (`0x2C5`), `XamShowNuiAchievementsUI` (`0x46E`), `XMsgStartIORequest(0xFB, 0x000B0008)` | **Pass-through nativo** para o **`gamerprofile.xex` Retail 17559 original** (jogos jogados, progresso, conquistas bloqueadas/desbloqueadas, descrições, Gamerscore e ícones PNG originais). Desbloqueios reais in-game gravam GPDs nativos, exibem o toast 608×90 único do `xam.xex` e sincronizam com a Universal Live via outbox offline durável (`uch_achievement_outbox.jsonl`) + validação autoritativa SPA/GPD. | **100% Original Retail (`gamerprofile.xex` + `xam.xex`) + Sync Universal Live** |
| **Loja Xbox / Downloads** | `XamShowMarketplaceUI`, `XamShowMarketplaceUIEx`, `XamShowMarketplaceDownloadItemsUI` | Catálogo local independente (`Loja Xbox`, `127.0.0.1`), downloads resumíveis com SHA-256 e instalação segura com backup prévio. | Módulo independente Universal Live |
| **Entrar no Xbox Live (quando desconectado)** | `XamUserLogon`, `XamShowLiveSignupUI`, `XamShowLiveUpsellUIEx` | Autentica sessão Bearer local contra o Hub (eliminando erro Microsoft `d000000f`) e abre o menu nativo `Conta e Rede`. | Infraestrutura Universal Live |
| **Aba `social` do Metro 17559 (`dash.xex` / `soclua`)** | `XamUserReadProfileSettings[Ex]` (`0x219`/`0x22A`), `XamQueryLiveHiveA` (`UchSocialFriendCount`), `XamShowPartyInviteUI` (`Amigos`), `XamShowPartyUI` (`Feed de Atividades`), `XamLaunchAvatarEditor` (`Loja Xbox Avatar`) | Preserva integralmente a cena Retail 17559 (`socxzp`/`soclua`): renderiza Avatar 3D + Gamertag + `Gamerscore Ⓖ` (glifo nativo via `.xttp`) + grade 3×3 (`MeSlotScene`), atualiza o badge numérico real no tile verde `Amigos`, oculta o banner offline quando conectado e abre `RunFriendsBlade`, `RunBeaconsBlade` e `AvatarEditor.xex` diretamente pelo controle. | **Original Retail (`dash.xex`) + Infraestrutura Universal Live (patch apenas em RAM)** |

---

## 2. Notificações Nativas do Xbox 360 (`XNotifyQueueUI` `0x290`)

Apenas notificações naturais de console — amigo online (`"{gamertag} está online"`, `notifyType = 0`), pedido de amizade, mensagem recebida, **convite de Grupo (Party)**, **Prêmio de Avatar (`XUserAwardAvatarAssets`)**, conquista desbloqueada e reconexão após queda — são entregues pelo componente nativo de toast do `hud.xex`/`xam.xex` (`XNotifyQueueUI` ordinal `0x290`). Toasts técnicos de infraestrutura (como boas-vindas de conexão do Hub ou canal local de TU) foram removidos para preservar 100% da naturalidade do Xbox 360.

---

## 3. Segurança, Privacidade e Isolamento de Rede

- **Loopback Estrito:** `uch_live_bridge` rejeita qualquer URL fora de `127.0.0.1`, `localhost` ou `::1`.
- **Token Privado de Processo:** `UCH_LIVE_BRIDGE_TOKEN` trafega apenas via variável de ambiente privada (nunca em argumentos de linha de comando, nunca impresso em `xenia.log`).
- **Zero Chamadas Microsoft:** Nenhum módulo do Guide (`hud.xex`, `gamerprofile.xex`, `Xam.Community.xex`) envia tráfego para servidores oficiais da Microsoft; todas as requisições HTTP bloqueadas ou redirecionadas são contabilizadas em `/api/v1/console/network-audit`.

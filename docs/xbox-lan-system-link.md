# Universal Live Takeover, LAN Network, Xbox Guide Online & System Link Multiplayer (Fases 5, 5.1 e 6)

Este documento descreve a arquitetura, o protocolo de segurança, o **Universal Live Takeover no Dashboard Metro 17559 (`dash.xex`)** (Fase 6), o **estado online centralizado do Xbox Guide 17559**, a camada **XNet / System Link** no fork do Xenia, a matriz honesta de compatibilidade e o guia prático de configuração em rede local (LAN) entre dois ou mais PCs executando **Universal Console Hub**.

> **Regras Inegociáveis**: Zero conexão com servidores oficiais da Microsoft Xbox Live, zero login Microsoft, zero binários de emulador ou ativos proprietários/copyrighted versionados no repositório Git. Toda a experiência social, de conteúdo dinâmico EPIX, de pareamento LAN e de sessões acontece **dentro do Xbox 360 emulado** (Dashboard Metro 17559 + Xbox Guide `hud.xex`), controlada integralmente pelo controle Xbox 360. Para a matriz completa da Fase 6, consulte também [UNIVERSAL_LIVE_COMPATIBILITY_MATRIX.md](./UNIVERSAL_LIVE_COMPATIBILITY_MATRIX.md) e [ADR 0010](./adr/0010-phase6-universal-live-takeover.md).

---

## 1. Arquitetura Multi-Instância (Hub-to-Hub LAN + XSession Multiplayer + UDP Relay + System Link)

Cada computador executa sua própria instalação independente do **Universal Console Hub**, com banco de dados SQLite próprio (`v12`, `66` tabelas `STRICT`), identidade LAN própria (`installation_id` + MAC `02:36:xx:xx:xx:xx`), **UDP Relay integrado (`UCHR`, porta padrão `36093`)** e processo próprio do `xenia_canary.exe`. As instâncias **nunca compartilham banco de dados**.

```
+----------------------------------------------+         +----------------------------------------------+
|                  PC A (Hub A)                |         |                  PC B (Hub B)                |
|                                              |         |                                              |
|  Xbox 360 Dashboard / Guide / Game           |         |  Xbox 360 Dashboard / Guide / Game           |
|    └─ Xenia Guide HUD + uch_live_bridge      |         |    └─ Xenia Guide HUD + uch_live_bridge      |
|         ├─ HTTP Loopback (Bearer SHA-256)    |         |         ├─ HTTP Loopback (Bearer SHA-256)    |
|         │    http://127.0.0.1:36090          |         |         │    http://127.0.0.1:36090          |
|         └─ uch_xnet_lan (70+ NetDll_* hooks) |         |         └─ uch_xnet_lan (70+ NetDll_* hooks) |
|              ├─ VDP/UDP Game Port :1000    <===========+===========> :1000  VDP/UDP Game Port (QNet)  |
|              ├─ System Link UDP   :3074    <===========+===========> :3074  System Link UDP           |
|              └─ UDP QoS Responder :3174    <===========+===========> :3174  UDP QoS Responder         |
|                                              |         |                                              |
|  Universal Console Hub (Rust / SQLite v12)   |         |  Universal Console Hub (Rust / SQLite v12)   |
|    ├─ Local Console API  127.0.0.1:36090     |         |    ├─ Local Console API  127.0.0.1:36090     |
|    ├─ UDP Discovery      239.255.36.92:36092 <=========> 239.255.36.92:36092 UDP Discovery            |
|    ├─ UDP Relay (UCHR)   0.0.0.0:36093     <===UCHR====> 0.0.0.0:36093       UDP Relay / NAT Fallback |
|    └─ LAN Peer HTTP API  0.0.0.0:36091     <===HMAC====> 0.0.0.0:36091       LAN Peer HTTP API        |
+----------------------------------------------+         +----------------------------------------------+
```

---

## 2. Protocolo Hub-to-Hub LAN e Segurança

### 2.1 Descoberta Automática na LAN (`UDP 36092`)
- **Multicast**: grupo `239.255.36.92:<discovery_port>` (`SO_REUSEADDR` habilitado).
- **Broadcast / Loopback**: fallback automático para `255.255.255.255:<discovery_port>` e `127.0.0.1:<discovery_port>` (permitindo testes multi-instância no mesmo PC).
- **Beacon**: JSON enxuto contendo apenas metadados públicos de descoberta (`installationId`, `displayName`, `lanHttpPort`, `systemLinkUdpPort`, `localMacHex`, `activeGamertag`, `activeXuid`, `presenceState`, `currentGameTitle`, `currentTitleIdHex`). Nenhum segredo ou token é transmitido por UDP.

### 2.2 Pareamento Mútuo com PIN de 6 Dígitos (`POST /api/v1/lan/pair/request`)
1. Cada Hub gera e persiste um **PIN de 6 dígitos** (`xbox_lan_identity.pairing_code`), visível no console em **Xbox Guide → Join Xbox Live → Mais Opções → LAN & Sessões → Rede LAN & Pareamento** (e rotacionável a qualquer momento).
2. Ao iniciar o pareamento a partir do PC A informando o PIN exibido no PC B:
   - Um PIN incorreto é rejeitado imediatamente com `HTTP 400 Bad Request`.
   - Com o PIN correto, ambos os Hubs derivam um segredo compartilhado de 256 bits via HMAC-SHA256 (`derive_pair_shared_secret`) e emitem tokens de sessão com expiração (`X-UCH-Session-Token`), marcando o peer como `trust_status = 'paired'` nos dois bancos SQLite independentes.

### 2.3 Autenticação em 4 Fatores nas Rotas `/api/v1/lan/sync/*` e `/api/v1/lan/pair/revoke`
Toda requisição Hub-to-Hub autenticada deve carregar e passar por 4 verificações simultâneas:
1. **`X-UCH-Peer-Id`**: deve corresponder a um peer cadastrado com `trust_status = 'paired'`.
2. **`X-UCH-Session-Token`**: token válido e não expirado emitido para o peer.
3. **`X-UCH-Timestamp` + `X-UCH-Nonce`**: timestamp UTC dentro da janela de tolerância (±120s) e nonce inédito registrado em `xbox_lan_sync_nonces` (reuso retorna **`409 Conflict`** — proteção anti-replay).
4. **`X-UCH-Signature`**: assinatura **RFC 2104 HMAC-SHA256** comparada em tempo constante (`constant_time_eq`) sobre:
   ```
   <HTTP_METHOD>\n<REQUEST_PATH>\n<TIMESTAMP>\n<NONCE>\n<SHA256_HEX(BODY)>
   ```

### 2.4 Rotas da API LAN (`0.0.0.0:36091`) e da API Local do Console (`127.0.0.1:36090`)
- **LAN Peer Server (`0.0.0.0:36091`)**:
  - `GET /api/v1/lan/health` — metadados públicos de identidade LAN.
  - `POST /api/v1/lan/pair/request` — handshake mútuo com validação de PIN de 6 dígitos.
  - `POST /api/v1/lan/pair/revoke` — revogação autenticada do pareamento.
  - `POST /api/v1/lan/sync/presence` — atualização de presença, jogo e `titleIdHex`.
  - `POST /api/v1/lan/sync/friend-request` & `POST /api/v1/lan/sync/friend-response` — pedidos de amizade cross-Hub e aceite/recusa mútuos.
  - `POST /api/v1/lan/sync/message` — entrega de mensagens diretas cross-Hub + geração de notificação nativa `XNotifyQueueUI`.
  - `POST /api/v1/lan/sync/session` & `POST /api/v1/lan/sync/session-invite` & `POST /api/v1/lan/sync/session-invite-response` — sincronização de sessões LAN/System Link e convites.
  - `POST /api/v1/lan/sync/reconcile` — reconciliação sob demanda de estado entre peers pareados.
- **Console Bridge Loopback (`127.0.0.1:36090`)**:
  - `GET /api/v1/console/connection-state` — fonte única de verdade do estado conectado/offline do Universal Xbox Live (incluindo `onlineXuid` determinístico independente `00090000...`, contagem de peers pareados e amigos online), também embutido em `GET /api/v1/console/bootstrap`.
  - `GET /api/v1/console/lan/peers`, `POST /api/v1/console/lan/pair`, `POST /api/v1/console/lan/revoke`, `POST /api/v1/console/lan/rotate-pin`, `POST /api/v1/console/lan/reconcile`.
  - `POST /api/v1/console/sessions/join`, `POST /api/v1/console/sessions/leave`, `POST /api/v1/console/sessions/invite/respond`.
  - `GET /api/v1/console/systemlink/peers`, `POST /api/v1/console/systemlink/announce`, `POST /api/v1/console/systemlink/telemetry` (persistência de telemetria de pacotes/QoS em `xbox_live_network_logs`).
  - Endpoints existentes (`/bootstrap`, `/friends`, `/messages`, `/sessions`, `/notifications`, `/presence`) fazem merge automático de dados locais + remotos LAN.

---

## 2.5 Estado Online Centralizado do Xbox Guide 17559 (Fase 5.1)

A partir da Fase 5.1, tanto o **Xbox Guide Retail 17559 (`hud.xex`)** quanto os jogos compartilham uma fonte única de verdade (`XboxLiveConnectionState` no Hub Rust ↔ `UchConnectionState` no Xenia):
- **Sem perfil ou com Hub desconectado**: `hud.xex` exibe coerentemente o estado desconectado (`Sign In` ou `Join Xbox Live`), sem simular conexão e sem travar.
- **Com perfil autenticado e Hub conectado**: `hud.xex` (isolado estritamente em `IsHudSystemModule` para que `Xam.Community.xex` e `dash.xex` nunca tentem contactar servidores Microsoft ou disparar `d000000f`) recebe:
  - `XamUserGetSigninState(0) = 2` (`SignedInToLive`) com debounce anti-flap de sign-out;
  - `XamUserGetXUID(0, mask=4)` preservado como `0x80070525` (`E_NO_SUCH_USER` — não-Guest), fornecendo o XUID online independente `00090000...` exclusivamente em `mask=2` (`ONLINE_ONLY`) e `XamUserGetSigninInfo`;
  - `XMsgInProcessCall(0xFC, 0x58003) = 0x001510F0` (`XONLINE_S_LOGON_CONNECTION_ESTABLISHED`) e `XamUserIsOnlineEnabled(0) = 1`.
- **Resultado visual comprovado ao vivo**: o **Xbox Guide 17559 original** exibe nativamente **`Friends`**, **`Party`**, **`Messages`**, **`Beacons & Activity`** e **`Chat`** (sem `"Join Xbox Live"` / `"Connect to Xbox Live"`), e selecionar **`Friends`** no Guide abre diretamente a blade nativa **`Universal Xbox Live - Amigos`** com os amigos LAN pareados. Ao encerrar o Hub em execução, o Guide reverte para `Join Xbox Live`; ao reiniciar o Hub, o Xenia reconecta automaticamente com toast nativo **`Universal Xbox Live reconectado`** e restaura o Guide conectado.

---

## 3. Camada XNet e System Link no Xenia (`uch_xnet_lan.{h,cc}`)

### 3.1 Cobertura Dupla LLE (`xam.xex`) + HLE (`xam_net.cc` / `xsocket.cc`)
Sob o Dashboard Retail 17559 com `lle_xam = "SYS:\\xam.xex"`, os jogos vinculam `NetDll_*` diretamente à `xam.xex` carregada em LLE. Para garantir funcionamento tanto em LLE quanto em HLE:
- **`uch_live_bridge.cc`** arma **59 hooks `NetDll_*`** (`HookKind::kXNetLanDispatch`, incluindo `WSAEnumNetworkEvents`) em módulos de jogo (`is_game && --uch_xnet_lan_enabled=true`), totalizando **74 hooks** em títulos como `Minecraft` (`584111F7`), além de 29 hooks em `dash`, 17 em `hud` (28 com `--uch_live_trace_hud=true`), 9 em `signin` e 9 em `Xam.Community`.
- **`uch_xnet_lan.cc` (Endurecimento Fase 5.1)**: corrigidos 5 bugs reais de rede (`FillGuestFromAddr` consultando `hub_peers` antes de `XNetXnAddrToInAddr`, `HleXNetQosLookup` resolvendo MACs `abEnet` e IPs virtuais `10.36.x.y` em `cxna` e `cina`, `NetDll_getsockname` para sockets UDP implícitos, `NetDll_WSAWaitForMultipleEvents` com polling ativo `::select` em fatias de 15ms + `NetDll_WSAEnumNetworkEvents`, e broadcast fan-out em loopback para testes multi-instância no mesmo host), além de telemetria estruturada `[UCH-XNet-PKT]` (`--uch_xnet_log_packets=true`) e envio para `/api/v1/console/systemlink/telemetry`.
- **`xam_net.cc`** e **`xsocket.cc`** também delegam para `uch_xnet_lan` quando `uch_xnet_lan_enabled=true`, corrigindo a conversão big-endian de IPv4/porta em `XSocket::SendTo` e implementando `NetDll_WSARecvFrom` real.

### 3.2 Recursos Implementados em `uch_xnet_lan`
- **Identidade de Rede Real**: `XNetStartup` obtém o IPv4 real da interface LAN ativa, faz parse do `localMacHex` (formato `XX:XX:XX:XX:XX:XX`) vindo do Hub para `XNADDR::abEnet` e abre o responder UDP QoS em `0.0.0.0:<sl_port + 100>`.
- **Separação Dashboard vs. Jogo em `XNetGetTitleXnAddr`**:
  - No Dashboard (`0xFFFE07D1`), retorna `ETHERNET | STATIC` (sem `ONLINE/DNS/GATEWAY`) para que `signin.xex` jamais tente autenticação automática nos servidores da Microsoft (eliminando `"Your console can't connect to Xbox Live"` e `Status Code: d000000f`).
  - Dentro de jogos (`title_id != 0xFFFE07D1`), retorna `ETHERNET | STATIC | GATEWAY | DNS | ONLINE`.
- **Virtualização de Porta System Link & Broadcast Fan-Out**:
  - Jogos Xbox 360 enviam broadcasts System Link para a porta lógica `3074` (ou configurada via `XNetSetSystemLinkPort`, como `1000`).
  - O motor virtualiza a porta lógica para a porta real do processo (`--uch_xnet_system_link_port`, padrão `3074`; ex.: `30750` e `30751` em testes no mesmo PC) e replica pacotes de broadcast (`255.255.255.255` / `INADDR_BROADCAST`) em unicast direto para cada `(lastIp, systemLinkUdpPort)` retornado por `/api/v1/console/systemlink/peers`, além do broadcast LAN real.
- **Chaves, NAT Virtual & QoS Real**:
  - `XNetCreateKey` (CSPRNG), `XNetRegisterKey` / `XNetReplaceKey` / `XNetUnregisterKey`.
  - Mapeamento NAT virtual `10.36.x.y` (`XNetXnAddrToInAddr`, `XNetInAddrToXnAddr`, `XNetUnregisterInAddr`, `XNetInAddrToString`, `XNetConnect`, `XNetGetConnectStatus`).
  - `XNetQosListen`, `XNetQosLookup`, `XNetQosRelease` com sondas UDP reais e medição de RTT em milissegundos.
- **Tabela Winsock2 UDP / VDP / TCP**:
  - `WSAStartup`, `WSACleanup`, `socket` (incluindo protocolo VDP `254` sobre UDP com cabeçalho de 2 bytes de comprimento de dados), `closesocket`, `bind`, `connect`, `listen`, `accept`, `setsockopt`, `getsockopt`, `ioctlsocket`, `getsockname`, `getpeername`, `send`, `sendto`, `WSASendTo`, `recv`, `recvfrom`, `WSARecvFrom`, `select`, `WSAEventSelect`, `WSACreateEvent`, `WSACloseEvent`, `WSASetEvent`, `WSAResetEvent`, `WSAWaitForMultipleEvents`, `WSAGetLastError`, `WSASetLastError`.

---

## 4. Matriz Honesta de Compatibilidade (Fases 5 e 5.1)

| Recurso | Camada Automatizada (Rust/Vitest/E2E) | Ao Vivo — 2 Processos Mesmo PC | Ao Vivo — 2 PCs Físicos na LAN |
|---|---|---|---|
| Estado centralizado `/connection-state` + XUID online independente `00090000...` | ✅ Verificado (`phase51_centralized_connection_state_lifecycle_and_systemlink_telemetry`) | ✅ Verificado (pré-perfil, autenticado, desconexão e reconexão) | ⏳ Pronto; depende de 2º PC físico |
| Xbox Guide Retail 17559 (`hud.xex`) em estado **ONLINE** (`Friends`, `Party`, `Messages`, `Beacons & Activity`, `Chat`) | — (GUI real do emulador) | ✅ Verificado ao vivo + PNGs (`phase51_final_01/05/15`), zero `d000000f` | ⏳ Pronto; depende de 2º PC físico |
| Abertura da blade nativa `Universal Xbox Live - Amigos` a partir de `Friends` no Guide | — (GUI real do emulador) | ✅ Verificado ao vivo + PNG (`phase51_final_02/03`, `BetaLive360 [online] 350G`) | ⏳ Pronto; depende de 2º PC físico |
| Transição coerente Hub desconectado (`Join Xbox Live`) ↔ Hub reiniciado (`Universal Xbox Live reconectado` + Guide ONLINE) | ✅ Verificado (estado HTTP/SQLite) | ✅ Verificado ao vivo + PNGs (`phase51_final_10/13/15`) | ⏳ Pronto; depende de 2º PC físico |
| Descoberta automática UDP multicast/broadcast | ✅ Verificado (`xbox_lan_network_integration.rs`) | ✅ Verificado (`2x universal-console-hub.exe`) | ⏳ Pronto; depende de 2º PC físico |
| Pareamento mútuo PIN 6 dígitos + rejeição PIN inválido (`400`) | ✅ Verificado | ✅ Verificado (HTTP 400 + pareamento OK) | ⏳ Pronto; depende de 2º PC físico |
| HMAC-SHA256 + Token expirável + Anti-replay (`409`) + Revogação | ✅ Verificado (Testes A–E) | ✅ Verificado | ⏳ Pronto; depende de 2º PC físico |
| Pedidos de amizade & aceite mútuo cross-Hub | ✅ Verificado | ✅ Verificado + toast `XNotifyQueueUI` | ⏳ Pronto; depende de 2º PC físico |
| Mensagens diretas cross-Hub com toast nativo no Xbox 360 | ✅ Verificado | ✅ Verificado + PNG (`Mensagem LAN de BetaLive360: Guia Online 5.1`) | ⏳ Pronto; depende de 2º PC físico |
| Presença em tempo real (`playing` / `in_dashboard`) sem sobrescrita | ✅ Verificado | ✅ Verificado (`2x xenia_canary.exe` + Minecraft) | ⏳ Pronto; depende de 2º PC físico |
| Sessões LAN & Convites no Xbox Guide (Criar / Entrar / Sair / Aceitar) | ✅ Verificado | ✅ Verificado (API + blades nativas) | ⏳ Pronto; depende de 2º PC físico |
| Camada XNet / VDP / QoS + `XSession*` (`0xFB`) + Convites (`0xFC/58023`) + UDP Relay `UCHR :36093` | ✅ Compilado Release (`/WX`, 0 warnings) + `xbox_multiplayer_integration.rs` + `universal_live_udp_relay` (`2/2`) | ✅ **VALIDADO AO VIVO em 2× `xenia_canary.exe` + 2× `universal-console-hub.exe` em *Minecraft: Xbox 360 Edition* (`584111F7`)**: `XSessionCreate`, `232B` QoS `GameSessionData`, `XSessionSearchByIDs`, `4/4 QOS_REPLY 1ms`, **`4.016` pacotes VDP porta `1000` sem perda** (`tx=1029 rx=979` ↔ `tx=979 rx=1029`), `joinState=connected` (`2/8`), **ambos os jogadores juntos no mesmo mundo 3D e na lista `"Jogadores no jogo"`** com `FAULTS=0` (`etapa4_minecraft_*.png`) | ⏳ Pronto (portas `1000`, `3074`, `3174`, `36091`, `36092`, `36093`); aguarda teste de campo em 2 PCs físicos |
| **Call of Duty: Black Ops III (`4156091D`)** | — | ⚠️ Testado ao vivo em 2 instâncias (`bind logical=1000 → os=28676/28677`, `FAULTS=0`): bloqueado na versão base por gate obrigatório de atualização Xbox Live / Compatibility Pack + servidor proprietário Demonware LSP (`etapa4_cod_bo3_mandatory_update_proof.png`) | ❌ Bloqueado na versão base por Demonware LSP / Compatibility Pack |
| **Call of Duty: BO2 (`415608C3`), MW3 (`415608CB`), BO1 (`41560855`), MW2 (`41560817`)** | ✅ Transporte System Link (portas `1000`/`3074`, QoS, `WSARecv`/`WSASend`, `XNetTsAddrToInAddr` offline limpo) implementado em `uch_xnet_lan` | ⏳ ISOs não disponíveis neste ambiente — System Link preparado; matchmaking ranqueado depende de servidores proprietários Demonware LSP | ⏳ Aguarda validação com ISOs legais do usuário em System Link |

---

## 5. Guia de Configuração e Teste em 2 PCs na LAN

### 5.1 Portas no Firewall do Windows (Perfil Privado / LAN)
Nos dois computadores na mesma sub-rede (ex.: `192.168.1.x`), libere as seguintes portas de entrada no Firewall do Windows Defender:

| Porta | Protocolo | Serviço |
|---|---|---|
| `36091` | TCP | API HTTP Hub-to-Hub LAN autenticada por HMAC-SHA256 |
| `36092` | UDP | Descoberta automática LAN (`239.255.36.92` multicast + broadcast) |
| `36093` | UDP | UDP Relay embutido `UCHR` (`UCH_RELAY_PORT`, fallback/NAT traversal) |
| `1000` | UDP | Tráfego VDP/UDP de jogos QNet / Xbox Live (ex.: *Minecraft 584111F7*, *Call of Duty* VDP) |
| `3074` | UDP | Tráfego System Link UDP/VDP do Xbox 360 (`--uch_xnet_system_link_port`) |
| `3174` | UDP | Responder UDP QoS (`sl_port + 100`) |

> A porta `36090/TCP` permanece vinculada exclusivamente a `127.0.0.1` e **nunca** deve ser exposta na rede.

### 5.2 Pareamento Diretamente Dentro do Xbox 360 (Controle)
1. Inicie o **Universal Console Hub** e abra o **Xbox 360** nos dois PCs.
2. No PC B, abra o **Xbox Guide** (botão Guide do controle) → **Amigos** → **Rede Local (LAN)** e anote o **PIN de 6 dígitos**.
3. No PC A, abra o mesmo menu **Rede Local (LAN)**: o PC B aparecerá listado automaticamente como `[DESCOBERTO]`.
4. Selecione **Parear Peer**, digite o PIN de 6 dígitos usando o teclado virtual nativo do Xbox 360 (`vk.xex` / `XamShowKeyboardUI`) e confirme.
5. Ambos os consoles exibirão **`[PAREADO/ON]`** e começarão a sincronizar presença, pedidos de amizade, mensagens, avatares 3D (`1000 B`), Parties, sessões `XSession` e convites de jogo automaticamente com notificações nativas (`XNotifyQueueUI`).

### 5.3 Executando 2 Instâncias Independentes no Mesmo PC (Desenvolvimento / Diagnóstico)
Use variáveis de ambiente para isolar diretórios de dados e portas sem alterar sua instalação pessoal:

```powershell
# Terminal 1 — Instância A
$env:UCH_DATA_DIR="C:\temp\uch_a"; $env:UCH_HTTP_PORT="36790"; $env:UCH_LAN_PORT="36791"
$env:UCH_DISCOVERY_PORT="36792"; $env:UCH_RELAY_PORT="36793"; $env:UCH_SYSTEM_LINK_PORT="30750"; $env:UCH_HUB_NAME="Hub-Alpha"
.\src-tauri\target\release\universal-console-hub.exe

# Terminal 2 — Instância B
$env:UCH_DATA_DIR="C:\temp\uch_b"; $env:UCH_HTTP_PORT="36890"; $env:UCH_LAN_PORT="36891"
$env:UCH_DISCOVERY_PORT="36792"; $env:UCH_RELAY_PORT="36893"; $env:UCH_SYSTEM_LINK_PORT="30751"; $env:UCH_HUB_NAME="Hub-Beta"
.\src-tauri\target\release\universal-console-hub.exe
```

---

## 6. Validação em Campo (2 PCs Físicos — LAN & Internet) e Alternativas de Voz

### 6.1 Pareamento entre PCs via Interface do Hub ou Script de Diagnóstico
1. Abra **Universal Xbox Live → Rede & API** nos dois PCs para visualizar seu IP local, revelar/rotacionar o PIN de 6 dígitos (TTL de 10 minutos, proteção contra força bruta `429 Retry-After`), configurar `Public Relay Endpoint` (`host:36093`) / `Public Hub Endpoint` (`https://...`) para jogos pela Internet e executar **Diagnóstico de Rede** ou **Field Test (Relay + HMAC)**.
2. Para validação automatizada de campo entre dois PCs físicos (sem vazar PINs ou tokens), execute:
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/uch_field_test_multiplayer.ps1 -PeerHost <IP_OU_HOSTNAME_DO_OUTRO_PC>
```
3. Para teste prolongado de estabilidade (10, 30 ou 60 minutos) de *Minecraft* em duas instâncias locais:
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/uch_minecraft_soak_test.ps1 -DurationMinutes 10
```

### 6.2 Limitações Conhecidas e Transparência Técnica

1. **Minecraft (`584111F7`) vs. Call of Duty (Demonware LSP)**:
   - **Minecraft: Xbox 360 Edition (`584111F7`)** usa puramente `XSession*` + `XFriends` + `XNet` QoS (`232 B`) + VDP porta `1000` (sem servidor proprietário de terceiros) e foi **validado ao vivo em 2 instâncias locais por 10 minutos contínuos (`20/20` amostras, `0` falhas, zero memory leak) + convite ao vivo (`XN_LIVE_INVITE_ACCEPTED`)**.
   - **Call of Duty: Black Ops III (`4156091D`)** no disco retail base não possui mapas `.ff` jogáveis de MP/Zombies (exige Compatibility Packs 1–4 + TU0 fornecidos legalmente pelo usuário) e matchmaking online exige servidores Demonware LSP.
   - **Call of Duty BO2 (`415608C3`), MW3 (`415608CB`), BO1 (`41560855`) e MW2 (`41560817`)** possuem modo **System Link** com todos os ganchos `XNet`/`XLiveBase` corrigidos (`XNetReplaceKey`, `XNetServerToInAddr`, `XNetGetConnectStatus`, `FillGuestFromAddr` porta `3074`, `XNetQosServiceLookup`, `XTitleServerCreateEnumerator 0x00058039`), aguardando testes ao vivo com ISOs legais do usuário. Matchmaking ranqueado Xbox Live exige Demonware LSP proprietário (fora de escopo).
2. **Validação em Dois PCs Físicos**: Todo o stack de rede LAN/Internet, `XSession`, `UCHR` Relay (`0x05/0x06` + `AUTH1`), segurança negativa (`10/10`) e soak de 10 min de *Minecraft* foi verificado localmente; o teste final em **dois PCs físicos distintos (LAN e Internet)** permanece como etapa de validação de campo usando `scripts/uch_field_test_multiplayer.ps1`.
3. **Sem Servidores Microsoft / Alternativas Externas para Chat de Voz**: O sistema é 100% independente (`officialMicrosoftLive: false`). Como o chat de voz nativo XHV/VoIP não é emulado no Xenia (`voiceChatSupported: false`), recomenda-se usar **Discord** ou **Mumble** em paralelo enquanto utiliza a Party nativa do console para presença, avatares 3D e convites de sessão.

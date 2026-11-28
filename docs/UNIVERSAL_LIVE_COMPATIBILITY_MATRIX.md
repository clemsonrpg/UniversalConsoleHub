# Matriz Honesta de Compatibilidade — Universal Live Takeover (Fase 6)

Este documento classifica com transparência técnica rigorosa cada subsistema da infraestrutura **Universal Live** do **Universal Console Hub**, separando explicitamente:

1. **Implementado** (código Hub Rust + fork Xenia Canary Guide HUD)
2. **Testado Automatizado** (Camada 1 Unit + Camada 2 Integração Real SQLite/HTTP/LAN + Camada 3 Playwright UI E2E)
3. **Verificado Ao Vivo — Dashboard Metro 17559 (`dash.xex`)**
4. **Verificado Ao Vivo — Xbox Guide Retail 17559 (`hud.xex`)**
5. **Verificado Ao Vivo — Jogos (`Minecraft` `584111F7` + hooks LLE/HLE)**
6. **Verificado Ao Vivo — 2 PCs Físicos na LAN / Pendências Honestas**

> **Regra Inegociável de Honestidade**: Nunca declaramos um recurso como verificado ao vivo em 2 PCs físicos ou in-game quando foi validado apenas em testes automatizados ou em 1 computador. Zero servidores oficiais da Microsoft Xbox Live são utilizados em qualquer fluxo.

---

## 1. Matriz por Subsistema

| Subsistema / Recurso | Implementado | Testes Automatizados | Ao Vivo — Dashboard Metro 17559 (`dash.xex`) | Ao Vivo — Xbox Guide 17559 (`hud.xex`) | Ao Vivo — Jogos (`default.xex`) | Ao Vivo — 2 PCs Físicos / Pendência |
|---|---|---|---|---|---|---|
| **Estado Centralizado de Conexão** (`/api/v1/console/connection-state` ↔ `UchConnectionState`) | ✅ Sim (`xbox_lan.rs`, `xbox_live_http_server.rs`, `uch_live_bridge.cc`) | ✅ Rust Unit + Integração Real (`phase51_*`, `phase6_*`) | ✅ Verificado (Home + 6 abas online) | ✅ Verificado (`Friends`, `Party`, `Messages`, `Beacons & Activity`, `Chat`) | ✅ Verificado (`game=in_game_online`) | ⏳ Pronto; aguarda 2º PC físico |
| **Substituição Integral EPIX do Dashboard Metro 17559** (`dashhome.xml` + tiles PNG RFC 1951 `< 32 KB`) | ✅ Sim (`universal_live_epix.rs`, `uch_xhttp_bridge.cc`, `XamQueryLiveHiveW/A`, `XamVerifyXSignerSignature`) | ✅ Rust Unit (`2` testes EPIX/PNG) + Integração Real (`phase6_*`) | ✅ Verificado ao vivo com evidência ANTES/DEPOIS (`phase6_before_offline_00..01.png` → `phase6_after_v2_00..09.png`, 21/21 HTTP 200 em `127.0.0.1`) | ✅ Coerente com o Dashboard | — (específico de `dash.xex`) | ✅ Independente de 2º PC |
| **Eliminação dos Cards Offline do Metro 17559** (Home *"Connect your Xbox 360..."* e Social *"You're not connected to Xbox Live"*) | ✅ Sim (`Template4HD.xur` dinâmico em `home`, `social`, `games`, `movies & tv`, `apps`; `template6hd.xur` 8/8 em `settings`) | ✅ Validado por assertions XML no Rust | ✅ Verificado visualmente em todas as 6 abas (`phase6_after_v2_00..07.png`) | ✅ Verificado (`phase6_after_v2_09.png`) | — | ✅ Concluído |
| **Camada `NetDll_XHttp*` XDK 360 (18 exports + `CrackUrlW` + `DoWork` async)** | ✅ Sim (`uch_xhttp_bridge.{h,cc}`) | ✅ Compilado Release D3D12 (`/WX`, 0 warnings) + endpoints reais testados em Rust | ✅ Verificado ao vivo (`21–22` chamadas HTTP 200 em `1–7 ms` sobre `127.0.0.1`) | ✅ Sem bloqueios | ✅ 78 hooks armados em módulos de jogo | ✅ Concluído |
| **Isolamento Total da Microsoft (Política 3 Vias + `[UCH-NetAudit]` + `/network-audit`)** | ✅ Sim (`uch_xhttp_bridge.cc` + `xbox_live_http_server.rs`) | ✅ Rust Integração Real (`phase6_*`, `officialMicrosoftLive: false`) | ✅ Verificado ao vivo (`0` conexões externas à Microsoft, `21–22` redirecionadas localmente) | ✅ Verificado (`0` erros `d000000f`) | ✅ Verificado (`0` chamadas externas) | ✅ Concluído |
| **Resiliência Offline ↔ Reconexão Automática (Hub encerrado/reiniciado em execução)** | ✅ Sim (`XN_LIVE_CONNECTIONCHANGED 0x02000001`, `XN_LIVE_LINK_STATE_CHANGED 0x02000003`, debounce anti-flap) | ✅ Rust Integração Real (estado offline/online) | ✅ Verificado ao vivo (`phase6_test_b_00` ONLINE → `01` OFFLINE coerente sem crash → `03` ONLINE reconectado) | ✅ Verificado ao vivo (`phase6_test_b_03.png` ONLINE após reconexão + Fase 5.1 `Join Xbox Live` ↔ reconectado) | ✅ Mantém estabilidade sem crash | ✅ Concluído |
| **Identidade Universal, Gamertag, XUID Online Independente (`00090000...`), Gamerscore & Gold Virtual** | ✅ Sim (SQLite v7, Bearer SHA-256 via `UCH_LIVE_BRIDGE_TOKEN`) | ✅ Rust Unit + Integração Real + Vitest + Playwright | ✅ Verificado nos tiles do Metro (`CLEMSON RPG 500G \| AUTENTICADO \| GOLD VIRTUAL`) e toast nativo | ✅ Verificado no cabeçalho e menu do Guide | ✅ `XamUserGetSigninState=2`, `XamUserCheckPrivilege`, `XamUserGetXUID(mask=2)` | ✅ Concluído |
| **Hub-to-Hub LAN (Descoberta UDP `36092`, PIN 6 dígitos, HMAC-SHA256, Anti-Replay `409`)** | ✅ Sim (`xbox_lan_network.rs`, `xbox_lan_service.rs`, `Migration 0007`) | ✅ Rust Integração Real (2 Hubs independentes, Testes A–E) | ✅ Verificado ao vivo no Teste C (`PEERS: 1 (1 ON) \| SESSOES: 1 \| UDP 30850 \| PIN LAN \| HMAC`) | ✅ Blade nativa `Rede LAN & Pareamento` | ✅ Sincroniza `/systemlink/peers` | ⏳ Validado em 2 instâncias no mesmo PC; aguarda 2º PC físico |
| **Social Cross-Hub (Amigos, Pedidos, Aceite, Mensagens & Presença em Tempo Real)** | ✅ Sim (`/friends`, `/messages`, `/presence/friends`, `/party`) | ✅ Rust Integração Real (2 Hubs) + Vitest + Playwright | ✅ Verificado ao vivo no Teste C (`AMIGOS: 1 MSGS: 1 LAN: 1`, `ONLINE: PLAYERTWOLAN` nos tiles do Metro!) | ✅ Blade nativa `Amigos` / `Mensagens` + toasts `XNotifyQueueUI` | ✅ Presença `playing` preservada (`Jogando Minecraft`, `584111F7`) | ⏳ Validado em 2 instâncias no mesmo PC; aguarda 2º PC físico |
| **Universal Marketplace Legal & Canal Local de Title Updates (SHA-256 + Backup)** | ✅ Sim (`xbox_connected_service.rs`, `/universal-live/catalog`) | ✅ Rust Integração Real (Range/SHA-256/rejeição de corrupção) + Vitest | ✅ Tile dinâmico (`MARKETPLACE: 8 ITENS LEGAIS \| COROA VIRTUAL GOLD \| SHA-256 \| 127.0.0.1`) + toast nativo de TU local (`phase6_test_d2_04.png`) | ✅ Blade nativa `Marketplace` | — | ✅ Nunca distribui jogos comerciais/ROMs/firmware |
| **Conquistas XDBF / GPD Reais & Notificações Nativas (`XNotifyQueueUI`)** | ✅ Sim (`xenia_gpd_reader.rs`, `achievement_manager.cc`) | ✅ Rust Unit + Integração Real + Vitest + Playwright | ✅ Toasts nativos (`Universal Xbox Live: clemson rpg conectado (500G)`, TU local, mensagens LAN) | ✅ Conquistas & Perfil no Guide | ✅ Hook `AchievementManager::EarnAchievement` armado | ✅ Concluído |
| **XNet + System Link UDP/VDP + Responder QoS (`uch_xnet_lan.{h,cc}`, 59 hooks `NetDll_*`)** | ✅ Sim (LLE + HLE + telemetria `[UCH-XNet-PKT]` + `/systemlink/telemetry`) | ✅ Compilado Release (`/WX`, 0 warnings) + `/systemlink/telemetry` SQLite | ✅ `XNetStartup ready` + QoS `:3174` inicializados ao vivo | ✅ Blade `Sessoes & Convites` | ✅ 78 hooks LLE armados em `Minecraft`; sondas UDP `UCHQ`/`UCHR` (`0.74ms`/`0.76ms` RTT) validadas em 2 Xenia no mesmo PC (Fase 5.1) | ❌ **Partida System Link jogável entre 2 PCs físicos** pendente de 2º PC físico + ISO legal com lobby System Link clássico (ex.: *Halo 3*, *CoD*, *Gears*, *Borderlands*) |
| **Xbox Live Matchmaking (`XSession*` / TrueSkill / Leaderboards / XBLA Lobby)** | 🟡 Parcial (`XGI` + `XLiveBase` online state + sessões LAN no Hub) | ✅ Sessões LAN & convites testados em Rust | ✅ Contagem de sessões no Metro | ✅ Blade `Sessoes & Convites` | ❌ Títulos XBLA sem System Link clássico (ex.: *Minecraft*) não possuem matchmaking `XSessionSearch` completo | ❌ Pendente para fase futura |
| **Voice Chat (XHV / VoIP In-Game e Party Voice)** | ❌ Não implementado | — | — | ❌ Item `Chat` visível no Guide Retail, sem transporte de áudio VoIP | ❌ Não suportado no Xenia | ❌ Honestamente fora de escopo / não suportado |
| **Loja Oficial Microsoft / Compras Reais / Assinatura Microsoft / Descriptografia de `Account` Retail** | ❌ Intencionalmente bloqueado/proibido | ✅ Verificado (`officialMicrosoftLive: false`, zero chaves proprietárias) | ❌ Bloqueado | ❌ Bloqueado | ❌ Bloqueado | 🔒 Limite legal e arquitetural permanente |

---

## 2. Evidência das 3 Camadas Automatizadas (Fase 6)

| Camada | Comando Executado | Resultado Observado |
|---|---|---|
| **Estática / Formatação / Lint** | `rustfmt --edition 2021 --check` · `cargo clippy --all-targets -- -D warnings` · `npx.cmd tsc --noEmit` | **0 diffs · 0 warnings · 0 erros** |
| **Camada 1 — Unit (Rust + Frontend)** | `cargo test --lib` · `npm.cmd run test -- --run` | **38/38 Rust Unit** + **44/44 Vitest (18/18 arquivos)** |
| **Camada 2 — Integração Real Backend** | `cargo test --test '*'` (SQLite v7 real + HTTP loopback/LAN real + UDP + processos reais) | **70/70 testes em 20 suítes** |
| **Camada 3 — UI E2E (Playwright, transporte injetado)** | `npm.cmd run test:e2e` | **8/8 cenários Chromium** |
| **Builds Release** | `cmake --build build --config Release --target xenia-app` · `npm.cmd run build` · `cargo build --release --features custom-protocol` | **Release D3D12 Xenia (`/WX`, 0 warnings) + Release Hub compilados** |

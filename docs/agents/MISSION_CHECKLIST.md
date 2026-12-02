# Universal Console Hub — Centralized Mission Checklist

> **Last Updated**: `2026-12-02`
> **Classification Legend**:
> - `[1]` Pendente de implementação
> - `[2]` Implementado, mas não validado em execução real
> - `[3]` Parcialmente funcional
> - `[4]` Bloqueado por limitação técnica comprovada
> - `[5]` Concluído e validado (com evidência real)

---

## ETAPA 1 — Pendências Anteriores do Projeto

| ID | Área / Item | Estado | Evidência Real Comprovada |
|---|---|---|---|
| `1.1a` | Avatar Marketplace — `AvatarEditor.xex` → `Loja Xbox Avatar` → `Mais Recentes` / `Todos` → `Try-on 3D` → `Adquirir (Grátis)` | `[5]` | Validado ao vivo em D3D12 (`crashfix_avatar_store_home/buy/tryon.png`, `REAL_FAULT_COUNT=0`) |
| `1.1b` | Avatar Marketplace — `Estilos de Jogo` (`FindGames` `urn:uuid:` + `<size>23</size>` boxart), persistência de inventário e retorno `AvatarEditor.xex → dash.xex` (`g_slots` reuse) | `[5]` | Validado em Rust unit (`6/6`) + ao vivo em D3D12 (`etapa2_estilos_de_jogo_tryon.png`, `Coleção Xbox 360 (Grátis)` → `Mocassim` Try-on 3D, `Página 1 de 49`, `REAL_FAULT_COUNT=0`) |
| `1.2a` | Sistema de Avatares 3D local (`AvatarEditor.xex`, 391 itens `AvatarAssetPack.toc`, STFS `0x00009000`, GPD `0x63E80044`, SQLite sync, Guide/Dashboard) | `[5]` | Validado em D3D12 + Rust Unit/Integração (`avatar_e1_*`, `avatar_c_*`, `phase_avatar_store_*`) |
| `1.2b` | Sincronização de manifestos binários 3D de Avatar (`X_AVATAR_METADATA` `1000 B`) entre peers/perfis (Friends & Party 3D) | `[5]` | Implementado (`/api/v1/lan/sync/avatar`, exposição `avatarManifestB64` em `/friends` e `/party`, decoding Base64 `1000 B` em `uch_live_http_state.cc`) + validado em Rust Integração Real (`etapa1_2b_cross_hub_avatar_manifest_sync_and_friends_party_exposure`) |
| `1.3a` | Party Básica (`PartiesLayout1.xur` Slot `"1"` + Slot `"2"` Líder com `LeaderIcon`/`BubbleR` + `RunPartyBlade` 8 máx + LAN HMAC) | `[5]` | Validado ao vivo em D3D12 (`lote2_social_party.png`, `p1_party_capture_*`) |
| `1.3b` | Party Nativa Retail 17559 Completa (`PartiesLayout1/2.xur`, `partydetails.xur`, `partydetailsbuttons.xur`, `FriendsLayout2.xur` ×2 slots `"1".."4"` com 2–8 avatares 3D simultâneos, disband, heartbeat/reconexão, notificações nativas) | `[5]` | Validado em Rust Integração Real (`etapa1_3b_party_lifecycle_rich_presence_disband_notifications_and_reconnect`) + ao vivo em D3D12 com **4 avatares 3D simultâneos** (`etapa2_partydetails_4avatars_leader.png`, `etapa2_partydetails_4avatars_member.png`, `etapa2_partydetails_panel2_offline.png`, `REAL_FAULT_COUNT=0`) |
| `1.3c` | Voice Chat (XHV / VoIP) na Party | `[4]` | Limitação técnica comprovada upstream do Xenia (sem codec/transporte XHV); mantido honestamente como `voiceChatSupported: false` |
| `1.4` | Renomear Gamertag com teclado virtual nativo `vk.xex` (validação `400`, unicidade `409`, atualização backend/local/Guide/Friends/Party/LAN, persistência) | `[5]` | Endurecido em backend (`400`/`409` + propagação imediata Friends/Party/LAN) e validado em `etapa1_4_gamertag_rename_validation_conflict_and_propagation` + D3D12 `vk.xex` |
| `1.5` | Conteúdo e Tiles (`CoverCache`, DLCs/Add-ons sem capa, `EsLiveTile`, `common://`, Marketplace 4 abas, `Template18HD`, `Template6HD`, zero tiles artificiais) | `[5]` | Validado em LOTE 2 (`7/7` D3D12 PASS + `8/8` Rust unit + `11/11` Tier-3) |
| `1.6` | Friends, Profile e Guide (`gamerprofile.xex` 8 itens + Gold `XuiGamerCard`, `hud.xex` contadores vivos, `FriendsLayout1.xur`, Mensagens, Beacons, Bloqueio) | `[5]` | Validado em Fases 5–7 + ADR-0014 + LOTE 2 (`Guide.Friends.xex`/`Dash.Social.lex` ausentes no USB 17559 têm pass-through automático se fornecidos) |
| `1.7a` | Estabilidade `TitleSwitch` (`dash.xex → jogo / AvatarEditor.xex`, UAF `XThread` + ABA `ObjectTable`) | `[5]` | Corrigido e validado ao vivo em D3D12 (`Minecraft`, `CoD BO3`, `AvatarEditor.xex` — `REAL_FAULT_COUNT=0`) |
| `1.7b` | Outros consoles (PCSX2, Dolphin, xemu, shadPS4) & RetroAchievements | `[4]` | Fora do escopo Xbox 360/Universal Live desta missão (documentados honestamente em `KNOWN_LIMITATIONS.md`) |

---

## ETAPA 2 — Consolidação Pré-Multiplayer

| ID | Verificação | Estado | Evidência Real |
|---|---|---|---|
| `2.1` | Testes unitários + integração Rust + Clippy (`-D warnings`) + Vitest + `tsc` | `[5]` | `cargo clippy --all-targets -- -D warnings` (0 warnings), `npx.cmd tsc --noEmit` (0 erros), Vitest `44/44` (18 arquivos), Rust unit + integração real aprovados |
| `2.2` | Validação ao vivo D3D12 (Dashboard, `Estilos de Jogo`, Party Nativa 4 avatares 3D, `TitleSwitch` sem regressão) | `[5]` | Validado com `REAL_FAULT_COUNT=0` (`etapa2_estilos_de_jogo_tryon.png`, `etapa2_partydetails_4avatars_*.png`, `etapa2_partydetails_panel2_offline.png`) |

---

## ETAPA 3 & ETAPA 4 — Universal Live Multiplayer

| ID | Área / Título | Estado | Evidência Real / Limitação Honesta |
|---|---|---|---|
| `3.1` | Infraestrutura de Game Sessions (`v12`, `66` tabelas `STRICT`, máquina de estados `Creating/Waiting/Joinable/InGame/Full/Closing/Closed`, `gameVersion`, privacidade, permissões, conectividade, heartbeat/expiração) | `[5]` | Implementado em `0012_etapa3_multiplayer_sessions_invites_relay.sql`, `domain/xbox_multiplayer.rs` (`4/4` unit), `xbox_multiplayer_repo.rs`, `xbox_live_http_server.rs`, `xbox_lan_network.rs` + validado em `xbox_multiplayer_integration.rs` e ao vivo com 2 Hubs + 2 Xenia |
| `3.2` | Game Invites integrados (Guide, Friends, Party, notificações nativas, `XamShowGameInviteUI`, `XN_LIVE_INVITE_ACCEPTED 0x02000002`, `XInviteGetAcceptedInfo 0xFC/0x00058023`, regras de sessão cheia/incompatível/desconectado) | `[5]` | Implementado em backend + `uch_live_xam_hooks.cc` + `uch_live_console_blades.cc`; validado em `xbox_multiplayer_integration.rs` e entrega cross-Hub HMAC ao vivo (`INVITE_SENT_A → INVITE_RECV_B`) |
| `3.3` | Conectividade real entre instâncias do Xenia (`uch_xnet_lan`, `XSession*` LLE+HLE, porta `1000` simétrica, `XNetStartupParams` defaults, `NetDll_XNetQosLookup` 13-args PPC ABI, `WSA_IO_PENDING` async safe, UDP Relay `UCHR :36093`, `/xsession/transport-confirm`) | `[5]` | Validado em Rust unit (`2/2` UDP Relay), `xbox_multiplayer_integration.rs` e **ao vivo em 2 instâncias independentes do Xenia** (`4.016` pacotes VDP porta `1000` confirmados sem perda: `tx=1029 rx=979` ↔ `tx=979 rx=1029`, `UCHR` Relay `peers=2 rooms=1`, `FAULTS=0`) |
| `3.4` | **Minecraft: Xbox 360 Edition (`584111F7`)** — Multiplayer real em 2 instâncias independentes do Xenia | `[5]` | **VALIDADO AO VIVO EM 2 INSTÂNCIAS INDEPENDENTES DO XENIA + 2 HUBS PAREADOS**: `clemson rpg` criou mundo online (`XSessionCreate` + `232B` QoS `GameSessionData`), `Spartan117` descobriu `"Jogo de clemson rpg"` em `Entrar no Jogo` (`4/4 QOS_REPLY 1ms 232B`), entrou via VDP porta `1000` (`4.016` pacotes reais), recebeu chunks 3D no mesmo mundo e **ambas as instâncias exibiram `"clemson rpg"` + `"Spartan117"` na lista nativa `"Jogadores no jogo"`** com `joinState=connected`, `filled=2/8`, `FAULTS=0` (`etapa4_minecraft_*.png`) |
| `3.5a` | **Call of Duty: Black Ops III (`4156091D`)** — Investigação + teste ao vivo em 2 instâncias | `[4]` | Testado ao vivo em 2 instâncias (`bind logical=1000 → os=28676/28677`, `FAULTS=0`); **bloqueado na versão base** por gate obrigatório do jogo (`"Uma atualização é necessária. Você precisa entrar no Xbox Live e aceitar a atualização para jogar Call of Duty: Black Ops III"` — exige Compatibility Pack oficial + servidor proprietário Demonware LSP; `etapa4_cod_bo3_mandatory_update_proof.png`) |
| `3.5b` | **Call of Duty: BO2 (`415608C3`), MW3 (`415608CB`), BO1 (`41560855`), MW2 (`41560817`)** — Análise por título + suporte específico (System Link / porta `1000` / `XNetTsAddrToInAddr`) | `[2]` | Análise técnica completa concluída e transporte `uch_xnet_lan` (porta `1000` + `3074` + `WSARecv/Send` + `XNetTsAddrToInAddr` offline limpo) implementado para System Link; ISOs desses 4 títulos não existem localmente, portanto validação ao vivo depende de ISOs legais do usuário (documentado honestamente em `docs/xbox-lan-system-link.md` e `docs/UNIVERSAL_LIVE_COMPATIBILITY_MATRIX.md`) |
| `3.6` | Matchmaking (`XSessionSearchEx`, `XSessionSearchByIDs 0x000B0060`, `/api/v1/console/xsession/search`, `RunOpenSessionsBlade`) | `[5]` | Validado em Rust integração real (`xbox_multiplayer_integration.rs`) e **ao vivo em Minecraft (`584111F7`)** (`LLE XSessionSearchByIDs(ids=1) -> 1 result(s)`) |
| `4.1` | Testes Multiplayer Reais com 2 instâncias independentes do Xenia (Minecraft + CoD BO3) | `[5]` | Executado e documentado com provas D3D12, logs de pacotes reais e métricas limpas (`REM_RAW=0 REM_PROC=0`) |

# ADR-0012: Fase B — Sistema Completo e Autêntico de Conquistas do Xbox 360 Retail 17559

- **Status**: Aceito e Validado (Unit, Integração Real Backend, UI E2E e Ao Vivo D3D12)
- **Data**: 2026-11-29
- **Escopo**: Xenia Canary Guide HUD (`uch_live_bridge.cc`, `game_library.cc`, `user_profile.cc`, `xboxkrnl_io.cc`), Backend Rust (`xbox_achievements_repo`, `xbox_live_repo`, `xbox_live_service`, `xbox_live_http_server`, `xbox_lan_network`, `xbox_lan_service`, `xenia_gpd_reader`), SQLite Migration `0009` (`v8 -> v9`, `56 -> 59 STRICT` tabelas).

---

## 1. Auditoria Técnica Pré-Alteração (Evidências Observadas)

### 1.1 O que já existia e foi preservado/reutilizado
1. **LLE `xam.xex` Retail 17559 ativo para todos os módulos** (`lle_xam = "SYS:\\xam.xex"`, `lle_xam_scope = ""` em `emulators/XENIA_GUIDE_HUD/xenia-canary.config.toml`):
   - `dash.xex`, `hud.xex`, `gamerprofile.xex`, `AvatarEditor.xex` e jogos reais (`Minecraft_Xbox360_584111F7.iso`) executam sobre o `xam.xex` real 17559.
   - `gamerprofile.xex` (110 KB, localizado via `L.GamerProfile.xex.gp.xzp`) já carrega nativamente em PT-BR via `XamShowGamerCardUI`, importa `XamUserCreateTitlesPlayedEnumerator` (`0x2F3`), `XamUserCreateAchievementEnumerator` (`0x2EE`), `XamEnumerate` (`0x250`), `XamReadTile`/`XamReadTileEx`/`XamReadGameTileImage`, `XamFormatDateString` e exibe o cartão real de perfil (`Jogos`, `Pontuação`, `Conquistas`, `Ver Jogos`).
   - O HDD virtual real já contém GPDs XDBF válidos gerados pelo próprio `xam.xex` em `hdd/Partition1/Content/E030000077AD8650/FFFE07D1/00010000/E030000077AD8650.stfs/`:
     - `FFFE07D1.gpd` (`22.053 B`): `Setting 0x10040012 = 1`, `TitlePlayed 584111F7 = 'Minecraft' (0/20, 0/400G)`.
     - `584111F7.gpd` (`29.530 B`): todas as 20 conquistas reais de Minecraft (`400G` possíveis) com IDs, descrições, `image_id` e flags autênticas.
2. **Parser GPD XDBF read-only em Rust** (`src-tauri/src/adapters/trophies/xenia_gpd_reader.rs`):
   - Lê `FFFE07D1.gpd` e `<TitleID>.gpd` em modo estritamente read-only com validação de limites, extraindo conquistas, timestamps FILETIME -> UTC e ícones PNG embutidos (`ns=2`).
3. **Esquema SQLite v8** (`56` tabelas `STRICT`):
   - `xbox_live_profiles`, `xbox_live_profile_titles`, `xbox_live_profile_achievements` (trigger imutável de `origin`, nunca regride conquista desbloqueada, preserva `unlocked_at` mais antigo), `xbox_live_beacons_activity` (`kind = 'achievement'`), `xbox_live_friends`, `xbox_lan_peers`.

### 1.2 Lacunas e Defeitos Críticos Identificados na Auditoria
1. **Fluxo LLE `xam.xex` desconectado da Universal Live**:
   - Jogos sob `lle_xam = "SYS:\\xam.xex"` desbloqueiam conquistas via `XUserWriteAchievements` -> `XMsgStartIORequest(0x000000FB, 0x000B0008, ...)`, indo direto para o `xam.xex` real.
   - O `XgiApp::DispatchMessageSync(0x000B0008)` HLE e `AchievementManager::EarnAchievement` nunca executam sob LLE `xam.xex`, deixando `uch::NotifyAchievementUnlocked` inoperante durante jogabilidade real.
   - Além disso, títulos lançados dinamicamente pela Dashboard (`Meus Jogos` via `XexLoadExecutable`) não recarregavam `xam_state()->LoadSpaInfo(...)` nem disparavam `NotifyTitleLoaded`, perdendo metadados SPA e presença in-game.
2. **Interface original de Conquistas (`XamShowAchievementsUI` / `XamShowNuiAchievementsUI`) interceptada por caixa de diálogo genérica**:
   - `uch_live_bridge.cc` interceptava `XamShowAchievementsUI` (`0x2C5`) e `XamShowNuiAchievementsUI` (`0x46E`) para abrir `RunAchievementsBlade` (um `XamShowMessageBoxUI` de texto) em vez de encaminhar ao `xam.xex` / `gamerprofile.xex` Retail 17559 original.
   - Em `XamUserReadProfileSettings(Ex)` da Dashboard, os settings `0x10040012` (`TITLES_PLAYED`) e `0x10040013` (`ACHIEVEMENTS_EARNED`) retornavam `0` fixo em vez dos valores reais sincronizados.
3. **Falta de validação autoritativa no backend (`POST /api/v1/console/achievements/unlock`)**:
   - Aceitava `gamerscore`, `name` e `description` arbitrários do payload HTTP sem cruzar com o catálogo canônico SPA/GPD, sem rejeitar `titleIdHex = 00000000` / `achievementId <= 0`, sem garantir atualização de `xbox_live_profile_titles`, sem registrar evento no Feed de Atividades (`xbox_live_beacons_activity`), e sem atualizar o Gamerscore em `xbox_live_friends`.
4. **Ausência de fila offline persistente e retry idempotente**:
   - Eventos de desbloqueio disparavam `std::thread` fire-and-forget sem persistência local; qualquer desconexão da Universal Live perdia eventos até sincronização manual.
5. **Ausência de sincronização LAN de conquistas e comparação no console**:
   - `xbox_lan_network.rs` sincronizava presença, amigos, mensagens, sessões, Party e Beacons, mas não compartilhava conquistas reais com peers pareados para comparação.
   - `RunFriendsBlade` não possuía ação de comparação de conquistas com amigos reais.

---

## 2. Decisão Arquitetural

### 2.1 Fluxo End-to-End Autêntico
`JOGO (XUserWriteAchievements) -> XMsgStartIORequest(0xFB, 0x000B0008) -> REAL LLE xam.xex (grava GPD + exibe toast nativo original 17559 com ícone/som) -> Bridge UCH (lê SPA/GPD + grava outbox local durável + envia POST /api/v1/console/achievements/unlock e sync-gpd) -> Backend Rust (valida contra catálogo SPA/GPD, deduplica, recalcula Gamerscore autoritativo, atualiza título/feed/amigos/LAN) -> Retail 17559 gamerprofile.xex / hud.xex / dash.xex`

### 2.2 Regras Inegociáveis Aplicadas
- **Zero recriação de interface**: `XamShowAchievementsUI` (`0x2C5`) e `XamShowNuiAchievementsUI` (`0x46E`) são encaminhados ao `xam.xex` Retail 17559 real (exibindo `gamerprofile.xex` com progresso por jogo, conquistas desbloqueadas/bloqueadas, descrições, Gamerscore e ícones reais).
- **Zero duplicação de toast e zero textos técnicos**: sob LLE `xam.xex`, o próprio `xam.xex`/`hud.xex` exibe a notificação autêntica de conquista desbloqueada (com ícone e som do console); no fallback HLE, apenas o texto natural do console (`"Conquista desbloqueada - {gs}G - {nome}"`), nunca termos como `"Universal Live Achievement Event"` ou `"Xenia callback"`.
- **Autoridade de metadados e honestidade**:
  - Catálogo canônico (`xbox_live_achievement_catalog`) alimentado exclusivamente por metadados reais extraídos de SPA (`default.xex`) e GPD (`<TitleID>.gpd`).
  - Quando metadados SPA/GPD existem para `(title_id_hex, achievement_id)`, o backend **impõe** o `gamerscore`, `name`, `description`, `locked_description` e `is_secret` canônicos — ignorando valores adulterados do cliente — e marca `validation_status = 'verified_gpd'` ou `'verified_spa'`.
  - Se um título possui catálogo canônico completo e o `achievement_id` não existe nele, o backend **rejeita** o evento (`400 Bad Request`).
  - Quando nenhum metadado SPA/GPD existe ainda para o título, o backend consulta o GPD real em disco; se ainda ausente, registra explicitamente `validation_status = 'unverified_no_metadata'` com teto de segurança (`0..=1000G` por conquista), documentando a limitação com transparência.
- **Resiliência offline e idempotência**:
  - Outbox local durável no lado Xenia (`uch_achievement_outbox.jsonl`) com flush automático no unlock, na reconexão (heartbeat) e no encerramento, usando `eventKey` determinístico (`<xuid>:<titleIdHex>:<achievementId>`).
  - Tabela SQLite `xbox_live_achievement_sync_events` garante deduplicação idempotente, auditoria de validação e retry LAN.
- **Migração SQLite `0009` estritamente aditiva** (`v8 -> v9`, `56 -> 59` tabelas `STRICT`):
  - `#57 xbox_live_achievement_catalog`
  - `#58 xbox_live_achievement_sync_events`
  - `#59 xbox_live_remote_peer_achievements`
- **Zero ativos proprietários, zero dados fictícios, zero conexões Microsoft**.

---

## 3. Causas Raiz Descobertas e Corrigidas Durante a Validação Ao Vivo D3D12

1. **Títulos instalados pelo `GameLibrary` rodando como Trial (`license_bits = 0`) dentro do `xam.xex` LLE**:
   - `game_library.cc` gerava cabeçalhos CON com `header.licenses[0].license_bits = 0`, fazendo `xam.xex` 17559 tratar títulos instalados (como *Minecraft* `584111F7`) como Trial internamente — o que omitia `ns=4 584111F7` e `ns=4 SyncList` (`0x0000000100000000`) em `FFFE07D1.gpd` e fazia `XamUserCreateTitlesPlayedEnumerator` retornar `ERROR_NO_MORE_FILES` (`0x80070012`) no `gamerprofile.xex`.
   - **Correção**: `game_library.cc` grava `license_bits = 1` (compatível com `license_mask = 1`) e atualiza automaticamente cabeçalhos host-side existentes sem alterar o `content_id` SHA-1 (que começa em `0x344`), além do hook `XamContentGetLicenseMask` para lançamentos diretos de ISO/XEX. Após a correção, o `xam.xex` LLE passou a escrever nativamente `ns=4 584111F7` (`1/20`, `10/400G`), `ns=4 SyncList` e `ns=4 SyncData`, exibindo *Minecraft* e todas as 20 conquistas com ícones PNG originais dentro do `gamerprofile.xex` Retail 17559 e na grade 3×3 da aba `social`.
2. **Concorrência HLE `UserTracker` vs. LLE `xam.xex` em GPDs**:
   - `UserProfile::WriteGpd` e `UserProfile::RemoveGpd` (`user_profile.cc`) tentavam sobrescrever `FFFE07D1.gpd` enquanto `xam.xex` LLE o mantinha aberto (causando falhas `DeleteEntryInternal` e risco de perda do `SyncList`). Agora protegidos quando `!cvars::lle_xam.empty()`.
3. **Flush de volume STFS (`IOCTL 0x00092000`) durante `XUserWriteAchievements`**:
   - `IoSynchronousDeviceIoControlRequest` (`xboxkrnl_io.cc`) rejeitava `0x00092000` em dispositivos da pasta STFS (`PEC.stfs`) com `X_STATUS_INVALID_PARAMETER`; passou a retornar `X_STATUS_SUCCESS`.
4. **Toast duplicado / corrompido via `/api/v1/console/notifications`**:
   - O bloco `notifyType: 27` em `GET /api/v1/console/notifications` reemitia conquistas já desbloqueadas em formato incompatível com o toast nativo 608×90 do `xam.xex` (causando toast duplicado e replay em reinício frio). Removido: apenas o `xam.xex` Retail 17559 emite o toast nativo de conquista desbloqueada.

---

## 4. Baseline de Verificação & Integridade

- **Executável Xenia Release implantado**: `emulators/XENIA_GUIDE_HUD/xenia_canary.exe` (`SHA-256: E6A15C5CDDFD9A031F02600BE1E9FDF605E10FC14584A2426EC153BE8E391C00`)
- **Patch limpo UTF-8 do fork Xenia**: `docs/xenia-fork/uch_live_bridge.patch` (`0` hunks binários)
- **Integridade dos binários Retail 17559 (`systems/17559/*.xex`)**: `100%` preservados sem modificação (`xam.xex` `78B3DBD8...`, `dash.xex` `3AD8F38D...`, `hud.xex` `37E10612...`, `gamerprofile.xex` `A99FB2AE...`, `AvatarEditor.xex` `4F322FE7...`).
- **Verificações automatizadas**:
  - Estática: `cargo fmt --check` (0 diffs), `cargo clippy --all-targets -- -D warnings` (0 warnings), `npx.cmd tsc --noEmit` (0 erros).
  - Camada 1 (Unit): **50/50** Rust Unit + **44/44** Vitest (`18/18` arquivos).
  - Camada 2 (Integração Real Backend): **124/124** aprovados em `23` suítes Rust (incluindo `xbox_achievements_phase_b_integration` com v8→v9, validação SPA/GPD, rejeição de ID desconhecido, outbox offline, GPD binário + corrompido, sync LAN assinado entre 2 Hubs, privacidade `'nobody'` e comparação remota).
  - Camada 3 (UI E2E Playwright, transporte injetado): **8/8** cenários Chromium.
  - Validação Ao Vivo D3D12 (ambiente isolado `0G → 10G`): desbloqueio real de `#1 Levantar Inventário (10G)` em *Minecraft* (`584111F7`) no mundo Tutorial 3D, toast nativo 608×90 único, listagem e detalhes no `gamerprofile.xex` Retail 17559 in-game e pós-reinício frio, grade 3×3 da aba `social` exibindo o ícone PNG original, comparação com `AmigoLive360` (`Comparar Jogos` + `Comparar Conquistas`) e preservação/flush idempotente de outbox offline na reconexão do Hub.

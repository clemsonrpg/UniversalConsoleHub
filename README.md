# Universal Console Hub 3.0

**The Authentic Multi-Console Ecosystem for Windows 10/11**

Universal Console Hub é um aplicativo desktop local-first (Tauri 2 + Rust + SQLite + React + TypeScript + Vite) projetado para unificar emulação autêntica de consoles, biblioteca multiplataforma, perfil universal de jogador, estatísticas reais de sessões, ecossistema de controles Windows e central de troféus/conquistas.

## Filosofia de Produto

- **Fidelidade máxima aos consoles reais:** O Hub organiza, valida e inicia emuladores reais preservando inicializações, dashboards, sons e menus originais sempre que suportados pela emulação.
- **Zero dashboards falsas:** O Hub tem sua própria interface desktop de gerenciamento; nunca substitui ou simula o sistema operacional original de um console fingindo ser emulação.
- **Zero ativos proprietários:** Este repositório não contém nem distribui BIOS, firmware (`PS3UPDAT.PUP`), NAND, MCPX, chaves criptográficas ou jogos protegidos. O usuário fornece seus próprios arquivos obtidos legalmente.
- **Transparência técnica:** Capacidades de consoles e emuladores são modeladas por funcionalidade independente e distinguem documentação upstream, presença de arquivos, construção de comando e confirmação em tempo de execução.

## Stack Tecnológica

- **Desktop & Backend:** Tauri 2 + Rust (`x86_64-pc-windows-msvc`)
- **Banco de Dados:** SQLite embarcado (`rusqlite` bundled, WAL, `STRICT`, `foreign_keys = ON`, migrations versionadas, backup/restauração via `VACUUM INTO`)
- **Frontend:** React + TypeScript estrito + Vite + CSS Modular
- **Testes:** Rust Unit (`cargo test --lib`), Real Backend Integration (`cargo test --test '*'`), Frontend Unit (Vitest), UI E2E (Playwright)

## Documentação

- [Arquitetura](docs/ARCHITECTURE.md) · [ADR-001](docs/adr/0001-clean-architecture-tauri2.md)
- [Roadmap](docs/ROADMAP.md)
- [Matriz de Compatibilidade](docs/COMPATIBILITY_MATRIX.md)
- [Integração de Emuladores](docs/EMULATOR_INTEGRATION.md)
- [Sistema de Troféus](docs/TROPHY_SYSTEM.md)
- [Perfil Universal](docs/UNIVERSAL_PROFILE.md)
- [Arquitetura de Temas](docs/THEME_ARCHITECTURE.md)
- [Navegação por Controle & Modo TV](docs/GAMEPAD_NAVIGATION.md)
- [Schema do Banco de Dados](docs/DATABASE_SCHEMA.md)
- [Universal Xbox Live LAN & System Link](docs/xbox-lan-system-link.md) · [ADR-0008](docs/adr/0008-universal-xbox-live-lan-and-system-link.md) · [Patch do Fork Xenia](docs/xenia-fork/README.md)
- [Estratégia de Testes](docs/TESTING.md)
- [Skills & Workflow](docs/SKILLS_AND_WORKFLOW.md)
- [Limitações Conhecidas](docs/KNOWN_LIMITATIONS.md)

## Status Atual

- **Fase 1 (Project Foundation):** Concluída e auditada (`10` commits preservados em `main`: `d7b059a..00488f8`) — fundação Tauri 2/Rust/React/SQLite (`19` tabelas `STRICT`), contrato de adaptadores, preparação RPCS3 em 4 estágios, Design System "Obsidian Hardware" e telas base.
- **Fase 2 (Universal Player, Console Environments & Sessions Foundation — Opção A):** Concluída e auditada (`11` commits em `main`: `c5f6660..a85a6f2`) — `Migration 0002` (`22` tabelas `STRICT` + índices aditivos), ambientes independentes por console (`ConsoleEnvironmentPage`), scanner assíncrono com parser binário `PARAM.SFO`, `CoverCache` seguro via `protocol-asset`, `GameDetailsPage`, `StatisticsPage`, recuperação idempotente de sessões órfãs via `last_heartbeat_at` e restauração SQLite ao vivo pela UI com confirmação e rollback automático.
- **Fase 3 (Perfis Reais de Console + Integração Ao Vivo PS3 via RPCS3 — Opção A):** Concluída e auditada (`12` commits em `main`: `1b221cf..e46719b`) — `Migration 0003` (`24` tabelas `STRICT`: `console_profiles` #23 e `console_local_users` #24), `Ps3ProfileProvider` somente leitura, `ConsoleProfileSyncService` idempotente preservando histórico em `missing_on_disk`, `LiveEmulatorRunner` + `WindowsWindowManager`, `LiveSessionOrchestrator` (sessão única, heartbeat 60s, pós-sync, 7 verificações independentes), 38 comandos IPC e remoção completa do formulário manual da `LibraryPage`. *Nota honesta:* a confirmação runtime final do XMB (`original_dashboard`) e da compatibilidade individual de títulos (`per_game_compatibility`) depende de execução manual com `rpcs3.exe`, firmware `PS3UPDAT.PUP` e jogos PS3 do usuário.
- **Fase 4 (Central Universal de Troféus integrada às Sessões Reais do PS3 — Opção A):** Concluída e verificada nas 3 camadas automatizadas + auditoria prática no `.exe` standalone (`7` Tasks TDD) — `Migration 0004` (`25` tabelas `STRICT`: `trophy_sets` #25 + `trophies.trophy_set_id`/`is_hidden` + ativação do `EmulatorAchievementProvider` offline), `Rpcs3TrophyReader` estritamente somente leitura (`TROPCONF.SFM`/`TROP.SFM` XML + `TROPUSR.DAT` binário big-endian checado por limites + `ICON0.PNG`/`TROPxxx.PNG`), `TrophySyncService` idempotente (nunca regride desbloqueios, preserva timestamp UTC mais antigo, vincula `console_local_user_id`, cacheia ícones via `CoverCache`, recalcula `completion_percent`), acoplamento automático pós-sessão no `LiveSessionOrchestrator`, 41 comandos IPC + eventos `trophies:synced`/`trophies:unlocked`, e `TrophiesPage` completa (progresso geral/por jogo, Platina/Ouro/Prata/Bronze, filtros, ocultação de spoilers com toggle explícito, raridade honesta `Local / Offline` e linha do tempo cronológica).
- **Reformulação Visual Completa, Sistema de Temas Extensível & Experiência 100% por Controle (v3.0):** Concluída e verificada — Motor de temas declarativo seguro (backend Rust `ThemePackageService` validando manifesto JSON e magic bytes PNG/JPEG/WebP sem execução de código arbitrário, `assetProtocol` `$APPLOCALDATA/themes/**`, 4 temas nativos com layouts distintos: *Universal Modern*, *Console Classic*, *Minimal* e *XMB Inspired* sem ativos proprietários, prévia ao vivo, personalização por tema e importação/remoção local), navegação completa por controle (monitor XInput não-exclusivo nativo Windows + fallback W3C Gamepad API, hot-plug, glyphs dinâmicos Xbox/PlayStation/Nintendo/Genérico, deadzone radial, anti-repetição, mapeamento configurável, foco espacial 2D, pilha de foco em modais e handoff com pausa/dreno de 350ms integrado ao `LiveSessionOrchestrator`), modos **Desktop ↔ Fullscreen TV (10-foot)** preservando estado e página, 45 comandos IPC, `ThemesPage` dedicada e `SettingsPage` reorganizada em 8 categorias reais.
- **Fase 5.1 — Primeiro Console Adicional Ao Vivo: Xbox 360 via Xenia Canary (`xenia-canary`):** Concluída e verificada nas 3 camadas automatizadas + build standalone Windows — generalização multi-emulador (`AdapterRegistry::with_default_adapters`, `inspect_emulator` — 47 comandos IPC, `EmulatorsPage` multi-emulador, `ReadinessTracker` e `ConsoleBootCurtain` dinâmicos), `XeniaCanaryAdapter` (detecção portátil `portable.txt` vs `Documents\Xenia`, leitura não destrutiva de `xenia-canary.config.toml`/`xenia.log`, CLI `--fullscreen=true` sem shell e validação opcional `XEX2` para `dash.xex` como `PARTIAL_DASHBOARD`), parser binário seguro `XEX2` + `STFS/GOD/XBLA` (`Xbox360GameDiscovery` com deduplicação `default.xex`, exclusão de `dash.xex`/`.data`/saves e extração de ícones PNG embutidos no `CoverCache`) e `XeniaCanaryProfileProvider` somente leitura (perfis `E000...` sem chaves proprietárias + contagem real de saves).
- **Fase 5 — Universal Xbox Live LAN Network + System Link Multiplayer:** Concluída na camada de infraestrutura local/LAN e no fork `xenia-guide-hud` (`Migration 0007`, `49` tabelas `STRICT`, descoberta automática UDP `239.255.36.92:36092`, servidor LAN dedicado `0.0.0.0:36091` com pareamento PIN de 6 dígitos + HMAC-SHA256 + tokens expiráveis + anti-replay `409`, sincronização cross-Hub de amigos/mensagens/presença/sessões/convites com toasts nativos `XNotifyQueueUI`, correção de `Join Xbox Live` sem `d000000f`, preservação de presença `playing`, blade nativa `Rede LAN & Pareamento` no Xbox Guide 17559 e camada real XNet + System Link UDP/VDP + QoS com 58 hooks `NetDll_*` em `uch_xnet_lan.{h,cc}`). *Nota honesta:* verificado nas camadas automatizadas e ao vivo com `2x universal-console-hub.exe` + `2x xenia_canary.exe` na mesma máquina; a validação de partida multiplayer System Link entre **dois PCs físicos** exige um segundo computador na LAN e um título com suporte clássico a System Link (veja [docs/xbox-lan-system-link.md](docs/xbox-lan-system-link.md)).
- **Próximas Etapas:** Validação em campo de System Link em 2 PCs físicos + consoles adicionais um por vez (PlayStation 2 via PCSX2 Qt, Nintendo Wii via Dolphin, Xbox Original via xemu e PlayStation 4 via shadPS4 Experimental).

# Registro Consolidado de Testes e Evidências — Xbox 360 Authenticity Lab

- **Projeto:** Universal Console Hub (UCH)
- **Data de Consolidação:** 2026-11-30
- **Política de Honestidade:** Nenhum teste não executado é declarado como aprovado. Cada linha abaixo separa explicitamente: **(1) Camada 1 — Unit**, **(2) Camada 2 — Integração Real Backend (SQLite + HTTP + OS)**, **(3) Camada 3 — UI E2E (Playwright, transporte injetado)** e **(4) Validação Ao Vivo D3D12 (Xenia + Retail 17559)**, indicando o commit/build exato em que foi observado.

---

## 1. Estado Salvo e Integridade dos Binários Verificados Nesta Execução

| Artefato | Localização | Tamanho | SHA-256 (prefixo verificado em 2026-11-30) | Estado |
|---|---|---:|---|---|
| **Repositório Principal UCH** | Branch `fix/xbox360-retail-17559-fidelity` | — | Commit `6127d4e` (base funcional `3d07cd5` + ADR-0014) | Salvo e preservado (nenhum arquivo de código alterado nesta investigação) |
| **Xenia Release Build (D3D12)** | `emulators/XENIA_GUIDE_HUD/xenia_canary.exe` | `17.705.472 B` | `c1121b1eda02d3fb...` | Compilado e implantado com upgrade RAM `FriendsLayout1.xur` |
| **Universal Console Hub Release** | `src-tauri/target/release/universal-console-hub.exe` | `21.008.896 B` | `108366fe4a5bc192...` | Compilado em Release standalone |
| **Pacote Retail `systems/17559/`** | `emulators/XENIA_GUIDE_HUD/systems/17559/` | `576` arquivos (`294.839.289 B`) | `dash.xex` `3AD8F38D...`, `xam.xex` `78B3DBD8...`, `hud.xex` `37E10612...`, `gamerprofile.xex` `A99FB2AE...`, `AvatarEditor.xex` `4F322FE7...` | **100% intocado em disco** |

---

## 2. Verificações Executadas Nesta Investigação (2026-11-30)

Como esta etapa foi estritamente de **investigação, inventário binário, auditoria visual/funcional e planejamento** (zero código Rust/TS/C++ alterado), as verificações executadas diretamente hoje foram:

| Verificação | Comando / Método | Resultado Observado |
|---|---|---|
| **Inventário completo `systems/17559/`** | `authenticity_inventory.py` sobre `emulators/XENIA_GUIDE_HUD/systems/17559/` | `576` arquivos (`171` na raiz: `39` `.xex`, `4` `.lex`, `4` `.xtt`, `2` `.xttp`, `115` `L.*.xzp`, `1` `system.manifest`), `281,18 MB`, integridade confirmada |
| **Inspeção binária de módulos Retail descompactados** | Leitura direta de `dash.bin`, `xam.bin`, `hud.bin`, `huduiskin.bin`, `AvatarEditor.bin`, `bootanim.bin`, `dashnui.bin` | `35` packs XUIZ mapeados em `dash.bin`, `7` em `xam.bin`, `3` em `AvatarEditor.bin`, `2` WaveBanks `XWB` (`dash.xwb` + `AvatarEditor`), `31` módulos ausentes no USB confirmados via `L.*.xzp` |
| **Auditoria de código (hooks, rotas e leaks Universal Live)** | `authenticity_code_audit.py` sobre `uch_live_bridge.cc`, `universal_live_epix.rs`, `xbox_live_http_server.rs` | `62` `HookKind`s, `16` blades `Run*Blade`, `55+` rotas HTTP, **15+ leaks de texto `"Universal Live"` / falta de acentos PT-BR** catalogados com linha exata |
| **Auditoria de log ao vivo (`bootanim`, `XAudio`, `XInputd`)** | Análise de `scratch/friends_3d_live/xenia_friends_3d.log` | `bootanim.xex` executou com seção `audio` (`137.560 B`); `XMA Decoder` e `AudioSystem` clients `0`/`1` registrados; `XInputd` LLE ativo; identificado 1 extern pendente (`XAudioSetSpeakerConfig`) |
| **Inspeção visual direta das capturas D3D12** | Leitura visual de `friends_3d_capture_{02,04,05,06,10}.png`, `fidelity_after_run1_dash_{00,05,08}.png`, `fidelity_after_run2_guide_{02,07,09}.png`, `after_{bing,tv_movies,music,apps,settings,xbox_guide}.png`, `phase_b_5e_03.png`, `avatar_c_09.png` | Todos os achados de `VISUAL_DIFFERENCES.md` e `AUTHENTICITY_AUDIT.md` confirmados visualmente |

---

## 3. Última Suíte Automatizada Completa Observada (Commit `3d07cd5` — Sem Alterações em Rust/TS Desde Então)

Os arquivos Rust (`src-tauri/`) e Frontend (`src/`) **não sofreram alterações** entre `3d07cd5` e `6127d4e` (apenas `uch_live_bridge.cc` C++ e `docs/adr/0014` foram atualizados depois, validados pela captura ao vivo `friends_3d_capture_*`). Os resultados observados na execução completa em `3d07cd5` são preservados abaixo sem reexecução redundante:

| Camada | Comando Executado (em `3d07cd5`) | Resultado Observado | Escopo Validado |
|---|---|---|---|
| **Estática Rust / TS** | `cargo clippy --all-targets -- -D warnings` · `npx.cmd tsc --noEmit` | **0 warnings · 0 erros** | Tipagem estrita TS + lint estrito Rust |
| **Camada 1 — Unit (Rust)** | `cargo test --lib` | **54 passed / 0 failed** | Domínio, EPIX, Avatar Store, GPD, Achievements repo |
| **Camada 1 — Unit (Frontend)** | `npm.cmd run test -- --run` (Vitest) | **18 arquivos / 44 passed / 0 failed** | Componentes, serviços e estado React/TS |
| **Camada 2 — Integração Real Backend** | `cargo test --tests` | **78 passed / 0 failed** (`2` opt-in RPCS3 ignorados) | SQLite v9 real (`59` tabelas `STRICT`), HTTP loopback/LAN real, UDP discovery, HMAC-SHA256, STFS, Achievements, Profile Settings |
| **Camada 3 — UI E2E (Playwright)** | `npm.cmd run test:e2e` | **8/8 passed** | Fluxos UI no Chromium com transporte IPC injetado (**não valida IPC/SQLite real — coberto pela Camada 2**) |

---

## 4. Validações Ao Vivo D3D12 Recentes e Lacunas Ainda Não Testadas

### 4.1 Validado Ao Vivo em D3D12 (`xenia_canary.exe` + Retail 17559)
- **Home, Social, Jogos (`Template18HD`), Marketplace 4 abas, Guide, Editar Perfil (8 itens + persistência `Recreação → Profissional`)**: `fidelity_after_run1_dash_00..13.png` e `fidelity_after_run2_guide_00..13.png`.
- **Tela 3D de Amigos (`FriendsLayout1.xur`) + Retorno com `B` para `social`**: `friends_3d_capture_00..11.png` (build `c1121b1e...` de 2026-11-30).
- **Conquistas em Gameplay Real (*Minecraft* `584111F7`, `0G → 10G`, toast único, `gamerprofile.xex`, outbox offline, reinício frio)**: `phase_b_5e_*.png` e `phase_b_5f_*.png`.
- **Avatar Editor 3D + Loja de Avatar Gratuita (`391` itens + prova 3D `Calça Cargo` + persistência GPD `0x63E80044`)**: `avatar_c_*.png`, `avatar_e1_*.png`, `avatar_e2_*.png`.

### 4.2 Explicitamente Pendentes de Teste Runtime (Não Declarados como Validados)
1. **Reprodução real de áudio/vídeo/fotos** em `Player de Música`, `Player de Vídeo`, `Visualizador de Fotos` e `minimediaplayer.xex` (`P2.3`).
2. **Busca end-to-end na aba `bing`** com `Dash.Search.xex` (`P2.2`).
3. **Aplicação de Temas Retail (`Theme0..2`)** via `ThemePicker.xur` + Diorama 3D em `FriendsLayout1` (`P1.1`).
4. **Conquistas ao vivo em um 2º título além de *Minecraft*** (`P2.4`).
5. **Teste auditivo/interativo com controle físico Xbox/DualSense** para efeitos sonoros `.xma`/`dash.xwb` e ergonomia de repetição/deadzone/handoff (`P3.1`, `P3.3`).
6. **Partida System Link / Hub-to-Hub LAN em 2 PCs físicos distintos** (`P4.1`).

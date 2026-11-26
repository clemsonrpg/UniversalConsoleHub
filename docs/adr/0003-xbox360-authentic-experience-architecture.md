# ADR 0003 — Arquitetura da Experiência Completa e Autêntica do Xbox 360 via Xenia

- **Status**: Aceito (Diretriz Arquitetural Definitiva)
- **Data**: 2026-11-26
- **Contexto**: Investigação técnica obrigatória (Seção 3) para entregar uma experiência real de console Xbox 360 integrada ao Universal Console Hub utilizando Xenia Canary (e forks compatíveis como Xenia Edge / XAM LLE) sem jamais simular o sistema operacional da Microsoft nem distribuir arquivos proprietários.

---

## 1. Auditoria Técnica Real (Ambiente Atual do Usuário)

### 1.1 Binário e Configuração Analisados
- **Emulador instalado**: `emulators/XENIA/xenia_canary.exe` (`canary_experimental@2da251989 on Nov 24 2026`).
- **Armazenamento ativo**: modo portátil automático (`emulators/XENIA/`), com `xenia-canary.config.toml`, `xconfig.settings` (6680 bytes), `recent.toml` e perfil real em `content/E03000007A951A6C/FFFE07D1/00010000/E03000007A951A6C/Account` + `Headers/00010000/E03000007A951A6C.header` (STFS `CON ` contendo Gamerpic PNG real em `0x171A` e `0x571A`).
- **Descoberta crítica de precedência CLI vs TOML (verificada empiricamente)**: na build `canary_experimental@2da251989`, o arquivo `xenia-canary.config.toml` **sobrescreve** flags de linha de comando como `--protect_zero=false` e `--kernel_build_version=...`. Portanto, parâmetros de kernel/memória necessários para dashboards precisam constar explicitamente no arquivo `.toml` (sempre mediante confirmação do usuário e backup prévio `.bak`).

### 1.2 Forense do Crash Real em `xenia.log`
Na execução real da dashboard atual (`emulators/XENIA/dash/dash.xex`, versão `2.0.1888.0` — Blades 2005), o `xenia.log` registrou:
1. `File not found: \Device\Harddisk0\Partition1\xam.xex` e `\$flash_xam.xex`
2. `ResolvePath(xam) failed - device not found`
3. `media:\XenonJKLatin.xtt` ausente (`C0000034`)
4. `User clemson rpg (XUID: E03000007A951A6C) doesn't have profile GPD!` (`FFFE07D1.gpd`)
5. **`==== CRASH DUMP ==== Access violation (read) at 0x0000000100000008`** (`PC: 0x921A5C14`, `r3 = 0x00000008`, leitura de página zero `NULL + 0x08`).

**Causa raiz comprovada**:
- A pasta `dash/` continha apenas `dash.xex` (`2.0.1888.0`) e `shrdres.xzp`, faltando `xam.xex` / recursos `.xzp` (`xam.xzp`, `gamercrd.xzp`) e fontes `.xtt` (`XenonJKLatin.xtt`).
- `protect_zero = true` no `xenia-canary.config.toml` encerra o processo imediatamente em leituras à página zero disparadas pela dashboard quando módulos/recursos da flash falham ou em builds NXE/Metro.

---

## 2. Matriz Técnica de Versões da Dashboard no Ecossistema Xenia

| Geração | Builds de Referência | `kernel_build_version` | Arquivos Legais da Flash / `$SystemUpdate` | Avatares | Estabilidade em Xenia Canary Padrão | Estabilidade em Forks Especializados |
|---|---|---|---|---|---|---|
| **Blades** | `2.0.1888.0`, `2.0.6717.0` | `1888` / `6717` | `dash.xex`, `xam.xex` (ou `.xzp`: `shrdres.xzp`, `xam.xzp`, `gamercrd.xzp`), `.xtt` (`XenonJKLatin.xtt`) | Não existiam | Parcial (`PARTIAL_DASHBOARD`): abre a 60 FPS com arquivos completos, sem lançamento nativo de jogos nem Guide `hud.xex` | Melhor em `seven7000real/xenia-canary` (`dbexperiment`) |
| **NXE** | `2.0.9199.0` | `9199` | `$flash_dash.xex`/`dash.xex`, `$flash_xam.xex`/`xam.xex`, `.xzp`, `.xtt`, pacote de Avatar | Sim (`allow_avatar_initialization = true`) | Parcial/Instável sem `protect_zero = false` e pacote completo | Em evolução em forks XAM LLE |
| **Kinect** | `2.0.12611.0` | `12611` | Idem NXE + recursos Kinect/Avatar | Sim | Parcial/Instável | Experimental |
| **Metro (Mais Recente)** | `2.0.17559.0` | `17559` | Conjunto completo de flash `17559` (`dash.xex`, `xam.xex`, `hud.xex`, `.xzp`, fontes `.xtt`, Avatar Asset Pack) | Sim (`allow_avatar_initialization = true`) | Parcial: exige `protect_zero = false`, `kernel_build_version = 17559`, fontes `.xtt`; `XamShowGuideUI` e `XamLoaderLaunchTitle` seguem limitados no Canary padrão | **Mais avançado em `has207/xenia-edge`** (Metro 17559, Install System Files, AvatarAssetPack, lançamento de títulos GOD/XBLA) e **`c373z/xenia-guide-hud`** (pesquisa XAM LLE / `hud.xex` Guide) |

---

## 3. Limitações Reais do Xenia Canary Padrão vs. O que Exige Fork/Modificação C++

Inspeção direta do binário `xenia_canary.exe` (`canary_experimental@2da251989`) confirmou:

1. **Xbox Guide (`XamShowGuideUI` / `hud.xex`)**:
   - `[HID] guide_button = true` encaminha o botão Xbox ao guest, mas o Windows Game Bar intercepta o botão se `HKCU\Software\Microsoft\GameBar\UseNexusForGameBarEnabled != 0` (o próprio Xenia registra `"Xbox Gamebar Enabled, using BACK button instead of GUIDE for controller hotkeys!!!"`).
   - No `xenia-canary` upstream padrão, `XamShowGuideUI` é HLE-stubbed e `hud.xex` não é carregado em paralelo a jogos. **Carregar o `hud.xex` nativo dentro do processo do jogo exige modificações C++ no kernel XAM do Xenia** (como pesquisado em `c373z/xenia-guide-hud`).
2. **Transição de Títulos (`XamLoaderLaunchTitle` / `XamLoaderRebootToDash`)**:
   - O `xenia-canary` padrão opera com **um título por processo**: ao chamar `XamLoaderLaunchTitle`, ele grava `launch_data.bin` e exibe `"Title closed with new launch data. Please restart Xenia. Game will be loaded automatically."`; ao sair para a dashboard, registra `"Game requested exit to dashboard."`.
   - **Solução integrada no Hub**: o `LiveSessionOrchestrator` monitora `xenia.log` e `launch_data.bin` ao encerramento do processo para (a) relançar automaticamente em transições `launch_data.bin`, e (b) retornar automaticamente à `dash.xex` quando um jogo solicitar `"Game requested exit to dashboard."`!

---

## 4. Decisão Arquitetural (Fases Incrementais Verificáveis)

1. **Suporte Multi-Variante Xenia (`Xenia Canary` + `Xenia Edge` + Forks XAM/Dashboard)**:
   - Aceitar e detectar `xenia_canary.exe`, `xenia_edge.exe` e forks compatíveis (`xenia-canary.config.toml` e `xenia-edge.config.toml`), mantendo classificação honesta baseada em verificação real.
2. **Motor de Auditoria Pré-Boot e Forense de Crash (`Xbox360DashboardDiagnostics`)**:
   - Inspecionar em modo somente leitura o `dash.xex` (versão e build XEX2 reais -> `Blades`/`NXE`/`Kinect`/`Metro`), módulos irmãos (`xam.xex`, `hud.xex`, `.xzp`, `.xtt`), configuração `.toml` (`kernel_build_version`, `protect_zero`, `guide_button`, `mount_cache`, `allow_avatar_initialization`), registro do Windows Xbox Game Bar e último `CRASH DUMP` do `xenia.log`.
   - Oferecer aplicação **explícita e confirmada pelo usuário** dos ajustes recomendados no `.toml`, **criando backup `.bak` obrigatório** antes de qualquer escrita (nunca alterando silenciosamente).
3. **Identidade Real do Perfil Xbox 360 (Zero Chaves Proprietárias)**:
   - Ler o Gamertag real emitido pelo próprio `ProfileManager` no `xenia.log` e importar o Gamerpic PNG real embutido em `Headers/00010000/<XUID>.header` via `CoverCache`, mantendo proveniência explícita (`native_platform` vs `hub_recorded` vs `unavailable`).
4. **Botão Xbox Guide Real (`XInputGetStateEx` Ordinal 100, bit `0x0400`) + Ponte de Sessão 100% por Controle**:
   - Atualizar `WindowsGamepadMonitor` para usar `XInputGetStateEx` (ordinal 100 em `xinput1_4.dll`/`xinput1_3.dll`) com fallback seguro para `XInputGetState`, detectando o botão físico **Xbox Guide (`0x0400`)**.
   - Preservar o encaminhamento nativo do botão Guide ao Xenia (`guide_button = true`) e disponibilizar a **Ponte de Sessão do Hub** via botão Guide (toque ou segurar, configurável por console para não conflitar com `hud.xex` em forks XAM LLE), permitindo trocar entre **Dashboard (`dash.xex`)**, **Jogos Xbox 360 descobertos**, **Perfil Real** e **Hub** integralmente pelo controle físico, sem mouse ou teclado e **sem imitar o SO da Microsoft**.
5. **Caminho Técnico Documentado para Modificações no Emulador (C++)**:
   - Para execução LLE nativa de `hud.xex` (Guide original dentro do frame D3D12 do jogo) e renderização completa de Avatares Metro `17559` sem restrições, o caminho técnico recomendado é apontar o executável do Xbox 360 para um build atualizado do **Xenia Guide LLE (`c373z/xenia-guide-hud`, branch `xam-lle-dashboard`)** acompanhado do pacote legal `SystemUpdate_17559_USB.zip` do usuário.

---

## 5. Adendo Empírico (2026-11-26) — Comparativo Verificado em Hardware Real: Xenia Edge vs. Xenia Guide LLE

Testes diretos no código C++ e em execução ao vivo (NVIDIA GeForce GTX 1660 SUPER, Windows 11, com o `SystemUpdate_17559_USB.zip` do usuário e zero arquivos proprietários distribuídos pelo repositório) comprovaram:

| Critério | Xenia Edge (`has207/xenia-edge` `20261126.7`) | Xenia Guide LLE (`c373z/xenia-guide-hud` `build-cddc643a8`) |
|---|---|---|
| **Botão físico Xbox Guide (`0x0400`)** | Mapeado em `emulator_window.cc` para `ToggleContextMenu(false)` (menu ImGui do próprio Xenia, **não** abre `hud.xex`). | Encaminhado via `kernel_xinputd = true` (`DrvXenonButtonPressed`) diretamente para **`xam.xex` LLE -> `hud.xex`**, abrindo o **Xbox Guide original da Microsoft** (lâminas *Games & Apps / Home / Media / Settings*, relógio, bateria e anel de luz). |
| **Botões da Dashboard (Sign In, Perfil, Configurações)** | Interceptados por diálogos HLE/ImGui do Xenia (`xam_ui.cc`: `XamShowSigninUI`, `XamShowAchievementsUI`, stubs para GamerCard/EditProfile). | Executados pelos módulos reais do console (`xam.xex` + `hud.xex` + `signin.xex` + `createprofile.xex` + `dash.xex` `2.0.17559.0`). |
| **Cold Boot & Desempenho Medido** | `bootanim.xex` + Metro `2.0.17559.0` a 59.99 FPS (Vulkan); D3D12 apresentou `DXGI_STATUS_OCCLUDED` a 0 FPS. | `bootanim.xex` -> `xam.xex` LLE -> `hud.xex` + `signin.xex` + Metro `2.0.17559.0` + Avatares (`SystemAuxPartition`) a **59.8–60.2 FPS em D3D12** com saída limpa (`WM_CLOSE`, código 0). |
| **Armazenamento de Perfis & Conteúdo** | `<storage>/content/<XUID>/...` (formato desempacotado do Xenia). | HDD virtual gravável em `<storage>/hdd/Partition1/Content/<XUID>/...` (pacotes STFS `CON ` compatíveis com `xam.xex` real). |

### Decisão Final de Roteamento do Botão Xbox Guide no Universal Console Hub
- O Hub introduz `guide_button_mode` por console (padrão **`native_console`** para `xbox360`, configurável para `hub_overlay` em Configurações do Console).
- Em `native_console`, o `WindowsGamepadMonitor` **não intercepta** o bit `XINPUT_GAMEPAD_GUIDE` (`0x0400`) enquanto a sessão do Xbox 360 está ativa — o botão Xbox vai **100% intacto para o console real (`hud.xex`)**.
- O retorno sem mouse/teclado ao Universal Console Hub permanece sempre disponível via **segurar View + Menu (Back + Start) por 1,8s** (ou desligando o console virtual).
- O adaptador `XeniaCanaryAdapter` e o provedor `XeniaCanaryProfileProvider` passam a detectar automaticamente a variante **`Xenia Guide LLE`** (`systems/<build>/dash.xex`, `guide_system_updates_folder = true`, `kernel_boot_via_xam = true`, `hdd/Partition1/Content`), inicializando com `xenia_canary.exe --fullscreen=true` para preservar o cold-boot completo (`bootanim.xex` -> `xam.xex` LLE -> `dash.xex` + `hud.xex`).

---

## 6. Adendo Empírico (2026-11-26) — Desligamento Nativo do Console e Inicialização Sem Costura

### 6.1 Causa Raiz dos Botões de Desligamento do Xbox 360 Não Encerrarem o Console
Auditoria direta do `xenia.log` real do usuário confirmou que, ao selecionar **"Desligar Console" / "Turn Off Console"** tanto em **Configurações da Dashboard (`dash.xex`)** quanto no **Xbox Guide (`hud.xex`)**, o guest invoca o kernel export `HalPowerDownToBackgroundMode` (não implementado no Xenia, gerando `!> ... undefined extern call to ... HalPowerDownToBackgroundMode` e retornando sem encerrar o processo).

**Solução Arquitetural Integrada (sem fork binário proprietário)**:
- `XeniaCanaryAdapter::detect_xenia_shutdown_signal()` identifica exclusivamente chamadas de desligamento em tempo de execução (`undefined extern call to ... HalPowerDownToBackgroundMode`, `HalShutDownSystem`, `Unimplemented SMC Command: 82`, `Game requested ... HalReturnToFirmware`), ignorando rigorosamente linhas estáticas da tabela de imports XEX (`F <va> <thunk> <ord> ...`) para zero falsos positivos no boot.
- `LiveSessionOrchestrator` monitora em tempo real somente os bytes novos gravados no `xenia.log` após o spawn (tratando automaticamente truncamento `O_TRUNC` do Xenia). Ao detectar o desligamento nativo do console, o Hub imediatamente eleva a cortina escura de retorno (`prepare_seamless_return` + `session:exiting`) acima do emulador e envia `WM_CLOSE` gracioso para o Xenia salvar `xconfig.settings`/HDD e encerrar limpo com código `0`, sincronizando o perfil e retornando ao Universal Console Hub.

### 6.2 Eliminação de Cortes Visuais na Inicialização e Retorno
- **Cortina Topmost Durante o Boot (`TauriWindowManager`)**: enquanto o emulador inicializa, compila shaders (`(Preloading shaders…)`) e configura sua swapchain em tela cheia, a cortina escura `ConsoleBootCurtain` permanece em tela cheia e `always_on_top(true)`, escondendo janelas transitórias `1280x720`/`1904x1021`, barra de menu Win32 (`File Disc Profile...`) e frames pretos iniciais.
- **Corte Atômico no Primeiro Frame Real**: no `Xenia Guide LLE`, o orquestrador aguarda o primeiro frame real apresentado pela GPU (`SwapTex: #0` / `GuideSwapFront:` / `SwapTick: #0`) + expansão da janela `--fullscreen=true` (com fallback seguro), prepara a geometria/remove eventual menu bar Win32 atrás da cortina, libera `always_on_top(false)` e transfere o foco em um único corte direto para o vídeo a 60 FPS.
- **Garantia de Segurança Topmost**: `always_on_top(false)` é liberado imediatamente antes de expor diálogos modais `#32770`, no timeout do watcher e incondicionalmente em `on_emulator_exited()` / falha de spawn.
- **Pintura Prévia da Cortina no Frontend (`App.tsx`)**: antes de acionar `launch_console_system` / `launch_game` via IPC Tauri, aguarda dois `requestAnimationFrame` para garantir que a cortina escura já esteja pintada antes de o Hub entrar em tela cheia.

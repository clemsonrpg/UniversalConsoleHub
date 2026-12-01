# Roadmap de Implementação Priorizado — Xbox 360 Authenticity Lab

- **Projeto:** Universal Console Hub (UCH) — Xbox 360 Retail Dashboard `2.0.17559.0`
- **Data:** 2026-11-30
- **Regra de Execução:** Cada item deve ser implementado de forma isolada, incremental e verificada proporcionalmente — **sem reformulações globais, sem alterar `systems/17559/` em disco e sem commits/pushes automáticos**.
- **Estado Atual:** Aguardando aprovação do usuário para iniciar os itens priorizados a partir de `P0`.

---

## P0 — Falhas que Comprometem a Autenticidade ou Funcionalidades Essenciais

### P0.1 — Tornar a Universal Live 100% Invisível e Corrigir Acentuação PT-BR no Console
- **Problema:** 15+ strings visíveis na Dashboard/Marketplace/modais ainda exibem `"Universal Live"`, sufixo `"(Gratis)"` no título da loja ou omitem acentos PT-BR (`Atualizacoes`, `Historico de Aquisicoes`, `Temas e Personalizacao`, `Avaliacao 5/5`, `Preco: Gratis`).
- **Evidência:** `friends_3d_capture_10.png`, `fidelity_after_run1_dash_08.png`, grep em `uch_live_bridge.cc` (L2368, L2550–2596, L2772–2891, L2999, L3340), `xbox_live_http_server.rs` (L1622, L1861, L2971, L3260, L4903, L6828–6848) e `universal_live_epix.rs` (L1615, L1743).
- **Arquivos Envolvidos:**
  - `emulators/xenia-guide-hud-src/src/xenia/kernel/uch_live_bridge.cc`
  - `src-tauri/src/infrastructure/system/xbox_live_http_server.rs`
  - `src-tauri/src/infrastructure/system/universal_live_epix.rs`
  - Testes unitários correspondentes em `universal_live_epix.rs` (atualizar `Gratis` → `Grátis` e assert de zero `"Universal Live"`).
- **Solução Recomendada:** Substituir toda menção a `"Universal Live"` / `"UCH"` em strings voltadas ao console pela terminologia original PT-BR do Xbox 360 (`Loja Xbox`, `Loja de Avatar`, `Grupo`, `Grátis`, `Avaliação 5/5`, `Histórico de Aquisições`, `Atualizações (TU)`, `Temas e Personalização`, `Preço: Grátis`) com codificação UTF-8 preservada na conversão para UTF-16BE do XAM.
- **Risco:** Baixo (estritamente apresentação textual; validar encoding UTF-8 → UTF-16 no `ShowNativeMessageBoxBlocking`).
- **Dependências:** Nenhuma.
- **Testes Necessários:** `cargo test --lib universal_live_epix`, build Xenia Release, captura rápida D3D12 da Loja e página de produto.
- **Complexidade Estimada:** Pequena (`S`).

### P0.2 — Evoluir a Tela 3D `amigos` (`FriendsLayout1.xur`) para Múltiplos Avatares de Amigos + Seleção Interativa (`A`)
- **Problema:** Embora `FriendsLayout1.xur` já renderize nativamente com os 3 tiles verdes (`Grupos`, `Avisos & Atividades`, `Adicionar Amigo`) e `amigos / 2 amigos, 1 online`, o slot `"4"` ainda renderiza apenas o **Avatar do próprio usuário logado** (`MeViewAvatarSlotScene`) sem interação ao pressionar `A`, em vez dos **Avatares 3D reais dos amigos** nos slots `"4".."7"` (e `FriendsLayout2.xur` para 5+ amigos).
- **Evidência:** `friends_3d_capture_05.png` vs. `REF-1`; `dash.bin` `socxzp\avatarslotscene.xur` (`btnSlot`, `txtPresence`, `figGameIcon`), `friendslayout1.xur` (slots `"4".."7"`), `friendslayout2.xur` (slots `"1".."5"`), `friendsc` (`189 KB` de animações `wave_n.bin`, `focus_jumpintro_n.bin`).
- **Arquivos Envolvidos:**
  - `emulators/xenia-guide-hud-src/src/xenia/kernel/uch_live_bridge.cc` (upgrade RAM em `soclua` + chave LiveHive `UchSocialFriends` já existente + `XamAvatarGetManifest` por XUID de amigo).
- **Solução Recomendada:** Carregar a lista de amigos via `UchSocialFriends`, popular slots `"4".."7"` (e página 2 `FriendsLayout2.xur` se >4 amigos) com `avatarslotscene.xur` (ou botão de avatar clicável) exibindo Gamertag + presença de cada amigo, manifestos 3D reais/distintos por amigo (do SQLite/LAN quando disponível) e ação `Press` abrindo `RunFriendGamerCardBlade(friend_xuid)` diretamente.
- **Risco:** Médio (exige inspeção precisa de `avatarslotscene.xur` e `XamAvatarGetManifest` por XUID para não travar o renderizador 3D com múltiplos avatares simultâneos).
- **Dependências:** Inspecionar `avatarslotscene.xur` STRN/controles e `XamAvatar*` para XUIDs remotos.
- **Testes Necessários:** Captura ao vivo D3D12 navegando da coluna esquerda (`Grupos`/`Adicionar Amigo`) para a direita (`AlexRetro360`, `SamiraLive`), pressionando `A` no amigo e retornando com `B`.
- **Complexidade Estimada:** Média (`M`).

---

## P1 — Recursos Originais Ausentes ou Subaproveitados que Podem Ser Recuperados Diretamente

### P1.1 — Ativar Diorama 3D & Temas Retail (`Theme0..2` + `ThemePicker.xur` + `diorama.xur`)
- **Problema:** A tela 3D `amigos` e a Dashboard ficam sobre o fundo cinza padrão sem o Diorama 3D (`Diorama1`/`Diorama2`) visto em `REF-1`, mesmo com 3 temas Retail (`52 PNGs` em `_packages/FFFE07DF00000006`) e `ThemePicker.xur` já presentes localmente.
- **Evidência:** `friends_3d_capture_05.png` vs. `REF-1`; `ASSET_INVENTORY.md` §3 (`[8]` `ThemesRoot.xur`/`ThemePicker.xur`, `[3]` `diorama.xur`) e §5 (`FFFE07DF00000006`).
- **Arquivos Envolvidos:** `uch_live_bridge.cc` (`Themes.lub` / `FriendsLayout1.xur` `Diorama1`/`Diorama2`), `emulators/xenia-guide-hud-src/src/xenia/vfs/` (montagem de pacotes de tema STFS se necessário).
- **Solução Recomendada:** Verificar por que `ThemeManager` não aplica o tema ativo em `FriendsLayout1` (`Diorama1`/`Diorama2`) e habilitar a seleção/aplicação de `Theme0..2` (e temas STFS instalados pelo Marketplace) via `MeViewScene → Alterar Tema`.
- **Risco:** Médio.
- **Dependências:** Diagnóstico de `Themes.lub` e `ThemeManager` no `dash.bin`.
- **Testes Necessários:** Captura D3D12 comprovando Diorama 3D atrás dos Avatares em `social → Amigos` e troca de tema em `Alterar Tema`.
- **Complexidade Estimada:** Média (`M`).

### P1.2 — Recuperar `partieslayout1.xur` / `partydetails.xur` Nativos para `social → Amigos → Grupos`
- **Problema:** Clicar em `Grupos` na tela `amigos` abre `RunPartyBlade` (modal cinza), apesar de `dash.xex` já embutir `partieslayout1.xur`, `partieslayout2.xur`, `partydetails.xur` e `partydetailsbuttons.xur`.
- **Evidência:** `ASSET_INVENTORY.md` §3 (`socxzp`) e `main.lub` L185-220 (`_mode == "parties"`).
- **Arquivos Envolvidos:** `uch_live_bridge.cc` (upgrade RAM `soclua` para `_mode == "parties"`).
- **Solução Recomendada:** Conectar o tile `Grupos` ao modo nativo `destination=parties` reutilizando `partieslayout1.xur` + `partydetails.xur` alimentados por `/api/v1/console/party`, mantendo `RunPartyBlade` apenas no Xbox Guide se necessário.
- **Risco:** Médio.
- **Dependências:** P0.2 concluído (reutiliza o mesmo padrão de slot de Avatar 3D).
- **Testes Necessários:** Captura D3D12 de `Amigos → Grupos`, criar grupo, ver membro no palco 3D e voltar com `B`.
- **Complexidade Estimada:** Média (`M`).

### P1.3 — Corrigir Gamerpic Cinza no Topo do Xbox Guide (`hud.xex`) e Glifo `Ⓖ` na `XuiGamerCard` (`gamerprofile.xex`)
- **Problema:** (a) No topo do Xbox Guide (`after_xbox_guide.png`), o Gamerpic aparece como quadrado cinza vazio; (b) na `XuiGamerCard` de `gamerprofile.xex` (`fidelity_after_run2_guide_09.png`), `Pontuação 1250` não exibe o glifo `Ⓖ` ao lado do número.
- **Evidência:** `after_xbox_guide.png` vs. `REF-3`; `fidelity_after_run2_guide_09.png` vs. `REF-2`.
- **Arquivos Envolvidos:** `uch_live_bridge.cc` (`kXamGamerCardProfileDoRead`, `XamReadTileToTexture` / `hud.xex` profile tile path).
- **Solução Recomendada:** Inspecionar qual `setting_id` / chamada `XamReadTileToTexture` o `hud.xex` usa para o Gamerpic do topo (e por que falhou na 1ª abertura) e verificar o controle de ícone `Ⓖ` em `xam.xex::gamercard.xur`.
- **Risco:** Baixo.
- **Dependências:** Nenhuma.
- **Testes Necessários:** Captura D3D12 do Guide (`hud.xex`) + `Editar Perfil` (`gamerprofile.xex`).
- **Complexidade Estimada:** Pequena (`S`).

### P1.4 — Conectar `Editar Perfil → Gamertag` ao Teclado Virtual (`vk.xex`) + SQLite
- **Problema:** Clicar em `Gamertag` em `Editar Perfil` tenta carregar `Dash.LF.GamerTagChange.lex` (ausente no USB 17559).
- **Evidência:** `FUNCTIONAL_DIFFERENCES.md` F4.
- **Arquivos Envolvidos:** `uch_live_bridge.cc` (hook `kProfileRenameAccount` / `Dash.LF.GamerTagChange.lex` -> `XamShowKeyboardUI` + `POST /api/v1/console/profile/settings`).
- **Solução Recomendada:** Interceptar o pedido de troca de Gamertag, abrir `vk.xex` pré-preenchido com o Gamertag atual, validar limites Xbox 360 (`1..15` chars) e persistir no GPD + SQLite.
- **Risco:** Baixo.
- **Dependências:** Endpoint `POST /api/v1/console/profile/settings` (já pronto).
- **Testes Necessários:** Teste ao vivo alterando Gamertag via `vk.xex` e verificando persistência após reinício.
- **Complexidade Estimada:** Pequena (`S`).

### P1.5 — Corrigir Capa Vazia em Destaques de DLC sem Arte (`início` e `jogos`)
- **Problema:** Em `fidelity_after_run1_dash_00.png` e `_05.png`, o tile `Pacote DLC Teste Legal` aparece como retângulo verde vazio com borda branca porque o item de catálogo não resolve uma imagem válida no slot de destaque.
- **Evidência:** `fidelity_after_run1_dash_00.png`, `fidelity_after_run1_dash_05.png`.
- **Arquivos Envolvidos:** `src-tauri/src/infrastructure/system/universal_live_epix.rs`, `xbox_live_http_server.rs`.
- **Solução Recomendada:** Nos slots de destaque da Home/Jogos, priorizar apenas jogos/itens com arte de capa válida (CoverCache ou PNG extraído do STFS via `/api/v1/marketplace/files/<id>/cover`); caso um item não possua imagem válida, usar um tile de sistema com ícone `common://` verificado em vez de slot de imagem quebrada.
- **Risco:** Baixo.
- **Dependências:** Nenhuma.
- **Testes Necessários:** Rust unit test em `universal_live_epix.rs` + captura D3D12 de `início` e `jogos`.
- **Complexidade Estimada:** Pequena (`S`).

---

## P2 — Integrações Incompletas da Universal Live e Validação Funcional

### P2.1 — Investigar `Details.xur` Embutido no `dash.xex` e Adicionar Ação Direta + Legenda `A Selecionar / B Voltar` na Página de Produto
- **Problema:** Página de produto 4 abas (`fidelity_after_run1_dash_08.png`) usa `Template18HD.xur` (sem fundo full-bleed / bloco de metadados do `REF-4`) e omite `A Selecionar` na legenda inferior.
- **Evidência:** `dash.bin` XUIZ `[19]` (`0xCBA600`, `Details.xur`, `DetailsRoot.xur`, `151` arquivos) + `fidelity_after_run1_dash_08.png`.
- **Arquivos Envolvidos:** `universal_live_epix.rs`, `xbox_live_http_server.rs` (e opcionalmente inspeção de `Details.xur`).
- **Solução Recomendada:** Verificar se `Details.xur` suporta navegação EPIX direta; garantir legenda `A Selecionar  B Voltar` e disparo direto de download/instalação `$0` com toast nativo sem passar por modal redundante.
- **Risco:** Médio.
- **Dependências:** P0.1.
- **Testes Necessários:** Rust unit + captura D3D12 da página de produto + aquisição/download direto.
- **Complexidade Estimada:** Média (`M`).

### P2.2 — Validar e Integrar Busca Local na Aba `bing` (`Dash.Search.xex`)
- **Problema:** `bing` renderiza visualmente (`after_bing.png`), mas a consulta end-to-end contra jogos locais e catálogo do Marketplace nunca foi validada em runtime.
- **Evidência:** `AUTHENTICITY_AUDIT.md` (`UNVERIFIED`).
- **Arquivos Envolvidos:** `uch_xhttp_bridge.cc`, `xbox_live_http_server.rs`, `universal_live_epix.rs`.
- **Solução Recomendada:** Testar `bing` ao vivo com captura de log XHTTP para mapear a rota requisitada por `Dash.Search.xex` e responder com resultados reais dos jogos instalados + catálogo local em `127.0.0.1`.
- **Risco:** Médio (`Dash.Search.lex` ausente pode limitar parte do fluxo).
- **Dependências:** Nenhuma.
- **Testes Necessários:** Teste ao vivo digitando termo de busca no `vk.xex` e validando retorno.
- **Complexidade Estimada:** Média (`M`).

### P2.3 — Validar Reprodução Real de Multimídia (`minimediaplayer.xex`, `Player de Vídeo/Música`, `Visualizador de Fotos`)
- **Problema:** As abas `filmes e tv`, `música` e `apps` são atualmente `UNVERIFIED` para mídia real (apenas aparência comprovada).
- **Evidência:** `after_tv_movies.png`, `after_music.png`, `after_apps.png`; `minimediaplayer.xex` + `dash.ExtraAVCodecs*.xex` presentes em `systems/17559/`.
- **Arquivos Envolvidos:** `emulators/xenia-guide-hud-src` (VFS mídia local) e configuração de diretórios de mídia.
- **Solução Recomendada:** Montar 1 arquivo de teste legal de áudio (MP3/WAV) e 1 imagem (JPG/PNG) em pasta de teste isolada e validar ao vivo `Player de Música`, `Visualizador de Fotos` e `Guide → Mídia` (`minimediaplayer.xex`), registrando exatamente o que o Xenia suporta.
- **Risco:** Baixo (diagnóstico primeiro, correção mínima apenas se houver gap de VFS).
- **Dependências:** Nenhuma.
- **Testes Necessários:** Captura ao vivo D3D12 com mídia local reproduzindo/exibindo.
- **Complexidade Estimada:** Pequena-Média (`S–M`).

### P2.4 — Validação Multi-Jogo de Conquistas e Retorno Limpo do Guide In-Game
- **Problema:** O fluxo completo de conquistas (desbloqueio → toast → `gamerprofile.xex` → SQLite → reinício frio) está comprovado ao vivo apenas em *Minecraft* (`584111F7`).
- **Evidência:** `phase_b_5e_*.png`, `phase_b_5f_*.png`.
- **Arquivos Envolvidos:** Sem mudança de código prevista a priori (validação de compatibilidade + ajustes pontuais se encontrados).
- **Solução Recomendada:** Validar um 2º título legal do usuário (ex.: XBLA ou disco) para confirmar desbloqueio, SPA/GPD, toast único e retorno do Xbox Guide ao gameplay.
- **Risco:** Baixo.
- **Dependências:** Segundo jogo legal disponível localmente.
- **Testes Necessários:** Execução ao vivo D3D12 + verificação SQLite/GPD.
- **Complexidade Estimada:** Pequena (`S`).

---

## P3 — Detalhes Visuais, Animações, Áudio e Ergonomia de Controle

### P3.1 — Auditoria e Polimento de Áudio UI (`XAudioSetSpeakerConfig` + Efeitos `.xma` / `dash.xwb`)
- **Problema:** O log ao vivo mostra `!> undefined extern call to 81A72A44 XAudioSetSpeakerConfig`; além disso, a reprodução auditiva dos efeitos originais (`bootanim`, `btn_Focus`, `btn_Select`, `btn_Back`, `tab_Switch`, `BladeOpen`, `NotifyPopup`) ainda não teve verificação sistemática.
- **Evidência:** `xenia_friends_3d.log` + `ASSET_INVENTORY.md` §4.2.
- **Arquivos Envolvidos:** `emulators/xenia-guide-hud-src/src/xenia/apu/` e `xboxkrnl` exports.
- **Solução Recomendada:** Implementar stub seguro de `XAudioSetSpeakerConfig` (retornando `S_OK`), confirmar via log de submissões XMA2 que os sons de navegação da Dashboard e Guide estão sendo decodificados e misturados sem silenciamento indevido.
- **Risco:** Baixo.
- **Dependências:** Nenhuma.
- **Testes Necessários:** Build Xenia Release + verificação no log de áudio (zero `undefined extern call to XAudioSetSpeakerConfig`, clientes XAudio ativos).
- **Complexidade Estimada:** Pequena (`S`).

### P3.2 — Polimento Visual Menor (`A - Z` ícone de lista, legenda `Y Pesquisar` e Photobooth 64×64)
- **Problema:** (a) Tile `A - Z` na aba `jogos` usa ícone de pasta em vez de lista (`REF-5`); (b) legenda `Y Pesquisar` ausente em `jogos`; (c) miniaturas 64×64 do Photobooth em `AvatarEditor.xex` apresentam artefato parcial de resolve EDRAM D3D12.
- **Evidência:** `fidelity_after_run1_dash_05.png` vs. `REF-5`; `UNIVERSAL_LIVE_COMPATIBILITY_MATRIX.md` L25.
- **Arquivos Envolvidos:** `universal_live_epix.rs` (ícone `common://` de lista), investigação D3D12 EDRAM no Xenia (separada).
- **Solução Recomendada:** Trocar ícone `A - Z` para o ícone de lista exato de `common.xzp`; manter investigação de resolve EDRAM do Photobooth isolada por ser código sensível do backend D3D12.
- **Risco:** Baixo (ícone) / Alto (EDRAM D3D12 — tratar separadamente).
- **Dependências:** Nenhuma.
- **Testes Necessários:** Captura D3D12 da aba `jogos`.
- **Complexidade Estimada:** Pequena (`S`) para ícone / Grande (`L`) para EDRAM Photobooth.

### P3.3 — Validação de Ergonomia de Controle Xbox (D-Pad, Analógico, Deadzone, Botão Guide, Repetição)
- **Problema:** Validações recentes usaram `--hid=nop` + `--hid_test_pad_script`; é necessário confirmar em sessão interativa real com controle físico (XInput/SDL/DualSense) a repetição de entrada, deadzone, latência do botão Xbox Guide e handoff/restauração de foco com `windows_gamepad.rs`.
- **Evidência:** `ASSET_INVENTORY.md` §7 (`windows_gamepad.rs`, `xenia/hid/*`).
- **Arquivos Envolvidos:** `src-tauri/src/infrastructure/system/windows_gamepad.rs`, `emulators/xenia-guide-hud-src/src/xenia/hid/`.
- **Solução Recomendada:** Executar checklist com controle físico real em Dashboard, Guide, `AvatarEditor.xex` e in-game; corrigir apenas se houver latência, double-input ou perda de foco no handoff.
- **Risco:** Baixo.
- **Dependências:** Controle físico conectado no Windows.
- **Testes Necessários:** Teste manual guiado + unit tests de `windows_gamepad.rs` caso alterado.
- **Complexidade Estimada:** Pequena (`S`).

---

## P4 — Melhorias de Qualidade, Compatibilidade e Limites Estruturais

### P4.1 — Teste de Campo Hub-to-Hub LAN e System Link em 2 PCs Físicos + `XSessionSearchEx`
- **Problema:** LAN HMAC e QoS (`0,74 ms`) foram validados em 2 instâncias no mesmo PC; falta validação em 2 PCs físicos na mesma rede local e expansão de `XSessionSearchEx` para jogos XBLA.
- **Arquivos Envolvidos:** `emulators/xenia-guide-hud-src/src/xenia/kernel/uch_xnet_lan.cc`, `xgi_app.cc`, `src-tauri/src/infrastructure/system/xbox_lan_network.rs`.
- **Risco:** Médio.
- **Complexidade Estimada:** Grande (`L`).

### P4.2 — Pass-Through Automático para Módulos Retail Opcionais Fornecidos pelo Usuário
- **Problema:** `Guide.Friends.xex`, `Dash.Social.lex`, `Dash.MP.ContentExplorer.lex`, `Dash.PrivacyUI.xex` não existem no `SystemUpdate_17559_USB.zip`.
- **Solução Recomendada:** Manter e documentar claramente a detecção automática (`HasFlashSystemModule`) para que, caso o usuário possua dump legal próprio desses módulos 17559, o Xenia execute-os nativamente sem exigir recompilação.
- **Complexidade Estimada:** Pequena (`S`).

# Matriz Técnica Offline vs. Online — Xbox 360 Retail `17559` + Universal Live

- **Projeto:** Universal Console Hub (UCH) — Xbox 360 Authenticity Lab
- **Data:** 2026-11-30
- **Princípio de Honestidade:** Funcionalidades dos servidores oficiais da Xbox Live (descontinuados/proprietários Microsoft) nunca são presumidas como ativas. Todo tráfego de rede sai exclusivamente em loopback (`127.0.0.1`) ou LAN pareada (`HMAC-SHA256`), com bloqueio explícito de hosts Microsoft (`officialMicrosoftLive: false`).

---

## 1. Taxonomia de Operação (Categorias A–F)

- **A — Totalmente Local:** Opera 100% sem rede nem serviços externos, tanto no Xbox 360 Retail quanto no UCH.
- **B — Offline com Dados Armazenados (Cache/Outbox):** Opera offline utilizando GPD, SQLite, STFS ou outbox durável, sincronizando ao reconectar à Universal Live.
- **C — Exige Serviços Online no Retail Original:** Dependia dos servidores Xbox Live no console original.
- **D — Substituída com Sucesso pela Universal Live (Local/LAN):** Reproduzida localmente (`127.0.0.1`) e/ou via Hub-to-Hub LAN sem servidores Microsoft.
- **E — Não Reproduzível Sem Recursos/Serviços Externos:** Exige infraestrutura proprietária externa (ex.: servidores comerciais, catálogo DRM Microsoft, Bing real).
- **F — Bloqueada por Dependência Técnica ou Licença:** Bloqueada por ausência de executável proprietário no USB 17559, ausência de hardware (Kinect), limitação do Xenia (VoIP XHV) ou limite legal.

---

## 2. Matriz Completa por Funcionalidade

| Funcionalidade | Cat. | Offline no Xbox 17559? | Depende de Conexão? | Depende de Serviço Externo? | Funciona Local no UCH? | Precisa da Universal Live? | Depende de Conteúdo Adicional? | Implementada? | Testada? | Limitações Conhecidas |
|---|---|---|---|---|---|---|---|---|---|---|
| **Boot Cold (`bootanim.xex`) + Dashboard Metro (`dash.xex`)** | **A** | Sim | Não | Não | Sim | Não (offline exibe `dashhome-offline.xml`; online exibe `dashhome.xml`) | `systems/17559/` do usuário | Sim | Sim (D3D12) | Aviso benigno `XAudioSetSpeakerConfig`; 8 abas completas em modo online Universal Live |
| **Login / Criação de Perfil Local (`signin.xex`, `createprofile.xex`)** | **A** | Sim | Não | Não | Sim | Não | `systems/17559/` + HDD `E030...` | Sim | Sim (D3D12) | Sem login Microsoft / download de gamertag oficial |
| **Execução de Jogos Locais (`Meus Jogos`)** | **A** | Sim | Não | Não | Sim | Não | ISOs/GOD/XEX legais do usuário | Sim | Sim (D3D12 *Minecraft*) | Compatibilidade por jogo depende do Xenia Canary |
| **Xbox Guide (`hud.xex`) — Abertura, Navegação e Retorno ao Jogo** | **A** | Sim | Não | Não | Sim | Somente para contadores online | `systems/17559/` | Sim | Sim (D3D12 Dash + In-Game) | Gamerpic do topo do Guide aparece cinza no primeiro frame em `after_xbox_guide.png` (P1) |
| **Desbloqueio de Conquistas & GPD (`xam.xex` + `FFFE07D1.gpd`)** | **B** | Sim | Não | Não | Sim | Somente p/ sync/comparação | Jogo legal do usuário | Sim | Sim (Unit + Real DB + D3D12) | Offline grava em GPD + `uch_achievement_outbox.jsonl` com flush automático ao voltar online |
| **Consulta de Jogos & Conquistas (`gamerprofile.xex`)** | **A / B** | Sim | Não | Não | Sim | Não (enriquecido com ícones SPA/GPD) | `systems/17559/` | Sim | Sim (D3D12) | 100% funcional offline e online |
| **Editor de Avatar 3D (`AvatarEditor.xex`, `AvatarAssetPack.toc`)** | **A** | Sim | Não | Não | Sim | Apenas para sync em SQLite e Loja Grátis | `FFFE07DF00000002` (17559) | Sim | Sim (D3D12) | Artefato parcial EDRAM D3D12 em miniaturas 64×64 do Photobooth |
| **Configurações do Console (`Sistema`, `Armazenamento`, `Rede`, `Preferências`)** | **A** | Sim | Não | Não | Sim | Não | `dash.xex` (`consoles`, `memory`, `network`) | Sim | Parcial (D3D12 `configurações`) | Configurações de hardware real (HDMI físico, Wi-Fi físico) são simuladas pelo Xenia |
| **Players de Mídia (`Player de Vídeo`, `Música`, `Fotos`, `minimediaplayer.xex`)** | **A** | Sim | Não | Não | Parcial | Não | Arquivos locais de mídia + `dash.ExtraAVCodecs*.xex` | Parcial (UI presente) | **Não testada com mídia real** | Requer teste runtime com MP3/WMV/JPG montados em `hdd`/`USB` |
| **Dashboard Home Online (`dashhome.xml`, capas CoverCache, destaques)** | **C / D** | Não (cai em layout offline reduzido) | Sim (loopback) | Não | Sim | **Sim** (`universal_live_epix.rs`) | Jogos locais + CoverCache | Sim | Sim (Unit + Integ. + D3D12) | Sem anúncios/ofertas externas Microsoft |
| **Editar Perfil Completo (8 opções + Gold Gamercard + Persistência)** | **C / D** | Parcial (apenas 3 opções offline) | Sim (loopback) | Não | Sim | **Sim** (`/api/v1/console/profile/settings`) | `gamerprofile.xex` | Sim | Sim (Integ. + D3D12) | `Gamertag` ainda referencia `Dash.LF.GamerTagChange.lex` ausente (precisa ponte `vk.xex` P1) |
| **Aba Social → Tela 3D de Amigos (`FriendsLayout1.xur`)** | **C / D** | Não | Sim (loopback/LAN) | Não | Sim | **Sim** (`UchSocialFriendsSubtitle`, `/friends`) | `dash.xex` (`socxzp`/`soclua`) | Parcial | Sim (D3D12) | Slot `"4"` exibe avatar do usuário ativo em vez de múltiplos avatares de amigos + Diorama de tema (P0) |
| **Lista de Amigos, Pedidos, Bloqueio, Presença & Comparar Conquistas** | **C / D** | Não | Sim (loopback/LAN) | Não | Sim | **Sim** (SQLite v9 + LAN HMAC) | 2º Hub na LAN para multi-PC | Sim | Sim (Integ. 2 Hubs + D3D12) | Sem `Guide.Friends.xex`, no Xbox Guide usa `XamShowMessageBoxUI` (bloco `RunFriendsBlade`) |
| **Mensagens de Texto & Teclado Virtual (`vk.xex`)** | **C / D** | Não | Sim (loopback/LAN) | Não | Sim | **Sim** (`/api/v1/console/messages*`) | `vk.xex` | Sim | Sim (Integ. + D3D12) | `Guide.ChatAndMessenger.xex` ausente no USB 17559 |
| **Party (até 8 jogadores) & Convites** | **C / D** | Não | Sim (loopback/LAN) | Não | Sim | **Sim** (`/api/v1/console/party/*`) | — | Sim | Sim (Integ. + D3D12) | Sem voz (XHV indisponível no Xenia); UI nativa `partieslayout1.xur` já embutida no `dash.xex` ainda não conectada (P1) |
| **Beacons & Activity Feed** | **C / D** | Não | Sim (loopback/LAN) | Não | Sim | **Sim** (`/api/v1/console/beacons*`) | — | Sim | Sim (Integ. + D3D12) | `Guide.Beacons.xex` ausente no USB 17559 |
| **Loja de Avatar (`AvatarEditor.xex` → `Loja de Avatar`, Grátis 0 MSP)** | **C / D** | Não | Sim (loopback) | Não | Sim | **Sim** (`/Catalog/Catalog.asmx`, `/xbos/history.asmx`) | `AvatarAssetPack.toc` + STFS `0x00009000` locais | Sim | Sim (Unit + Integ. + D3D12) | Blade de compra exibe texto `"Universal Live"` (corrigir em P0) |
| **Marketplace (4 Abas, DLC, TU, Temas, Downloads Ativos, Histórico)** | **C / D** | Não | Sim (loopback) | Não | Sim | **Sim** (`xbox_live_http_server.rs` + STFS) | Pacotes STFS legais locais do usuário | Sim | Sim (Integ. + D3D12) | `Dash.MP.ContentExplorer.lex` ausente; usa `Template18HD.xur`; textos com falta de acentos e `(Gratis)` (P0) |
| **System Link / Multiplayer LAN (`uch_xnet_lan` + `XSession*`)** | **A / D** | System Link sim; XLive não | Sim (LAN) | Não | Parcial | **Sim** (LAN discovery + QoS `:3174` + `xsession`) | 2 PCs físicos + título compatível | Parcial | Parcial (2 instâncias locais QoS `0.74 ms`) | Partida jogável em 2 PCs físicos e `XSessionSearchEx` completo ainda pendentes (P4) |
| **Busca Bing (`bing` → `Dash.Search.xex`)** | **C / D / E** | Não | Sim | Bing externo descontinuado | Parcial | Substituível p/ busca local de jogos/catálogo | `Dash.Search.xex` (`Dash.Search.lex` ausente) | Visual / Parcial | **Não testada end-to-end** | Necessita verificação de resposta do endpoint local de busca |
| **Voz (XHV / Party Voice / In-Game Voice Chat)** | **F** | Não | Sim | Não | Não | — | Suporte XHV no Xenia | Não | Verificado como indisponível | `XVoicedIsActiveProcess` / codec / captura VoIP ausentes no Xenia (`voiceChatSupported: false`) |
| **Kinect / Comandos de Voz NUI (`dashnui.xex`)** | **F** | Sim (com sensor) | Não | Não | Não | Não | Sensor físico Kinect + emulação USB NUI | Não | N/A | Sem suporte a hardware Kinect no Xenia |
| **Conta Microsoft, Assinaturas Pagas, Compras Reais, Streaming Netflix/YouTube/Zune Cloud, Privacidade/Família XLive** | **E / F** | Não | Sim | Sim (Microsoft/terceiros) | Não | Intencionalmente bloqueado | Módulos ausentes (`Dash.PrivacyUI.xex`, `Dash.FamilyCenter.xex`, `Dash.MP.AccountMgmt.lex`) + servidores extintos | Bloqueado | Verificado (0 chamadas Microsoft) | Limite legal e técnico permanente |

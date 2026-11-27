# ADR 0005 — Universal Xbox 360 Connected Ecosystem: Rede Própria, Serviços HTTP Locais, Avatares e Infraestrutura de Marketplace

- **Status**: Aceito e em implementação
- **Data**: 2026-11-27
- **Baseado em**: [ADR 0003](file:///c:/Users/loure/OneDrive/%C3%81rea%20de%20Trabalho/univesalconsolehub/docs/adr/0003-xbox360-authentic-experience-architecture.md) e [ADR 0004](file:///c:/Users/loure/OneDrive/%C3%81rea%20de%20Trabalho/univesalconsolehub/docs/adr/0004-universal-xbox-live-architecture.md)

## 1. Auditoria Empírica das Capacidades Reais do Xenia (Antes de Modificar Código)

A inspeção binária e de configuração de `emulators\XENIA_GUIDE_HUD\xenia_canary.exe` (`canary_experimental@9090088`), `xenia-canary.config.toml` e `systems\17559\` estabeleceu os fatos concretos abaixo:

1. **Rede, XNet, XOnline e HTTP no Xenia Guide LLE**:
   - O binário declara exports `NetDll_WSA*`, `NetDll_XHttp*` e `NetDll_Upnp*` além de sondas diagnósticas (`guide_net_probe_seconds`, `guide_trace_live_auth`).
   - Entretanto, `XLiveBaseLogonGetHR`, `XSessionCreate`, `XSessionStart`, `XSessionEnd`, `XGISessionDelete` e `XUserGetANID` estão marcados literalmente no binário como **`implemented in netplay`**, e o arquivo `xenia-canary.config.toml` **não** contém `api_address` nem seção `[Network]`/`[XLive]`.
   - **Consequência arquitetural**: o Hub separa e reporta de forma independente **4 camadas reais de conectividade**:
     1. **Internet do Computador Host** (sonda TCP/DNS real para infraestrutura neutra fora da Microsoft, nunca tocando servidores Xbox Live).
     2. **Conectividade do Processo Xenia** (identificação real de build `Xenia Guide LLE` vs fork `Xenia Canary Netplay` + presença de `api_address` + estado do processo ativo).
     3. **Serviços Locais HTTP/1.1 do Universal Console Hub** (servidor Tokio real em `127.0.0.1:<porta>`, jamais exposto em `0.0.0.0`, com autenticação própria via token Bearer SHA-256 e logs persistentes de comunicação).
     4. **Conectividade entre Consoles / Usuários** (Hub Party local operacional vs System Link LAN / Netplay dependente de fork compatível).
   - O servidor HTTP do Hub também expõe rotas compatíveis com `Xenia-WebServices` (`/players`, `/sessions`) para que qualquer build `Xenia Canary Netplay` configurada pelo usuário com `api_address = "http://127.0.0.1:<porta>"` converse diretamente com o backend próprio do Hub.

2. **Avatares (`AvatarEditor.xex`, `Guide.AvatarMiniCreator.xex` e `AvatarAssetPack.toc`)**:
   - O pacote legal do usuário em `systems\17559\_packages\FFFE07DF00000002\AvatarAssetPack.toc` (~14,6 MB) já está montado via `kernel_system_aux_path`, e os executáveis `AvatarEditor.xex` e `Guide.AvatarMiniCreator.xex` existem em `systems\17559\`.
   - **Estratégia dupla transparente**:
     - **Nativo no Console**: detectar `AvatarAssetPack.toc` + `AvatarEditor.xex` e permitir lançar a Dashboard / `AvatarEditor.xex` diretamente no Xenia com o perfil ativo no Slot 0.
     - **Camada de Compatibilidade do Hub**: fornecer um **Editor Interativo Completo de Avatar** (tipo corporal, pele, cabelo, olhos, barba, roupa, calça, acessórios, expressão e fundo NXE/Metro) persistido por perfil no SQLite (`xbox_live_avatar_profiles`), exibido ao vivo no Gamercard/Editor e servido pela API local, documentando explicitamente o que roda no Xenia vs no aplicativo.

3. **Marketplace & Entrega de Conteúdo**:
   - No binário do Xenia, `XamShowMarketplaceUI*` registra explicitamente que o emulador não acessa o Xbox Marketplace oficial e requer instalação manual de conteúdos.
   - O Hub implementa o **backend funcional completo do Universal Marketplace** (catálogo categorizado em Jogos, DLCs, Title Updates, Avatares, Temas, Adicionais e Conteúdo de Sistema; biblioteca/licenças por perfil; motor real de download HTTP/local retomável com `Range`, Pausar/Retomar/Cancelar, validação SHA-256 em streaming e instalação segura com backup `.bak` prévio).
   - **Zero pirataria e zero DRM bypass**: apenas conteúdos próprios/gratuitos do Hub e fontes locais ou HTTP legalmente fornecidas pelo usuário.

4. **Sincronização Contínua de Conquistas `.gpd`**:
   - Além da sincronização no encerramento da sessão, o `LiveSessionOrchestrator` monitora mudanças de timestamp/tamanho nos arquivos `.gpd` durante sessões ativas de Xbox 360, disparando leitura somente leitura XDBF/GPD e atualização de Gamerscore/histórico em tempo real sem sobrescrever arquivos nativos.

## 2. Evolução Modular (11 Serviços sobre a Base Existente — Zero Duplicação)

Sem duplicar nenhuma tabela ou serviço da entrega anterior (`v5`, 33 tabelas):
- **Migration `0006_xbox_connected_ecosystem.sql` (`v5 -> v6`, 33 → 42 tabelas `STRICT`)**:
  - `#34 xbox_live_auth_sessions` (autenticação própria via hash SHA-256 de Bearer token)
  - `#35 xbox_live_avatar_profiles` (personalização completa de Avatar por perfil)
  - `#36 xbox_live_friend_requests` (solicitações de amizade pendentes/aceitas/recusadas)
  - `#37 xbox_live_profile_privacy` (privacidade e modo de rede por perfil)
  - `#38 xbox_live_profile_favorites` (jogos/títulos favoritos por perfil Xbox 360)
  - `#39 xbox_live_marketplace_items` (catálogo do Universal Marketplace por categoria)
  - `#40 xbox_live_profile_entitlements` (biblioteca/itens adquiridos por perfil)
  - `#41 xbox_live_downloads` (fila, progresso, pausa/retomada, SHA-256 e histórico de instalações)
  - `#42 xbox_live_network_logs` (auditoria real de conectividade e requisições HTTP locais)
- **Módulos adicionados**:
  - `domain/xbox_connected.rs` (contratos puros + classificação honesta de 6 estados)
  - `infrastructure/db/xbox_connected_repo.rs` (persistência transacional SQLite v6)
  - `infrastructure/system/xbox_live_http_server.rs` (servidor HTTP/1.1 real em `127.0.0.1` + streaming `Range`)
  - `application/xbox_connected_service.rs` (Network, Auth/Identity, Avatar, Privacy, Social Requests/Compare, Marketplace & Resumable Content Delivery)

## 3. Classificação Honesta de 6 Estados

| Funcionalidade | Classificação Oficial |
|---|---|
| Perfil no Slot 0, Dashboard Metro/NXE, Xbox Guide (`hud.xex`), leitura `.gpd` e `AvatarEditor.xex` (com arquivos legais) | **FUNCIONANDO NATIVAMENTE NO XENIA** |
| Seleção automática de perfil, monitoramento live de `.gpd`, presença ligada à sessão, API HTTP `127.0.0.1` + ponte Netplay `/players`/`/sessions` | **FUNCIONANDO POR INTEGRAÇÃO COM O HUB** |
| Editor interativo de Avatar do Hub, Marketplace com downloads retomáveis + SHA-256 + instalação com backup, tokens de autenticação próprios, privacidade, comparação de conquistas | **FUNCIONANDO APENAS NO APLICATIVO** |
| Gold Virtual, solicitações de amizade locais, grupos, mensagens e salas `local_party` | **SIMULADO LOCALMENTE** |
| XOnline nativo no Guide (`XLiveBaseLogonGetHR`, `XSession*`, Xbox Marketplace dentro do `dash.xex`, multiplayer System Link em `XENIA_GUIDE_HUD`) | **BLOQUEADO POR LIMITAÇÃO DO XENIA** |
| Federação multi-PC com servidor comunitário remoto externo / catálogo web externo automatizado | **PLANEJADO, AINDA NÃO IMPLEMENTADO** |

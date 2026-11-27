# ADR 0004 — Universal Xbox Live: Arquitetura de Ecossistema Local Integrado ao Xbox 360 (Xenia Canary / Guide LLE)

- **Status**: Aceito e em implementação
- **Data**: 2026-11-27
- **Contexto Relacionado**: [ADR 0003](file:///c:/Users/loure/OneDrive/%C3%81rea%20de%20Trabalho/univesalconsolehub/docs/adr/0003-xbox360-authentic-experience-architecture.md)

## 1. Diagnóstico Técnico Empírico (Etapa 1)

Uma auditoria técnica direta sobre a instalação local do **Xenia Guide LLE** (`canary_experimental@9090088`, modo portátil), sua configuração (`xenia-canary.config.toml`), seu HDD virtual (`hdd\Partition1\Content\...`) e seus arquivos binários revelou os mecanismos reais utilizados pelo Xbox 360 emulado:

### 1.1 Armazenamento de Perfis e XUID
- **Layout de Disco**: Em builds `Xenia Guide LLE` (`xam-lle-dashboard`), o HDD virtual da console reside em `hdd\Partition1\Content\<16-HEX-XUID>\FFFE07D1\00010000\`, contendo:
  - `<XUID>` (contêiner STFS `CON `) e `<XUID>.stfs\` (pasta expandida lida/escrita em tempo real pelo `xam.xex` / `ProfileManager`).
  - `Account` (404 bytes, formato retail criptografado com chave proprietária Microsoft). **Regra legal inegociável**: o Universal Console Hub **NUNCA** embute chaves proprietárias de descriptografia retail da Microsoft; nomes de Gamertag nativos são lidos de cabeçalhos STFS não criptografados, da saída real do `ProfileManager` no `xenia.log` (`Loaded <Gamertag> (GUID: <XUID>)`) e do banco local SQLite.
  - `FFFE07D1.gpd` (perfil principal da Dashboard, formato `XDBF` v`0x10000`) e `<TitleID>.gpd` (ex.: `584111F7.gpd` para Minecraft Xbox 360 Edition), além de `PEC.stfs\<TitleID>.gpd` (Profile Embedded Content, ignorado na contagem para evitar duplicação).
- **Formato de XUID Compatível**:
  - Perfis locais/offline do Xbox 360 utilizam identificadores de 64 bits (16 dígitos hexadecimais maiúsculos, nunca `0000000000000000`) no espaço de prefixo offline/local `0xE000xxxxxxxxxxxx` (retail offline) ou `0xE030xxxxxxxxxxxx` (Xenia Guide LLE / Canary local, ex.: `E030000077AD8650`).
  - O Hub valida rigorosamente formato 16-hex, rejeita `0000000000000000` e impõe `UNIQUE(xuid)` no SQLite para impedir qualquer colisão.
- **Criação Nativa de Perfis sem Chaves Proprietárias**:
  - O Xenia Guide LLE expõe a cvar `[Profiles] create_profile_gamertag` (`--create_profile_gamertag=<Gamertag>`): *"Create a profile with this gamertag at startup unless one already has it — with an emulated hard drive the profile is written in the console's own form, so the real xam sees it too."*
  - O Hub utiliza o próprio executável do Xenia para provisionar perfis nativos em formato STFS real quando solicitado (e quando o Xenia estiver configurado), adotando o XUID exato gerado pelo emulador, sem nunca fabricar nem assinar arquivos `Account` com chaves proprietárias.
- **Seleção Automática na Inicialização**:
  - Como `xenia-canary.config.toml` pode sobrepor flags de linha de comando em builds Canary, ao ativar ou iniciar um perfil Xbox 360, o Hub:
    1. Cria backup obrigatório `.bak.<timestamp>` antes de gravar qualquer alteração em `xenia-canary.config.toml`;
    2. Atualiza `logged_profile_slot_0_xuid = "<XUID>"` na seção `[Profiles]`;
    3. Passa `--logged_profile_slot_0_xuid=<XUID>` (e `--create_profile_gamertag=<Gamertag>` se o perfil ainda estiver pendente de provisionamento no disco) no array direto de argumentos (`Command::new`), sem shell.

### 1.2 Formato Real XDBF / GPD e Conquistas
A inspeção binária direta dos arquivos `.gpd` reais confirmou a estrutura big-endian `XDBF`:
- **Cabeçalho (24 bytes BE)**: `magic ("XDBF")`, `version (u32 = 0x10000)`, `entry_table_len (u32)`, `entry_count (u32)`, `free_table_len (u32)`, `free_count (u32)`.
- **Tabela de Entradas (18 bytes BE cada)**: `namespace (u16)`, `id (u64)`, `offset (u32)`, `length (u32)`, com base de dados em `24 + entry_table_len * 18 + free_table_len * 8`. Entradas de sincronização `id == 0x100000000` (`SyncList`) e `0x200000000` (`SyncData`) são ignoradas.
- **Namespaces úteis (leitura estritamente somente leitura com validação de limites)**:
  - **Namespace `1` (Achievements)**: cabeçalho de 28 bytes (`struct_size`, `achievement_id`, `image_id`, `gamerscore`, `flags`, `unlock_filetime` em ticks de 100ns desde `1601-01-01T00:00:00Z`) seguido por 3 strings UTF-16BE terminadas em NUL (`name`, `unlocked_description`, `locked_description`).
    - Desbloqueio real: `(flags & 0x00030000) != 0` (`0x00010000` offline, `0x00020000` online).
    - Conquista secreta: `(flags & 0x00000008) == 0` (`SHOW_UNACHIEVED` ausente).
  - **Namespace `2` (Images)**: ícones PNG embutidos (`89 50 4E 47 ...`), importados no `CoverCache` com validação de magic bytes e SHA-256.
  - **Namespace `3` (Settings)**: metadados do perfil (ex.: Gamerscore acumulado no `FFFE07D1.gpd`).
  - **Namespace `4` (Titles)**: registros de títulos jogados em `FFFE07D1.gpd` (`title_id`, `achievements_unlocked / total`, `gamerscore_earned / possible`, nome UTF-16BE do título).
  - **Namespace `5` (Strings)**: `id = 0x8000` com nome do título no `<TitleID>.gpd`.

### 1.3 XAM, XOnline, Avatares e Xenia Canary Netplay
- **XAM / Xbox Guide (`hud.xex`)**: No `Xenia Guide LLE`, `xam.xex` e `hud.xex` rodam em LLE real. Ao abrir o Xbox Guide dentro do console, o jogador vê **nativamente** o perfil logado em `slot 0` (Gamertag, Gamerpic STFS, Gamerscore e conquistas gravadas nos `.gpd`s).
- **XOnline e Netplay**: A auditoria binária de `emulators\XENIA_GUIDE_HUD\xenia_canary.exe` confirmou **0 ocorrências** de `api_address` e stubs `XOnline*` marcados como `implemented in netplay`. O fork `AdrianCassar/xenia-canary` (Netplay com `api_address` + `Xenia-WebServices` + System Link LAN/vLAN) é um ramo upstream distinto do fork `Xenia Guide LLE` (`xam-lle-dashboard`).
  - **Decisão**: Preservar o `Xenia Guide LLE` como runtime primário da dashboard/Guide autêntica e implementar detecção real de capacidades Netplay (`detect_netplay_capabilities`, inspecionando `api_address` / `upnp` / `network_guid` no `.toml`) + gerenciamento funcional de grupos/sessões locais LAN/Party no Hub, comunicando com total honestidade quando o executável atual exige um fork Netplay para System Link / REST API.
- **Avatares**: O pacote legal do usuário em `systems\17559\_packages\FFFE07DF00000002` (`AvatarAssetPack.toc`) montado via `kernel_system_aux_path` com `allow_avatar_initialization = true` permite que o editor 3D autêntico rode dentro da Dashboard original. O Hub detecta essa disponibilidade em disco e armazena preferências/cartão visual do perfil sem falsificar renderização proprietária nem distribuir ativos da Microsoft.

## 2. Arquitetura Modular do Universal Xbox Live

Seguindo estritamente Clean Architecture (Regra de Dependência apontando para dentro):

1. **Domínio (`src-tauri/src/domain/xbox_live.rs`)**: entidades puras, enums (`XboxSubscriptionState`, `XboxPresenceState`, `XboxGamerZone`, `XboxSessionMode`, `XboxAchievementOrigin`), validadores de Gamertag (1–15 ASCII) e XUID (16-hex único), sem dependências de SQLite/Tauri/OS.
2. **Persistência (`Migration 0005`, `v4 -> v5`, 25 -> 33 tabelas `STRICT`)**:
   - Adição aditiva `ALTER TABLE trophies ADD COLUMN points INTEGER NOT NULL DEFAULT 0 CHECK (points >= 0);`
   - 8 novas tabelas `STRICT` isoladas por perfil: `xbox_live_profiles`, `xbox_live_profile_titles`, `xbox_live_profile_achievements` (com trigger de imutabilidade em `origin`), `xbox_live_friends`, `xbox_live_groups`, `xbox_live_group_members`, `xbox_live_messages`, `xbox_live_sessions`.
   - Repositório dedicado (`src-tauri/src/infrastructure/db/xbox_live_repo.rs`) com transações `BEGIN IMMEDIATE` e isolamento estrito entre perfis.
3. **Adaptador Somente Leitura XDBF/GPD (`src-tauri/src/adapters/trophies/xenia_gpd_reader.rs`)**:
   - Parser puro e à prova de arquivos truncados/corrompidos; implementa `TrophyReaderPort` para `"xbox360"` e alimenta tanto o Universal Trophy Center quanto o Universal Xbox Live.
4. **Serviço de Aplicação (`src-tauri/src/application/xbox_live_service.rs`)**:
   - Opera de forma independente mesmo com o Xenia fechado.
   - Sincroniza perfis/GPD/Gamerpics do Xenia sob demanda, no boot do Hub e automaticamente ao encerrar sessões em `LiveSessionOrchestrator`.
   - Deriva presença real (`playing`, `in_dashboard`, `online`, `away`, `offline`) a partir do `ActiveSessionSnapshot` do `LiveSessionOrchestrator`.
   - Impõe controle de recursos sociais via **Gold Virtual** (`virtual_gold_active`), sempre identificado explicitamente como ecossistema local independente (nunca Microsoft Xbox Live oficial).
   - Fornece backup de diretórios nativos de perfil e exportação/importação JSON de perfis sem ativos proprietários.
5. **Interface (`src/pages/UniversalXboxLivePage.tsx`)**:
   - Identidade visual fiel ao Xbox 360 (NXE / Metro / Guide): superfície grafite escura, blocos limpos sem glassmorphism/neon, acento verde Xbox `#107C10`/`#52B043` e fita Gold Virtual `#D4A017`, 100% navegável por controle e teclado, complementando (nunca substituindo) o Xbox Guide original.

## 3. Matriz de Honestidade e Limites

| Recurso | Classificação | Detalhe Técnico |
|---|---|---|
| Perfis múltiplos, Gamertag, XUID único, persistência SQLite, backup/exportação | **Nativo / Hub (Implementado e testado)** | Banco SQLite v5 (`STRICT`, WAL), isolamento por perfil e backup `.bak`. |
| Provisionamento nativo no Xenia + login automático no Slot 0 (`dash.xex` / `hud.xex`) | **Integração nativa Xenia** | `logged_profile_slot_0_xuid` (com `.bak`) + `--create_profile_gamertag`. |
| Leitura de conquistas, timestamps FILETIME, ícones PNG e Gamerscore dos `.gpd` | **Nativo Xenia (Somente leitura)** | Parser XDBF em `FFFE07D1.gpd` e `<TitleID>.gpd` (`origin='emulator'`). |
| Registro manual de conquistas no Hub | **Registro do Hub (Explícito)** | Marcado como `origin='local'` / `Registro Manual do Hub`, nunca disfarçado de nativo. |
| Assinatura Gold Virtual, Amigos locais, Grupos, Mensagens locais, Presença real | **Ecossistema local Universal Xbox Live** | Presença ligada às sessões reais do Hub; sem falsificação de serviços Microsoft. |
| Multiplayer System Link / XOnline via `api_address` | **Dependente de fork Xenia Netplay** | Detectado automaticamente no `.toml`; `XENIA_GUIDE_HUD` não possui `api_address`. |
| Servidores oficiais Microsoft Xbox Live / descriptografia retail de `Account` | **Não suportado (Proibido)** | Nenhum acesso/spoofing oficial nem chaves proprietárias no repositório. |

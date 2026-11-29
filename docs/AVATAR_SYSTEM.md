# Sistema Completo de Avatares 3D Xbox 360 — Universal Console Hub

> **Princípio Inegociável:** O Universal Console Hub **nunca** recria o Editor de Avatar ou a Loja de Avatar em React/HTML como substituto do sistema original do Xbox 360, **nunca** inclui binários ou ativos proprietários (`AvatarEditor.xex`, `AvatarAssetPack.toc`, `dash.xex`, `xam.xex`, pacotes STFS comerciais ou chaves RSA/HV) no repositório e **nunca** contata servidores oficiais da Microsoft (`officialMicrosoftLive: false`). Toda a experiência executa os executáveis originais **Retail `2.0.17559.0`** fornecidos localmente pelo usuário, com a infraestrutura online substituída transparentemente pela **Universal Live** em loopback local (`127.0.0.1`) e **todo o catálogo da Loja de Avatar 100% gratuito (`0 MSP / Grátis`)**.

---

## 1. Inventário Técnico Completo dos Componentes Originais (Retail `2.0.17559.0`)

Todos os arquivos proprietários permanecem locais em `emulators/XENIA_GUIDE_HUD/systems/17559/` (fora do Git) com integridade **100% intocada em disco**:

| Componente Original | Caminho Local | Tamanho | SHA-256 Verificado | Papel Real |
|---|---|---:|---|---|
| **`AvatarEditor.xex`** (`584D07D1`, `XAVATAR 2.0.17559.0`) | `systems/17559/AvatarEditor.xex` / `_sysext/20449700/AvatarEditor.xex` | `18.378.752 B` | `4F322FE7B9956CF1FAA74345B0C723B0EC92541D7B83655A3C823A3BDF4E2598` | Estúdio 3D autêntico do Xbox 360: Seletor Inicial, `Alterar Características`, `Alterar Meu Estilo`, **`Loja de Avatar`**, `Brindes`, `Imagem do Jogador` (Photobooth) e `Salvar e Sair`. |
| **`AvatarAssetPack.toc`** | `systems/17559/_packages/FFFE07DF00000002/AvatarAssetPack.toc` | `14.662.168 B` | `A8C90B3DB5C6349A55FCB72EDA47E08E4940F88FABDA4FF73025D9728832DAA8` | Catálogo binário Retail 17559 (cabeçalho `0x28`, `1.282` entradas, stride `0x10C`, `1.103` ativos `STRB`, **`391` itens vestíveis** com nomes nativos PT-BR e EN, `pack_ts = 0x01C8F109A19CB2E0`). |
| **`gamerprofile.xex`** | `systems/17559/gamerprofile.xex` | `110.592 B` | `A99FB2AE20C4B3FFAB9FA5F6A73E5766B49FBED5716E8B4D3752D1B97B83AAD4` | Aberto por `Guide → Configurações → Perfil → Editar Perfil → Avatar`; invoca `XamLaunchAvatarEditor` (`0x7DB`) para abrir o `AvatarEditor.xex` nativamente sem erro `0x8B050008`. |
| **`dash.xex`** | `systems/17559/dash.xex` | `5.971.968 B` | `3AD8F38D070EAF63CADAC0697E3E8802C565CBFD0825A485347C5D718014F927` | Dashboard Metro Retail 17559: renderiza o Avatar 3D customizado colorido na tela `entrar ou sair` e na aba `social`, com tile `Loja Xbox Avatar` abrindo `AvatarEditor.xex`. |
| **`xam.xex`** | `systems/17559/xam.xex` | `2.424.832 B` | `78B3DBD8AE866F4258F5444205486EA9F8451AFAA30F469C875DCF345F828467` | Runtime LLE oficial (`XAVATAR 2.0.17559.0`), gerencia `FFFE07D1.gpd`, `XamAvatarGetAssetBinary` (`0x5F5`), `XamAvatarGetAssetIcon` (`0x5F3`) e `XamAvatarSetManifest`. |
| **`hud.xex`** | `systems/17559/hud.xex` | `118.784 B` | `37E10612AFDE211E1D349838704F7CC2648AD5A4D1F8CA459F18ECD2C1F31AC7` | Xbox Guide original (`Painel Xbox`), fornece entrada `Configurações → Perfil` e `Jogos e Aplicativos → Prêmios`. |
| **`Guide.AvatarMiniCreator.xex`** | `systems/17559/Guide.AvatarMiniCreator.xex` | `495.616 B` | Local (não versionado) | Mini-criador do Guide (`XamShowAvatarMiniCreatorUI`, ordinal `0x6A4`). |

---

## 2. Persistência Real no Perfil Xbox 360 (`FFFE07D1.gpd`) & SQLite v8

1. **Gravação Autêntica pelo `AvatarEditor.xex` / `xam.xex` LLE:**
   - Ao clicar em **`Salvar e Sair`**, o runtime grava o bloco binário `X_AVATAR_METADATA` de **`1.000` bytes (`0x3E8`)** no XDBF `hdd/Partition1/Content/<XUID>/FFFE07D1/00010000/<XUID>.stfs/FFFE07D1.gpd`:
     - **Retail 17559 Setting ID:** `0x63E80044` (`XPROFILE_AVATAR_INFO_1`, namespace `3` — também compatível com `0x63E83FFF` em namespaces `3`/`6`)
     - **Tipo XDBF:** `6` (`XUSER_DATA_TYPE_BINARY`, `24 B` cabeçalho + `1.000 B` payload)
     - **Layout de `X_AVATAR_ASSET_ID` (16 bytes big-endian):**
       `{component_mask:08x}-{entry_index:04x}-{body_type:04x}-{ts_hi}` com flag `0xC0` no byte 8 (`c1c8f109a19cb2e0`), por exemplo:
       - `Camiseta Macaco`: `00000008-008e-0001-c1c8-f109a19cb2e0`
       - `Calça Cargo`: `00000010-008f-0001-c1c8-f109a19cb2e0`
2. **Sincronização com SQLite v8 (`56` tabelas `STRICT`):**
   - [`universal_live_avatar.rs`](file:///c:/Users/loure/OneDrive/%C3%81rea%20de%20Trabalho/univesalconsolehub/src-tauri/src/infrastructure/system/universal_live_avatar.rs) lê `FFFE07D1.gpd` em modo estritamente somente-leitura, extrai os `1.000` bytes, calcula `SHA-256` e persiste por perfil em `xbox_live_avatar_manifests` (isolamento estrito por `profile_id`/`xuid`).
   - O hook `XamAvatarSetManifest` + retorno `584D07D1 → FFFE07D1` em `uch_live_bridge.cc` disparam `POST /api/v1/console/avatar/sync-gpd` automaticamente.

---

## 3. Loja Xbox Avatar Original (`AvatarEditor.xex`) 100% Gratuita via Universal Live

Implementada sem recriar a interface — o próprio **`AvatarEditor.xex` Retail 17559** consome a API local Universal Live em `http://127.0.0.1:<port>`:

| Camada / Endpoint | Implementação | Comportamento Verificado |
|---|---|---|
| **Storefront Epix XML** (`GET /api/v1/universal-live/avatar-store/<locale>/avatarmarketplace.xml`) | [`universal_live_avatar_store.rs`](file:///c:/Users/loure/OneDrive/%C3%81rea%20de%20Trabalho/univesalconsolehub/src-tauri/src/infrastructure/system/universal_live_avatar_store.rs) | Gramática SAX exata do Retail 17559 (elementos filhos `<property><name>...</name><value>...</value></property>`, `<channeldef><description>...</description>`, comandos `param2`: `items:all`, `storelist:alltitles`, `items:shirt`, `items:trouser`, `items:costume`, `items:shoes`, `items:hat`, `items:glasses`, `items:access`). |
| **Catálogo Xbox Live** (`GET/POST /Catalog/Catalog.asmx/Query`) | `universal_live_avatar_store.rs` + `xbox_live_http_server.rs` | Responde `FindCategories` (IDs Retail `13150..13650` + raiz `14001`), `FindGames` (`584D07D1` + títulos de pacotes STFS `0x00009000` do usuário) e `FindGameOffers` (`MediaTypes=47`, filtro bitmask `AvatarBodyTypes`, **`<price>0</price>`**, **`<priceText>Grátis</priceText>`** para todos os `391` itens + pacotes STFS locais). |
| **Histórico de Compras** (`POST /xbos/history.asmx/Query`) | `uch_live_bridge.cc` (`XMsgInProcessCall` `FC / 0x58007` → `127.0.0.1:<port>`) + `xbox_live_http_server.rs` | Retorna `PurchaseHistory` em XML a partir de `xbox_live_avatar_inventory` do perfil ativo, sem tocar servidores Microsoft. |
| **Ícones & Prova 3D ao Vivo** | `uch_live_bridge.cc` (`XamAvatarGetAssetBinary` `0x5F5` & `XamAvatarGetAssetIcon` `0x5F3`) + `/global/t.<tid>/avataritem/<guid>/128` + `/api/v1/universal-live/avatar-assets/<tid>/avataritems/<guid>.acp` | Itens do `AvatarAssetPack.toc` resolvem o `STRB` 3D real pelo próprio `xam.xex` LLE (prova 3D em tempo real no avatar); ícones 128×128 PNG servem miniaturas reais embutidas de STFS `0x00009000` ou silhuetas geométricas procedurais limpas por categoria (zero ativos com copyright). |
| **Checkout Nativo `$0 / Grátis`** | `uch_live_bridge.cc` (`XamShowMarketplaceUI` / `XamShowNuiMarketplaceUI` → `RunAvatarStorePurchaseBlade`) + `POST /api/v1/console/avatar/store/acquire` | Intercepta `XamShowMarketplaceUI`, resolve o `offerId` de 64 bits (incluindo o formato de metades invertidas `(low32<<32)\|high32` do Retail 17559), exibe blade nativo **`Loja de Avatar — Universal Live`** (`Grátis — 0 MSP`), persiste em `xbox_live_avatar_inventory` (e instala STFS `0x00009000` no HDD quando aplicável) e exibe toast nativo `XNotifyQueueUI` **`Adquirido (Grátis): <item>`**. |
| **Importação Legal STFS `0x00009000`** | `POST /api/v1/console/avatar/import-stfs` + `import_user_stfs_avatar_package` | Valida cabeçalho STFS (`LIVE`/`PIRS`/`CON `) + `ContentType == 0x00009000`, extrai miniatura PNG embutida quando presente e instala localmente em `hdd/Partition1/Content/0000000000000000/<TitleID>/00009000/`. |
| **Correções de ABI / Compatibilidade no Fork Xenia** | [`uch_live_bridge.patch`](file:///c:/Users/loure/OneDrive/%C3%81rea%20de%20Trabalho/univesalconsolehub/docs/xenia-fork/uch_live_bridge.patch) | (1) `StackArgList::get32()` em `xboxkrnl_strings.h` corrigido para `util::get_arg_32` (eliminando `(null)` em URLs de catálogo e crash em `_snwprintf_entry`); (2) bypass estritamente controlado em `XeKeysVerifyRSASignature` apenas para carregamento local quando `--uch_live_enabled` está ativo sem chave proprietária embutida; (3) `XMsgInProcessCall(0xFC, 0x58007)` preenchendo `XONLINE_SERVICE_INFO` em loopback com `wReserved=1`. |

---

## 4. Evidências de Verificação (Camadas Separadas + Ao Vivo em D3D12)

### A. Verificação Ao Vivo em D3D12 (`xenia_canary.exe` Release + `universal-console-hub.exe` Release)
1. **Criação, Edição 3D & Salvamento em `FFFE07D1.gpd`**: Seletor inicial → Estúdio 3D → `Alterar Características` → `Alterar Meu Estilo` (`Camiseta Macaco`) → `Salvar e Sair` → `0x63E80044` (`1.000 B`, `SHA-256: A391A20B...`) persistido no HDD virtual e sincronizado no SQLite v8 (`avatar_b3_14.png`).
2. **Persistência após Reinício Frio**: Novo processo limpo do Xenia renderiza o Avatar 3D customizado em cores na tela `entrar ou sair` (`avatar_e2_03.png`) e na aba `social` do Metro 17559 (`avatar_e1_00.png`).
3. **Loja Xbox Avatar 100% Funcional e Gratuita**: Storefront (`avatar_c_04.png`, `avatar_c_06.png`) → `Todos` → `Para a Parte Inferior` (`Página 1 de 7`) → todos os 8 tiles com ícones PNG sem `(!)` → **prova 3D ao vivo da `Calça Cargo` vestida no Avatar** (`avatar_c_09.png`) → blade **`Loja de Avatar — Universal Live`** (`Grátis — 0 MSP`, `avatar_c_10.png`) → `POST /api/v1/console/avatar/store/acquire` `HTTP 200` → toast nativo **`Adquirido (Grátis): Calça Cargo`** (`avatar_c_12.png`) e retorno limpo com 0 crashes (`avatar_c_13.png`).
4. **Integração Nativa pelo Xbox Guide (`gamerprofile.xex`)**: `Guide → Configurações → Perfil → Editar Perfil → Avatar` (`avatar_e1_04.png`) abre diretamente `AvatarEditor.xex` (`avatar_e1_09.png`) com **zero `0x8B050008`**.
5. **Photobooth (`Imagem do Jogador`)**: `AvatarEditor.xex → Imagem do Jogador` abre a tela autêntica `Escolha a pose` (`Supermodelo`, `Página 1 de 7`, `avatar_e1_12.png`) e confirmação `Usar esta imagem como a sua imagem do jogador?` (`avatar_e1_14.png`).

### B. Limitações Conhecidas Documentadas Honestamente
- **Miniaturas 64×64 do Photobooth (D3D12 EDRAM Resolve):** No Xenia Canary atual, o render target pequeno usado para gerar as miniaturas 64×64 das poses no Photobooth apresenta artefato parcial de resolve EDRAM sobre o fundo azul (`avatar_e1_12.png` / `avatar_e1_14.png`), embora o palco 3D principal e todo o fluxo do Photobooth executem nativamente.
- **Compatibilidade por Jogo (`Minecraft: Xbox 360 Edition`, `584111F7`):** A inspeção direta dos imports XEX2 de `584111F7` confirma que *Minecraft* utiliza skins voxel próprias e não importa as APIs 3D `XamAvatar*` (apenas `XamUserReadProfileSettings`/`XamUserWriteProfileSettings` e prêmios via `XUserAwardAvatarAssets` `0xB0071`). Jogos que usam `XamAvatarGetManifestLocalUser` / `XamAvatarGetAssets` herdam o runtime real `xam.xex` LLE + `AvatarAssetPack.toc` + `FFFE07D1.gpd` (`0x63E80044`), sujeitos à compatibilidade individual de renderização de cada título no Xenia Canary.
- **Pacotes Comerciais STFS `0x00009000`:** Nenhum DLC comercial é embutido ou baixado pelo Hub; o catálogo base expõe os `391` itens vestíveis autênticos do `AvatarAssetPack.toc` local do usuário e integra automaticamente quaisquer pacotes STFS `0x00009000` legais importados pelo usuário.

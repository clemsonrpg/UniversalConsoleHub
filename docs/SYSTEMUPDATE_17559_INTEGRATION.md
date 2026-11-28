# Integração do SystemUpdate 2.0.17559.0 (Metro Retail) — Universal Console Hub

> **Fase 7 — Complete Original Xbox 360 Experience**  
> **Princípio Inegociável:** O Universal Console Hub **nunca redistribui, empacota ou versiona no Git** binários proprietários da Microsoft (`.xex`, `.xzp`, `.toc`, pacotes PIRS/STFS, NAND, KeyVault ou chaves RSA). Todos os arquivos oficiais abaixo pertencem exclusivamente ao `SystemUpdate_17559_USB` fornecido localmente pelo usuário fora do controle de versão (`emulators/XENIA_GUIDE_HUD/systems/17559/`).

---

## 1. Visão Geral da Montagem 2.0.17559.0

A instalação local `emulators/XENIA_GUIDE_HUD/systems/17559/` contém **576 arquivos extraídos** da atualização oficial Retail **`2.0.17559.0`** (`SystemUpdate_17559_USB.zip`, `115.992.188 B`, `152` entradas PIRS/XEX/XZP).

No Xenia Canary Guide HUD (`xenia-canary.config.toml`), as partições oficiais do Xbox 360 são montadas em modo **somente leitura** e isoladas dos dados do usuário:

| Ponto de Montagem Xbox 360 | Diretório Local (Não Versionado) | Conteúdo Autêntico 2.0.17559.0 |
|---|---|---|
| `\SYS\` / Flash (`$flash`) | `systems/17559/` | `xam.xex`, `dash.xex`, `hud.xex`, `huduiskin.xex`, `gamerprofile.xex`, `signin.xex`, `createprofile.xex`, `vk.xex`, `Xam.Community.xex`, `Guide.AvatarMiniCreator.xex`, `bootanim.xex`, `deviceselector.xex` |
| `\Device\Harddisk0\SystemAuxPartition` | `systems/17559/_packages/FFFE07DF00000002/` | `AvatarAssetPack.toc` (`14.662.168 B`, `1.103` ativos 3D `STRB` + `AvatarAssetPackLegacyV1.toc`) |
| `\Device\Harddisk0\SystemExtPartition` | `systems/17559/_sysext/` | `20449700/AvatarEditor.xex` (`18.378.752 B`, Title ID `584D07D1`, `XAVATAR 2.0.17559.0`) + pacotes `FFFE07DF0000000{1,2,6,8}` (`58,19 MB`) |
| `\Device\Harddisk0\Partition1\Content` | `hdd/Partition1/Content/` | Perfis XDBF/STFS (`E030...`), `FFFE07D1.gpd` (configuração binária `0x63E83FFF` do Avatar 3D), conquistas e itens STFS `0x00009000` |

---

## 2. Separação Estrita de Versões (Zero Mistura de Pacotes)

Durante a auditoria da Fase 7 (`docs/xbox360-original-assets/ADDITIONAL_ASSETS.md`), inspecionamos também o disco Retail `Minecraft - Xbox 360 Edition` (XGD2, `7,8 GB`), que embute um `$SystemUpdate` anterior (`su20076000_00000000`, `11,7 MB`) e um `AvatarAssetPack` anterior (`13,79 MB`).

- **Decisão técnica:** **Nunca** misturar binários ou TOCs de revisões anteriores com a árvore `2.0.17559.0`. A biblioteca `XAVATAR : 2.0.17559.0` dentro de `xam.xex` e `AvatarEditor.xex` exige consistência exata com `FFFE07DF00000002/AvatarAssetPack.toc` (`SHA-256: A8C90B3D...`).

---

## 3. Fluxo de Boot e Substituição de Infraestrutura Online (Universal Live Takeover)

1. **Boot Autêntico (`bootanim.xex` → `xam.xex` LLE → `dash.xex` + `hud.xex`):**
   - `xam.xex` (`2.424.832 B`) roda integralmente em LLE dentro do Xenia Guide HUD.
   - `uch_live_bridge` instala hooks seletivos apenas nos thunks de importação de `xam.xex` dos módulos de interface (`dash.xex`, `hud.xex`, `gamerprofile.xex`, `Xam.Community.xex`, `signin.xex`) e, opcionalmente, nos jogos (`--uch_live_hook_games`), mantendo `xam.xex`, `AvatarEditor.xex`, `huduiskin.xex`, `vk.xex` e demais módulos críticos de sistema preservados.
2. **EPIX e LiveHive 100% Locais (`127.0.0.1`):**
   - Tanto os hooks LLE (`uch_live_bridge.cc`) quanto os exports HLE (`xam_info.cc`: `XamQueryLiveHiveA/W`, `XamGetLiveHiveValueA/W`) consultam o resolvedor unificado `ResolveLiveHiveValue(...)`, apontando `EpixXManUriRoot`, `EpixXManManifestUriPath` e `GameImageAssetUriRoot` exclusivamente para `http://127.0.0.1:<port>/api/v1/universal-live/...`.
   - Qualquer tentativa de conexão a domínios Microsoft/Xbox Live (`*.xboxlive.com`, `*.microsoft.com`, `*.msftncsi.com`) é isolada localmente pelo `uch_xhttp_bridge` e registrada na trilha de auditoria SQLite (`/api/v1/console/network-audit`).
3. **Preservação do Fluxo Nativo de Perfil e Avatar 3D:**
   - Na Fase 7, `XamShowGamerCardUI` (`kShowGamerCardUI`) passa a encaminhar chamadas do **próprio perfil do usuário 0** (traduzindo o `onlineXuid` independente `0009...` para o `localXuid` `E030...`) diretamente ao `xam.xex` LLE real → abrindo **`gamerprofile.xex`** autêntico → **`Customize Avatar`** → **`AvatarEditor.xex` (`584D07D1`)**.
   - Ao sair de `AvatarEditor.xex` (`584D07D1`) para `dash.xex` (`FFFE07D1`), o bridge aciona automaticamente `POST /api/v1/console/avatar/sync-gpd`, extraindo em modo somente leitura o bloco binário real `0x63E83FFF` (`1000 bytes`, `X_AVATAR_METADATA`) de `FFFE07D1.gpd` para a tabela SQLite v8 `xbox_live_avatar_manifests`.

---

## 4. Inventário de Recursos Embutidos no `dash.xex` Retail 17559 e Restauração das 8 Abas Metro NXE

A inspeção direta das seções XUIZ embutidas em `dash.xex` (`2.0.17559.0`, `SHA-256: 3AD8F38D...`, preservado **100% intacto em disco**) confirmou que as abas do Metro Dashboard **não são executáveis independentes**, mas sim layouts XUR e módulos Lua 5.1.4 big-endian carregados diretamente pelo `dash.xex`:

| Seção / Binário Retail 17559 | Conteúdo Original Identificado | Utilização no Universal Live |
|---|---|---|
| `dash.xex` → `epix` (`0x92BBC580`) | Templates oficiais `Template1HD.xur` (9 slots, `home`), `Template3HD.xur` (10 slots, `games`), `Template4HD.xur` (7 slots, `bing`), `Template6HD.xur` (8 slots, `settings`), `Template8HD.xur` (8 slots, `tv & movies`, `music`, `apps`) | Alimentados pelo manifesto EPIX local `http://127.0.0.1:<port>/api/v1/universal-live/epix/$locale/dashhome.xml` com todas as **8 abas Metro NXE** (`bing`, `home`, `social`, `games`, `tv & movies`, `music`, `apps`, `settings`) e tiles PNG Metro Studio RFC 1951 |
| `dash.xex` → `socxzp` (`0x92AC2380`) + `soclua` (`0x92ADE280`) | Cena 3D `HubChannelLayout.xur`, `MeSlotScene.xur/.lub`, `ButtonSlotScene.xur/.lub`, `HubChannel.lub` (bytecode Lua 5.1.4 big-endian) | Canal `social` (`channel://BuiltIn.Social.Lua.Offline.xzp`) com **upgrade cirúrgico apenas em RAM convidada** (`20.096 → 17.756 B`, 5 protos em `HubChannel.lub`, `dash.xex` intocado em disco) + hook `XamUserReadProfileSettings[Ex]` (`ExecuteRaw`, ABI PPC 10 args `sp+0x5C`) desbloqueando `MeSlotScene` (Avatar 3D, Gamertag, Gamerscore, grade 3×3), badge dinâmico `Friends` (`UchSocialFriendCount`) via corrotina `self:Start`, remoção do card offline e ações funcionais (`Friends → RunFriendsBlade`, `Activity Feed → RunBeaconsBlade`, `Avatar Store → AvatarEditor.xex`) |
| `dash.xex` → `luaxbox` (`0x92A81080`), `hubui`, `dashlua` | Bindings Lua `Xbox.User.GetProfileInfo`, `Xbox.System.GetLiveHiveValue`, `Social.*` | Unificados ao backend SQLite local do Hub sem tráfego Microsoft |
| `Dash.Search.xex`, `gamerprofile.xex`, `AvatarEditor.xex`, `hud.xex`, `huduiskin.xex`, `xam.xex` | Busca local, Perfil Retail, Editor de Avatar 3D (`584D07D1`), Xbox Guide e núcleo XAM LLE | Executados nativamente com integridade binária preservada (hashes SHA-256 intactos) |

## 5. Componentes Presentes vs. Ausentes no Pacote USB 17559

Inventário detalhado completo em [`SYSTEMUPDATE_INVENTORY.md`](file:///c:/Users/loure/OneDrive/Área%20de%20Trabalho/univesalconsolehub/docs/xbox360-original-assets/SYSTEMUPDATE_INVENTORY.md) e [`SOCIAL_MODULES.md`](file:///c:/Users/loure/OneDrive/Área%20de%20Trabalho/univesalconsolehub/docs/xbox360-original-assets/SOCIAL_MODULES.md):

- **Presentes e utilizados nativamente:** `dash.xex` (com `epix`, `socxzp`, `soclua`, `luaxbox`, `hubui`, `dashlua`), `Dash.Search.xex`, `hud.xex`, `huduiskin.xex`, `xam.xex`, `gamerprofile.xex`, `AvatarEditor.xex` (`584D07D1`), `Guide.AvatarMiniCreator.xex`, `AvatarAssetPack.toc`, `Xam.Community.xex`, `vk.xex`, `signin.xex`, `createprofile.xex`, `bootanim.xex`.
- **Ausentes no `SystemUpdate_17559_USB.zip`:**
  1. `Dash.Social.lex` (pacote Lua baixado dinamicamente da Xbox Live na era 360: `ActivitySlotScene.lub`, `FriendsButton.lub`, `FriendsScene.lub`, responsável pelos avatares 3D adicionais de amigos em `AvatarSlotScene.xur`). **Alternativa técnica aplicada:** upgrade em memória de `HubChannel.lub` embutido em `soclua` + integração ao SQLite do Universal Live (preservando 100% do layout Retail de `social`, Avatar 3D próprio, Gamertag, Gamerscore, grade 3×3, contador real `Friends` e abertura nativa de `RunFriendsBlade` / `RunBeaconsBlade` / `AvatarEditor.xex`).
  2. Executáveis `Guide.Friends.xex`, `Guide.Beacons.xex`, `Guide.ChatAndMessenger.xex` e `Xam.LiveMessenger.xex` (o pacote USB contém apenas recursos de localização delta `BDES v1`: `L.Guide.Friends.xex.friends.xzp`, `L.Guide.Beacons.xex.media.xzp`, `L.Guide.ChatAndMessenger.xex.media.xzp`).
- **Transparência obrigatória:** Os módulos sociais substitutos (`Amigos`, `Pedidos`, `Mensagens`, `Party até 8`, `Beacons & Atividade`, `Sessões LAN`) são renderizados usando a interface nativa do `xam.xex` (`XamShowMessageBoxUI`, `XamShowKeyboardUI`, `XNotifyQueueUI`) e **explicitamente identificados como módulos independentes do Universal Live**, jamais disfarçados como executáveis originais da Microsoft.

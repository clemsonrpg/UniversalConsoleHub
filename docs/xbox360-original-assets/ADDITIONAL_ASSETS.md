# Inventário de Fontes Adicionais, Discos & Referências Técnicas

- **Data da Auditoria**: 2026-11-28
- **Escopo**: Todas as fontes locais adicionais encontradas no ambiente + referências públicas de engenharia reversa consultadas na Parte 1.2 (nenhum arquivo foi inventado ou baixado ilegalmente).

---

## 1. Fontes Locais Adicionais Verificadas em Disco

### 1.1 Disco Retail ISO: `Minecraft - Xbox 360 Edition (World) (En,Ja,Fr,De,Es,It,Pt,Zh,Ko).iso`
- **Caminho Local (fora do Git)**: `C:\Users\loure\OneDrive\Área de Trabalho\Minecraft - Xbox 360 Edition (World) (En,Ja,Fr,De,Es,It,Pt,Zh,Ko).iso` (`7.838.695.424 B`, partição XDVDFS XGD2 em `0xFD90000`).
- **Componentes de Sistema e Conteúdo Encontrados na Partição XDVDFS (inspeção somente leitura)**:
  - `$SystemUpdate/su20076000_00000000` (`11.726.848 B`, `PIRS`, `ct=0x000B0000`, `tid=FFFE07D1`, versão mais antiga do disco — **não misturar** com o System Update `2.0.17559.0` de `115,9 MB`).
  - `$SystemUpdate/system.manifest` (`30.980 B`, `XMNP`).
  - **`AvatarAssetPack`** (`13.799.424 B`, `PIRS`, `ct=0x00008000`, `tid=FFFE07DF`, `dn='AvatarAsset'`) — confirma exatamente a categoria da Parte 3.4 (`~13,2 MB` em disco, separado do `SystemUpdate_17559_USB` que já fornece o `FFFE07DF00000002` `2.0.17559.0` de `16.064.512 B` / `AvatarAssetPack.toc` de `14.662.168 B`). **Decisão técnica**: manter exclusivamente o `FFFE07DF00000002` da versão `2.0.17559.0` para evitar incompatibilidade de versão com `xam.xex` / `AvatarEditor.xex` `2.0.17559.0`.
  - **`$TitleUpdate/584111F7/tu00000001_00000000`** (`30.478.336 B`, `PIRS`, `ct=0x000B0000`, `tid=584111F7`, `dn='Minecraft Title Update'`).
  - **`Content/0000000000000000/584111F7/000D0000/49AAD81B9FCDA45E4A03D71BFCB353F8FADB236C58`** (`118.661.120 B`, `PIRS`, `ct=0x000D0000`, `dn='Minecraft: Xbox 360 Edition'`).

### 1.2 Outras Instalações Locais de Xenia
| Diretório Local | Arquivos Relevantes | Observação de Compatibilidade |
|---|---|---|
| `emulators/XENIA_EDGE/system/` | `175` arquivos (`sysext/20449700/Xam.Community.xex`, `L.xam.xex.*.xzp`, `PlayReady.xex`, `Xna_TitleLauncher.xex`) | Mesma geração `2.0.17559.0` (`20449700`); sem executáveis sociais adicionais (`Guide.Friends/Beacons/ChatAndMessenger` ou `Xam.LiveMessenger` ausentes também lá). |
| `emulators/XENIA/dash/` | `dash.xex`, `shrdres.xzp` | Cópia isolada usada pela instalação padrão do Xenia Canary (não alterada). |
| `C:\Users\loure\Downloads\dash.xex` | `2.596.864 B` | Versão distinta/anterior de `dash.xex`; **não misturar** com o `dash.xex` `2.0.17559.0` (`5.971.968 B`). |

---

## 2. Pesquisa nas Fontes Técnicas de Engenharia Reversa (Parte 1.2)

| Referência | Achados Técnicos Verificados | Impacto na Arquitetura da Fase 7 |
|---|---|---|
| **`Trinculo54/XB360_DASH`** | Documenta a anatomia do `hud.xex` (`hud` XUIZ), `huduiskin.xex` (`skin` + `xam` XUIZ) e confirma que `Guide.Friends.xex`, `Guide.Beacons.xex` e `Guide.ChatAndMessenger.xex` eram baixados sob demanda via Xbox Live para o HDD, deixando apenas seus delta-packs `L.*.xzp` no USB 17559. | Valida nossa estratégia: usar 100% os módulos Retail existentes (`dash.xex`, `hud.xex`, `huduiskin.xex`, `gamerprofile.xex`, `AvatarEditor.xex`, `Guide.AvatarMiniCreator.xex`, `Xam.Community.xex`) e implementar módulos sociais independentes integrados nativamente ao HUD para os 3 módulos ausentes. |
| **`InvoxiPlayGames/x360-research` & `consolemods.org`** | Documentam a separação estrita em 2 estágios no Xbox 360: (1) arquivos de flash/dashboard (`su20076000_00000000`) e (2) partições estendidas `SystemExtPartition` (`_sysext/20449700/*`) e `SystemAuxPartition` (`FFFE07DF00000002/AvatarAssetPack.toc`). Sem `SystemAuxPartition`, os avatares ficam cinzas ou o Avatar Editor falha. | Confirma por que o nosso fork Xenia Guide HUD monta `\Device\Harddisk0\SystemAuxPartition` → `_packages\FFFE07DF00000002` e `\Device\Harddisk0\SystemExtPartition` → `_sysext`. |
| **`dbox.tools` (`584D07D1`, discos `2718`, `2530`, `2622`, `2970`)** | Cataloga o Title ID `584D07D1` (`AvatarEditor.xex`, `14–18 MB` conforme revisão do dashboard), `AvatarAssetPack` (`~13,2 MB` em discos intermediários vs. `14,66 MB` `AvatarAssetPack.toc` na 17559), `Xam.Community.xex` e `Xam.LiveMessenger.xex` (presente apenas em dashboards mais antigos antes da descontinuação do Windows Live Messenger no Xbox 360). | Confirma não misturar `Xam.LiveMessenger.xex` ou `AvatarEditor.xex` de discos mais antigos com a build `2.0.17559.0`. |
| **`AdrianCassar/xenia-canary` (Netplay Fork)** | Referência comparativa para `XamParseGamerTileKey`, `XamReadTileToTexture`, stubs de `XamUserValidateAvatarManifest`, `XSession*` e presença online. | Mantemos integralmente nosso fork local `c373z/xenia-guide-hud` (com LLE `xam.xex` real!), usando essas assinaturas ABI apenas como referência comparativa para complementar HLE e pontes LLE/Universal Live. |

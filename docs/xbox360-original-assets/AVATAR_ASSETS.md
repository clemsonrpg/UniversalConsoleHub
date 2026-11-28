# Inventário e Arquitetura de Assets de Avatar 3D (Partes 3 e 4)

- **Data da Auditoria**: 2026-11-28
- **Separação Obrigatória (Parte 4)**: Inventariamos separadamente as 5 categorias distintas do ecossistema de Avatares do Xbox 360.

---

## 1. Separação Estrita das 5 Categorias de Avatar

| # | Categoria | Localização Real Encontrada | Versão / Compatibilidade 17559 | Tamanho | SHA-256 |
|---|---|---|---|---:|---|
| **1** | **System Update do Dashboard** | `updates/SystemUpdate_17559_USB.zip` → `su20076000_00000000` (`dash.xex`, `xam.xex`, `hud.xex`, `gamerprofile.xex`) | `2.0.17559.0` ✅ Exata | `115.992.188 B` (ZIP) | Ver `SYSTEMUPDATE_INVENTORY.md` |
| **2** | **Dados Adicionais de Avatar do Update (`FFFE07DF`)** | `_sysext/Content/0000000000000000/FFFE07DF/00008000/FFFE07DF0000000{1,2,6,8}` + `_packages/FFFE07DF00000006/` (`13` animações `Sleep*.bin`) | `2.0.17559.0` ✅ Exata | `58.191.872 B` (4 PIRS) | `0001: 81D5FB97...` · `0002: 9DCEF5B4...` · `0006: EDBF716D...` · `0008: 0113CF33...` |
| **3** | **AvatarAssetPack (3D Skeletons/Meshes/Clothes)** | `_packages/FFFE07DF00000002/AvatarAssetPack.toc` + `AvatarAssetPackLegacyV1.toc` (montado em `\Device\Harddisk0\SystemAuxPartition`) | `2.0.17559.0` ✅ Exata (`1.103` ativos binários `STRB`, v2, `1.282` entradas) | `14.662.168 B` + `1.252.000 B` | `A8C90B3DB5C6349A55FCB72EDA47E08E4940F88FABDA4FF73025D9728832DAA8` |
| *(ref)* | *(AvatarAssetPack de Disco Anterior — NÃO misturar)* | `Minecraft - Xbox 360 Edition (...).iso :: AvatarAssetPack` | Versão de disco anterior ⚠️ Incompatível com 17559 | `13.799.424 B` | Mantido intocado na ISO |
| **4** | **Avatar Editor Executável & Recursos** | `systems/17559/AvatarEditor.xex` (`_sysext/20449700/AvatarEditor.xex`) + `Guide.AvatarMiniCreator.xex` + `L.AvatarEditor.xex.{common,controlp,MEDIA}.xzp` | `2.0.17559.0` · `Title ID 584D07D1` ✅ Exata | `18.378.752 B` + `495.616 B` + `100.085 B` (`L.*`) | `AvatarEditor.xex`: `4F322FE7B9956CF1FAA74345B0C723B0EC92541D7B83655A3C823A3BDF4E2598` |
| **5** | **Avatar Items Individuais (`Content Type 0x00009000`)** | Varredura completa de `hdd/Partition1/Content/`, `content/` e ISO local | Nenhum pacote STFS comercial `0x00009000` externo fornecido pelo usuário até o momento | `0` pacotes comerciais externos | Inventário local do Universal Live suporta registro e detecção automática de pacotes legais `0x00009000` fornecidos pelo usuário em `hdd/Partition1/Content/0000000000000000/<TitleID>/00009000/` |

---

## 2. Anatomia Interna do `AvatarEditor.xex` (`584D07D1`, `2.0.17559.0`)

- **PE Original**: `AvatarEditor.exe` (`XEX_HEADER_BOUNDING_PATH: \SEP\20449700\AvatarEditor.xex`).
- **Biblioteca embutida**: `XAVATAR : 2.0.17559.0` (mesma revisão que `xam.xex` LLE!).
- **Imports**: exclusivamente `xam.xex` e `xboxkrnl.exe`.
- **Recursos XUIZ embutidos no XEX2**:
  - `584D07D1` (`12.031 B`) — metadados de título
  - `common` (`994.473 B`) — componentes XUI compartilhados (+ delta `L.AvatarEditor.xex.common.xzp` `53.406 B`)
  - `controlp` (`487.943 B`) — controles de UI (+ delta `L.AvatarEditor.xex.controlp.xzp` `7.531 B`)
  - `MEDIA` (`13.525.088 B`) — cenas XUR, ícones, efeitos e sons do editor (+ delta `L.AvatarEditor.xex.MEDIA.xzp` `39.148 B`)
- **Persistência no Perfil Retail (`FFFE07D1.gpd`)**:
  - O Avatar Runtime da `xam.xex` persiste o manifesto binário de `1.000 bytes` (`0x3E8`, estrutura `X_AVATAR_METADATA`) no setting `XPROFILE_GAMERCARD_AVATAR_INFO_1` (`0x63E83FFF`) dentro do `FFFE07D1.gpd` do perfil em `hdd/Partition1/Content/<XUID>/FFFE07D1/00010000/<XUID>.stfs/FFFE07D1.gpd`.
  - Na auditoria inicial do perfil `clemson rpg` (`E030000077AD8650`), `FFFE07D1.gpd` ainda não continha o setting `0x63E83FFF`, explicando a silhueta 3D cinza observada em `phase7_probe_avatar_editor_00.png` antes da criação/salvamento do avatar no editor.

# Pesquisa de HDD Virtual, Armazenamento de Sistema & Conteúdo Instalado (Parte 7)

- **Data da Auditoria**: 2026-11-28
- **Política de Segurança (Parte 7.1)**: Todas as inspeções foram executadas exclusivamente em modo somente leitura, sem alterar NAND, KeyVault, assinaturas Retail ou licenças. Nenhum dump de HDD ou conteúdo protegido é versionado no Git.

---

## 1. Estrutura Real do HDD Emulado (`emulators/XENIA_GUIDE_HUD/hdd/Partition1`)

O Xenia Guide HUD monta `emulators/XENIA_GUIDE_HUD/hdd/Partition1` como `\Device\Harddisk0\Partition1` (gravável pelo console), além de `\Device\Harddisk0\SystemExtPartition` (`systems/17559/_sysext`, somente leitura) e `\Device\Harddisk0\SystemAuxPartition` (`systems/17559/_packages/FFFE07DF00000002`, somente leitura).

| Caminho no HDD Virtual | Tipo / Formato | Title ID | Tamanho | Observações Verificadas |
|---|---|---|---:|---|
| `Partition1/Content/E030000077AD8650/FFFE07D1/00010000/E030000077AD8650` | `CON` (Perfil Xbox 360) | `FFFE07D1` | `40.960 B` | Perfil local `clemson rpg` (`E030000077AD8650`) |
| `.../E030000077AD8650.stfs/Account` | Bloco Retail Criptografado | — | `404 B` | Preservado intocado (zero descriptografia proprietária no Hub) |
| `.../E030000077AD8650.stfs/FFFE07D1.gpd` | `XDBF` (Dashboard GPD) | `FFFE07D1` | `14.558 B` | Contém `8` entradas no momento da auditoria inicial; ainda sem `XPROFILE_GAMERCARD_AVATAR_INFO_1` (`0x63E83FFF`) até salvar o avatar no `AvatarEditor.xex` |
| `.../E030000077AD8650.stfs/FFFE07D1.fit` | `XDBF` | `FFFE07D1` | `13.739 B` | Fitness/Dashboard auxiliary GPD |
| `.../E030000077AD8650.stfs/584111F7.gpd` + `PEC.stfs/584111F7.gpd` | `XDBF` (Conquistas) | `584111F7` | `29.530 B` + `2.468 B` | Conquistas reais de *Minecraft: Xbox 360 Edition* |
| `.../E030000077AD8650.stfs/4D530A81.gpd` | `XDBF` (Conquistas) | `4D530A81` | `18.100 B` | Registro histórico de título no perfil |
| `Partition1/Content/0000000000000000/FFFE07DF/00040000/ContentCache.pkg` | `CON` (`ct=0x00040000`) | `FFFE07DF` | `40.960 B` | Cache de conteúdo (`CDIs.bin`, `1.548 B`) |
| `Partition1/Content/0000000000000000/584111F7/00004000/DBAAB86EAACBF2296E55EB8A7CD33B56` | `CON` (`ct=0x00004000`) | `584111F7` | `45.056 B` + `117,4 MB` | Instalação GoD/link de *Minecraft* exibida em `My Games` |
| `Partition1/BoxArt/{4d530a81,584111f7}/{large,small}boxart.jpg` | JPEG | — | `42.584 B` cada | Capas em cache no HDD virtual |

---

## 2. Dump de HDD Físico de Console (Pendência Opcional do Usuário)

- **Situação atual**: Não há dump de HDD físico de um console Xbox 360 real presente no ambiente analisado.
- **O que um dump legítimo de HDD físico do usuário poderia acrescentar no futuro** (somente se o usuário fornecer cópia local de seu próprio console):
  - Módulos sob demanda baixados pela Xbox Live antiga em `Hdd1:\Content\0000000000000000\FFFE07DF\...` ou partição `SysExt` (`Guide.Friends.xex`, `Guide.Beacons.xex`, `Guide.ChatAndMessenger.xex`, `Guide.MP.Download.xex`), desde que confirmados na versão `2.0.17559.0`.
  - Pacotes pessoais de **Avatar Items** (`Content Type 0x00009000`) em `Hdd1:\Content\0000000000000000\<TitleID>\00009000\`.
- **Importante**: Todo o fluxo da Fase 7 (**Dashboard Metro 17559 + Avatar Editor 3D Original `AvatarEditor.xex` + AvatarAssetPack 17559 + Xbox Guide + Social/Party/Beacons/Mensagens/Marketplace Universal Live**) funciona **sem exigir** um dump de HDD externo.

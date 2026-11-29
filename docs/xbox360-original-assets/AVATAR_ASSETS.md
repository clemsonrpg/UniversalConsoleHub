# Inventário e Arquitetura de Assets de Avatar 3D (Retail `2.0.17559.0`)

- **Última Auditoria:** 2026-11-29
- **Separação Obrigatória:** Inventário rigoroso das 5 categorias distintas do ecossistema de Avatares do Xbox 360, preservando todos os arquivos originais intocados em disco e fora do controle de versão.

---

## 1. Separação Estrita das 5 Categorias de Avatar

| # | Categoria | Localização Real Encontrada | Versão / Compatibilidade 17559 | Tamanho | SHA-256 Verificado (Intocado) |
|---|---|---|---|---:|---|
| **1** | **System Update do Dashboard** | `updates/SystemUpdate_17559_USB.zip` → `su20076000_00000000` (`dash.xex`, `xam.xex`, `hud.xex`, `gamerprofile.xex`) | `2.0.17559.0` ✅ Exata | `115.992.188 B` (ZIP) | `dash.xex`: `3AD8F38D070EAF63CADAC0697E3E8802C565CBFD0825A485347C5D718014F927` · `xam.xex`: `78B3DBD8AE866F4258F5444205486EA9F8451AFAA30F469C875DCF345F828467` · `hud.xex`: `37E10612AFDE211E1D349838704F7CC2648AD5A4D1F8CA459F18ECD2C1F31AC7` · `gamerprofile.xex`: `A99FB2AE20C4B3FFAB9FA5F6A73E5766B49FBED5716E8B4D3752D1B97B83AAD4` |
| **2** | **Dados Adicionais de Avatar do Update (`FFFE07DF`)** | `_sysext/Content/0000000000000000/FFFE07DF/00008000/FFFE07DF0000000{1,2,6,8}` + `_packages/FFFE07DF00000006/` (`13` animações `Sleep*.bin`) | `2.0.17559.0` ✅ Exata | `58.191.872 B` (4 PIRS) | `0001: 81D5FB97...` · `0002: 9DCEF5B4...` · `0006: EDBF716D...` · `0008: 0113CF33...` |
| **3** | **AvatarAssetPack (Malhas, Roupas, Texturas & Ícones 3D)** | `_packages/FFFE07DF00000002/AvatarAssetPack.toc` + `AvatarAssetPackLegacyV1.toc` (montado em `\Device\Harddisk0\SystemAuxPartition`) | `2.0.17559.0` ✅ Exata (`1.282` entradas, `1.103` `STRB`, **`391` itens vestíveis** com nomes PT-BR e EN) | `14.662.168 B` + `1.252.000 B` | `A8C90B3DB5C6349A55FCB72EDA47E08E4940F88FABDA4FF73025D9728832DAA8` |
| *(ref)* | *(AvatarAssetPack de Disco Anterior — NÃO misturar)* | `games/Minecraft_Xbox360_584111F7.iso :: AvatarAssetPack` | Versão de disco anterior ⚠️ Incompatível com 17559 | `13.799.424 B` | Mantido intocado na ISO |
| **4** | **Avatar Editor Executável & Recursos** | `systems/17559/AvatarEditor.xex` (`_sysext/20449700/AvatarEditor.xex`) + `Guide.AvatarMiniCreator.xex` + `L.AvatarEditor.xex.{common,controlp,MEDIA}.xzp` | `2.0.17559.0` · `Title ID 584D07D1` ✅ Exata | `18.378.752 B` + `495.616 B` + `100.085 B` (`L.*`) | `AvatarEditor.xex`: `4F322FE7B9956CF1FAA74345B0C723B0EC92541D7B83655A3C823A3BDF4E2598` |
| **5** | **Avatar Items Individuais (`Content Type 0x00009000`)** | `hdd/Partition1/Content/0000000000000000/<TitleID>/00009000/` e staging `hdd/Partition1/AvatarStorePackages/<TitleID>/` | Importação legal local via `POST /api/v1/console/avatar/import-stfs` | Fornecido localmente pelo usuário (`0` pacotes comerciais distribuídos no Hub) | Validação automática de cabeçalho `LIVE`/`PIRS`/`CON `, `ContentType = 0x00009000`, extração de miniatura PNG embutida (`0x1712`/`0x171A`) e exposição gratuita (`0 MSP`) na Loja de Avatar Universal Live |

---

## 2. Anatomia Interna do `AvatarAssetPack.toc` & `AvatarEditor.xex` (`2.0.17559.0`)

- **Estrutura de `AvatarAssetPack.toc`:**
  - Cabeçalho: `0x28` bytes (`+0x10`: `pack_ts = 0x01C8F109A19CB2E0`, `+0x1C`: `entry_count = 1.282`).
  - Tabela de entradas: stride fixo `0x10C` (`+0x00`: `data_offset`, `+0x04`: `data_size`, `+0x08`: `component_mask`, `+0x0C`: `body_type`, `+0xA4`: `icon_guid` 16B, `+0xC4`: offset string UTF-16BE EN, `+0xE8`: offset string UTF-16BE PT-BR).
  - GUID canônico (`X_AVATAR_ASSET_ID`): `{mask:08x}-{entry_index:04x}-{body_type:04x}-{ts_hi}` com `0xC0` no byte 8 (`c1c8-f109a19cb2e0`).
- **Categorias de Marketplace no `AvatarEditor.xex` (`0x923245B8`):**
  - `13150` Trajes (`0x1000`), `13200` Parte Superior (`0x0008`), `13250` Parte Inferior (`0x0010`), `13300` Sapatos (`0x0020`), `13350` Chapéus (`0x0040`), `13400` Luvas (`0x0080`), `13450` Óculos (`0x0100`), `13500` Pulsos (`0x0200`), `13550` Brincos (`0x0400`), `13600` Anéis (`0x0800`), `13650` Incrementos (`0x4000`).
- **Persistência no Perfil Retail (`FFFE07D1.gpd`):**
  - Confirmado ao vivo no perfil `clemson rpg` (`E030000077AD8650`): `AvatarEditor.xex` + `xam.xex` LLE gravam o bloco de `1.000` bytes (`X_AVATAR_METADATA`) no setting **`0x63E80044`** (`XPROFILE_AVATAR_INFO_1`, namespace `3` — `SHA-256: A391A20BCF5A5577227701ED4977EEDE7101A3BDA9C7E3EB7BD3043B1028B7A4`), sincronizado automaticamente com `xbox_live_avatar_manifests` no SQLite v8.

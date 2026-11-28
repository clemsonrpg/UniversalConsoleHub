# Sistema de Avatar 3D Xbox 360 — Universal Console Hub (Fase 7)

> **Princípio Inegociável:** O Universal Console Hub **nunca** cria um editor de avatar 3D fake em React/HTML disfarçado de Xbox 360, **nunca** inclui binários/assets proprietários (`AvatarEditor.xex`, `AvatarAssetPack.toc`, `se_17489_hv_kernel.bin`) no repositório e **nunca** derrota verificação criptográfica RSA com chaves embutidas.

---

## 1. Arquitetura Completa do Sistema de Avatar 3D (`2.0.17559.0`)

O sistema de Avatar do Universal Console Hub integra os componentes autênticos do `SystemUpdate_17559_USB` fornecido localmente pelo usuário com persistência binária e inventário em SQLite v8 (`56` tabelas `STRICT`):

| Componente | Localização / Implementação | Papel na Fase 7 |
|---|---|---|
| **`AvatarEditor.xex`** (`584D07D1`, `18.378.752 B`, `XAVATAR 2.0.17559.0`) | `systems/17559/AvatarEditor.xex` e `_sysext/20449700/AvatarEditor.xex` (local, não versionado) | Aplicativo oficial 3D de customização de Avatar. Lançado a partir do Dashboard Metro 17559 online pelo Portal Universal Live (`Perfil & Conquistas → Editar Avatar 3D`) via `XamLoaderLaunchTitleEx` (`0x1A5`). |
| **`gamerprofile.xex`** (`110.592 B`) | `systems/17559/gamerprofile.xex` (local) | Aberto nativamente via **`Guide → Settings → Profile`** após correção do pass-through de 1 argumento em `XamShowGamerCardUI` (`0x2C4`). Expõe `Edit Profile → Gamer Picture / Profile Name / Avatar`. |
| **`Guide.AvatarMiniCreator.xex`** (`495.616 B`) | `systems/17559/Guide.AvatarMiniCreator.xex` (local) | Mini-criador oficial do Guide (`XamShowAvatarMiniCreatorUI`, ordinal `0x6A4`). |
| **`AvatarAssetPack.toc`** (`14.662.168 B`, `1.103` ativos `STRB`, SHA-256 `A8C90B3D...`) | `systems/17559/_packages/FFFE07DF00000002/` montado como `\Device\Harddisk0\SystemAuxPartition` | Pacote base de malhas/texturas/animações 3D carregado por `xam.xex` LLE (usado no render 3D da silhueta no Metro 17559). |
| **Leitor XDBF `0x63E83FFF` Somente-Leitura** | [`universal_live_avatar.rs`](file:///c:/Users/loure/OneDrive/Área%20de%20Trabalho/univesalconsolehub/src-tauri/src/infrastructure/system/universal_live_avatar.rs) | Extrai com verificação de limites o bloco binário exato de `1000` bytes (`0x3E8`, `X_AVATAR_METADATA`) gravado em `FFFE07D1.gpd` (`XPROFILE_GAMERCARD_AVATAR_INFO_1`), calcula `SHA-256`, detecta `body_type_code` e escaneia pacotes locais STFS `0x00009000` sem modificar assinaturas originais. |
| **Persistência SQLite v8** | [`0008_phase7_avatar_party_beacons.sql`](file:///c:/Users/loure/OneDrive/Área%20de%20Trabalho/univesalconsolehub/src-tauri/src/infrastructure/db/sql/0008_phase7_avatar_party_beacons.sql) + [`xbox_phase7_repo.rs`](file:///c:/Users/loure/OneDrive/Área%20de%20Trabalho/univesalconsolehub/src-tauri/src/infrastructure/db/xbox_phase7_repo.rs) | Tabelas `STRICT` `xbox_live_avatar_manifests` e `xbox_live_avatar_inventory`, expostas por `GET /api/v1/console/avatar`, `POST /api/v1/console/avatar/sync-gpd`, `/award` e `/equip`. |
| **APIs XAM / XGI no Fork Xenia** | `xam_avatar.cc`, `xgi_app.cc`, `uch_live_bridge.cc` | `XamUserValidateAvatarManifest` (`0x207`, validação real não-nula/não-zerada), `XamAvatarManifestGetBodyType`, `XamAvatarSetManifest` (dispara sync assíncrono com o Hub), `XUserAwardAvatarAssets` (`0xB0071` → grava no inventário SQLite + toast nativo `XNotifyQueueUI`), e sync automático ao retornar de `584D07D1` → `FFFE07D1`. |

---

## 2. Formato Binário `XPROFILE_GAMERCARD_AVATAR_INFO_1` (`0x63E83FFF`)

Quando o console salva um Avatar 3D, o `xam.xex` escreve uma entrada no namespace `6` (Settings) do arquivo XDBF `hdd/Partition1/Content/<XUID>/FFFE07D1/00010000/<XUID>.stfs/FFFE07D1.gpd`:

- **Setting ID:** `0x63E83FFF`
- **Tipo XDBF:** `6` (`XUSER_DATA_TYPE_BINARY`)
- **Tamanho exato do payload:** `1000` bytes (`0x3E8`, estrutura `X_AVATAR_METADATA`)
- **Persistência no Hub:** armazenado em hexadecimal canônico (`2000` caracteres), com `SHA-256`, `avatar_asset_pack_sha256`, `gpd_path` e registro no Feed de Atividade (`avatar_updated`).

---

## 3. Resultado da Verificação Ao Vivo (Fase 7 — Transparência Total)

Durante os testes reais em D3D12 no Xenia Canary Guide HUD + Universal Console Hub v8:

1. **Render 3D de Silhueta no Metro 17559:** **Confirmado ao vivo** — `dash.xex` + `xam.xex` LLE (`XAVATAR 2.0.17559.0`) renderizam os manequins 3D nativamente na tela de seleção de perfil sobre `SystemAuxPartition`.
2. **Abertura Autêntica do `gamerprofile.xex` pelo Xbox Guide:** **Confirmado ao vivo** — `Guide → Settings → Profile` abre o `gamerprofile.xex` original (`Profile → Edit Profile → Gamer Picture / Profile Name / Avatar`) sobre o Metro 17559 online.
3. **Execução Real do `AvatarEditor.xex` (`584D07D1`) a partir do Metro 17559 Online:** **Confirmado ao vivo** — selecionar `LB+RB+Back → Perfil & Conquistas → Editar Avatar 3D` executa `XamLoaderLaunchTitleEx(\Device\Harddisk0\SystemExtPartition\20449700\AvatarEditor.xex)`, encerra `dash.xex` graciosamente, carrega `AvatarEditor.xex` (`584D07D1`), mapeia suas seções `MEDIA` (`13,5 MB`), `controlp` (`487 KB`) e `common` (`994 KB`), inicializa o ringbuffer D3D12 + XAudio2 e renderiza a tela de carregamento verde pontilhada autêntica do Editor de Avatar do Xbox 360.
4. **Causa Raiz Exata do Bloqueio Final do Estúdio 3D (Requisito de HV Legal do Usuário):**
   - Os logs de kernel comprovaram a causa exata e única pela qual:
     - `gamerprofile.xex → Edit Profile → Avatar` retorna `0x8B050008` (*"Update Required"*), e
     - `AvatarEditor.xex` permanece no spinner verde após abrir `\Device\Harddisk0\SystemExtPartition\20449700\AvatarAssetPack`:
   - Em ambos os casos, o `xam.xex` invoca **`XeKeysVerifyRSASignature(type 0)`** para validar a assinatura RSA oficial da Microsoft de `system.manifest` e `AvatarAssetPack`. No `c373z/xenia-guide-hud`, `XeKeysVerifyRSASignature` lê a chave pública RSA diretamente da imagem Hypervisor (HV) legal fornecida pelo usuário em:
     `emulators/XENIA_GUIDE_HUD/support/se_17489_hv_kernel.bin`
   - Sem esse arquivo legal local (`support/se_17489_hv_kernel.bin`), `XeKeysVerifyRSASignature(type 0)` retorna `FALSE`.
   - **Limite legal respeitado:** O Universal Console Hub **não** inclui, baixa nem substitui chaves RSA/HV da Microsoft. Quando o usuário fornecer sua própria imagem HV legalmente extraída em `support/se_17489_hv_kernel.bin`, a verificação nativa do `system.manifest` e do `AvatarAssetPack` é liberada automaticamente sem alteração de código, e o salvamento do bloco `0x63E83FFF` em `FFFE07D1.gpd` sincroniza de imediato para o banco SQLite v8 (pipeline já 100% validado em testes de integração reais com XDBF sintético).
5. **Testes Automatizados do Pipeline Binário 3D:** **100% aprovados** — `universal_live_avatar::tests` (`2` testes unitários) + `phase7_avatar_gpd_party_8_members_beacons_block_and_xsession_integration` (leitura real de `FFFE07D1.gpd` `0x63E83FFF` `1000` bytes → SQLite `xbox_live_avatar_manifests` → `/avatar/award` → `/avatar/equip` → Feed de Atividade).

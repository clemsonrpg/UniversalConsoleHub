# Inventário Completo — System Update 2.0.17559.0 (`SystemUpdate_17559_USB`)

- **Data da Auditoria**: 2026-11-28
- **Commit Base Preservado**: `6b62b0d` (tag de recuperação `phase6-recovery-6b62b0d`)
- **Política Legal**: Somente metadados, estrutura técnica e hashes SHA-256 são versionados no Git. **Zero binários proprietários, firmware, NAND ou KeyVault** são commitados ou modificados.
- **Manifesto Completo JSON**: [`hashes/phase7_sha256_manifest.json`](./hashes/phase7_sha256_manifest.json)

---

## 1. Pacote Primário Localizado no Ambiente

| Origem Local (fora do Git) | Tamanho | SHA-256 | Estrutura |
|---|---:|---|---|
| `emulators/XENIA_GUIDE_HUD/updates/SystemUpdate_17559_USB.zip` | `115.992.188 B` | `VERIFICADO EM DISCO (ZIP idêntico em Downloads)` | `152` entradas sob `$SystemUpdate/`: `26` `.xex`, `4` `.lex`, `115` `.xzp`, `5` containers sem extensão (`su20076000_00000000` + 4x `FFFE07DF0000000*`), `1` `system.manifest`, `1` `.xtt` |
| `emulators/XENIA_GUIDE_HUD/systems/17559/` | `576` arquivos extraídos (somente leitura) | Ver [`hashes/phase7_sha256_manifest.json`](./hashes/phase7_sha256_manifest.json) | Raiz `17559/`, `_packages/` (`245` arquivos, `57.075.441 B`), `_sysext/` (`151` arquivos, `148.031.677 B`), `_update/` (`9` arquivos, `1.845.872 B`) |

### Container Interno `su20076000_00000000`
- **Formato**: `PIRS` (`Content Type = 0x000B0000`, `Title ID = FFFE07D1`, `Display Name = "System Update"`).
- **Conteúdo Extraído em `_update/` e raiz `systems/17559/`**: executáveis de sistema `$flash_*` (`xam.xex`, `hud.xex`, `huduiskin.xex`, `gamerprofile.xex`, `createprofile.xex`, `signin.xex`, `bootanim.xex`, `vk.xex`, `minimediaplayer.xex`, `deviceselector.xex`, `ximecore.xex`, `updater.xex`, `mfgbootlauncher.xex`) e atualizadores de flash (`$flash_systemupdate.xex`, `$flash_oddupd1..3.xex`, `crl.bin`, `dae.bin`, `xboxupd.bin` — mantidos intocados, nunca aplicados a NAND/KeyVault).

---

## 2. Inventário Verificado dos Componentes Core (2.0.17559.0)

| Componente | Caminho em `systems/17559/` | Formato | Versão XEX2 | Title ID | PE Original | Tamanho (B) | SHA-256 | Recursos Embutidos (`XEX2 0x000002FF`) |
|---|---|---|---|---|---|---:|---|---|
| **Dashboard Metro** | `dash.xex` | XEX2 | `2.0.17559.0` | `FFFE07D1` | `dash.exe` | `5.971.968` | `3AD8F38D070EAF63CADAC0697E3E8802C565CBFD0825A485347C5D718014F927` | `32` packs XUIZ (`FFFE07D1`, `epix`, `socxzp`, `soclua`, `friendsc`, `gamercar`, `dashuisk`, `network`, `memory`, `music`, `videos`, `pictures`, `dvd`, `download`, `SharedUI`, `consoles`, etc.) |
| **XAM Core (LLE)** | `xam.xex` | XEX2 | `2.0.17559.0` | `00000000` | `xamc.dll` | `2.424.832` | `78B3DBD8AE866F4258F5444205486EA9F8451AFAA30F469C875DCF345F828467` | `11` packs (`FFFE07D2`, `fusion`, `controlp`, `chnlchng`, `mplayer`, `gamercrd`, `skin`, `shrdres`, `xam`, `lld2lico`, `lld2sico`) |
| **Xbox Guide HUD** | `hud.xex` | XEX2 | `2.0.17559.0` | `00000000` | `hud.dll` | `118.784` | `37E10612AFDE211E1D349838704F7CC2648AD5A4D1F8CA459F18ECD2C1F31AC7` | `hud(167581B)` |
| **Xbox Guide Skin** | `huduiskin.xex` | XEX2 | `2.0.17559.0` | `00000000` | `huduiskin.dll` | `81.920` | `FDBE68D20FA6B013282CE8F21CEBDDC34FE4E3A92A71C28983D63F288D2252CC` | `skin(75851B)`, `xam(156069B)` |
| **Gamer Profile** | `gamerprofile.xex` | XEX2 | `2.0.17559.0` | `00000000` | `GamerProfile.dll` | `110.592` | `A99FB2AE20C4B3FFAB9FA5F6A73E5766B49FBED5716E8B4D3752D1B97B83AAD4` | `gp(146082B)` |
| **Create Profile** | `createprofile.xex` | XEX2 | `2.0.17559.0` | `00000000` | `CreateProfile.dll` | `49.152` | `C5DAE66E2E7B408EF6D84D659A2232AD89F01D78FA38C365D8732F2E0A221BBD` | `cp` |
| **Avatar Editor 3D** | `AvatarEditor.xex` | XEX2 | `2.0.17559.0` | `584D07D1` | `AvatarEditor.exe` | `18.378.752` | `4F322FE7B9956CF1FAA74345B0C723B0EC92541D7B83655A3C823A3BDF4E2598` | `584D07D1(12031B)`, `common(994473B)`, `controlp(487943B)`, `MEDIA(13525088B)` |
| **Avatar Mini Creator** | `Guide.AvatarMiniCreator.xex` | XEX2 | `2.0.17559.0` | `00000000` | `Guide.AvatarMiniCreator.dll` | `495.616` | `1B93032F2CEC407D75E6718204624675EF4886BAC576A87C60B1F0DCFB81960D` | `avatarmc(398229B)` |
| **Sign-In** | `signin.xex` | XEX2 | `2.0.17559.0` | `00000000` | `signin.dll` | `106.496` | `86695C6C36250CC4B4ADDB7CCC07D15D54492B352C979CF5C0934804109A6130` | `signin` |
| **XAM Community** | `Xam.Community.xex` | XEX2 | `2.0.17559.0` | `00000000` | `Xam.Community.dll` | `335.872` | `A5228C5628DC4EB86B02C16865ABE1206AB8E4D596D6279402A8186F9EBE28EF` | módulo comunitário LLE carregado pelo `hud.xex` |
| **Virtual Keyboard** | `vk.xex` | XEX2 | `2.0.17559.0` | `00000000` | `vk.dll` | `45.056` | `876DDBB333D83F408AB7C69267703E623DAEF6DA5B1EB3302BD94D246155724E` | `vk` |
| **Mini Media Player** | `minimediaplayer.xex` | XEX2 | `2.0.17559.0` | `00000000` | `MiniMediaPlayer.dll` | `49.152` | `98E3937157E58E880E87AE65AEE5FA761A366F5429BEFDE421A7CCD530FB805D` | `mplayer` |
| **Dash NUI / Kinect** | `dashnui.xex` | XEX2 | `2.0.17559.0` | `00000000` | `dashnui.dll` | `3.219.456` | `5CBCCC32723F460D0C6009AF8D3611576926BCECF51381E00DE7CA0CB6273C0B` | NUI runtime |
| **NUI HUD** | `nuihud.xex` | XEX2 | `2.0.17559.0` | `00000000` | `nuihud.dll` | `69.632` | `489BA9BB2F04EEA28F32E7381813A1040953FE479967E53B8704B05DA0038DFE` | NUI HUD |
| **Dash Search** | `Dash.Search.xex` | XEX2 | `2.0.17559.0` | `00000000` | `Dash.Search.dll` | `761.856` | `39A08DB2F55947634A25EDF800C1ACB8743639D0A51FDCA5A3721E92CB7F1611` | busca local/online |
| **Dash LEX Extensions** | `Dash.Kiosk.lex`, `Dash.NetworkStorage.lex`, `Dash.NuiTroubleshooter.lex`, `Dash.FieldCalibration.lex` | XEX2 | `2.0.17559.0` | `00000000` | — | `303K` / `200K` / `2.46M` / `630K` | Ver manifesto JSON | extensões carregáveis do Dashboard |
| **Guide Extensions Presentes** | `Guide.AccountRecovery.xex`, `Guide.CSVTrans.xex`, `Guide.Fitness.xex`, `Guide.NuiTroubleshooter.xex`, `Guide.TFA.xex` | XEX2 | `2.0.17559.0` | `00000000` | — | `958K` / `102K` / `200K` / `729K` / `729K` | Ver manifesto JSON | módulos auxiliares do Guide presentes no USB |
| **System Manifest** | `_sysext/system.manifest` | `XMNP` | `2.0.17559.0` | — | — | `32.228` | `54BBA6D3C7F1C48EF6419DBC3F556ABC250AE9A8550A9BBF690D0E3F68682BF7` | índice de módulos em `\Device\Harddisk0\SystemExtPartition\` |

---

## 3. Pacotes `FFFE07DF` (`System Extended / Avatar / Themes / Speech`)

Todos os 4 containers PIRS (`Content Type = 0x00008000`, `Title ID = FFFE07DF`) presentes no `SystemUpdate_17559_USB.zip` estão preservados em `_sysext/Content/0000000000000000/FFFE07DF/00008000/` e extraídos em `_packages/`:

| Pacote PIRS | Tamanho PIRS (B) | SHA-256 | Arquivos Extraídos | Conteúdo Verificado |
|---|---:|---|---:|---|
| `FFFE07DF00000001` | `1.150.976` | `81D5FB97EC81FA421B6C25E442A08EF3479112128BF945B8A7F3B270BFA8C0BB` | `33` | `crown1..19.png`, `milestone1..3.png`, `xbox360*.png/jpeg`, `audios.bin`, `NuiCam*.bin`, `2bl.bin`, `fwversions.txt` |
| `FFFE07DF00000002` | `16.064.512` | `9DCEF5B4CC309EAFEE50C8EC2B0453E2D835D776F667269ECB2C4D11D93CD8D6` | `2` | **`AvatarAssetPack.toc` (`14.662.168 B`, `1.103` ativos 3D `STRB`, `1.282` entradas)** + **`AvatarAssetPackLegacyV1.toc` (`1.252.000 B`)** — montado diretamente como `\Device\Harddisk0\SystemAuxPartition`! |
| `FFFE07DF00000006` | `7.962.624` | `EDBF716DE85276323509425E9F671C627FD4AB203CE5CF08A69C3C5661C1F8DB` | `79` | `13` animações 3D de Avatar (`Sleep_Loop.bin`, `Sleep_TeddyBear_Loop.bin`, `Sleep_Sheep_Loop.bin`, `SleepSelect_*.bin`), `Nielsen.xma`, e 3 temas Retail (`Theme0`, `Theme1`, `Theme2` — 52 PNGs + wallpapers) |
| `FFFE07DF00000008` | `33.013.760` | `0113CF332515866A8AF06CFDBACFBBDA5AC4669DA9D1A295E20BACDF152E7989` | `131` | Bancos NUI/Kinect (`Database.gmsodf`, `HeadPosition.mshdf`, `NuiIdentityNN/PCA.bin.be`) e reconhecimento de voz em 14 locales |

---

## 4. Recursos Originais do Guide (`hud.xex` + `huduiskin.xex` + `L.*.xzp`)

- **`hud.xex`** embute o recurso XUIZ `hud` (`167.581 B`) e tem patch de localização delta `BDES v1` em `L.hud.xex.hud.xzp` (`42.767 B`, SHA-256 `1A85A0C1...`).
- **`huduiskin.xex`** embute `skin` (`75.851 B`) e `xam` (`156.069 B`), com localização `BDES v1` em `L.huduiskin.xex.xam.xzp` (`61.345 B`, SHA-256 `AE48EF7C...`).
- **`gamerprofile.xex`** embute `gp` (`146.082 B`) com `L.GamerProfile.xex.gp.xzp` (`50.008 B`).
- **`xam.xex`** embute `gamercrd` (`32.827 B`), `shrdres` (`223.911 B`), `mplayer` (`3.092 B`), `controlp` (`142.298 B`), `skin` (`39.895 B`) e `xam` (`59.961 B`), todos com seus respectivos arquivos `L.xam.xex.*.xzp` (`BDES v1`).
- **Ausência confirmada no USB 17559**: `Guide.Friends.xex`, `Guide.Beacons.xex`, `Guide.ChatAndMessenger.xex` e `Xam.LiveMessenger.xex` **não existem** como executáveis no pacote `SystemUpdate_17559_USB.zip` (veja [`SOCIAL_MODULES.md`](./SOCIAL_MODULES.md)).

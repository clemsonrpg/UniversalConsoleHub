# Inventário Técnico de Recursos — Xbox 360 Retail Dashboard `2.0.17559.0`

- **Projeto:** Universal Console Hub (UCH) — Xbox 360 Authenticity Lab
- **Data da Investigação:** 2026-11-30
- **Versão Exata da Dashboard Auditada:** `2.0.17559.0` (final oficial Retail, lançada em 12/11/2019)
- **Snapshot Preservado:** Repositório principal em `fix/xbox360-retail-17559-fidelity` (`6127d4e`), fork Xenia `emulators/xenia-guide-hud-src` (`xam-lle-dashboard` + patch local `uch_live_bridge`), `emulators/XENIA_GUIDE_HUD/systems/17559/` **intocado em disco** (`576` arquivos totais / `171` na raiz, `294.839.289 B` / `281,18 MB`).
- **Política Legal:** Somente metadados, estruturas internas, offsets, tamanhos e hashes parciais/SHA-256 são registrados aqui. Nenhum binário proprietário, firmware, NAND, KeyVault ou ROM/ISO é versionado no Git.

---

## 1. Resumo Quantitativo do Pacote Retail `2.0.17559.0`

| Origem Local (fora do Git) | Escopo | Quantidade | Tamanho Total | Integridade |
|---|---|---:|---:|---|
| `emulators/XENIA_GUIDE_HUD/updates/SystemUpdate_17559_USB.zip` | Pacote USB oficial Retail 17559 | `152` entradas (`$SystemUpdate/`) | `115.992.188 B` | Verificado em disco |
| `emulators/XENIA_GUIDE_HUD/systems/17559/` (raiz) | Executáveis XEX/LEX, fontes `.xtt`/`.xttp`, deltas `L.*.xzp`, `system.manifest` | `171` arquivos | — | Intocado (somente leitura) |
| `emulators/XENIA_GUIDE_HUD/systems/17559/_packages/` | 4 containers PIRS `FFFE07DF0000000{1,2,6,8}` extraídos | `245` arquivos | `57.075.441 B` | Intocado |
| `emulators/XENIA_GUIDE_HUD/systems/17559/_sysext/` | Espelho `SystemExtPartition` (`20449700`, `20417f00`, `Content/FFFE07DF`) | `151` arquivos | `148.031.677 B` | Intocado |
| `emulators/XENIA_GUIDE_HUD/systems/17559/_update/` | Flash updaters (`$flash_*`, `crl.bin`, `dae.bin`, `xboxupd.bin`) | `9` arquivos | `1.845.872 B` | Nunca aplicados / preservados |

**Distribuição por extensão em `systems/17559/` (`576` arquivos):**
`.xzp` (`230`), `.png` (`76`), `.xex` (`71`, sendo `39` únicos na raiz), `.bin` (`36`), `.lxa` (`28`), `.ini` (`16`), sem extensão/PIRS (`15`), `.am`/`.cw`/`.phn`/`.smp`/`.wwd` (`14` cada, bancos de voz), `.lex` (`8`, sendo `4` únicos na raiz), `.xtt` (`5`, `4` na raiz), `.xexp` (`5`), `.xttp` (`2`), `.toc` (`2`), `.manifest` (`2`), `.txt` (`2`), `.jpeg` (`2`), `.xma` (`1`), `.gmsodf` (`1`), `.mshdf` (`1`), `.be` (`2`), `.json` (`1`).

---

## 2. Executáveis e Módulos Retail Presentes (`systems/17559/`)

| Nome | Origem | Versão | Localização (`systems/17559/`) | Função Real | Dependências | Integridade | Reutilização no Xenia | Compat. 17559 | Evidência Encontrada |
|---|---|---|---|---|---|---|---|---|---|
| **`dash.xex`** | `su20076000_00000000` | `2.0.17559.0` (`FFFE07D1`) | `dash.xex` (`5.971.968 B`) | Dashboard Metro 8 abas, Lua 5.1.4 engine, EPIX client, 35 packs XUIZ embutidos | `xam.xex`, `hud.xex`, fontes `.xtt/.xttp`, EPIX loopback `127.0.0.1` | Intacto (`3AD8F38D...`) | **Direta (LLE)** + hooks seletivos RAM (`uch_live_bridge.cc`) | Exata | Boot ao vivo D3D12 confirmado em todas as 8 abas (`after_*.png`, `friends_3d_capture_*.png`) |
| **`xam.xex`** | `su20076000_00000000` | `2.0.17559.0` (`xamc.dll`) | `xam.xex` (`2.424.832 B`) | Runtime XAM LLE: XUI, `XAVATAR`, `XuiGamerCard`, `XNotifyQueueUI`, `XInputd`, `XamUser*` | `systems/17559/L.xam.xex.*.xzp`, `AvatarAssetPack.toc` | Intacto (`78B3DBD8...`) | **Direta (`lle_xam`)** + 62 `HookKind` seletivos em RAM | Exata | Carregado em LLE em toda execução; 7 XUIZ embutidos + toasts 608×90 |
| **`hud.xex`** | `su20076000_00000000` | `2.0.17559.0` (`hud.dll`) | `hud.xex` (`118.784 B`) | Xbox Guide (`Painel Xbox` — 5 abas, sobreposição in-game e Dashboard) | `xam.xex`, `huduiskin.xex`, `Xam.Community.xex`, `L.hud.xex.hud.xzp` | Intacto (`37E10612...`) | **Direta (LLE)**; botão Guide `0x0400` | Exata | Validado ao vivo sobre Dashboard e in-game *Minecraft* (`after_xbox_guide.png`, `phase_b_5e_*`) |
| **`huduiskin.xex`** | `su20076000_00000000` | `2.0.17559.0` (`huduiskin.dll`) | `huduiskin.xex` (`81.920 B`) | Skin visual e tabela `XamStrings.xus` do Guide + XAM (`skin` `75KB`, `xam` `156KB`) | `L.huduiskin.xex.xam.xzp` | Intacto (`FDBE68D2...`) | **Direta (LLE)** | Exata | Carregado automaticamente por `hud.xex` |
| **`gamerprofile.xex`** | `su20076000_00000000` | `2.0.17559.0` (`GamerProfile.dll`) | `gamerprofile.xex` (`110.592 B`) | Perfil, Editar Perfil (8 opções online), Ver Jogos/Conquistas, lançamento Avatar Editor | `xam.xex` (`XuiGamerCard`), `L.GamerProfile.xex.gp.xzp` | Intacto (`A99FB2AE...`) | **Direta (LLE)** + 3 hooks `XuiGamerCard` (`0x818C86E0`, `0x8172BF24`, `0x818C79B8`) | Exata | Validado ao vivo (`fidelity_after_run2_guide_07..13.png`, `phase_b_5e_12/14.png`) |
| **`AvatarEditor.xex`** | `_sysext/20449700` | `2.0.17559.0` (`584D07D1`) | `AvatarEditor.xex` (`18.378.752 B`) | Estúdio 3D de Avatar, Photobooth e Loja de Avatar (`EditorMarketplace.xur`) | `xam.xex` (`XAVATAR`), `AvatarAssetPack.toc`, `/Catalog/Catalog.asmx` loopback | Intacto (`4F322FE7...`) | **Direta (LLE)** | Exata | Validado ao vivo 3D colorido + Loja Grátis (`avatar_e1_*.png`, `avatar_c_*.png`) |
| **`Guide.AvatarMiniCreator.xex`** | `_sysext/20449700` | `2.0.17559.0` | `Guide.AvatarMiniCreator.xex` (`495.616 B`) | Criador rápido de avatar inicial (`avatarmc` `398KB`) | `xam.xex`, `AvatarAssetPack.toc` | Intacto (`1B93032F...`) | **Direta (LLE)** | Exata | Presente e compatível com `XamShowAvatarMiniCreatorUI` (`0x6A4`) |
| **`bootanim.xex`** | `su20076000_00000000` | `2.0.17559.0` (`bootanim.dll`) | `bootanim.xex` (`397.312 B`) | Animação de inicialização + seção `audio` (`137.560 B`) | `guide_cold_boot_path = "SYS:\\bootanim.xex"`, APU Xenia | Intacto (`45eb980c...`) | **Direta (LLE)** — já executa no cold boot! | Exata | Log ao vivo: `AniStartBootAnimation(false)` -> `section='audio' size=137560` -> `Run returned` |
| **`signin.xex`** | `su20076000_00000000` | `2.0.17559.0` (`signin.dll`) | `signin.xex` (`106.496 B`) | Tela nativa de seleção/login de perfis locais | `xam.xex`, `L.signin.xex.signin.xzp` | Intacto (`86695C6C...`) | **Direta (LLE)** | Exata | Usado em todo boot e troca de perfil |
| **`createprofile.xex`** | `su20076000_00000000` | `2.0.17559.0` (`CreateProfile.dll`) | `createprofile.xex` (`49.152 B`) | Assistente nativo de criação de perfil local | `xam.xex`, `vk.xex` | Intacto (`C5DAE66E...`) | **Direta (LLE)** | Exata | Presente e validado via `signin.xex` |
| **`vk.xex`** | `su20076000_00000000` | `2.0.17559.0` (`vk.dll`) | `vk.xex` (`45.056 B`) | Teclado virtual nativo do Xbox 360 (`XamShowKeyboardUI`) | `xam.xex`, `L.vk.xex.vk.xzp`, `ximecore.xex` | Intacto (`876DDBB3...`) | **Direta (LLE)** | Exata | Validado ao vivo em Editar Perfil, Mensagens, Beacons e Adicionar Amigo |
| **`Xam.Community.xex`** | `_sysext/20449700` | `2.0.17559.0` (`Xam.Community.dll`) | `Xam.Community.xex` (`335.872 B`) | Módulo comunitário carregado pelo `hud.xex` | `xam.xex`, `hud.xex` | Intacto (`A5228C56...`) | **Direta (LLE)** + 11 hooks de isolamento | Exata | Carregado no boot do `hud.xex` sem `d000000f` |
| **`minimediaplayer.xex`** | `su20076000_00000000` | `2.0.17559.0` (`MiniMediaPlayer.dll`) | `minimediaplayer.xex` (`49.152 B`) | Mini player de música/mídia dentro do Xbox Guide (aba `Mídia`) | `xam.xex`, `L.MiniMediaPlayer.xex.media.xzp` | Intacto (`98e39371...`) | **Direta (LLE)** — ainda não verificado com mídia real | Exata | Arquivo íntegro; execução com MP3/WMA ainda não testada ao vivo |
| **`Title.Zune.xex`** | `_sysext/20417f00` | `2.0.17559.0` | `Title.Zune.xex` (`21.938.176 B`) | Player completo Xbox Music / Video (Zune) | `PlayReady.xex`, `dash.ExtraAVCodecs*.xex` | Intacto (`d9486bb8...`) | **Parcial/A investigar** (requer serviços Zune para streaming; playback local a testar) | Exata | Arquivo íntegro em disco; não testado em runtime no Xenia |
| **`dash.ExtraAVCodecs.xex` / `2.xex`** | `su20076000_00000000` | `2.0.17559.0` | `3.448.832 B` / `495.616 B` | Codecs extras de áudio/vídeo (AAC/MPEG-4/H.264/DivX) | `dash.xex`, `Title.Zune.xex` | Intactos (`0b14919a...` / `cd39ead5...`) | **Disponível (LLE)** | Exata | Presentes em `systems/17559/`; playback real não verificado |
| **`Dash.Search.xex`** | `_sysext/20449700` | `2.0.17559.0` (`Dash.Search.dll`) | `Dash.Search.xex` (`761.856 B`) | Módulo nativo de busca Bing (`search:`) | `dash.xex`, EPIX/Search endpoint | Intacto (`39a08db2...`) | **Parcial** (`Dash.Search.lex` ausente; busca ao vivo a verificar) | Exata | Referenciado pela aba `bing` (`Template20HD.xur`) |
| **`deviceselector.xex`** | `su20076000_00000000` | `2.0.17559.0` | `deviceselector.xex` (`40.960 B`) | Seletor nativo de dispositivo de armazenamento (`XamShowDeviceSelectorUI`) | `xam.xex`, `L.deviceselector.xex.media.xzp` | Intacto (`2334c677...`) | **Direta (LLE)** | Exata | Usado por jogos (ex.: *Minecraft* save device) e `Sistema -> Armazenamento` |
| **Extensões LEX (4)** | `_sysext/20449700` | `2.0.17559.0` | `Dash.{Kiosk,NetworkStorage,NuiTroubleshooter,FieldCalibration}.lex` | Extensões auxiliares de Dashboard | `dash.xex` | Intactos | Baixa prioridade (Kiosk/Kinect/Cloud) | Exata | Verificados no `system.manifest` |
| **Extensões Guide (5)** | `_sysext/20449700` | `2.0.17559.0` | `Guide.{AccountRecovery,CSVTrans,Fitness,NuiTroubleshooter,TFA}.xex` | Módulos auxiliares do Guide (Kinect/recuperação/2FA) | `hud.xex` | Intactos | Não essenciais para uso local/Universal Live | Exata | Verificados no `system.manifest` |

---

## 3. Recursos Embutidos dentro do `dash.xex` (35 Packs XUIZ Verificados em `dash.bin`)

A inspeção binária direta do `dash.bin` (`16.941.056 B` descompactado em memória, base `0x92000000`) confirmou **35 arquivos XUIZ embutidos** — incluindo recursos de Friends, Parties, Detalhes de Produto, Temas, Configurações, Armazenamento e Mídia que **já estão disponíveis sem depender de módulos externos**:

| # | Offset `dash.bin` | Tamanho | Arquivos | Nome / Função | Reaproveitamento Atual / Oportunidade |
|---:|---|---:|---:|---|---|
| 0 | `0xA81080` | `77.654 B` | 35 | `luaxbox` (`hsm.lub`, `console.lub`, `user.lub`, `profile.lub`) | Ativo em LLE |
| 1 | `0xA94000` | `189.216 B` | 15 | **`friendsc`**: animações 3D de amigos (`friendschannel_salute`, `friendschannel_shuffle`, `wave_n.bin`, `focus_jumpintro/outro`) | **Recuperável (P1)** para animar avatares 3D de amigos na tela `amigos` |
| 2 | `0xAC2380` | `644 B` | 1 | `FullscreenVideo.xur` | Reprodução de vídeo em tela cheia |
| 3 | `0xAC2680` | `113.570 B` | 302 | **`socxzp`**: `friendslayout1.xur`, **`friendslayout2.xur`**, **`partieslayout1.xur`**, **`partieslayout2.xur`**, **`partydetails.xur`**, **`partydetailsbuttons.xur`**, **`avatarslotscene.xur`**, `diorama.xur`, `buttonslotscene.xur`, `meview*.xur`, `strings.xus` (todos idiomas incl. `pt-br`) | `friendslayout1.xur` já ativo! **`avatarslotscene.xur`, `friendslayout2.xur`, `partieslayout1.xur` e `partydetails.xur` recuperáveis diretamente (P0/P1)** |
| 4 | `0xADE280` | `241.452 B` | 43 | **`soclua`**: `main.lub`, `HubChannel.lub`, `MeViewScene.lub`, `SocialBaseScene.lub`, `Avatars.lub`, `Animations.lub`, `Themes.lub`, `Util.lub`, `ButtonSlotScene.lub`, `MeYouAvatarSlotBase.lub` | Ativo em LLE + upgrades em RAM (`HubChannel.lub`, `main.lub`, `MeViewScene.lub`) |
| 5 | `0xB19200` | `487.943 B` | 281 | `controlp` (`aura_floor.png`, `aura_background.jpg`, `guidebug_hd.png`, controles base) | Ativo em LLE |
| 8 | `0xBA9880` | `6.829 B` | 66 | **`gamer` / Temas**: `ThemesRoot.xur`, `ThemePicker.xur`, `ThemeVisionEffects.xur` | **Recuperável (P1)** — integra aos 3 temas Retail em `FFFE07DF00000006` |
| 10 | `0xBB0500` | `35.807 B` | 135 | `slots` (`BoxArtContainerScene.xur`, `CarouselSlotScene.xur`, `DvdTraySlotScene.xur`, `LiveTileSlot.xur`) | Ativo em LLE |
| 12 | `0xBBC580` | `127.409 B` | 500 | **`epix`**: templates `Template1HD..Template20HD.xur`, `dashhome-offline.xml`, `config.xml`, `strings.xus` | Ativo em LLE + servido por `universal_live_epix.rs` |
| 18 | `0xC63F00` | `353.998 B` | 360 | **`network`**: `2000_NetworkConfigList.xur`, `2004_NetworkDetails.xur`, `2015_WirelessInformation.xur` | Ativo em `Configurações -> Sistema -> Rede` |
| 19 | `0xCBA600` | `47.758 B` | 151 | **`Details` (`arcade`/títulos)**: `Details.scb`, `Details.xur`, `DetailsRoot.xur`, `DetailsActions.scb` | **Oportunidade (P1/P2)** para enriquecer páginas de detalhes sem `Dash.MP.ContentExplorer.lex` |
| 20 | `0xCC6100` | `19.947 B` | 40 | **`pictures`**: `905_IndividualDeviceMain.xur`, `slideshowControls.xur`, `ico_32x_Loop_Off.png` | Disponível em `Visualizador de Fotos` (playback local a verificar) |
| 21 | `0xCCAF00` | `89.278 B` | 279 | **`music`**: `1020_ripCDlist.xur`, `1021_RipProgress.xur`, strings | Disponível em `Player de Música` (playback local a verificar) |
| 22 | `0xCE0C00` | `215.735 B` | 269 | **`memory`**: `DeviceSelector.xur`, `DeviceDetails.xur`, `DeviceConfigureScene.xur` | Ativo em `Configurações -> Sistema -> Armazenamento` |
| 23 | `0xD15700` | `24.938 B` | 27 | `gamercar`: `gamercard.xur`, `star_qtr/half/3qtr.png` | Ativo em LLE |
| 24 | `0xD1B880` | `48.614 B` | 182 | **`dvd`**: `DvdAction.xur`, `DvdInfo.xur`, `DvdPadDisplay.xur` | Disponível em LLE |
| 25 | `0xD27680` | `994.473 B` | 494 | **`common`**: 494 ícones `common://ico_64x_*.png`, `Apptile_XboxMusic/Video.png`, `dashStrings.xus` | Ativo em LLE e EPIX |
| 27 | `0xE1B200` | `974.106 B` | 668 | **`consoles`**: `SystemScene.xur`, `KinectSettings.xur`, todas telas de Configurações do Console | Ativo em `Configurações -> Sistema` |
| 28 | `0xF08F80` | `291.133 B` | 66 | `SharedUI`: `MPDashSkin.xur`, `TermsOfUseScene.xur` | Ativo em LLE |
| 29 | `0xF50100` | `107.409 B` | 303 | **`ActivityDetails`**: `ActivityDetailsChannelLayout.xur`, `ActivityDetailsUserSlot.xur` | **Recuperável (P2)** para detalhes de atividade social |
| 30 | `0xF6A500` | `414.181 B` | 68 | `epixlua` (`ActionSlot.lub`, `App.Data.lub`, runtime Lua EPIX) | Ativo em LLE |
| 31–33 | `0xFCF700..0xFF6780` | `356.904 B` | 139 | `hubui` (`hubscene.xur`, `hubhomepage.xur`) + `dashlua` + runtime Lua | Ativo em LLE |
| 34 | `0x1026A80` | `5.234 B` | 22 | `download`: `InstallTitleScene.xur` | Disponível em LLE |

*(Packs adicionais de suporte presentes em `dash.bin`: `[6]` ThermalPost, `[7]` OOBE, `[9]` SigninProfile, `[11]` RatingStrings, `[13]` IPTV, `[14]` MediaCenter, `[15]` `modules.ox`, `[16]` SignupBootstrap, `[17]` `dashuisk/skin.xur`, `[26]` `DashAppHost`.)*

---

## 4. Recursos Sensoriais: Fontes, Áudio Original e Localização `pt-BR`

### 4.1 Tipografia Original (`systems/17559/`)

| Arquivo | Tamanho | SHA-256 (prefixo) | Função | Estado no UCH |
|---|---:|---|---|---|
| `SegoeXbox-Light.xtt` | `24.576 B` | `7b03c1731c6cb874...` | Fonte Metro leve (cabeçalhos de abas, títulos grandes) | Carregada nativamente em LLE |
| `XenonSCLatin.xtt` | `1.392.640 B` | `6d44d6b65605bee7...` | Fonte principal Xenon Latin/CJK | Carregada nativamente em LLE |
| `xenonclatin.xtt` | `1.634.304 B` | `73205f347584226d...` | Conjunto latino principal XUI | Carregada nativamente em LLE |
| `xenonjklatin.xtt` | `2.400.256 B` | `9c04d421c8745129...` | Conjunto estendido Latin/JK | Carregada nativamente em LLE |
| `xenonclatin.xttp` | `98.304 B` | `1c9b7b77837838db...` | **Patch suplementar de glifos** (inclui `Ⓖ` `U+E00A`, botões `A/B/X/Y`) | Carregado via hook `XamGetLanguageTypefacePatch` em `uch_live_bridge.cc` |
| `xenonjklatin.xttp` | `28.672 B` | `7e9c994d3535af39...` | Patch suplementar JK | Carregado nativamente |

### 4.2 Áudio e Efeitos Sonoros Originais Embutidos

| Módulo / Pacote | Ativos de Áudio Encontrados | Estado no Xenia (`apu = "any"`, `xma_decoder = "new"`) |
|---|---|---|
| **`bootanim.xex`** | Seção `audio` (`137.560 B` — som original de boot do Xbox 360) | **Ativo no cold boot** (`AudioSystem::RegisterClient` client 0 confirmado em log) |
| **`dash.xex`** | 1 WaveBank `XWB` (`dash.xwb`) + refs `dash.xgs`/`dash.xsb` e `23` efeitos `.xma` (`btn_Focus`, `btn_Select`, `btn_Back`, `btn_InactiveSelect`, `tab_Switch`, `snd_buttonselect`, `snd_buttonback`, `snd_channelup/down`, `snd_pageleft/right`, `snd_panelleft/right/fold/unfold`, `snd_transitionfrom`, `engage`, `disengage`, `progress_meter`, `wave_success`) | **Ativo via XMA2 Decoder** (observado aviso não-fatal `!> undefined extern call to XAudioSetSpeakerConfig` no log; audibilidade em tempo real no dispositivo de saída do usuário marcada para validação P3) |
| **`hud.xex`** | `BladeOpen.xma`, `BladeSwitch_1..4.xma`, `tab_Switch.xma` (embutidos em `hud` XUIZ) | Carregados pelo `hud.xex` LLE |
| **`xam.xex` & `huduiskin.xex`** | `HUD_open.xma`, `HUD_close.xma`, `NotifyPopup.xma`, `btn_backG.xma`, `btn_selectG.xma`, `vk_Focus.xma`, `vk_Select.xma` | Carregados em LLE (som de conquista/notificação `NotifyPopup.xma` associado a `XNotifyQueueUI`) |
| **`AvatarEditor.xex`** | 1 WaveBank `XWB` (`Avatar_Steve_Burke_Ver3_Intro_Main_Screen.xma`, `Avatars2_Background_01..08.xma`, `Camera.xma`, `Emote_trigger.xma`, `Feature_unlocked.xma`, `Focus_negative.xma`, etc.) | Embutido no executável LLE `AvatarEditor.xex` |
| **`FFFE07DF00000006`** | `Nielsen.xma` | Presente em `_packages/FFFE07DF00000006/` |

### 4.3 Localização `pt-BR`

- Todos os módulos core possuem deltas `BDES v1` (`L.*.xzp`, `115` entradas na raiz) **e** tabelas `pt-br\*.xus` dentro dos XUIZ (`socxzp\pt-br\strings.xus` com `170` strings, `dash.xex` `epix`/`common`/`consoles`, `hud.xex`, `huduiskin.xex`, `gamerprofile.xex`, `xam.xex`, `AvatarEditor.xex`).
- `xenia_canary.exe` roda com `--uch_console_locale=pt-BR` (Locale ID `0x0416` / Português do Brasil).

---

## 5. Pacotes de Avatar, Temas e Conteúdo Estendido (`FFFE07DF`)

| Pacote | Tamanho | Conteúdo Verificado | Estado |
|---|---:|---|---|
| `FFFE07DF00000001` | `1.150.976 B` | `crown1..19.png`, `milestone1..3.png`, `audios.bin`, `NuiCam*.bin` | Intacto em `_packages/` |
| `FFFE07DF00000002` | `16.064.512 B` | **`AvatarAssetPack.toc`** (`14.662.168 B`, `1.282` entradas, `1.103` malhas `STRB`, `391` itens vestíveis PT-BR/EN) + `AvatarAssetPackLegacyV1.toc` | Montado em `\Device\Harddisk0\SystemAuxPartition`; **100% funcional no `AvatarEditor.xex` e `dash.xex`** |
| `FFFE07DF00000006` | `7.962.624 B` | `13` animações `Sleep*.bin` + **3 temas Retail (`Theme0`, `Theme1`, `Theme2` — 52 PNGs + wallpapers)** | Animações presentes; **temas Retail ainda não aplicados ao Diorama do `FriendsLayout1` (oportunidade P1)** |
| `FFFE07DF00000008` | `33.013.760 B` | Modelos NUI/Kinect + bancos de voz em 14 idiomas | Intacto (Kinect físico não suportado no Xenia) |

---

## 6. Módulos Retail Ausentes no `SystemUpdate_17559_USB.zip` (Confirmados por Deltas `L.*.xzp`)

Os `31` módulos abaixo possuem **apenas** arquivos delta de tradução `L.<modulo>.*.xzp` (`BDES v1`, sem código executável nem cenas XUR base) no pacote USB oficial 17559 — em um console Retail eram baixados sob demanda dos servidores da Microsoft Xbox Live (descontinuados em julho/2024):

| Categoria | Módulos Ausentes (apenas `L.*.xzp` presente) | Impacto no UCH |
|---|---|---|
| **Xbox Guide Social** | `Guide.Friends.xex`, `Guide.Beacons.xex`, `Guide.ChatAndMessenger.xex`, `Guide.PlayerFeedback.xex`, `Guide.SocialPost.xex`, `Guide.Voicemail.xex`, `Guide.NuiCommunity.xex` | Guide `Amigos`/`Mensagens`/`Avisos` usam blades `uch_live_bridge` (com pass-through automático para `Guide.Friends.xex` se fornecido legalmente pelo usuário) |
| **Xbox Guide Marketplace** | `Guide.MP.Download.xex`, `Guide.MP.Purchase.xex`, `Guide.MP.NuiPurchase.xex`, `Guide.MP.Subscriptions.xex`, `Guide.MP.LiveAccount.xex`, `Guide.MP.Payment.xex`, `Guide.MP.PaymentInst.xex` | `Downloads Ativos` e aquisições `$0` atendidos via `uch_live_bridge` |
| **Dashboard Social & Busca** | `Dash.Social.lex`, `Dash.Search.lex` | `social -> Amigos` já restaurado via `socxzp\friendslayout1.xur` embutido no `dash.xex`! `Dash.Search.xex` existe, mas `Dash.Search.lex` está ausente |
| **Dashboard Marketplace** | `Dash.MP.ContentExplorer.lex`, `Dash.MP.Core.xex`, `Dash.MP.MicrosoftStore.lex`, `Dash.MP.Purchase.lex`, `Dash.MP.AccountMgmt.lex`, `Dash.MP.LiveSignup.lex` | Páginas de produto usam `Template18HD.xur` 4 abas via EPIX (sem o template dedicado de `ContentExplorer.lex`, porém `dash.xex` embute `Details.xur` para investigação futura) |
| **Conta, Privacidade & Família** | `Dash.LF.GamerTagChange.lex`, `Dash.PrivacyUI.xex`, `Dash.FamilyCenter.xex`, `Dash.FamilyWizard.lex`, `LiveSignup.xex`, `Title.NewLiveSignup.xex`, `Dash.OnlineCommon.lex` | Itens `Conta`, `Privacidade`, `Família` e `Alterar Gamertag` não possuem executável Retail local |
| **Mídia / Armazenamento Nuvem** | `DvdXPlayer.xex`, `Guide.NetworkStorage.xex` | Leitor de DVD físico e Cloud Saves Microsoft não existem localmente |

---

## 7. Inventário da Ponte Xenia ↔ Universal Live (Código Auditado)

| Camada | Arquivo Principal | Escopo Verificado |
|---|---|---|
| **Xenia LLE Hooks & Blades** | `emulators/xenia-guide-hud-src/src/xenia/kernel/uch_live_bridge.cc` | `62` `HookKind`s XAM/XAPI, `3` hooks em `xam.xex` (`XuiGamerCard`), upgrade Lua 5.1.4 em RAM (`HubChannel.lub`, `main.lub`, `MeViewScene.lub`), `12` chaves LiveHive, `16` blades `Run*Blade`, outbox de conquistas `uch_achievement_outbox.jsonl` |
| **XHTTP Loopback Isolation** | `emulators/xenia-guide-hud-src/src/xenia/kernel/uch_xhttp_bridge.cc` | Redireciona hosts EPIX/Avatar para `127.0.0.1` e bloqueia tráfego externo Microsoft antes da abertura de socket |
| **XNet / System Link LAN** | `emulators/xenia-guide-hud-src/src/xenia/kernel/uch_xnet_lan.cc` | 59 hooks `NetDll_*`, QoS UDP `:3174`, System Link VDP/UDP |
| **HID / Controle Windows** | `emulators/xenia-guide-hud-src/src/xenia/hid/{sdl,xinput,winkey,nop}/` + `src-tauri/src/infrastructure/system/windows_gamepad.rs` | `kernel_xinputd = true` (`XInputd` Retail em LLE), drivers `hid = "any"` (XInput + SDL + Winkey), botão Xbox Guide `0x0400`, handoff de foco do Hub |
| **EPIX & Catálogos** | `src-tauri/src/infrastructure/system/universal_live_epix.rs` | Gera `dashhome.xml` (`Template1HD`/`Template18HD`/`Template8HD`/`Template19HD`/`Template20HD`), catálogo Marketplace e páginas 4 abas (`visão geral | detalhes | extras | galeria`) |
| **HTTP Loopback / LAN API** | `src-tauri/src/infrastructure/system/xbox_live_http_server.rs` | `55+` rotas `/api/v1/*`, `/Catalog/Catalog.asmx/Query`, `/xbos/history.asmx/Query`, `/covers/*`, SQLite v9 (`59` tabelas `STRICT`) |

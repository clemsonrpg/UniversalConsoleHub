# Inventário dos Módulos Sociais Originais do Xbox Guide & XAM (Partes 5 e 6)

- **Data da Auditoria**: 2026-11-28
- **Verificação Direta nos Arquivos Locais** (`SystemUpdate_17559_USB.zip`, `systems/17559/`, `XENIA_EDGE/system/` e `hdd/`).

---

## 1. Estado Real de Cada Módulo Social no Pacote 2.0.17559.0

| Módulo | Executável Retail `.xex` Presente? | Patch de Localização `L.*.xzp` Presente? | Diagnóstico Técnico Verificado | Estratégia na Fase 7 |
|---|---|---|---|---|
| **`Guide.Friends.xex`** | ❌ **Ausente** no USB 17559 (distribuído sob demanda pela Xbox Live legada para o HDD) | ✅ `L.Guide.Friends.xex.friends.xzp` (`59.505 B`, `BDES v1`, SHA-256 `8203FE6F...`) | Apenas delta de strings/localização — não contém código executável nem cenas XUR base. | **Implementação independente integrada ao HUD original** via `uch_live_bridge` (`XamShowFriendsUI` / `XamShowFriendRequestUI`) consumindo `/api/v1/console/friends` + Hub-to-Hub LAN (adicionar, aceitar, recusar, remover, bloquear/desbloquear, presença, convites e Gamer Card). |
| **`Guide.Beacons.xex`** | ❌ **Ausente** no USB 17559 | ✅ `L.Guide.Beacons.xex.media.xzp` (`16.050 B`, `BDES v1`, SHA-256 `65377C33...`) | Apenas delta de localização `BDES v1`. | **Implementação independente integrada ao HUD original** via `XamShowBeaconsUI` conectada ao **Activity & Beacons Service** real no SQLite v8 do Hub (criar/limpar Beacon do jogo atual, listar Beacons/Atividade dos amigos locais e LAN). Sem fabricar compatibilidade in-game inexistente. |
| **`Guide.ChatAndMessenger.xex`** | ❌ **Ausente** no USB 17559 | ✅ `L.Guide.ChatAndMessenger.xex.media.xzp` (`8.699 B`, `BDES v1`, SHA-256 `39BD0F74...`) | Apenas delta de localização `BDES v1`. | **Implementação independente integrada ao HUD original** via `XamShowMessagesUI` / `XamShowQuickChatUI` / `XamShowMessageComposeUI` consumindo conversas persistentes em SQLite + sincronização Hub-to-Hub LAN + toasts `XNotifyQueueUI`. |
| **`Xam.Community.xex`** | ✅ **Presente** (`335.872 B`, `2.0.17559.0`, `Xam.Community.dll`, SHA-256 `A5228C56...`) | — (carregado em LLE pelo `hud.xex` no boot) | Carrega nativamente no Xenia Guide HUD! Armamos `11` hooks XAM em `Xam.Community` mantendo isolamento contra chamadas Microsoft `d000000f`. | **Módulo Retail preservado e integrado** ao estado Universal Live. |
| **`Xam.LiveMessenger.xex`** | ❌ **Ausente** no USB 17559 e em todas as fontes locais | ❌ `L.Xam.LiveMessenger.xex.xmsgr.xzp` ausente (Windows Live Messenger descontinuado antes da build 17559) | Não misturar binários de dashboards anteriores (`< 17559`) por risco de incompatibilidade ABI com `xam.xex` `2.0.17559.0`. | Substituído funcionalmente para mensagens de texto pelo Messaging Service do Universal Live; `messenger_app.cc` (`0xF7`) mantido estável. |
| **`gamerprofile.xex`** | ✅ **Presente** (`110.592 B`, `2.0.17559.0`, `GamerProfile.dll`, recurso `gp 146KB`) | ✅ `L.GamerProfile.xex.gp.xzp` (`50.008 B`, `BDES v1`) | Módulo Retail completo de Perfil / Gamer Card / acesso a `Customize Avatar` (`XamLaunchAvatarEditor`). | **Preservado integralmente** — na Fase 7 garantimos que o acesso ao `gamerprofile.xex` original e ao `AvatarEditor.xex` 3D nunca fique bloqueado pelos hooks do Universal Live. |
| **Recursos `L.xam.xex.*.xzp`** | ✅ Todos os 5 presentes na raiz `systems/17559/` (`gamercrd`, `shrdres`, `mplayer`, `controlp`, `xam`) | ✅ Em uso direto pelo `xam.xex` LLE `2.0.17559.0` | `gamercrd` `6.435 B`, `shrdres` `14.021 B`, `mplayer` `1.492 B`, `controlp` `958 B`, `xam` `874 B`. | **100% preservados e carregados nativamente.** |

---

## 2. Transparência Obrigatória (Parte 5.5)

Toda blade ou tela fornecida pelo `uch_live_bridge` para substituir módulos ausentes (`Guide.Friends.xex`, `Guide.Beacons.xex`, `Guide.ChatAndMessenger.xex`, `Guide.MP.Download.xex`) é renderizada pelos controles nativos `XamShowMessageBoxUI` / `XamShowKeyboardUI` da própria `xam.xex` LLE, mas é explicitamente rotulada como **Universal Live (Implementação Independente)** — nunca fingindo ser um executável Retail da Microsoft ausente.

# ADR-0014: Retail 17559 Visual & Functional Fidelity Restoration

- **Date**: 2026-11-30
- **Status**: Accepted
- **Branch**: `fix/xbox360-retail-17559-fidelity`

## Context

Visual auditing of the live D3D12 Retail 17559 Xbox 360 Dashboard (`dash.xex`), Xbox Guide (`hud.xex`), and Profile UI (`gamerprofile.xex`) against five authentic Retail 17559 reference screens (`REF-1`..`REF-5`) identified concrete functional and layout gaps:

1. **REF-2 (`gamerprofile.xex` / `XuiGamerCard`)**: `Editar Perfil` displayed only the 3 offline items (`Imagem do Jogador`, `Nome de Perfil`, `Avatar`) and the right-hand `XuiGamerCard` control in `xam.xex` rendered `offlineBaseScene` (`Jogos / Pontuação 0 / Conquistas 0`) instead of `onlineBaseScene` (`Rep ★★★★★ / Pontuação / Área`) and all 8 online items (`Gamertag`, `Imagem do Jogador`, `Área do Jogador`, `Lema`, `Avatar`, `Nome`, `Local`, `Biografia`).
2. **REF-5 (`jogos` tab)**: `dashhome.xml` used `Template3HD.xur` (fewer slots), leaked system app `584D07D1 Editor de Avatar` into game highlight slots, and showed duplicate lower-resolution cover tiles.
3. **REF-4 (Marketplace Product Detail)**: Clicking a game highlight opened a generic catalog channel rather than a 4-tab product page (`visão geral | detalhes | extras | galeria`) bound to that specific item, with `$0 / Grátis`, metadata, related DLC/TU extras, gallery, and verified `common.xzp` icons.
4. **REF-1 & REF-3 (Social Friends 3D stage & Guide 4-tab Community Friends)**: Inspection of `SystemUpdate_17559_USB.zip` and `systems/17559/` confirmed that `Dash.Social.lex`, `Guide.Friends.xex`, and `Dash.MP.ContentExplorer.lex` are absent from the stock Retail USB update package (only `L.*` localization deltas exist).

## Decision

1. **Preserve Authentic Retail 17559 Binaries (Zero Reconstructions, Zero Disk Modifications)**:
   - Never reconstruct Xbox 360 interfaces in React/HTML and never modify files under `systems/17559/`.
   - **Profile Settings Backend (`xbox_live_http_server.rs`)**: Added `POST /api/v1/console/profile/settings` (owner-authorized via Bearer token, clamped to Xbox 360 field byte limits, persisted in SQLite `xbox_live_profiles` + `settings_json`), exposed `realName`, `location`, and `gamerZoneCode` (`1..4`) in `/api/v1/console/bootstrap` and `/api/v1/console/profile`, and enriched `/api/v1/console/friends` with profile card fields.
   - **Xenia Universal Live Bridge (`uch_live_bridge.cc`)**:
     - Implemented `XMsgInProcessCall(0xFC, 0x0005801C)` (`XPresenceGetUserState`) returning `state=0x00000001` (`ONLINE_ACTIVE`) so `gamerprofile.xex`'s `XamGetUserStatus` (`0x90121EC8`) returns `0x0D`.
     - Armed three signature-verified in-memory hooks on Retail 17559 `xam.xex` (`0x818C86E0` `MeGamercardWorker` user status -> `0x0D`, `0x8172BF24` online-branch membership tier -> `6` Gold, and `0x818C79B8` `CProfileSettingsReader::DoRead` -> synchronous real LLE read preserving local GPD Gamerpic + Universal Live overlay for `CRED`, `ZONE`, `REP` `0x5004000B`, `MOTTO`, `TIER`, writing `S_OK` to `this->0x24` for immediate frame-1 `XuiGamerCard` delivery). Because `EditProfileScene` (`0x9010CBE0`) gates `onlineButtonGroup` on `IGamerCardData::GetStatus()`, this unlocks all 8 online items and live `XamUserWriteProfileSettings` -> SQLite persistence natively inside `gamerprofile.xex`.
   - **Games Tab & 4-Tab Product Detail (`universal_live_epix.rs`, `xbox_live_http_server.rs`)**:
     - Upgraded the `GAMES` channel to `epix://Template18HD.xur` (exact 9-slot layout matching REF-5) using verified `common.xzp` icons, excluding system apps (`584D07D1`, `FFFE07D1`, `FFFE07DF`) and deduplicating covers by canonical title key and resolution.
     - Upgraded `build_marketplace_item_detail_manifest_xml` to a 4-channel Retail 17559 EPIX manifest (`visão geral | detalhes | extras | galeria`), linking each Home and Games highlight directly to `/epix/marketplace/game/<idx>.xml` or `/epix/marketplace/item/<id>.xml`, strictly `$0 / Grátis (0 MSP)`.
   - **Native Retail 17559 3D Friends Screen (`REF-1`) Inside `dash.xex` (`uch_live_bridge.cc`)**:
     - Deep inspection of Retail 17559 `dash.xex` revealed that all authentic XUI layouts and assets for REF-1 are already embedded inside `dash.xex` (`socxzp\friendslayout1.xur`, `friendslayout2.xur`, `diorama.xur`, `buttonslotscene.xur`, `meyouviewavatarslot.xur`, `strings.xus`, `common://ico_64x_StartParty.png`, `ico_64x_Beacon.png`, `ico_64x_AddFriends.png`).
     - In-memory Lua 5.1.4 upgrades inside `soclua` (guest RAM only, `dash.xex` untouched on disk, zero proprietary bytecode embedded):
       - `HubChannel.lub`: `Amigos` tile navigates natively via `App.UI.NavigateToApp("builtin.social.lua.offline.xzp", "destination=friends")`.
       - `main.lub`: routes `_mode == "friends"` to `MeViewScene`.
       - `MeViewScene.lub`: when `Driver._mode == "friends"`, loads authentic `social#FriendsLayout1.xur`, populates the 3 left green Metro tiles (`Grupos` -> `RunPartyBlade`, `Avisos & Atividades` -> `RunBeaconsBlade`, `Adicionar Amigo` -> `RunFriendRequestsBlade`), attaches the 3D Xbox 360 Avatar + Diorama (`MeViewAvatarSlotScene`) in slot `"4"`, hides `GamerpicLayer`/`NoFriendsScene`, and populates the top-right header (`amigos` / `X amigos, Y online`) live from Universal Live SQLite via LiveHive key `UchSocialFriendsSubtitle`. When `Driver._mode == "meview"`, delegates 100% to the original Retail `MeViewScene`.
   - **Honest Dependency Boundary for `REF-3` (`Guide.Friends.xex`)**:
     - `Guide.Friends.xex` (the Xbox Guide 4-tab Community Friends blade) is absent from `systems/17559/` (only localization delta `L.Guide.Friends.xex.friends.xzp` exists). Automatic pass-through detection (`HasFlashSystemModule("Guide.Friends.xex")`) runs it natively if supplied by the user; otherwise Xbox Guide -> `Amigos` uses the unified in-console `RunFriendsBlade`.

## Consequences

- `gamerprofile.xex` natively renders the Gold online Gamercard (`Rep ★★★★★`, `Gamerscore`, `Área`), all 8 online `Editar Perfil` options, and persists edits (`Área do Jogador`, `Lema`, `Nome`, `Local`, `Biografia`, `Gamertag`) directly to SQLite across restarts.
- `dash.xex` preserves all 8 original Metro tabs (`bing | início | social | jogos | filmes e tv | música | apps | configurações`) with zero fabricated games/covers/ads and zero outbound Microsoft network traffic (`127.0.0.1` loopback exclusively).
- All `171` stock files in `systems/17559/` remain byte-identical (SHA-256 unchanged).

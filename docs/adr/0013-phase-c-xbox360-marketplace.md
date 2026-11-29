# ADR-0013: Phase C — Authentic Xbox 360 Retail 17559 Marketplace + Universal Live Integration

- **Status**: Accepted
- **Date**: 2026-11-29
- **Branch**: `phase-c-xbox360-marketplace` (from `main` @ `ee33d96`, tag `pre-marketplace-phase-c-20261129`, preserving historical reference `0b48ae0`)

## 1. Context & Mandatory Audit Findings

### 1.1 Retail 17559 System Update (`systems/17559/`)
- **Present & Operational Native Retail 17559 Binaries**:
  - `dash.xex`: Authentic Metro 17559 Dashboard containing the native EPIX layout/navigation engine (`Template1HD.xur`, `Template3HD.xur`, `Template6HD.xur`, `Template8HD.xur`, `Template19HD.xur`, `Template20HD.xur`, `EcNavToEpixManifest`, `EcNavToURI`, `EcNavBack`, `EcLaunchFromSystemPackage`, `EsLiveTile`, `shallowimg`), native `Home -> Browse Games`, `Games -> Browse Games / Game Add-ons`, `Apps -> Browse Apps`, and `Social -> Loja Xbox Avatar`.
  - `AvatarEditor.xex` (`584D07D1`): Full native Retail 17559 Avatar Store (`avatarmarketplace.xml`, `/Catalog/Catalog.asmx/Query` `FindCategories` / `FindGames` / `FindGameOffers`, `/xbos/history.asmx/Query` `PurchaseHistory`, live 3D `.acp`/`STRB` try-on, `XamShowNuiMarketplaceUI` / `XamShowMarketplaceUI`).
  - `hud.xex`: Native Retail 17559 Xbox Guide with `Jogos e Aplicativos -> Downloads Ativos` (`XamShowMarketplaceUIEx` with `ui_type = X_MARKETPLACE_ENTRYPOINT::ActiveDownloads = 12`).
  - `xam.xex`, `Dash.Search.xex`, `gamerprofile.xex`, `deviceselector.xex`, and `AvatarAssetPack.toc` (`391` real wearable 3D STRB items).
- **Absent Proprietary Code Binaries in `SystemUpdate_17559_USB`**:
  - `Dash.MP.Core.xex`, `Dash.MP.ContentExplorer.lex`, `Dash.MP.MicrosoftStore.lex`, `Dash.MP.Purchase.lex`, `Dash.MP.AccountMgmt.lex`, `Guide.MP.Download.xex`, `Guide.MP.Purchase.xex`, `Guide.MP.NuiPurchase.xex`, and `Guide.MP.Payment.xex` are **not shipped** as executable `.xex`/`.lex` binaries in `SystemUpdate_17559_USB` (only their `L.*.xzp` locale UI archives are present).
  - We NEVER bundle, download, or fabricate missing proprietary Microsoft binaries; instead, we reuse `dash.xex`'s native EPIX engine, `AvatarEditor.xex`'s native Avatar Marketplace, `hud.xex`'s native `Downloads Ativos` entrypoint, and real `xam.xex` dialogs (`XamShowMessageBoxUI` + `XNotifyQueueUI`).

### 1.2 Xenia Fork (`emulators/xenia-guide-hud-src`) Audit
- **Critical Mounting Bug Discovered in `StfsCreateDevice_entry` (`xboxkrnl_io.cc:1292-1315`)**:
  - Previously, `StfsCreateDevice_entry` only mounted real single-file STFS containers (`CON `, `LIVE`, `PIRS`) through `vfs::XContentContainerDevice::CreateContentDevice` when `read_only_source == true`.
  - On the writable virtual HDD (`hdd/Partition1/Content/0000000000000000/<TitleID>/<TypeHex>/<pkg>`), `read_only_source` is `false`, causing `StfsCreateDevice_entry` to create an empty `<pkg>.stfs/` directory instead of mounting the real STFS package!
  - Meanwhile, all Xenia/xam folder-backed packages (saves, profiles, caches) either already have a sibling `.stfs/` directory or are newly created header-only `CON ` files (`file_size <= padded_header_size`).
- **Marketplace & Active Downloads Entry Points (`uch_live_bridge.cc`)**:
  - Previously, `XamShowMarketplaceUI*` only specialized `AvatarEditor.xex` (`RunAvatarStorePurchaseBlade`) and sent every other call (including `Guide -> Downloads Ativos` `ui_type == 12` and in-game `ContentList` `ui_type == 0`) to a flat list without Pause/Resume/Cancel, Queue management, Product Details, Purchase History, or `title_id` filtering.

### 1.3 Universal Live Backend Audit
- `xbox_connected_service.rs` previously installed Xenia packages into `layout.content_dir` (`content/`) instead of `layout.virtual_hdd_content_dir` (`hdd/Partition1/Content/`) when present, renamed files to `<slug>_<version>.pkg` instead of preserving Content ID / original package filenames, and only handled `000B0000`, `00000002`, `00007000`.
- `universal_live_avatar_store.rs` (`xbox_live_avatar_inventory`) and `xbox_connected_repo.rs` (`xbox_live_marketplace_items` / `xbox_live_profile_entitlements`) were maintained separately instead of sharing a unified catalog & acquisition history.
- `xbox_live_downloads` lacked explicit `preparing` and `installing` states, `speed_bytes_per_sec`, duplicate download prevention, and startup recovery for interrupted downloads.

## 2. Architectural Decisions

### 2.1 Additive SQLite Migration `0010` (`v9 -> v10`, 59 -> 61 STRICT Tables)
1. **Extend `xbox_live_marketplace_items`** with real Xbox 360 package metadata columns (`media_id_hex`, `content_id_hex`, `stfs_content_type_hex`, `original_filename`, `dependencies_json`, `compatibility_status`, `avatar_offer_id_hex`, `avatar_asset_guid`, `is_available`) and accept `'demo'`, `'expansion'`, `'map_pack'`, `'gamerpic'`, `'avatar_item'`, `'theme'`, `'dlc'`, `'title_update'`, `'game'`, `'addon'`, `'system_content'` as content types & authentic `xenia_*` install targets.
2. **Upgrade `xbox_live_downloads`** (preserving all existing rows in an `IMMEDIATE` transaction) to support all 8 canonical states (`queued`, `preparing`, `downloading`, `paused`, `verifying`, `installing`, `completed`, `installed`, `failed`, `cancelled`) plus `speed_bytes_per_sec`, `stage_label_pt`, `resumable`, and `attempt_count`.
3. **Add STRICT Table #60 `xbox_live_marketplace_acquisitions`**: Unified per-profile persistent acquisition & purchase history shared across Games/DLC/TU/Themes AND Avatar Store items, with DB-level `CHECK (price_points = 0)` guaranteeing `$0 / Grátis` with zero billing, credit cards, or Microsoft Points.
4. **Add STRICT Table #61 `xbox_live_installed_packages`**: Tracks verified installed packages on the virtual Xbox 360 HDD with `title_id_hex`, `media_id_hex`, `content_id_hex`, `stfs_content_type_hex`, `original_filename`, `installed_path`, `backup_path`, `sha256`, `signature_kind`, and honest `recognition_status` (`installed_unverified`, `recognized_by_xenia`, `recognized_in_game`, `blocked_by_drm`).

### 2.2 Authentic Xbox 360 STFS / XContent Package Inspector & Non-Destructive Installer
- New module `src-tauri/src/infrastructure/system/xbox_package_inspector.rs` (read-only bounds-checked parser):
  - Extracts `magic` (`CON `, `LIVE`, `PIRS`), `volume_type`, `content_type` (`0x00000002`, `0x000B0000`, `0x00030000`, `0x00009000`, `0x00080000`, `0x00020000`, `0x00007000`, `0x00004000`, `0x000D0000`), `content_id_hex` (20-byte SHA-1 at `0x32C`), `title_id_hex` (`0x360`), `media_id_hex` (`0x354`), `version`, `display_name`, `description`, `publisher`, `title_name`, embedded Thumbnail PNG (`0x1712`/`0x171A`), and Title Thumbnail PNG (`0x1716`).
  - Scans user-supplied legal packages in `hdd/Partition1/MarketplacePackages/` and installed packages in `hdd/Partition1/Content/0000000000000000/` without ever mutating package bytes or bypassing DRM/signatures.
  - Installs verified STFS packages into `<hdd_or_content>/0000000000000000/<TitleID>/<ExactContentTypeHex>/<OriginalFilenameOrContentId>` with mandatory `.bak.<ts>` backup on collision, preserving byte-for-byte identity.

### 2.3 Unified Catalog & Avatar Store Integration
- One unified catalog service in Universal Live backs:
  1. Retail 17559 `dash.xex` EPIX Marketplace (`marketplace.xml`, category sub-manifests for `Jogos`, `Demonstrações`, `Complementos (DLC)`, `Expansões & Mapas`, `Title Updates`, `Temas`, `Loja de Avatar`, `Histórico & Downloads`, and authentic EPIX Product Detail pages with honest empty states whenever a category has no legal local packages — NEVER fabricating fictional games).
  2. Retail 17559 `AvatarEditor.xex` (`/Catalog/Catalog.asmx/Query`, `/xbos/history.asmx/Query`, `avatarmarketplace.xml`), sharing the exact same `xbox_live_avatar_inventory` + `xbox_live_marketplace_acquisitions` persistence so free avatar items acquired from either Marketplace or Avatar Editor immediately appear in the profile's inventory and can be equipped in 3D `AvatarEditor.xex`.
  3. Console HTTP API (`/api/v1/console/marketplace*`, `/api/v1/console/downloads*`, `/api/v1/console/marketplace/history`, `/api/v1/console/marketplace/title/<TitleID>`).

### 2.4 Real STFS Mounting in Xenia (`xboxkrnl_io.cc`) & Authentic Console Flows (`uch_live_bridge.cc`)
- Fix `StfsCreateDevice_entry` in `xboxkrnl_io.cc` so real single-file STFS containers (`LIVE`, `PIRS`, or `CON ` with `file_size > padded_header_size`) on `hdd/Partition1/Content/` mount cleanly via `vfs::XContentContainerDevice::CreateContentDevice`, while preserving folder-backed saves/profiles/caches untouched.
- Route `XamShowMarketplaceUI*` / `XamShowMarketplaceDownloadItemsUI` accurately by entrypoint:
  - `ActiveDownloads (12)` -> `RunActiveDownloadsBlade` (Start/Pause/Resume/Cancel/Install, live progress %, size, speed, states, SHA-256 verification, native toasts).
  - `AvatarEditor.xex` -> `RunAvatarStorePurchaseBlade` (unified `$0` acquisition + inventory + purchase history).
  - In-game `ContentList (0)` / `ContentItem (1)` -> title-scoped Marketplace & Add-ons blade for the running `TitleID`.
  - Dashboard EPIX actions -> authentic product detail, `$0` acquisition, purchase history, and download manager directly over native `dash.xex` EPIX + `xam.xex` UI.

### 2.5 Security & Isolation Guarantees
- Loopback-only (`127.0.0.1`), zero Microsoft Xbox Live endpoints.
- Bearer token verification + profile ownership validation on Marketplace & Download mutation endpoints (401 on invalid/revoked token, 403 on cross-profile access).
- `/api/v1/marketplace/files/<id_or_slug>` strictly resolves items from SQLite `xbox_live_marketplace_items` with `is_available = 1` and canonical file validation — rejecting path traversal (`..`, `/`, `\`, `%2e`, null bytes) and arbitrary filesystem reads.
- Console JSON endpoints return logical Xbox 360 paths (`HDD:\Content\...`) instead of exposing raw Windows host paths or internal credentials.

//! Universal Live EPIX Manifest & Authentic Retail Metro 17559 Tile Generator.
//!
//! Serves authentic Retail Metro 17559 `dash.xex` EPIX XML manifests (`dashhome.xml`
//! and sub-manifests) using `dash.xex`'s own built-in Metro layouts:
//! - `bing`        -> `epix://Template20HD.xur` (authentic native search tab launching Retail `Dash.Search.xex` via `search:` URI)
//! - `home`        -> `epix://Template1HD.xur` (exact 9-slot asymmetric Metro Home: Disc, My Pins, Recent, 466x264 Featured, native slots)
//! - `social`      -> `channel://BuiltIn.Social.Lua.Offline.xzp` (authentic Retail `socxzp` 3D Avatar stage: Friends, Avatar Store, Sign In or Out, real 3D Avatars + Gamertag + Gamerscore + 3x3 Achievements)
//! - `games`       -> `epix://Template18HD.xur` (exact 9-slot Retail 17559 Metro Games: left 2x3 My Games / Add Ons / Browse Games / Demos / Search Games / A - Z + right 1 large 352x264 highlight + 2 bottom 174x130 highlights linking to exact Marketplace product pages)
//! - `tv & movies` -> `epix://Template8HD.xur` (local video library, players & sources)
//! - `music`       -> `epix://Template8HD.xur` (local music library, playback & audio sources)
//! - `apps`        -> `epix://Template19HD.xur` (exact 9-slot Metro Apps layout: My Apps / Browse Apps / Search Apps + 2 large 352x264 + 4 bottom 174x130)
//! - `settings`    -> `epix://template6hd.xur` (100% authentic Retail 17559 Settings 8-tile grid)
//!
//! Guardrails:
//! - Zero proprietary or copyrighted Microsoft artwork/assets.
//! - Zero official Microsoft servers or URLs.
//! - Clean Xbox 360 Metro studio-lit geometric artwork PNGs (< 28 KB) letting
//!   `dash.xex`'s native Segoe UI render all tile captions with zero overlapping bitmap text.

use std::fmt::Write as _;
use std::path::PathBuf;

/// A real user-owned Xbox 360 game or real installable Marketplace package backed by an
/// authorized PNG/JPEG cover or embedded STFS thumbnail.
#[derive(Debug, Clone)]
pub struct FeaturedXbox360Game {
    pub title: String,
    pub title_id_hex: Option<String>,
    pub cover_ext: String,
    pub cover_path: PathBuf,
    /// Relative Universal Live URL path for `<shallowimg>` (e.g. `covers/games-0.jpg` or
    /// `marketplace/thumb/<id>.png`). When empty, falls back to `covers/{slot_key}.{ext}`.
    pub cover_url_path: String,
    /// Relative Universal Live EPIX manifest path for this exact product page
    /// (e.g. `epix/marketplace/item/<id>.xml` or `epix/marketplace/game/<idx>.xml`).
    pub detail_epix_path: String,
    pub marketplace_item_id: Option<String>,
    pub publisher: String,
    pub subtitle: String,
    pub description: String,
    pub content_type: String,
    pub file_size_bytes: i64,
}

/// Live snapshot extracted from Universal Console Hub's SQLite database to populate
/// Retail Metro 17559 EPIX manifests and dynamic tile graphics.
#[derive(Debug, Clone)]
pub struct UniversalLiveDashboardSnapshot {
    pub hub_port: u16,
    pub gamertag: String,
    pub xuid: String,
    pub online_xuid: String,
    pub gamerscore: i64,
    pub is_gold: bool,
    pub auth_verified: bool,
    pub presence_state: String,
    pub friends_online: usize,
    pub friends_total: usize,
    pub pending_requests: usize,
    pub unread_messages: usize,
    pub open_sessions: usize,
    pub lan_peers_paired: usize,
    pub lan_peers_online: usize,
    pub lan_pairing_code: String,
    pub lan_system_link_port: u16,
    pub marketplace_items_count: usize,
    pub achievements_unlocked: i64,
    pub recent_titles_count: usize,
    pub external_blocked_count: usize,
    pub redirected_count: usize,
    pub avatar_manifest_synced: bool,
    pub party_member_count: usize,
    pub active_beacons_count: usize,
    pub featured_catalog_titles: Vec<String>,
    pub online_friend_names: Vec<String>,
    pub featured_games: Vec<FeaturedXbox360Game>,
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn fit_metro_caption(input: &str, max_chars: usize) -> String {
    let trimmed = input.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let collected: String = trimmed.chars().take(max_chars).collect();
    if let Some(space_idx) = collected.rfind(' ') {
        if space_idx >= max_chars / 2 {
            return collected[..space_idx].trim_end().to_string();
        }
    }
    collected.trim_end().to_string()
}

/// Maps an Xbox 360 content type to an authentic, verified Retail 17559 `common://` icon
/// present in `dash.xex`'s `dashcomm` XUIZ archive (`@0xD27680`) so tiles without cover art
/// never render as empty green rectangles.
fn native_content_type_tile_icon(content_type: &str, large: bool) -> &'static str {
    match content_type.trim().to_ascii_lowercase().as_str() {
        "dlc" | "addon" | "expansion" | "map_pack" | "extra" => {
            if large {
                "common://ico_96x_gameaddon.png"
            } else {
                "common://ico_64x_gameaddon.png"
            }
        }
        "demo" => {
            if large {
                "common://ico_96x_gamedemo.png"
            } else {
                "common://ico_64x_gamedemo.png"
            }
        }
        "theme" => {
            if large {
                "common://ico_96x_changeTheme.png"
            } else {
                "common://ico_64x_changeTheme.png"
            }
        }
        "avatar_item" => {
            if large {
                "common://ico_96x_CustomizeAvatar.png"
            } else {
                "common://ico_64x_AvatarMarketplace.png"
            }
        }
        "title_update" => {
            if large {
                "common://ico_96x_gameaddon.png"
            } else {
                "common://ico_64x_gameaddon.png"
            }
        }
        "game" => {
            if large {
                "common://ico_96x_installedgame.png"
            } else {
                "common://ico_64x_gond.png"
            }
        }
        _ => {
            if large {
                "common://ico_96x_controller.png"
            } else {
                "common://ico_64x_controller.png"
            }
        }
    }
}

fn render_featured_game_slot_xml(
    slot_key: &str,
    idx: usize,
    game: &FeaturedXbox360Game,
    base: &str,
    max_caption_chars: usize,
    is_large: bool,
) -> String {
    let caption = xml_escape(&fit_metro_caption(&game.title, max_caption_chars));
    let has_cover = !game.cover_url_path.trim().is_empty() || !game.cover_path.as_os_str().is_empty();
    let visual_xml = if has_cover {
        let ext = if game.cover_ext.eq_ignore_ascii_case("jpg")
            || game.cover_ext.eq_ignore_ascii_case("jpeg")
        {
            "jpg"
        } else {
            "png"
        };
        let img_url = if game.cover_url_path.trim().is_empty() {
            format!("{base}/covers/{slot_key}.{ext}")
        } else {
            format!("{base}/{}", game.cover_url_path.trim_start_matches('/'))
        };
        let img_escaped = xml_escape(&img_url);
        format!("                    <shallowimg>{img_escaped}</shallowimg>")
    } else {
        let icon = native_content_type_tile_icon(&game.content_type, is_large);
        format!(
            r##"                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>{icon}</param>
                    </deepasset>"##
        )
    };
    let detail_url = if game.detail_epix_path.trim().is_empty() {
        format!("{base}/epix/marketplace/game/{idx}.xml")
    } else {
        format!("{base}/{}", game.detail_epix_path.trim_start_matches('/'))
    };
    let detail_escaped = xml_escape(&detail_url);
    format!(
        r##"            <slotgroup>
                <slot>
                    <name>{caption}</name>
                    <description>{caption}</description>
{visual_xml}
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{detail_escaped}</param>
                    </onclick>
                </slot>
            </slotgroup>"##
    )
}

/// Builds the live online Metro 17559 `dashhome.xml` manifest consumed natively by
/// Retail `dash.xex`'s `Epix::HomepageMgr`.
///
/// Restores all 8 authentic Xbox 360 Metro NXE categories (`bing`, `home`, `social`,
/// `games`, `tv & movies`, `music`, `apps`, `settings`) using Retail `dash.xex`'s
/// built-in asymmetric templates (`Template1HD.xur`, `Template18HD.xur`, `Template8HD.xur`,
/// `Template19HD.xur`, `template6hd.xur`) and native Social 3D channel
/// (`channel://BuiltIn.Social.Lua.Offline.xzp`).
pub fn build_dashhome_manifest_xml(snap: &UniversalLiveDashboardSnapshot) -> String {
    let base = format!("http://127.0.0.1:{}/api/v1/universal-live", snap.hub_port);

    let home_slot2_xml = snap
        .featured_games
        .first()
        .map(|g| render_featured_game_slot_xml("home-0", 0, g, &base, 34, true))
        .unwrap_or_else(|| {
            r##"            <slotgroup>
                <slot>
                    <name>Featured Games</name>
                    <description>%EvResStr(IDS_SLOT_GAMES_COLLECTION_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_controller.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>gameslibrary:_RootTitle=%slot_description%;</param>
                    </onclick>
                </slot>
            </slotgroup>"##
                .to_string()
        });

    let home_slot7_xml = snap
        .featured_games
        .get(1)
        .map(|g| render_featured_game_slot_xml("home-1", 1, g, &base, 24, false))
        .unwrap_or_else(|| {
            r##"            <slotgroup>
                <slot>
                    <name>Installed Games</name>
                    <description>Jogos Instalados</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_installedgame.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>gameslibrary:_RootTitle=%slot_description%;</param>
                    </onclick>
                </slot>
            </slotgroup>"##
                .to_string()
        });

    let home_slot8_xml = snap
        .featured_games
        .get(2)
        .map(|g| render_featured_game_slot_xml("home-2", 2, g, &base, 24, false))
        .unwrap_or_else(|| {
            r##"            <slotgroup>
                <slot>
                    <name>My Video Apps</name>
                    <description>%EvResStr(IDS_SLOT_VIDEO_COLLECTION_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_video.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToVideoLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>"##
                .to_string()
        });

    // Games Tab (Template18HD.xur — exact 9-slot Retail 17559 layout matching REF-5):
    //   Slot 3 (356,0)   352x264: Large Top Highlight #1
    //   Slot 8 (356,268) 174x130: Bottom-Left Highlight #2
    //   Slot 9 (534,268) 174x130: Bottom-Right Highlight #3
    let games_highlight_top_xml = snap
        .featured_games
        .first()
        .map(|g| render_featured_game_slot_xml("games-0", 0, g, &base, 32, true))
        .unwrap_or_else(|| {
            format!(
                r##"            <slotgroup>
                <slot>
                    <name>Games Store</name>
                    <description>Loja Xbox</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_marketplace.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace.xml</param>
                    </onclick>
                </slot>
            </slotgroup>"##
            )
        });

    let games_highlight_bl_xml = snap
        .featured_games
        .get(1)
        .map(|g| render_featured_game_slot_xml("games-1", 1, g, &base, 22, false))
        .unwrap_or_else(|| {
            format!(
                r##"            <slotgroup>
                <slot>
                    <name>Themes</name>
                    <description>Temas</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_changeTheme.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-themes.xml</param>
                    </onclick>
                </slot>
            </slotgroup>"##
            )
        });

    let games_highlight_br_xml = snap
        .featured_games
        .get(2)
        .map(|g| render_featured_game_slot_xml("games-2", 2, g, &base, 22, false))
        .unwrap_or_else(|| {
            format!(
                r##"            <slotgroup>
                <slot>
                    <name>Avatar Store</name>
                    <description>Loja de Avatar</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_AvatarMarketplace.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-avatar.xml</param>
                    </onclick>
                </slot>
            </slotgroup>"##
            )
        });

    let mut xml = String::with_capacity(20 * 1024);
    let _ = write!(
        xml,
        r##"<manifest>
    <id>nuihub</id>
    <defaultchannelid>HOME</defaultchannelid>

    <!-- 1. BING / NATIVE SEARCH HUB (8-Tab Retail Metro Leftmost Tab launching Dash.Search.xex via search: URI) -->
    <channel>
        <id>BING</id>
        <channeldef layouttemplate="epix://Template20HD.xur">
            <description>bing</description>
            <searchcontext>all</searchcontext>

            <!-- Slot 1 (0,0) 707x398: Primary Bing Search launching Retail Dash.Search.xex -->
            <slotgroup>
                <slot>
                    <name>Bing Search</name>
                    <description>bing</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_search.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>search:</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 2 (711,0) 174x130: Search Games -->
            <slotgroup>
                <slot>
                    <name>Search Games</name>
                    <description>%EvResStr(IDS_SLOT_GAMES_SEARCH_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_controller.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>search:filter=games</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 3 (711,134) 174x130: Search All (Peeks cleanly at mid-left of Home!) -->
            <slotgroup>
                <slot>
                    <name>Search</name>
                    <description>%EvResStr(IDS_SLOT_APPS_SEARCH_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_search.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>search:</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 4 (711,268) 174x130: Search Movies and TV -->
            <slotgroup>
                <slot>
                    <name>Search Movies</name>
                    <description>Buscar Filmes e TV</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_movie.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>search:filter=video</param>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- 2. HOME HUB (Exact Retail 17559 Asymmetric 9-Slot Layout via Template1HD.xur) -->
    <channel>
        <id>HOME</id>
        <channeldef layouttemplate="epix://Template1HD.xur">
            <description>%EvResStr(IDS_CHANNEL_HOME_VUI_DISPLAY)%</description>
            <searchcontext>all</searchcontext>

            <!-- Slot 1 (0,0) 174x130: Native Disc / Active Game Tray -->
            <slotgroup>
                <slot>
                    <definitionpath>slot://DiscInTray</definitionpath>
                </slot>
            </slotgroup>

            <!-- Slot 2 (178,0) 466x264: Large Asymmetric Central Featured Slot (Real Cover or Native Tile) -->
{home_slot2_xml}

            <!-- Slot 3 (648,0) 174x130: Top-Right (Browse Games) -->
            <slotgroup>
                <slot>
                    <name>Browse Games</name>
                    <description>%EvResStr(IDS_SLOT_GAMES_MARKETPLACE_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_marketplace.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 4 (0,134) 174x130: My Pins (Authentic Green Metro LiveTile) -->
            <slotgroup>
                <slot>
                    <name>My Pins</name>
                    <description>%EvResStr(IDS_SLOT_PINS_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_overlay_bookmark.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>gameslibrary:_RootTitle=%slot_description%;</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 5 (648,134) 174x130: Mid-Right (My Apps) -->
            <slotgroup>
                <slot>
                    <name>My Apps</name>
                    <description>%EvResStr(IDS_SLOT_APPS_COLLECTION_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_apps.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>applibrary:_LibraryType=apps;</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 6 (0,268) 174x130: Recent / Quickplay (Authentic Green Metro LiveTile) -->
            <slotgroup>
                <slot>
                    <name>Recent</name>
                    <description>%EvResStr(IDS_SLOT_QUICKPLAY_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_clock.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>contentlibrary:_SlotCount=10;SortOrder=2;_Launch=true;_Quickplay</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 7 (178,268) 231x130: Bottom-Center-Left (Real Game Cover or Installed Games) -->
{home_slot7_xml}

            <!-- Slot 8 (412,268) 231x130: Bottom-Center-Right (Real Game Cover or My Video Apps) -->
{home_slot8_xml}

            <!-- Slot 9 (648,268) 174x130: Bottom-Right (My Music Apps) -->
            <slotgroup>
                <slot>
                    <name>My Music Apps</name>
                    <description>Meus Apps de Música</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_SongFile.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToMusicLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- 3. SOCIAL HUB (100% Authentic Retail 17559 Social 3D Avatar Channel: Friends, Activity Feed, Avatar Store, Sign In or Out + Real 3D Avatar) -->
    <channel>
        <id>social</id>
        <definitionpath>channel://BuiltIn.Social.Lua.Offline.xzp</definitionpath>
    </channel>

    <!-- 4. GAMES HUB (Exact Retail 17559 9-Slot Layout via Template18HD.xur — Pixel-Exact Match to REF-5!) -->
    <channel>
        <id>GAMES</id>
        <metadata>
            <property>
                <name>VuiContext</name>
                <value>game</value>
            </property>
        </metadata>
        <channeldef layouttemplate="epix://Template18HD.xur">
            <description>%EvResStr(IDS_CHANNEL_GAMES_VUI_DISPLAY)%</description>
            <searchcontext>games</searchcontext>

            <!-- Slot 1 (0,0) 174x130: My Games -->
            <slotgroup>
                <slot>
                    <name>My Games</name>
                    <description>%EvResStr(IDS_SLOT_GAMES_COLLECTION_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_controller.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>gameslibrary:_RootTitle=%slot_description%;</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 2 (178,0) 174x130: Add Ons -->
            <slotgroup>
                <slot>
                    <name>Add Ons</name>
                    <description>Complementos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gameaddon.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-dlc.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 3 (356,0) 352x264: Large Top Featured Highlight #1 -> Exact Marketplace Product Page -->
{games_highlight_top_xml}

            <!-- Slot 4 (0,134) 174x130: Browse Games -->
            <slotgroup>
                <slot>
                    <name>Browse Games</name>
                    <description>%EvResStr(IDS_SLOT_GAMES_MARKETPLACE_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_marketplace.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 5 (178,134) 174x130: Demos -->
            <slotgroup>
                <slot>
                    <name>Demos</name>
                    <description>Demos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gamedemo.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-games.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 6 (0,268) 174x130: Search Games -->
            <slotgroup>
                <slot>
                    <name>Search Games</name>
                    <description>%EvResStr(IDS_SLOT_GAMES_SEARCH_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_search.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>search:filter=games</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 7 (178,268) 174x130: A - Z -->
            <slotgroup>
                <slot>
                    <name>A - Z</name>
                    <description>A - Z</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_games.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-all.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 8 (356,268) 174x130: Bottom-Left Highlight #2 -> Exact Marketplace Product Page -->
{games_highlight_bl_xml}

            <!-- Slot 9 (534,268) 174x130: Bottom-Right Highlight #3 -> Exact Marketplace Product Page -->
{games_highlight_br_xml}
        </channeldef>
    </channel>

    <!-- 5. TV AND MOVIES HUB (8-Slot Asymmetric Layout via Template8HD.xur - Native System Video and Media Functions Only) -->
    <channel>
        <id>VIDEO</id>
        <metadata>
            <property>
                <name>VuiContext</name>
                <value>video</value>
            </property>
        </metadata>
        <channeldef layouttemplate="epix://Template8HD.xur">
            <description>filmes e tv</description>
            <searchcontext>video</searchcontext>

            <!-- Slot 1 (0,0) 174x130: My Video Apps -->
            <slotgroup>
                <slot>
                    <name>My Video Apps</name>
                    <description>Meus Apps de Vídeo</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_video.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToVideoLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 2 (178,0) 263x197: System Video Player -->
            <slotgroup>
                <slot>
                    <name>System Video Player</name>
                    <description>Player de Vídeo</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_movie.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToVideoLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 3 (445,0) 231x130: Picture Viewer -->
            <slotgroup>
                <slot>
                    <name>Picture Viewer</name>
                    <description>Visualizador de Fotos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_pic.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToPictureLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 4 (0,134) 174x130: Browse Movies and TV -->
            <slotgroup>
                <slot>
                    <name>Browse Videos</name>
                    <description>Filmes e TV</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_movie.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>applibrary:Category=4;_LibraryType=video;</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 5 (445,134) 231x130: TV -->
            <slotgroup>
                <slot>
                    <name>TV</name>
                    <description>TV</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_tv.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToVideoLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 6 (0,268) 174x130: Search Movies and TV -->
            <slotgroup>
                <slot>
                    <name>Search Videos</name>
                    <description>Buscar Filmes e TV</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_search.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>search:filter=video</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 7 (178,201) 263x197: Windows Media Center -->
            <slotgroup>
                <slot>
                    <name>Windows Media Center</name>
                    <description>Windows Media Center</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_PC_white.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToMediaCenter</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 8 (445,268) 231x130: Video Apps -->
            <slotgroup>
                <slot>
                    <name>Video Apps</name>
                    <description>%EvResStr(IDS_SLOT_APPS_COLLECTION_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_apps.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>applibrary:Category=4;_LibraryType=video;</param>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- 6. MUSIC HUB (8-Slot Asymmetric Layout via Template8HD.xur — Native System Music Functions Only) -->
    <channel>
        <id>MUSIC</id>
        <metadata>
            <property>
                <name>VuiContext</name>
                <value>music</value>
            </property>
        </metadata>
        <channeldef layouttemplate="epix://Template8HD.xur">
            <description>%EvResStr(IDS_CHANNEL_MUSIC_VUI_DISPLAY)%</description>
            <searchcontext>music</searchcontext>

            <!-- Slot 1 (0,0) 174x130: My Music Apps -->
            <slotgroup>
                <slot>
                    <name>My Music</name>
                    <description>Meus Apps de Música</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_SongFile.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToMusicLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 2 (178,0) 263x197: System Music Player -->
            <slotgroup>
                <slot>
                    <name>System Music Player</name>
                    <description>Player de Música</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_groove.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToMusicLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 3 (445,0) 231x130: Recent -->
            <slotgroup>
                <slot>
                    <name>Recent</name>
                    <description>%EvResStr(IDS_SLOT_QUICKPLAY_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_clock.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>contentlibrary:_SlotCount=10;SortOrder=2;_Launch=true;_Quickplay</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 4 (0,134) 174x130: Browse Music -->
            <slotgroup>
                <slot>
                    <name>Browse Music</name>
                    <description>%EvResStr(IDS_SLOT_MUSIC_MARKETPLACE_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_groove.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToMusicLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 5 (445,134) 231x130: USB Music -->
            <slotgroup>
                <slot>
                    <name>USB Devices</name>
                    <description>Dispositivos Portáteis</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_USB.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToMusicLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 6 (0,268) 174x130: Search Music -->
            <slotgroup>
                <slot>
                    <name>Search Music</name>
                    <description>%EvResStr(IDS_SLOT_MUSIC_SEARCH_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_search.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>search:filter=music</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 7 (178,201) 263x197: Audio CD -->
            <slotgroup>
                <slot>
                    <name>Audio CD</name>
                    <description>CD de Áudio</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_OpticalMedia.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>musiclibrary:LaunchCD</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 8 (445,268) 231x130: Windows Media Center -->
            <slotgroup>
                <slot>
                    <name>Windows Media Center</name>
                    <description>Windows Media Center</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_PC_white.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToMediaCenter</cmd>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- 7. APPS HUB (Exact Retail 17559 9-Slot Asymmetric Layout via Template19HD.xur — Matches REF-A1!) -->
    <channel>
        <id>APPS</id>
        <channeldef layouttemplate="epix://Template19HD.xur">
            <description>apps</description>
            <searchcontext>apps</searchcontext>

            <!-- Slot 1 (0,0) 174x130: My Apps -->
            <slotgroup>
                <slot>
                    <name>My Apps</name>
                    <description>%EvResStr(IDS_SLOT_APPS_COLLECTION_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_apps.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>applibrary:_LibraryType=apps;</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 2 (178,0) 352x264: Large Top-Left Feature (System Video Player) -->
            <slotgroup>
                <slot>
                    <name>System Video Player</name>
                    <description>Player de Vídeo</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_movie.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToVideoLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 3 (534,0) 352x264: Large Top-Right Feature (System Music Player) -->
            <slotgroup>
                <slot>
                    <name>System Music Player</name>
                    <description>Player de Música</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_groove.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToMusicLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 4 (0,134) 174x130: Browse Apps -->
            <slotgroup>
                <slot>
                    <name>Browse Apps</name>
                    <description>%EvResStr(IDS_SLOT_APPS_MARKETPLACE_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_marketplace.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 5 (0,268) 174x130: Search Apps -->
            <slotgroup>
                <slot>
                    <name>Search Apps</name>
                    <description>%EvResStr(IDS_SLOT_APPS_SEARCH_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_search.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>search:filter=apps</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 6 (178,268) 174x130: Picture Viewer -->
            <slotgroup>
                <slot>
                    <name>Picture Viewer</name>
                    <description>Visualizador de Fotos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_pic.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToPictureLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 7 (356,268) 174x130: Windows Media Center -->
            <slotgroup>
                <slot>
                    <name>Windows Media Center</name>
                    <description>Windows Media Center</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_PC_white.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToMediaCenter</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 8 (534,268) 174x130: My Pins -->
            <slotgroup>
                <slot>
                    <name>My Pins</name>
                    <description>%EvResStr(IDS_SLOT_PINS_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_overlay_bookmark.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>applibrary:_LibraryType=apps;</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 9 (712,268) 174x130: Recent -->
            <slotgroup>
                <slot>
                    <name>Recent</name>
                    <description>%EvResStr(IDS_SLOT_QUICKPLAY_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_clock.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>contentlibrary:_SlotCount=10;SortOrder=2;_Launch=true;_Quickplay</param>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- 8. SETTINGS HUB (100% Authentic Retail 17559 Settings Layout Preserved via template6hd.xur) -->
    <channel>
        <id>SETTINGS</id>
        <channeldef layouttemplate="epix://template6hd.xur">
            <description>%EvResStr(IDS_CHANNEL_SETTINGS_VUI_DISPLAY)%</description>

            <slotgroup>
                <slot>
                    <name>System</name>
                    <description>%EvResStr(IDS_SLOT_SETTINGS_SYSTEM_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_console.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToSettings</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Profile</name>
                    <description>%EvResStr(IDS_SLOT_SETTINGS_PROFILE_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_pic.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcShowGamerCard</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Preferences</name>
                    <description>%EvResStr(IDS_SLOT_SETTINGS_PREFERENCES_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_settingspreferences.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcShowOptionsUI</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Kinect</name>
                    <description>%EvResStr(IDS_SLOT_SETTINGS_KINECTID_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_kinect_device.png</param>
                    </deepasset>
                    <metadata>
                        <property>
                            <name>enabled</name>
                            <value>no</value>
                        </property>
                    </metadata>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Account</name>
                    <description>%EvResStr(IDS_SLOT_SETTINGS_ACCOUNT_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_accountmanagement.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Online Safety</name>
                    <description>%EvResStr(IDS_SLOT_SETTINGS_ONLINESAFETY_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_privacy.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/lan.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Family</name>
                    <description>%EvResStr(IDS_SLOT_SETTINGS_FAMILY_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_family.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToFamilySettings</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Turn Off</name>
                    <description>%EvResStr(IDS_SLOT_SETTINGS_TURNOFF_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_turnoff.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcShutdownConsole</cmd>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>
</manifest>
"##
    );
    xml
}

/// Lightweight view model for rendering real Marketplace catalog items inside authentic
/// Retail 17559 `dash.xex` EPIX manifests (strictly real legal items — never fabricated).
#[derive(Debug, Clone)]
pub struct EpixMarketplaceItem {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub publisher: String,
    pub category: String,
    pub content_type: String,
    pub title_id_hex: Option<String>,
    pub media_id_hex: Option<String>,
    pub version: String,
    pub file_size_bytes: i64,
    pub compatibility_status: String,
    pub owned: bool,
    pub installed: bool,
    pub has_real_thumb: bool,
    /// Optional explicit cover URL path (relative to `/api/v1/universal-live/`, e.g.
    /// `covers/games-0.jpg`) used for local library Xbox 360 games backed by `CoverCache`.
    pub cover_url_override: Option<String>,
    /// True when this product page represents a local installed Xbox 360 library title
    /// (so primary action launches `Meus Jogos` / library in addition to Extras & Details).
    pub is_local_library_game: bool,
}

/// Builds the authentic Retail 17559 Xbox Games Store / Marketplace root EPIX manifest
/// (`Template8HD.xur`) preserving native Metro navigation, sounds, focus, and B-button back.
pub fn build_marketplace_submanifest_xml(snap: &UniversalLiveDashboardSnapshot) -> String {
    let base = format!("http://127.0.0.1:{}/api/v1/universal-live", snap.hub_port);

    format!(
        r##"<manifest>
    <id>xbox_games_marketplace</id>
    <description>Loja Xbox</description>
    <defaultchannelid>MARKETPLACE</defaultchannelid>
    <channel>
        <id>MARKETPLACE</id>
        <channeldef layouttemplate="epix://Template8HD.xur">
            <description>Loja Xbox</description>

            <!-- Slot 1 (0,0) 174x130: Jogos e Demos -->
            <slotgroup>
                <slot>
                    <name>Jogos e Demos</name>
                    <description>Jogos e Demos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gond.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-games.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 2 (178,0) 263x197: Complementos e DLC -->
            <slotgroup>
                <slot>
                    <name>Complementos e DLC</name>
                    <description>Complementos e DLC</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gameaddon.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-dlc.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 3 (445,0) 231x130: Loja Xbox Avatar (Catalogo Unificado Gratis) -->
            <slotgroup>
                <slot>
                    <name>Loja de Avatar</name>
                    <description>Loja Xbox Avatar</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_marketplace.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-avatar.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 4 (0,134) 174x130: Title Updates -->
            <slotgroup>
                <slot>
                    <name>Title Updates</name>
                    <description>Atualizações (TU)</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_controller.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-tu.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 5 (445,134) 231x130: Temas e Personalização -->
            <slotgroup>
                <slot>
                    <name>Temas</name>
                    <description>Temas e Personalização</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_pic.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-themes.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 6 (0,268) 174x130: Voltar -->
            <slotgroup>
                <slot>
                    <name>Voltar</name>
                    <description>Voltar</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_cancel.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavBack</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 7 (178,201) 263x197: Downloads Ativos -->
            <slotgroup>
                <slot>
                    <name>Downloads Ativos</name>
                    <description>Downloads Ativos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_clock.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/active-downloads.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 8 (445,268) 231x130: Histórico de Aquisições -->
            <slotgroup>
                <slot>
                    <name>Histórico</name>
                    <description>Histórico de Aquisições</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_overlay_bookmark.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/purchase-history.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>
</manifest>
"##
    )
}

/// Builds a Retail 17559 EPIX category sub-manifest displaying ONLY real legal items for the
/// requested category — or an honest empty state when no legal local packages are present.
pub fn build_marketplace_category_manifest_xml(
    category_id: &str,
    category_title: &str,
    items: &[EpixMarketplaceItem],
    snap: &UniversalLiveDashboardSnapshot,
) -> String {
    let base = format!("http://127.0.0.1:{}/api/v1/universal-live", snap.hub_port);
    let mut slots_xml = String::new();

    if items.is_empty() {
        // Honest empty state inside original Metro 17559 EPIX UI — NEVER invent fake products!
        slots_xml.push_str(&format!(
            r##"            <slotgroup>
                <slot>
                    <name>Categoria Vazia</name>
                    <description>Nenhum conteúdo disponível</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_marketplace.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/action-browse-{cat}.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Downloads Ativos</name>
                    <description>Downloads Ativos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_clock.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/active-downloads.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Histórico</name>
                    <description>Histórico de Aquisições</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_overlay_bookmark.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/purchase-history.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Voltar</name>
                    <description>Voltar para Loja Xbox</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_cancel.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavBack</cmd>
                    </onclick>
                </slot>
            </slotgroup>"##,
            cat = xml_escape(category_id),
        ));
    } else {
        for it in items.iter().take(6) {
            let status_tag = if it.installed {
                "Instalado"
            } else if it.owned {
                "Adquirido"
            } else {
                "Grátis"
            };
            let label = format!("{} ({})", it.title, status_tag);
            let visual_xml = if it.has_real_thumb {
                format!(
                    "                    <shallowimg>{base}/marketplace/thumb/{}.png</shallowimg>",
                    xml_escape(&it.id)
                )
            } else {
                let icon = native_content_type_tile_icon(&it.content_type, false);
                format!(
                    r##"                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>{icon}</param>
                    </deepasset>"##
                )
            };
            slots_xml.push_str(&format!(
                r##"            <slotgroup>
                <slot>
                    <name>{name}</name>
                    <description>{desc}</description>
{visual_xml}
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/item/{item_id}.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
"##,
                name = xml_escape(&it.slug),
                desc = xml_escape(&label),
                item_id = xml_escape(&it.id),
            ));
        }
        slots_xml.push_str(&format!(
            r##"            <slotgroup>
                <slot>
                    <name>Downloads Ativos</name>
                    <description>Downloads Ativos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_clock.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/active-downloads.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Voltar</name>
                    <description>Voltar para Loja Xbox</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_cancel.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavBack</cmd>
                    </onclick>
                </slot>
            </slotgroup>"##
        ));
    }

    let layout = if items.is_empty() {
        "epix://Template20HD.xur"
    } else {
        "epix://Template8HD.xur"
    };
    format!(
        r##"<manifest>
    <id>xbox_marketplace_{cat}</id>
    <description>{title}</description>
    <defaultchannelid>CATEGORY</defaultchannelid>
    <channel>
        <id>CATEGORY</id>
        <channeldef layouttemplate="{layout}">
            <description>{title} ({count})</description>
{slots_xml}
        </channeldef>
    </channel>
</manifest>
"##,
        cat = xml_escape(category_id),
        title = xml_escape(category_title),
        count = items.len(),
    )
}

/// Builds an authentic 4-tab Retail 17559 EPIX Product Detail page matching REF-4
/// (`visao geral | detalhes | extras | galeria`), with left 2x2 action block, large right
/// real cover artwork, `$0 / Gratis` acquisition, related Extras, Active Downloads,
/// Purchase History, and native B-button Back navigation.
pub fn build_marketplace_item_detail_manifest_xml(
    item: &EpixMarketplaceItem,
    related_extras: &[EpixMarketplaceItem],
    snap: &UniversalLiveDashboardSnapshot,
) -> String {
    let base = format!("http://127.0.0.1:{}/api/v1/universal-live", snap.hub_port);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(1);

    let action_label = if item.is_local_library_game {
        "Jogar / Biblioteca"
    } else if item.installed {
        "Instalado — Rebaixar"
    } else if item.owned {
        "Baixar Novamente"
    } else {
        "Adquirir (Grátis)"
    };
    let size_label = if item.file_size_bytes >= 1024 * 1024 {
        format!("{:.1} MB", item.file_size_bytes as f64 / (1024.0 * 1024.0))
    } else if item.file_size_bytes >= 1024 {
        format!("{} KB", item.file_size_bytes / 1024)
    } else if item.file_size_bytes > 0 {
        format!("{} B", item.file_size_bytes)
    } else {
        "Biblioteca Local".to_string()
    };
    let tid_label = item
        .title_id_hex
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .map(|t| format!("TID {t}"))
        .unwrap_or_else(|| "Conteúdo Local".to_string());
    let pub_label = if !item.publisher.trim().is_empty() {
        item.publisher.trim().to_string()
    } else if !item.category.trim().is_empty() {
        item.category.trim().to_string()
    } else {
        "Xbox 360".to_string()
    };
    let type_label = match item.content_type.trim().to_ascii_lowercase().as_str() {
        "game" => "Jogo Xbox 360",
        "dlc" | "addon" | "expansion" | "map_pack" | "extra" => "Complemento (DLC)",
        "demo" => "Demo Xbox 360",
        "title_update" => "Atualização (TU)",
        "theme" => "Tema Xbox 360",
        "avatar_item" => "Item de Avatar",
        _ => "Conteúdo Xbox 360",
    };
    let desc_snippet = if !item.subtitle.trim().is_empty() {
        fit_metro_caption(&item.subtitle, 34)
    } else if !item.description.trim().is_empty() {
        fit_metro_caption(&item.description, 34)
    } else {
        format!("{type_label} • {tid_label}")
    };

    let hero_visual = if let Some(ref ov) = item.cover_url_override {
        let trimmed = ov.trim_start_matches('/');
        format!(
            "                    <shallowimg>{base}/{}</shallowimg>",
            xml_escape(trimmed)
        )
    } else if item.has_real_thumb {
        format!(
            "                    <shallowimg>{base}/marketplace/thumb/{}.png</shallowimg>",
            xml_escape(&item.id)
        )
    } else {
        let icon = native_content_type_tile_icon(&item.content_type, true);
        format!(
            r##"                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>{icon}</param>
                    </deepasset>"##
        )
    };

    let primary_onclick_xml = if item.is_local_library_game {
        r##"                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>gameslibrary:_RootTitle=%slot_description%;</param>
                    </onclick>"##
            .to_string()
    } else {
        format!(
            r##"                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/action-acquire/{id}.xml?t={nonce}</param>
                    </onclick>"##,
            id = xml_escape(&item.id),
        )
    };
    let primary_icon = if item.is_local_library_game {
        "common://ico_64x_controller.png"
    } else {
        "common://ico_64x_marketplace.png"
    };

    let details_onclick_xml = if item.is_local_library_game {
        format!(
            r##"                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-dlc.xml</param>
                    </onclick>"##
        )
    } else {
        format!(
            r##"                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/action-details/{id}.xml?t={nonce}</param>
                    </onclick>"##,
            id = xml_escape(&item.id),
        )
    };

    // Build EXTRAS channel slots from real matching DLC / Add-ons / TUs (never fabricated).
    let mut extras_slots_xml = String::new();
    if related_extras.is_empty() {
        extras_slots_xml.push_str(&format!(
            r##"            <slotgroup>
                <slot>
                    <name>Sem Extras</name>
                    <description>Nenhum extra local para este titulo</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gameaddon.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-dlc.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Todos Complementos</name>
                    <description>Ver Complementos e DLC</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gameaddon.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-dlc.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Atualizações</name>
                    <description>Atualizações (TU)</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_controller.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-tu.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Temas</name>
                    <description>Temas e Personalização</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_changeTheme.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-themes.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Voltar</name>
                    <description>Voltar</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_cancel.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavBack</cmd>
                    </onclick>
                </slot>
            </slotgroup>"##
        ));
    } else {
        for ex in related_extras.iter().take(6) {
            let ex_visual = if ex.has_real_thumb {
                format!(
                    "                    <shallowimg>{base}/marketplace/thumb/{}.png</shallowimg>",
                    xml_escape(&ex.id)
                )
            } else {
                let icon = native_content_type_tile_icon(&ex.content_type, false);
                format!(
                    r##"                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>{icon}</param>
                    </deepasset>"##
                )
            };
            extras_slots_xml.push_str(&format!(
                r##"            <slotgroup>
                <slot>
                    <name>{ex_slug}</name>
                    <description>{ex_title} (Grátis)</description>
{ex_visual}
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/item/{ex_id}.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
"##,
                ex_slug = xml_escape(&ex.slug),
                ex_title = xml_escape(&fit_metro_caption(&ex.title, 28)),
                ex_id = xml_escape(&ex.id),
            ));
        }
        extras_slots_xml.push_str(&format!(
            r##"            <slotgroup>
                <slot>
                    <name>Downloads Ativos</name>
                    <description>Downloads Ativos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_clock.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/active-downloads.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Voltar</name>
                    <description>Voltar</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_cancel.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavBack</cmd>
                    </onclick>
                </slot>
            </slotgroup>"##
        ));
    }

    format!(
        r##"<manifest>
    <id>xbox_marketplace_item_{slug}_{nonce}</id>
    <description>{title}</description>
    <defaultchannelid>OVERVIEW_{nonce}</defaultchannelid>

    <!-- 1. OVERVIEW (REF-4: 2x2 Green Action Tiles Left + Large Hero Art Right + Metadata) -->
    <channel>
        <id>OVERVIEW_{nonce}</id>
        <channeldef layouttemplate="epix://Template18HD.xur">
            <description>visão geral</description>

            <!-- Slot 1 (0,0) 174x130: Primary Action (Adquirir Grátis / Jogar) -->
            <slotgroup>
                <slot>
                    <name>Adquirir</name>
                    <description>{action_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>{primary_icon}</param>
                    </deepasset>
{primary_onclick_xml}
                </slot>
            </slotgroup>

            <!-- Slot 2 (178,0) 174x130: Secondary Action (Ficha / Complementos) -->
            <slotgroup>
                <slot>
                    <name>Ficha</name>
                    <description>{secondary_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gameaddon.png</param>
                    </deepasset>
{details_onclick_xml}
                </slot>
            </slotgroup>

            <!-- Slot 3 (356,0) 352x264: Large Real Product Cover / STFS Artwork -->
            <slotgroup>
                <slot>
                    <name>Capa</name>
                    <description>{title_short}</description>
{hero_visual}
{primary_onclick_xml}
                </slot>
            </slotgroup>

            <!-- Slot 4 (0,134) 174x130: Real Catalog Content Type Metadata (Zero Fabricated Ratings) -->
            <slotgroup>
                <slot>
                    <name>Categoria</name>
                    <description>{type_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_games.png</param>
                    </deepasset>
{details_onclick_xml}
                </slot>
            </slotgroup>

            <!-- Slot 5 (178,134) 174x130: Active Downloads Queue -->
            <slotgroup>
                <slot>
                    <name>Downloads Ativos</name>
                    <description>Downloads Ativos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_clock.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/active-downloads.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 6 (0,268) 174x130: Back -->
            <slotgroup>
                <slot>
                    <name>Voltar</name>
                    <description>Voltar</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_cancel.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavBack</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 7 (178,268) 174x130: Purchase History -->
            <slotgroup>
                <slot>
                    <name>Histórico</name>
                    <description>Histórico</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_overlay_bookmark.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/purchase-history.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 8 (356,268) 174x130: Price ($0 / Grátis) -->
            <slotgroup>
                <slot>
                    <name>Preço</name>
                    <description>Grátis (0 MSP)</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gond.png</param>
                    </deepasset>
{primary_onclick_xml}
                </slot>
            </slotgroup>

            <!-- Slot 9 (534,268) 174x130: Publisher and Package Size -->
            <slotgroup>
                <slot>
                    <name>Publicador</name>
                    <description>{pub_short} | {size_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_installedgame.png</param>
                    </deepasset>
{details_onclick_xml}
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- 2. DETAILS (REF-4: Complete Metadata, Publisher, Type, Size, Compatibility) -->
    <channel>
        <id>DETAILS_{nonce}</id>
        <channeldef layouttemplate="epix://Template8HD.xur">
            <description>detalhes</description>
            <slotgroup>
                <slot>
                    <name>Titulo</name>
                    <description>{title_short}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_games.png</param>
                    </deepasset>
{details_onclick_xml}
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Descricao</name>
                    <description>{desc_snippet}</description>
{hero_visual}
{details_onclick_xml}
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Publicador</name>
                    <description>{pub_short} (v{ver})</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_Studios.png</param>
                    </deepasset>
{details_onclick_xml}
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Identificador</name>
                    <description>{tid_label} | {type_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_controller.png</param>
                    </deepasset>
{details_onclick_xml}
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Tamanho</name>
                    <description>{size_label} | {compat}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_HD.png</param>
                    </deepasset>
{details_onclick_xml}
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Voltar</name>
                    <description>Voltar</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_cancel.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavBack</cmd>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Preço</name>
                    <description>Grátis (0 MSP)</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_marketplace.png</param>
                    </deepasset>
{primary_onclick_xml}
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Downloads Ativos</name>
                    <description>Downloads Ativos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_clock.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/active-downloads.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- 3. EXTRAS (REF-4: Real Related Add-ons / DLC / Title Updates for this Title) -->
    <channel>
        <id>EXTRAS_{nonce}</id>
        <channeldef layouttemplate="epix://Template8HD.xur">
            <description>extras</description>
{extras_slots_xml}
        </channeldef>
    </channel>

    <!-- 4. GALLERY (REF-4: Real Product Cover / STFS Artwork — Zero Fabricated Screenshots) -->
    <channel>
        <id>GALLERY_{nonce}</id>
        <channeldef layouttemplate="epix://Template18HD.xur">
            <description>galeria</description>
            <slotgroup>
                <slot>
                    <name>Adquirir</name>
                    <description>{action_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>{primary_icon}</param>
                    </deepasset>
{primary_onclick_xml}
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Detalhes</name>
                    <description>Ficha Técnica</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_pic.png</param>
                    </deepasset>
{details_onclick_xml}
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Arte Oficial</name>
                    <description>{title_short}</description>
{hero_visual}
{primary_onclick_xml}
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Downloads</name>
                    <description>Downloads Ativos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_clock.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/active-downloads.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Complementos</name>
                    <description>Complementos e DLC</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gameaddon.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/cat-dlc.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Voltar</name>
                    <description>Voltar</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_cancel.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavBack</cmd>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Histórico</name>
                    <description>Histórico</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_overlay_bookmark.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/purchase-history.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Tipo</name>
                    <description>{type_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_games.png</param>
                    </deepasset>
{details_onclick_xml}
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Tamanho</name>
                    <description>{size_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_HD.png</param>
                    </deepasset>
{details_onclick_xml}
                </slot>
            </slotgroup>
        </channeldef>
    </channel>
</manifest>
"##,
        slug = xml_escape(&item.slug),
        title = xml_escape(&item.title),
        title_short = xml_escape(&fit_metro_caption(&item.title, 30)),
        action_label = xml_escape(action_label),
        secondary_label = if item.is_local_library_game {
            "Complementos"
        } else {
            "Ver Ficha"
        },
        tid_label = xml_escape(&tid_label),
        size_label = xml_escape(&size_label),
        pub_short = xml_escape(&fit_metro_caption(&pub_label, 18)),
        type_label = xml_escape(type_label),
        desc_snippet = xml_escape(&desc_snippet),
        compat = xml_escape(if item.compatibility_status.trim().is_empty() {
            "Verificado"
        } else {
            item.compatibility_status.trim()
        }),
        ver = xml_escape(&item.version),
    )
}

/// Builds the authentic Retail 17559 Online Safety & Xbox Live Local Network sub-manifest
/// (`epix/lan.xml`) using verified `common://` `EsLiveTile` icons and console-native copy.
/// Uses Retail 17559 `epix://Template6HD.xur` (uniform `197x197` 4-column Settings grid:
/// Slots 1..4 = `(0,0)`, `(201,0)`, `(402,0)`, `(603,0)`) so Slot 1 focus-zoom never overlaps
/// adjacent tile captions.
pub fn build_lan_submanifest_xml(snap: &UniversalLiveDashboardSnapshot) -> String {
    let lan_label = if snap.lan_peers_paired == 1 {
        "Rede Local (1 console)".to_string()
    } else if snap.lan_peers_paired > 1 {
        format!("Rede Local ({} consoles)", snap.lan_peers_paired)
    } else {
        "Rede Local Xbox Live".to_string()
    };
    let status_label = if snap.friends_online == 1 {
        "Status da Rede (1 amigo)".to_string()
    } else if snap.friends_online > 1 {
        format!("Status da Rede ({} amigos)", snap.friends_online)
    } else {
        "Status da Rede".to_string()
    };
    format!(
        r##"<manifest>
    <id>xbox_online_safety</id>
    <description>Privacidade e Segurança Online</description>
    <defaultchannelid>LAN</defaultchannelid>
    <channel>
        <id>LAN</id>
        <channeldef layouttemplate="epix://Template6HD.xur">
            <description>Privacidade e Segurança Online</description>
            <slotgroup>
                <slot>
                    <name>Privacidade e Segurança Online</name>
                    <description>Privacidade e Segurança Online</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_privacy.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Rede Local Xbox Live</name>
                    <description>{lan_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_network.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Status da Rede</name>
                    <description>{status_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_globe.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Voltar</name>
                    <description>Voltar</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_cancel.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavBack</cmd>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>
</manifest>
"##,
        lan_label = xml_escape(&lan_label),
        status_label = xml_escape(&status_label),
    )
}

#[derive(Clone, Copy)]
enum MetroEmblem {
    XboxOrb,
    StoreBag,
    LanNodes,
    SocialPeople,
    TrophyOrb,
    KinectBar,
    SearchLens,
    MusicBars,
    VideoPlay,
    ShieldCheck,
}

/// Renders a crisp, 100% original Xbox 360 Metro-style RGB PNG tile (< 28 KB)
/// with clean geometric studio lighting and iconic vector emblems — zero pixelated
/// bitmap text, leaving the bottom caption band cleanly reserved for `dash.xex`'s
/// own native Segoe UI tile captions.
pub fn render_dynamic_tile_png(tile_name: &str, snap: &UniversalLiveDashboardSnapshot) -> Vec<u8> {
    let clean = tile_name
        .trim_matches('/')
        .trim_end_matches(".png")
        .trim_end_matches(".jpg")
        .trim_end_matches(".jpeg");

    // Match native Template1HD hero (466x264) vs standard featured tiles (360x220)
    // while staying compact (< 28 KB) for Xbox 360 EPIX DDQ buffer acceptance.
    let (w, h, top_rgb, bot_rgb, accent_rgb, emblem) = match clean {
        "home-hero" => (
            466u32,
            264u32,
            if snap.is_gold {
                [24u8, 134, 24] // Authentic Xbox Live Metro Green
            } else {
                [18u8, 114, 24]
            },
            [11u8, 68, 14],
            [132u8, 214, 72],
            MetroEmblem::XboxOrb,
        ),
        "home-promo" => (
            360u32,
            220u32,
            [20u8, 128, 22],
            [10u8, 66, 14],
            [118u8, 206, 66],
            MetroEmblem::XboxOrb,
        ),
        "kinect-central" => (
            348u32,
            260u32,
            [74u8, 42, 118], // Classic Kinect Central Metro Violet-Green studio tone
            [36u8, 20, 64],
            [144u8, 216, 78],
            MetroEmblem::KinectBar,
        ),
        "social-live" => (
            360u32,
            210u32,
            [24u8, 132, 34],
            [12u8, 72, 22],
            [134u8, 222, 86],
            MetroEmblem::SocialPeople,
        ),
        "marketplace-live" => (
            360u32,
            220u32,
            [32u8, 138, 28],
            [14u8, 74, 16],
            [156u8, 226, 84],
            MetroEmblem::StoreBag,
        ),
        "lan-live" => (
            360u32,
            220u32,
            [20u8, 108, 72], // Deep Emerald-Teal LAN Metro block
            [10u8, 56, 40],
            [104u8, 218, 152],
            MetroEmblem::LanNodes,
        ),
        "profile-live" => (
            360u32,
            220u32,
            [28u8, 124, 38],
            [14u8, 64, 22],
            [228u8, 202, 78], // Gamerscore gold accent
            MetroEmblem::TrophyOrb,
        ),
        "bing-search" => (
            360u32,
            220u32,
            [26u8, 126, 42],
            [14u8, 70, 24],
            [140u8, 224, 96],
            MetroEmblem::SearchLens,
        ),
        "music-live" => (
            360u32,
            220u32,
            [26u8, 128, 36],
            [12u8, 66, 20],
            [152u8, 226, 88],
            MetroEmblem::MusicBars,
        ),
        "video-live" => (
            360u32,
            220u32,
            [24u8, 118, 46],
            [12u8, 60, 26],
            [138u8, 218, 92],
            MetroEmblem::VideoPlay,
        ),
        _ => (
            360u32,
            220u32,
            [26u8, 96, 42], // Isolation / fallback Metro green-slate
            [14u8, 50, 24],
            [118u8, 212, 84],
            MetroEmblem::ShieldCheck,
        ),
    };

    render_metro_studio_tile_png(w, h, top_rgb, bot_rgb, accent_rgb, emblem)
}

fn blend_pixel(rgb: &mut [u8], w: usize, h: usize, x: i32, y: i32, color: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 || alpha <= 0.0 {
        return;
    }
    let a = alpha.clamp(0.0, 1.0);
    let idx = (y as usize * w + x as usize) * 3;
    rgb[idx] = (rgb[idx] as f32 * (1.0 - a) + color[0] as f32 * a) as u8;
    rgb[idx + 1] = (rgb[idx + 1] as f32 * (1.0 - a) + color[1] as f32 * a) as u8;
    rgb[idx + 2] = (rgb[idx + 2] as f32 * (1.0 - a) + color[2] as f32 * a) as u8;
}

#[allow(clippy::too_many_arguments)]
fn draw_filled_circle(
    rgb: &mut [u8],
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    r: f32,
    color: [u8; 3],
    alpha: f32,
) {
    let x0 = (cx - r - 1.0).floor() as i32;
    let x1 = (cx + r + 1.0).ceil() as i32;
    let y0 = (cy - r - 1.0).floor() as i32;
    let y1 = (cy + r + 1.0).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= r - 0.5 {
                blend_pixel(rgb, w, h, x, y, color, alpha);
            } else if dist < r + 0.5 {
                let cov = (r + 0.5 - dist).clamp(0.0, 1.0);
                blend_pixel(rgb, w, h, x, y, color, alpha * cov);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_ring(
    rgb: &mut [u8],
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    r_outer: f32,
    r_inner: f32,
    color: [u8; 3],
    alpha: f32,
) {
    let x0 = (cx - r_outer - 1.0).floor() as i32;
    let x1 = (cx + r_outer + 1.0).ceil() as i32;
    let y0 = (cy - r_outer - 1.0).floor() as i32;
    let y1 = (cy + r_outer + 1.0).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist >= r_inner && dist <= r_outer {
                blend_pixel(rgb, w, h, x, y, color, alpha);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rect_alpha(
    rgb: &mut [u8],
    w: usize,
    h: usize,
    x0: i32,
    y0: i32,
    rw: i32,
    rh: i32,
    color: [u8; 3],
    alpha: f32,
) {
    for y in y0.max(0)..(y0 + rh).min(h as i32) {
        for x in x0.max(0)..(x0 + rw).min(w as i32) {
            blend_pixel(rgb, w, h, x, y, color, alpha);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_thick_line(
    rgb: &mut [u8],
    w: usize,
    h: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    color: [u8; 3],
    alpha: f32,
) {
    let steps = ((x1 - x0).hypot(y1 - y0).ceil() as usize).max(1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        draw_filled_circle(
            rgb,
            w,
            h,
            x0 + (x1 - x0) * t,
            y0 + (y1 - y0) * t,
            radius,
            color,
            alpha,
        );
    }
}

fn render_metro_studio_tile_png(
    width: u32,
    height: u32,
    top_rgb: [u8; 3],
    bot_rgb: [u8; 3],
    accent_rgb: [u8; 3],
    emblem: MetroEmblem,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut rgb = vec![0u8; w * h * 3];

    // Clean authentic Xbox 360 Metro green surface (zero diagonal stripes or neon bars)
    // with reserved bottom caption band for dash.xex's native Segoe UI caption.
    let caption_y = h.saturating_sub(56);
    for y in 0..h {
        let qy = (y / 8) * 8;
        let t = (qy as f32 / h as f32).clamp(0.0, 1.0);
        let mut br = (top_rgb[0] as f32 * (1.0 - t) + bot_rgb[0] as f32 * t) as u8;
        let mut bg = (top_rgb[1] as f32 * (1.0 - t) + bot_rgb[1] as f32 * t) as u8;
        let mut bb = (top_rgb[2] as f32 * (1.0 - t) + bot_rgb[2] as f32 * t) as u8;

        if y >= caption_y {
            br = (br as u16 * 5 / 9) as u8;
            bg = (bg as u16 * 5 / 9) as u8;
            bb = (bb as u16 * 5 / 9) as u8;
        }

        for x in 0..w {
            let idx = (y * w + x) * 3;
            rgb[idx] = br;
            rgb[idx + 1] = bg;
            rgb[idx + 2] = bb;
        }
    }

    // Center of emblem lies above the native Segoe UI bottom caption strip
    let cx = w as f32 * 0.50;
    let cy = (caption_y as f32) * 0.50;
    let unit = (caption_y as f32).min(w as f32) * 0.24;
    let white = [248u8, 252, 248];
    let soft = [220u8, 244, 220];

    match emblem {
        MetroEmblem::XboxOrb => {
            // Clean Xbox-inspired geometric sphere + crisp crossing X arcs
            draw_filled_circle(&mut rgb, w, h, cx, cy, unit * 1.48, accent_rgb, 0.22);
            draw_ring(
                &mut rgb,
                w,
                h,
                cx,
                cy,
                unit * 1.12,
                unit * 0.92,
                white,
                0.95,
            );
            draw_thick_line(
                &mut rgb,
                w,
                h,
                cx - unit * 0.62,
                cy - unit * 0.62,
                cx + unit * 0.62,
                cy + unit * 0.62,
                unit * 0.14,
                white,
                0.96,
            );
            draw_thick_line(
                &mut rgb,
                w,
                h,
                cx + unit * 0.62,
                cy - unit * 0.62,
                cx - unit * 0.62,
                cy + unit * 0.62,
                unit * 0.14,
                white,
                0.96,
            );
        }
        MetroEmblem::StoreBag => {
            let bw = (unit * 1.65) as i32;
            let bh = (unit * 1.45) as i32;
            let bx = cx as i32 - bw / 2;
            let by = cy as i32 - bh / 2 + (unit * 0.22) as i32;
            draw_rect_alpha(&mut rgb, w, h, bx, by, bw, bh, white, 0.94);
            draw_ring(
                &mut rgb,
                w,
                h,
                cx,
                by as f32,
                unit * 0.52,
                unit * 0.36,
                white,
                0.94,
            );
            draw_rect_alpha(
                &mut rgb,
                w,
                h,
                bx + bw / 4,
                by + bh / 3,
                bw / 2,
                bh / 5,
                top_rgb,
                0.85,
            );
        }
        MetroEmblem::LanNodes => {
            let r = unit * 0.28;
            let dx = unit * 0.95;
            let dy = unit * 0.55;
            draw_thick_line(
                &mut rgb,
                w,
                h,
                cx - dx,
                cy + dy,
                cx,
                cy - dy,
                3.0,
                soft,
                0.9,
            );
            draw_thick_line(
                &mut rgb,
                w,
                h,
                cx + dx,
                cy + dy,
                cx,
                cy - dy,
                3.0,
                soft,
                0.9,
            );
            draw_thick_line(
                &mut rgb,
                w,
                h,
                cx - dx,
                cy + dy,
                cx + dx,
                cy + dy,
                3.0,
                soft,
                0.9,
            );
            draw_filled_circle(&mut rgb, w, h, cx, cy - dy, r * 1.15, white, 0.98);
            draw_filled_circle(&mut rgb, w, h, cx - dx, cy + dy, r, white, 0.95);
            draw_filled_circle(&mut rgb, w, h, cx + dx, cy + dy, r, white, 0.95);
        }
        MetroEmblem::SocialPeople => {
            // Center avatar silhouette + 2 side friend silhouettes
            draw_filled_circle(
                &mut rgb,
                w,
                h,
                cx,
                cy - unit * 0.45,
                unit * 0.36,
                white,
                0.96,
            );
            draw_rect_alpha(
                &mut rgb,
                w,
                h,
                (cx - unit * 0.52) as i32,
                (cy + unit * 0.02) as i32,
                (unit * 1.04) as i32,
                (unit * 0.82) as i32,
                white,
                0.96,
            );
            for sign in [-1.0f32, 1.0f32] {
                let fx = cx + sign * unit * 1.18;
                draw_filled_circle(
                    &mut rgb,
                    w,
                    h,
                    fx,
                    cy - unit * 0.30,
                    unit * 0.27,
                    soft,
                    0.82,
                );
                draw_rect_alpha(
                    &mut rgb,
                    w,
                    h,
                    (fx - unit * 0.38) as i32,
                    (cy + unit * 0.08) as i32,
                    (unit * 0.76) as i32,
                    (unit * 0.68) as i32,
                    soft,
                    0.82,
                );
            }
        }
        MetroEmblem::TrophyOrb => {
            draw_filled_circle(&mut rgb, w, h, cx, cy, unit * 1.15, accent_rgb, 0.28);
            draw_ring(
                &mut rgb,
                w,
                h,
                cx,
                cy,
                unit * 0.95,
                unit * 0.74,
                white,
                0.96,
            );
            // Clean G-bar inside the Gamerscore orb
            draw_rect_alpha(
                &mut rgb,
                w,
                h,
                cx as i32,
                (cy - unit * 0.12) as i32,
                (unit * 0.85) as i32,
                (unit * 0.24) as i32,
                white,
                0.96,
            );
        }
        MetroEmblem::KinectBar => {
            // Sleek horizontal sensor bar + 3 sensor lenses + pedestal
            let bw = (unit * 2.5) as i32;
            let bh = (unit * 0.52) as i32;
            draw_rect_alpha(
                &mut rgb,
                w,
                h,
                cx as i32 - bw / 2,
                cy as i32 - bh / 2 - 4,
                bw,
                bh,
                white,
                0.96,
            );
            draw_filled_circle(
                &mut rgb,
                w,
                h,
                cx - unit * 0.65,
                cy - 4.0,
                unit * 0.15,
                top_rgb,
                0.95,
            );
            draw_filled_circle(&mut rgb, w, h, cx, cy - 4.0, unit * 0.18, accent_rgb, 0.98);
            draw_filled_circle(
                &mut rgb,
                w,
                h,
                cx + unit * 0.65,
                cy - 4.0,
                unit * 0.15,
                top_rgb,
                0.95,
            );
            draw_rect_alpha(
                &mut rgb,
                w,
                h,
                cx as i32 - (unit * 0.45) as i32,
                cy as i32 + bh / 2,
                (unit * 0.90) as i32,
                (unit * 0.22) as i32,
                soft,
                0.85,
            );
        }
        MetroEmblem::SearchLens => {
            draw_ring(
                &mut rgb,
                w,
                h,
                cx - unit * 0.25,
                cy - unit * 0.22,
                unit * 0.86,
                unit * 0.64,
                white,
                0.96,
            );
            draw_thick_line(
                &mut rgb,
                w,
                h,
                cx + unit * 0.32,
                cy + unit * 0.32,
                cx + unit * 1.05,
                cy + unit * 1.02,
                unit * 0.14,
                white,
                0.96,
            );
        }
        MetroEmblem::MusicBars => {
            let heights = [0.65f32, 1.25, 1.65, 0.95, 1.40];
            let bar_w = (unit * 0.34) as i32;
            let gap = (unit * 0.18) as i32;
            let total_w = 5 * bar_w + 4 * gap;
            let x_start = cx as i32 - total_w / 2;
            let base_y = (cy + unit * 0.85) as i32;
            for (i, &hf) in heights.iter().enumerate() {
                let bh = (unit * hf) as i32;
                draw_rect_alpha(
                    &mut rgb,
                    w,
                    h,
                    x_start + i as i32 * (bar_w + gap),
                    base_y - bh,
                    bar_w,
                    bh,
                    if i == 2 { accent_rgb } else { white },
                    0.95,
                );
            }
        }
        MetroEmblem::VideoPlay => {
            draw_ring(
                &mut rgb,
                w,
                h,
                cx,
                cy,
                unit * 1.08,
                unit * 0.90,
                white,
                0.95,
            );
            // Crisp play triangle built from horizontal scanlines
            let tri_h = (unit * 1.04) as i32;
            let tri_x0 = (cx - unit * 0.32) as i32;
            for dy in -tri_h / 2..=tri_h / 2 {
                let frac = 1.0 - (dy.abs() as f32 / (tri_h as f32 * 0.5)).clamp(0.0, 1.0);
                let rw = ((unit * 0.92) * frac) as i32;
                draw_rect_alpha(
                    &mut rgb,
                    w,
                    h,
                    tri_x0,
                    cy as i32 + dy,
                    rw.max(1),
                    1,
                    white,
                    0.96,
                );
            }
        }
        MetroEmblem::ShieldCheck => {
            let sw = (unit * 1.50) as i32;
            let sh = (unit * 1.60) as i32;
            draw_rect_alpha(
                &mut rgb,
                w,
                h,
                cx as i32 - sw / 2,
                cy as i32 - sh / 2,
                sw,
                sh * 2 / 3,
                white,
                0.92,
            );
            draw_thick_line(
                &mut rgb,
                w,
                h,
                cx - unit * 0.38,
                cy - unit * 0.02,
                cx - unit * 0.08,
                cy + unit * 0.28,
                unit * 0.11,
                top_rgb,
                0.96,
            );
            draw_thick_line(
                &mut rgb,
                w,
                h,
                cx - unit * 0.08,
                cy + unit * 0.28,
                cx + unit * 0.44,
                cy - unit * 0.30,
                unit * 0.11,
                top_rgb,
                0.96,
            );
        }
    }

    encode_rgb_png(width, height, &rgb)
}

/// Pure-Rust spec-compliant RGB PNG encoder using RFC 1951 fixed-Huffman LZ77
/// compression (dist=1 / dist=3 pixel-run back-references) + Adler-32 + CRC-32.
/// Compresses HD Metro tiles from ~350 KB down to ~8-22 KB so Xbox 360's
/// EPIX shallow-image DDQ buffer always accepts them without external crates.
pub fn encode_rgb_png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    assert_eq!(rgb.len(), w * h * 3);

    // Filter 0 (None) scanlines
    let row_bytes = w * 3;
    let mut raw = Vec::with_capacity((row_bytes + 1) * h);
    for y in 0..h {
        raw.push(0u8);
        raw.extend_from_slice(&rgb[y * row_bytes..(y + 1) * row_bytes]);
    }

    let zdata = zlib_compress_fixed_huffman(&raw);

    let mut out = Vec::with_capacity(zdata.len() + 64);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(2); // color type: Truecolor RGB
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    push_png_chunk(&mut out, b"IHDR", &ihdr);
    push_png_chunk(&mut out, b"IDAT", &zdata);
    push_png_chunk(&mut out, b"IEND", &[]);
    out
}

struct BitWriter {
    bytes: Vec<u8>,
    cur: u8,
    bits: u8,
}

impl BitWriter {
    fn new(cap: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(cap),
            cur: 0,
            bits: 0,
        }
    }

    fn write_lsb(&mut self, val: u32, count: u8) {
        for i in 0..count {
            if ((val >> i) & 1) != 0 {
                self.cur |= 1 << self.bits;
            }
            self.bits += 1;
            if self.bits == 8 {
                self.bytes.push(self.cur);
                self.cur = 0;
                self.bits = 0;
            }
        }
    }

    fn write_msb(&mut self, val: u32, count: u8) {
        for i in (0..count).rev() {
            if ((val >> i) & 1) != 0 {
                self.cur |= 1 << self.bits;
            }
            self.bits += 1;
            if self.bits == 8 {
                self.bytes.push(self.cur);
                self.cur = 0;
                self.bits = 0;
            }
        }
    }

    fn write_fixed_sym(&mut self, sym: u16) {
        match sym {
            0..=143 => self.write_msb(0x30 + u32::from(sym), 8),
            144..=255 => self.write_msb(0x190 + u32::from(sym - 144), 9),
            256..=279 => self.write_msb(u32::from(sym - 256), 7),
            280..=287 => self.write_msb(0xC0 + u32::from(sym - 280), 8),
            _ => unreachable!(),
        }
    }

    fn write_length_and_small_dist(&mut self, length: usize, dist_code: u32) {
        // RFC 1951 Section 3.2.5 length codes (length in 3..=258)
        const LEN_TABLE: [(usize, u8); 29] = [
            (3, 0),
            (4, 0),
            (5, 0),
            (6, 0),
            (7, 0),
            (8, 0),
            (9, 0),
            (10, 0),
            (11, 1),
            (13, 1),
            (15, 1),
            (17, 1),
            (19, 2),
            (23, 2),
            (27, 2),
            (31, 2),
            (35, 3),
            (43, 3),
            (51, 3),
            (59, 3),
            (67, 4),
            (83, 4),
            (99, 4),
            (115, 4),
            (131, 5),
            (163, 5),
            (195, 5),
            (227, 5),
            (258, 0),
        ];
        let mut idx = 28usize;
        for i in 0..28 {
            if length >= LEN_TABLE[i].0 && length < LEN_TABLE[i + 1].0 {
                idx = i;
                break;
            }
        }
        let (base_len, extra_bits) = LEN_TABLE[idx];
        self.write_fixed_sym(257 + idx as u16);
        if extra_bits > 0 {
            self.write_lsb((length - base_len) as u32, extra_bits);
        }
        // Distance codes 0..=3 (distances 1..=4) have 5 MSB bits and 0 extra bits
        self.write_msb(dist_code, 5);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.bytes.push(self.cur);
        }
        self.bytes
    }
}

fn zlib_compress_fixed_huffman(raw: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::new(raw.len() / 8 + 64);
    // RFC 1950 zlib header (deflate, 32K window, FCHECK valid: 0x7801 % 31 == 0)
    bw.bytes.push(0x78);
    bw.bytes.push(0x01);
    // Single final block (BFINAL=1), Fixed Huffman (BTYPE=01)
    bw.write_lsb(1, 1);
    bw.write_lsb(1, 2);

    let n = raw.len();
    let mut i = 0usize;
    while i < n {
        let mut best_len = 0usize;
        let mut best_dist_code = 0u32;

        // Check dist=1 (code 0) and dist=3 (code 2, RGB pixel runs)
        for &(dist, dcode) in &[(1usize, 0u32), (3usize, 2u32)] {
            if i >= dist {
                let max_l = (n - i).min(258);
                let mut l = 0usize;
                while l < max_l && raw[i + l] == raw[i + l - dist] {
                    l += 1;
                }
                if l >= 3 && l > best_len {
                    best_len = l;
                    best_dist_code = dcode;
                }
            }
        }

        if best_len >= 3 {
            bw.write_length_and_small_dist(best_len, best_dist_code);
            i += best_len;
        } else {
            bw.write_fixed_sym(u16::from(raw[i]));
            i += 1;
        }
    }

    // End-of-block symbol (256)
    bw.write_fixed_sym(256);
    let mut out = bw.finish();
    let adler = adler32(raw);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn push_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut crc_buf = Vec::with_capacity(4 + data.len());
    crc_buf.extend_from_slice(tag);
    crc_buf.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_buf).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snap() -> UniversalLiveDashboardSnapshot {
        UniversalLiveDashboardSnapshot {
            hub_port: 36090,
            gamertag: "AlphaLive360".to_string(),
            xuid: "E030000077AD8650".to_string(),
            online_xuid: "000900006FF398ED".to_string(),
            gamerscore: 1250,
            is_gold: true,
            auth_verified: true,
            presence_state: "in_dashboard".to_string(),
            friends_online: 2,
            friends_total: 4,
            pending_requests: 1,
            unread_messages: 3,
            open_sessions: 1,
            lan_peers_paired: 2,
            lan_peers_online: 1,
            lan_pairing_code: "482910".to_string(),
            lan_system_link_port: 3074,
            marketplace_items_count: 8,
            achievements_unlocked: 15,
            recent_titles_count: 3,
            external_blocked_count: 5,
            redirected_count: 12,
            avatar_manifest_synced: true,
            party_member_count: 2,
            active_beacons_count: 1,
            featured_catalog_titles: vec!["Tema Metro 17559".to_string()],
            online_friend_names: vec!["BetaFriend".to_string()],
            featured_games: Vec::new(),
        }
    }

    #[test]
    fn dashhome_manifest_renders_real_cover_cache_games_on_home_and_games_slots() {
        let mut snap = sample_snap();
        snap.featured_games = vec![
            FeaturedXbox360Game {
                title: "Minecraft: Xbox 360 Edition".to_string(),
                title_id_hex: Some("584111F7".to_string()),
                cover_ext: "png".to_string(),
                cover_path: PathBuf::from("minecraft.png"),
                cover_url_path: String::new(),
                detail_epix_path: "epix/marketplace/game/0.xml".to_string(),
                marketplace_item_id: None,
                publisher: "Mojang".to_string(),
                subtitle: "Xbox 360 Edition".to_string(),
                description: "Sandbox Xbox 360".to_string(),
                content_type: "game".to_string(),
                file_size_bytes: 0,
            },
            FeaturedXbox360Game {
                title: "Halo 3".to_string(),
                title_id_hex: Some("4D5307E6".to_string()),
                cover_ext: "jpg".to_string(),
                cover_path: PathBuf::from("halo3.jpg"),
                cover_url_path: String::new(),
                detail_epix_path: "epix/marketplace/item/halo3-item.xml".to_string(),
                marketplace_item_id: Some("halo3-item".to_string()),
                publisher: "Bungie".to_string(),
                subtitle: "Full Game".to_string(),
                description: "FPS Xbox 360".to_string(),
                content_type: "game".to_string(),
                file_size_bytes: 1024 * 1024,
            },
        ];
        let xml = build_dashhome_manifest_xml(&snap);
        assert!(xml.contains("http://127.0.0.1:36090/api/v1/universal-live/covers/home-0.png"));
        assert!(xml.contains("http://127.0.0.1:36090/api/v1/universal-live/covers/home-1.jpg"));
        assert!(xml.contains("http://127.0.0.1:36090/api/v1/universal-live/covers/games-0.png"));
        assert!(xml.contains("http://127.0.0.1:36090/api/v1/universal-live/covers/games-1.jpg"));
        // Each highlight links to its exact own Marketplace product detail page
        assert!(xml.contains("http://127.0.0.1:36090/api/v1/universal-live/epix/marketplace/game/0.xml"));
        assert!(xml.contains("http://127.0.0.1:36090/api/v1/universal-live/epix/marketplace/item/halo3-item.xml"));
        assert!(xml.contains("<description>Minecraft: Xbox 360 Edition</description>"));
        assert!(xml.contains("<description>Halo 3</description>"));
        assert!(!xml.contains("Universal Live"));
    }

    #[test]
    fn marketplace_item_detail_manifest_renders_four_authentic_ref4_channels() {
        let snap = sample_snap();
        let item = EpixMarketplaceItem {
            id: "item-theme-1".to_string(),
            slug: "theme-metro-17559".to_string(),
            title: "Tema Metro 17559".to_string(),
            subtitle: "Tema local STFS".to_string(),
            description: "Tema autêntico de personalização Xbox 360".to_string(),
            publisher: "Comunidade".to_string(),
            category: "themes".to_string(),
            content_type: "theme".to_string(),
            title_id_hex: Some("584111F7".to_string()),
            media_id_hex: None,
            version: "1.0".to_string(),
            file_size_bytes: 2 * 1024 * 1024,
            compatibility_status: "verified".to_string(),
            owned: false,
            installed: false,
            has_real_thumb: true,
            cover_url_override: None,
            is_local_library_game: false,
        };
        let extra = EpixMarketplaceItem {
            id: "item-dlc-1".to_string(),
            slug: "dlc-pack-1".to_string(),
            title: "Pacote Extra".to_string(),
            subtitle: "DLC".to_string(),
            description: "Extra".to_string(),
            publisher: "Comunidade".to_string(),
            category: "dlc".to_string(),
            content_type: "dlc".to_string(),
            title_id_hex: Some("584111F7".to_string()),
            media_id_hex: None,
            version: "1.0".to_string(),
            file_size_bytes: 512 * 1024,
            compatibility_status: "verified".to_string(),
            owned: false,
            installed: false,
            has_real_thumb: false,
            cover_url_override: None,
            is_local_library_game: false,
        };
        let xml = build_marketplace_item_detail_manifest_xml(&item, &[extra], &snap);
        assert!(xml.contains("<description>visão geral</description>"));
        assert!(xml.contains("<description>detalhes</description>"));
        assert!(xml.contains("<description>extras</description>"));
        assert!(xml.contains("<description>galeria</description>"));
        assert!(xml.contains("epix://Template18HD.xur"));
        assert!(xml.contains("Grátis (0 MSP)"));
        assert!(!xml.contains("Avaliação 5/5"));
        assert!(!xml.contains("5/5"));
        assert!(xml.contains("<description>Tema Xbox 360</description>"));
        assert!(xml.contains("Histórico"));
        assert!(xml.contains("epix/marketplace/item/item-dlc-1.xml"));
        assert!(!xml.contains("Universal Live"));
        assert!(!xml.contains("Gratis"));
        assert!(!xml.contains("xboxlive.com"));
        assert!(!xml.contains("microsoft.com"));
        let mkt_xml = build_marketplace_submanifest_xml(&snap);
        assert!(mkt_xml.contains("<description>Loja Xbox</description>"));
        assert!(!mkt_xml.contains("Universal Live"));
        assert!(!mkt_xml.contains("(Gratis)"));
        assert!(mkt_xml.contains("Atualizações (TU)"));
        assert!(mkt_xml.contains("Temas e Personalização"));
        assert!(mkt_xml.contains("Histórico de Aquisições"));
        let lan_xml = build_lan_submanifest_xml(&snap);
        assert!(!lan_xml.contains("Universal Live"));
    }

    fn extract_tag_contents<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        let mut out = Vec::new();
        let mut rest = xml;
        while let Some(start) = rest.find(&open) {
            let after = &rest[start + open.len()..];
            if let Some(end) = after.find(&close) {
                out.push(&after[..end]);
                rest = &after[end + close.len()..];
            } else {
                break;
            }
        }
        out
    }

    fn extract_common_icon_filenames(xml: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let mut rest = xml;
        while let Some(pos) = rest.find("common://") {
            let after = &rest[pos + "common://".len()..];
            let end = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-'))
                .unwrap_or(after.len());
            if end > 0 {
                out.push(&after[..end]);
            }
            rest = &after[end..];
        }
        out
    }

    #[test]
    fn lan_submanifest_uses_authentic_retail_eslivetile_without_diagnostic_ui() {
        let snap = sample_snap();
        let xml = build_lan_submanifest_xml(&snap);
        // Preserve integration contract (<id>LAN</id>) and uniform Retail Template6HD.xur 197x197 grid
        assert!(xml.contains("<id>LAN</id>"));
        assert!(xml.contains("epix://Template6HD.xur"));
        assert!(!xml.contains("Template20HD.xur"));
        assert!(xml.contains("<cmd>EcConnectToLive</cmd>"));
        assert!(xml.contains("<cmd>EcNavBack</cmd>"));

        // Zero procedural diagnostic <shallowimg> tiles or non-authentic blocker/debug copy
        assert!(!xml.contains("<shallowimg>"));
        assert!(!xml.contains("lan-live.png"));
        assert!(!xml.contains("isolation-live.png"));
        assert!(!xml.contains("social-live.png"));
        assert!(!xml.contains("Isolamento Microsoft"));
        assert!(!xml.contains("bloq."));
        assert!(!xml.contains("PIN "));
        assert!(!xml.contains("Isolation Audit"));

        // Verified Retail 17559 common:// EsLiveTile icons
        assert!(xml.contains("<param>common://ico_64x_privacy.png</param>"));
        assert!(xml.contains("<param>common://ico_64x_network.png</param>"));
        assert!(xml.contains("<param>common://ico_64x_globe.png</param>"));
        assert!(xml.contains("<param>common://ico_64x_cancel.png</param>"));

        // Authentic PT-BR Retail copy with zero Universal Live / UCH branding in visible tags
        assert!(xml.contains("<description>Privacidade e Segurança Online</description>"));
        assert!(xml.contains("Rede Local (2 consoles)"));
        assert!(xml.contains("Status da Rede (2 amigos)"));
        for visible in extract_tag_contents(&xml, "name")
            .into_iter()
            .chain(extract_tag_contents(&xml, "description"))
        {
            let lower = visible.to_ascii_lowercase();
            assert!(!lower.contains("universal live"), "leaked branding: {visible}");
            assert!(!lower.contains("uch"), "leaked UCH branding: {visible}");
            assert!(!lower.contains("isolamento microsoft"), "leaked diagnostic: {visible}");
        }

        // Verify singular (1) and zero-peer / zero-friend fallback copy stays crisp and authentic
        let mut single_snap = sample_snap();
        single_snap.lan_peers_paired = 1;
        single_snap.friends_online = 1;
        let single_xml = build_lan_submanifest_xml(&single_snap);
        assert!(single_xml.contains("<description>Rede Local (1 console)</description>"));
        assert!(single_xml.contains("<description>Status da Rede (1 amigo)</description>"));

        let mut empty_snap = sample_snap();
        empty_snap.lan_peers_paired = 0;
        empty_snap.friends_online = 0;
        let empty_xml = build_lan_submanifest_xml(&empty_snap);
        assert!(empty_xml.contains("<description>Rede Local Xbox Live</description>"));
        assert!(empty_xml.contains("<description>Status da Rede</description>"));
    }

    #[test]
    fn item_detail_overview_uses_real_metadata_without_hardcoded_rating_or_mixed_gameaddon_case() {
        let snap = sample_snap();
        let demo_item = EpixMarketplaceItem {
            id: "item-demo-1".to_string(),
            slug: "demo-test".to_string(),
            title: "Demo Xbox 360 Test".to_string(),
            subtitle: "Versão de demonstração".to_string(),
            description: "Demonstração local".to_string(),
            publisher: "Estúdio Local".to_string(),
            category: "demos".to_string(),
            content_type: "demo".to_string(),
            title_id_hex: Some("4D5307E6".to_string()),
            media_id_hex: None,
            version: "1.0".to_string(),
            file_size_bytes: 64 * 1024 * 1024,
            compatibility_status: "verified".to_string(),
            owned: false,
            installed: false,
            has_real_thumb: false,
            cover_url_override: None,
            is_local_library_game: false,
        };
        // Empty related_extras specifically exercises the empty-extras branch (previously ico_64x_gameAddOn.png)
        let xml = build_marketplace_item_detail_manifest_xml(&demo_item, &[], &snap);
        assert!(!xml.contains("Avaliação 5/5"));
        assert!(!xml.contains("5/5"));
        assert!(!xml.contains("ico_64x_gameAddOn.png"));
        assert!(xml.contains("<param>common://ico_64x_gameaddon.png</param>"));
        assert!(xml.contains("<name>Categoria</name>"));
        assert!(xml.contains("<description>Demo Xbox 360</description>"));
        assert!(xml.contains("<param>common://ico_96x_gamedemo.png</param>"));
        for visible in extract_tag_contents(&xml, "name")
            .into_iter()
            .chain(extract_tag_contents(&xml, "description"))
        {
            let lower = visible.to_ascii_lowercase();
            assert!(!lower.contains("universal live"), "leaked branding: {visible}");
            assert!(!lower.contains("uch"), "leaked UCH branding: {visible}");
        }
    }

    #[test]
    fn all_emitted_common_icons_exist_in_verified_retail_17559_dashcomm_catalog() {
        // Case-insensitive verified whitelist extracted from Retail 17559 dash.bin @0xD27680 (dashcomm)
        const VERIFIED_RETAIL_17559_COMMON_ICONS_LOWER: &[&str] = &[
            "ico_64x_accountmanagement.png",
            "ico_64x_activityfeed.png",
            "ico_64x_addfriends.png",
            "ico_64x_apps.png",
            "ico_64x_avatarmarketplace.png",
            "ico_64x_cancel.png",
            "ico_64x_changetheme.png",
            "ico_64x_clock.png",
            "ico_64x_console.png",
            "ico_64x_controller.png",
            "ico_64x_family.png",
            "ico_64x_gameaddon.png",
            "ico_64x_gamedemo.png",
            "ico_64x_games.png",
            "ico_64x_globe.png",
            "ico_64x_gond.png",
            "ico_64x_hd.png",
            "ico_64x_installedgame.png",
            "ico_64x_kinect_device.png",
            "ico_64x_marketplace.png",
            "ico_64x_movie.png",
            "ico_64x_network.png",
            "ico_64x_overlay_bookmark.png",
            "ico_64x_pc_white.png",
            "ico_64x_pic.png",
            "ico_64x_popular.png",
            "ico_64x_privacy.png",
            "ico_64x_search.png",
            "ico_64x_settingspreferences.png",
            "ico_64x_songfile.png",
            "ico_64x_studios.png",
            "ico_64x_turnoff.png",
            "ico_64x_tv.png",
            "ico_64x_video.png",
            "ico_96x_changetheme.png",
            "ico_96x_controller.png",
            "ico_96x_customizeavatar.png",
            "ico_96x_gameaddon.png",
            "ico_96x_gamedemo.png",
            "ico_96x_gond.png",
            "ico_96x_groove.png",
            "ico_96x_installedgame.png",
            "ico_96x_movie.png",
            "ico_96x_opticalmedia.png",
            "ico_96x_usb.png",
        ];

        for ct in [
            "dlc",
            "addon",
            "expansion",
            "map_pack",
            "extra",
            "demo",
            "theme",
            "avatar_item",
            "title_update",
            "game",
            "other",
        ] {
            for large in [false, true] {
                let uri = native_content_type_tile_icon(ct, large);
                let fname = uri.strip_prefix("common://").expect("common:// prefix");
                assert!(
                    !fname.contains("gameAddOn"),
                    "mixed-case gameAddOn emitted for {ct}/{large}: {uri}"
                );
                assert!(
                    VERIFIED_RETAIL_17559_COMMON_ICONS_LOWER.contains(&fname.to_ascii_lowercase().as_str()),
                    "unverified Retail 17559 common:// icon for {ct}/{large}: {uri}"
                );
            }
        }

        let snap = sample_snap();
        let tu_item = EpixMarketplaceItem {
            id: "item-tu-1".to_string(),
            slug: "tu-1".to_string(),
            title: "Title Update 1".to_string(),
            subtitle: "TU".to_string(),
            description: "Atualização".to_string(),
            publisher: "Estúdio".to_string(),
            category: "tu".to_string(),
            content_type: "title_update".to_string(),
            title_id_hex: Some("584111F7".to_string()),
            media_id_hex: None,
            version: "1.0".to_string(),
            file_size_bytes: 1024 * 1024,
            compatibility_status: "verified".to_string(),
            owned: false,
            installed: false,
            has_real_thumb: false,
            cover_url_override: None,
            is_local_library_game: false,
        };
        let manifests = [
            ("dashhome", build_dashhome_manifest_xml(&snap)),
            ("marketplace", build_marketplace_submanifest_xml(&snap)),
            (
                "category-empty",
                build_marketplace_category_manifest_xml("cat-tu", "Atualizações", &[], &snap),
            ),
            (
                "category-populated",
                build_marketplace_category_manifest_xml(
                    "cat-tu",
                    "Atualizações",
                    std::slice::from_ref(&tu_item),
                    &snap,
                ),
            ),
            (
                "item-detail-empty-extras",
                build_marketplace_item_detail_manifest_xml(&tu_item, &[], &snap),
            ),
            ("lan", build_lan_submanifest_xml(&snap)),
        ];
        for (name, xml) in &manifests {
            assert!(!xml.contains("ico_64x_gameAddOn.png"), "{name} emitted mixed-case gameAddOn");
            assert!(!xml.contains("ico_64x_gameextensions.png"), "{name} emitted missing common:// gameextensions");
            assert!(!xml.contains("ico_96x_marketplace.png"), "{name} emitted missing common:// 96x_marketplace");
            for icon in extract_common_icon_filenames(xml) {
                assert!(
                    VERIFIED_RETAIL_17559_COMMON_ICONS_LOWER.contains(&icon.to_ascii_lowercase().as_str()),
                    "manifest `{name}` emitted unverified Retail 17559 common:// icon: {icon}"
                );
            }
        }
    }

    #[test]
    fn dashhome_manifest_restores_all_8_retail_metro_tabs_and_never_contacts_microsoft() {
        let xml = build_dashhome_manifest_xml(&sample_snap());
        assert!(xml.starts_with("<manifest>"));
        assert!(xml.contains("<defaultchannelid>HOME</defaultchannelid>"));

        // Verify exact 8-tab Metro NXE order: bing, home, social, games, tv & movies, music, apps, settings
        let p_bing = xml.find("<id>BING</id>").expect("BING channel missing");
        let p_home = xml.find("<id>HOME</id>").expect("HOME channel missing");
        let p_social = xml.find("<id>social</id>").expect("social channel missing");
        let p_games = xml.find("<id>GAMES</id>").expect("GAMES channel missing");
        let p_video = xml.find("<id>VIDEO</id>").expect("VIDEO channel missing");
        let p_music = xml.find("<id>MUSIC</id>").expect("MUSIC channel missing");
        let p_apps = xml.find("<id>APPS</id>").expect("APPS channel missing");
        let p_settings = xml
            .find("<id>SETTINGS</id>")
            .expect("SETTINGS channel missing");
        assert!(
            p_bing < p_home
                && p_home < p_social
                && p_social < p_games
                && p_games < p_video
                && p_video < p_music
                && p_music < p_apps
                && p_apps < p_settings
        );

        // Authentic Retail 17559 templates, native Bing search tab, & native Social 3D channel
        assert!(xml.contains("epix://Template20HD.xur"));
        assert!(xml.contains("epix://Template1HD.xur"));
        assert!(xml.contains("channel://BuiltIn.Social.Lua.Offline.xzp"));
        assert!(xml.contains("epix://Template18HD.xur"));
        assert!(xml.contains("common://ico_64x_games.png"));
        assert!(xml.contains("epix://Template8HD.xur"));
        assert!(xml.contains("epix://Template19HD.xur"));
        assert!(xml.contains("epix://template6hd.xur"));
        assert!(xml.contains("slot://DiscInTray"));
        // Strict immersion: ZERO Universal Live / Rede LAN / Isolamento tiles on the main Dashboard
        assert!(!xml.contains("Universal Live"));
        assert!(!xml.contains("Rede LAN"));
        assert!(!xml.contains("Isolamento Microsoft"));
        assert!(!xml.contains("Kinect Central"));
        assert!(!xml.contains(".png?"));
        assert!(!xml.contains(" & "));
        assert!(!xml.contains("Offline_Slot_Home.jpg"));
        assert!(!xml.contains("TemplateOffline1HD.xur"));
        assert!(!xml.contains("xboxlive.com"));
        assert!(!xml.contains("microsoft.com"));
    }

    #[test]
    fn dlc_without_cover_renders_native_deepasset_fallback_never_broken_shallowimg() {
        let mut snap = sample_snap();
        snap.featured_games = vec![
            FeaturedXbox360Game {
                title: "Minecraft: Xbox 360 Edition".to_string(),
                title_id_hex: Some("584111F7".to_string()),
                cover_ext: "jpg".to_string(),
                cover_path: PathBuf::from("C:/covers/minecraft.jpg"),
                cover_url_path: String::new(),
                detail_epix_path: "epix/marketplace/game/0.xml".to_string(),
                marketplace_item_id: None,
                publisher: "Mojang".to_string(),
                subtitle: "Sandbox".to_string(),
                description: "Minecraft".to_string(),
                content_type: "game".to_string(),
                file_size_bytes: 0,
            },
            FeaturedXbox360Game {
                title: "Pacote DLC Sem Capa".to_string(),
                title_id_hex: Some("584111F7".to_string()),
                cover_ext: "png".to_string(),
                cover_path: PathBuf::new(),
                cover_url_path: String::new(),
                detail_epix_path: "epix/marketplace/item/dlc-nocover.xml".to_string(),
                marketplace_item_id: Some("dlc-nocover".to_string()),
                publisher: "Estúdio".to_string(),
                subtitle: "DLC".to_string(),
                description: "Expansão".to_string(),
                content_type: "dlc".to_string(),
                file_size_bytes: 512 * 1024,
            },
        ];
        let xml = build_dashhome_manifest_xml(&snap);
        // Slot 0 with real cover keeps <shallowimg>
        assert!(xml.contains("covers/home-0.jpg"));
        assert!(xml.contains("covers/games-0.jpg"));
        // Slot 1 DLC without cover MUST use native Retail EsLiveTile + common://ico_64x_gameaddon.png
        assert!(xml.contains("Pacote DLC Sem Capa"));
        assert!(xml.contains("<param>common://ico_64x_gameaddon.png</param>"));
        assert!(!xml.contains("covers/home-1."));
        assert!(!xml.contains("covers/games-1."));
    }

    #[test]
    fn dynamic_metro_tile_pngs_are_valid_and_compact_for_epix_buffer() {
        let snap = sample_snap();
        for asset in [
            "home-hero.png",
            "home-promo.png",
            "kinect-central.png",
            "social-live.png",
            "marketplace-live.png",
            "lan-live.png",
            "profile-live.png",
            "bing-search.png",
            "music-live.png",
            "video-live.png",
            "isolation-live.png",
        ] {
            let png = render_dynamic_tile_png(asset, &snap);
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "{asset} bad PNG sig");
            assert!(png.windows(4).any(|w| w == b"IHDR"), "{asset} missing IHDR");
            assert!(png.windows(4).any(|w| w == b"IDAT"), "{asset} missing IDAT");
            assert!(
                png.ends_with(b"\x00\x00\x00\x00IEND\xae\x42\x60\x82"),
                "{asset} bad IEND"
            );
            assert!(
                png.len() < 32_768,
                "{asset} exceeded 32 KB EPIX DDQ budget: {} bytes",
                png.len()
            );
        }
    }
}

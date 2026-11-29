//! Universal Live EPIX Manifest & Authentic Retail Metro 17559 Tile Generator.
//!
//! Serves authentic Retail Metro 17559 `dash.xex` EPIX XML manifests (`dashhome.xml`
//! and sub-manifests) using `dash.xex`'s own built-in Metro layouts:
//! - `bing`        -> `epix://Template20HD.xur` (authentic native search tab launching Retail `Dash.Search.xex` via `search:` URI)
//! - `home`        -> `epix://Template1HD.xur` (exact 9-slot asymmetric Metro Home: Disc, My Pins, Recent, 466x264 Featured, native slots)
//! - `social`      -> `channel://BuiltIn.Social.Lua.Offline.xzp` (authentic Retail `socxzp` 3D Avatar stage: Friends, Avatar Store, Sign In or Out, real 3D Avatars + Gamertag + Gamerscore + 3x3 Achievements)
//! - `games`       -> `epix://Template3HD.xur` (exact 10-slot Metro Games: My Games / Browse Games / Search Games left column peeking into Social + asymmetric feature tiles)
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

/// A real user-owned Xbox 360 title backed by an authorized PNG/JPEG cover inside `CoverCache`.
#[derive(Debug, Clone)]
pub struct FeaturedXbox360Game {
    pub title: String,
    pub title_id_hex: Option<String>,
    pub cover_ext: String,
    pub cover_path: PathBuf,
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

fn render_featured_game_slot_xml(
    slot_key: &str,
    game: &FeaturedXbox360Game,
    base: &str,
    max_caption_chars: usize,
) -> String {
    let caption = xml_escape(&fit_metro_caption(&game.title, max_caption_chars));
    let ext = if game.cover_ext.eq_ignore_ascii_case("jpg")
        || game.cover_ext.eq_ignore_ascii_case("jpeg")
    {
        "jpg"
    } else {
        "png"
    };
    format!(
        r##"            <slotgroup>
                <slot>
                    <name>{caption}</name>
                    <description>{caption}</description>
                    <shallowimg>{base}/covers/{slot_key}.{ext}</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>gameslibrary:_RootTitle=%slot_description%;</param>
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
/// built-in asymmetric templates (`Template1HD.xur`, `Template3HD.xur`, `Template8HD.xur`,
/// `Template4HD.xur`, `template6hd.xur`) and native Social 3D channel
/// (`channel://BuiltIn.Social.Lua.Offline.xzp`).
pub fn build_dashhome_manifest_xml(snap: &UniversalLiveDashboardSnapshot) -> String {
    let base = format!("http://127.0.0.1:{}/api/v1/universal-live", snap.hub_port);

    let home_slot2_xml = snap
        .featured_games
        .first()
        .map(|g| render_featured_game_slot_xml("home-0", g, &base, 34))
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
        .map(|g| render_featured_game_slot_xml("home-1", g, &base, 24))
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
        .map(|g| render_featured_game_slot_xml("home-2", g, &base, 24))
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

    let games_slot2_xml = snap
        .featured_games
        .first()
        .map(|g| render_featured_game_slot_xml("games-0", g, &base, 28))
        .unwrap_or_else(|| {
            r##"            <slotgroup>
                <slot>
                    <name>Recent Games</name>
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
            </slotgroup>"##
                .to_string()
        });

    let games_slot3_xml = snap
        .featured_games
        .get(1)
        .map(|g| render_featured_game_slot_xml("games-1", g, &base, 28))
        .unwrap_or_else(|| {
            r##"            <slotgroup>
                <slot>
                    <name>Installed Games</name>
                    <description>Jogos Instalados</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_installedgame.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>gameslibrary:PackageType=1;</param>
                    </onclick>
                </slot>
            </slotgroup>"##
                .to_string()
        });

    let games_slot8_xml = snap
        .featured_games
        .get(2)
        .map(|g| render_featured_game_slot_xml("games-2", g, &base, 28))
        .unwrap_or_else(|| {
            r##"            <slotgroup>
                <slot>
                    <name>Game Demos</name>
                    <description>Demos de Jogos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_gamedemo.png</param>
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

    let games_slot9_xml = snap
        .featured_games
        .get(3)
        .map(|g| render_featured_game_slot_xml("games-3", g, &base, 28))
        .unwrap_or_else(|| {
            r##"            <slotgroup>
                <slot>
                    <name>Game Videos</name>
                    <description>Vídeos de Jogos</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_96x_GameVideos.png</param>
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

    <!-- 4. GAMES HUB (Exact Retail 17559 10-Slot Layout via Template3HD.xur — Left Column My Games / Browse / Search peeks into Social) -->
    <channel>
        <id>GAMES</id>
        <metadata>
            <property>
                <name>VuiContext</name>
                <value>game</value>
            </property>
        </metadata>
        <channeldef layouttemplate="epix://Template3HD.xur">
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

            <!-- Slot 2 (178,0) 263x197: Featured Game #1 or Recent -->
{games_slot2_xml}

            <!-- Slot 3 (445,0) 263x197: Featured Game #2 or Installed Games -->
{games_slot3_xml}

            <!-- Slot 4 (712,0) 231x130: Games on Demand -->
            <slotgroup>
                <slot>
                    <name>Games on Demand</name>
                    <description>Jogos sob Demanda</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gond.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToURI</cmd>
                        <param>gameslibrary:_RootTitle=%slot_description%;</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- Slot 5 (0,134) 174x130: Browse Games -->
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

            <!-- Slot 6 (712,134) 231x130: Game Add-ons -->
            <slotgroup>
                <slot>
                    <name>Game Add-ons</name>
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

            <!-- Slot 7 (0,268) 174x130: Search Games -->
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

            <!-- Slot 8 (178,201) 263x197: Featured Game #3 or Game Demos -->
{games_slot8_xml}

            <!-- Slot 9 (445,201) 263x197: Featured Game #4 or Game Videos -->
{games_slot9_xml}

            <!-- Slot 10 (712,268) 231x130: My Pins -->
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
    pub category: String,
    pub content_type: String,
    pub title_id_hex: Option<String>,
    pub media_id_hex: Option<String>,
    pub version: String,
    pub file_size_bytes: i64,
    pub owned: bool,
    pub installed: bool,
    pub has_real_thumb: bool,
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
            <description>Loja Xbox (Gratis)</description>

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
                    <description>Atualizacoes (TU)</description>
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

            <!-- Slot 5 (445,134) 231x130: Temas e Personalizacao -->
            <slotgroup>
                <slot>
                    <name>Temas</name>
                    <description>Temas e Personalizacao</description>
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

            <!-- Slot 8 (445,268) 231x130: Historico de Aquisicoes -->
            <slotgroup>
                <slot>
                    <name>Historico</name>
                    <description>Historico de Aquisicoes</description>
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
                    <description>Nenhum conteudo legal disponivel</description>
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
                    <name>Historico</name>
                    <description>Historico de Aquisicoes</description>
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
                "Gratis"
            };
            let label = format!("{} ({})", it.title, status_tag);
            let visual_xml = if it.has_real_thumb {
                format!(
                    "                    <shallowimg>{base}/marketplace/thumb/{}.png</shallowimg>",
                    xml_escape(&it.id)
                )
            } else {
                let icon = match it.content_type.as_str() {
                    "game" => "common://ico_64x_gond.png",
                    "dlc" | "addon" => "common://ico_64x_gameaddon.png",
                    "theme" => "common://ico_64x_pic.png",
                    "avatar_item" => "common://ico_64x_marketplace.png",
                    _ => "common://ico_64x_controller.png",
                };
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

/// Builds an authentic Retail 17559 EPIX Product Detail page for a real catalog item,
/// providing `$0 / Grátis` free acquisition, full metadata sheet, Active Downloads queue,
/// Purchase History, and native B-button Back navigation.
pub fn build_marketplace_item_detail_manifest_xml(
    item: &EpixMarketplaceItem,
    snap: &UniversalLiveDashboardSnapshot,
) -> String {
    let base = format!("http://127.0.0.1:{}/api/v1/universal-live", snap.hub_port);
    let action_label = if item.installed {
        "Instalado — Rebaixar (Gratis)"
    } else if item.owned {
        "Baixar Novamente (Gratis)"
    } else {
        "Adquirir e Baixar (Gratis)"
    };
    let size_label = if item.file_size_bytes >= 1024 * 1024 {
        format!("{:.1} MB", item.file_size_bytes as f64 / (1024.0 * 1024.0))
    } else if item.file_size_bytes >= 1024 {
        format!("{} KB", item.file_size_bytes / 1024)
    } else {
        format!("{} B", item.file_size_bytes)
    };
    let tid_label = item
        .title_id_hex
        .as_deref()
        .map(|t| format!("TID {t}"))
        .unwrap_or_else(|| "Conteudo Local".to_string());
    let hero_visual = if item.has_real_thumb {
        format!(
            "                    <shallowimg>{base}/marketplace/thumb/{}.png</shallowimg>",
            xml_escape(&item.id)
        )
    } else {
        r##"                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_marketplace.png</param>
                    </deepasset>"##
            .to_string()
    };

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(1);
    let pub_label = if item.category.trim().is_empty() {
        "Universal Live".to_string()
    } else {
        item.category.clone()
    };

    format!(
        r##"<manifest>
    <id>xbox_marketplace_item_{slug}_{nonce}</id>
    <description>{title}</description>
    <defaultchannelid>DETAILS_{nonce}</defaultchannelid>
    <channel>
        <id>DETAILS_{nonce}</id>
        <channeldef layouttemplate="epix://Template8HD.xur">
            <description>{title} — Gratis (0 MSP)</description>
            <!-- Slot 1 (0,0) 174x130: Primary Free Acquisition / Download CTA -->
            <slotgroup>
                <slot>
                    <name>Adquirir e Baixar</name>
                    <description>{action_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_marketplace.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/action-acquire/{id}.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>
            <!-- Slot 2 (178,0) 263x197: Real Embedded STFS Cover Art -->
            <slotgroup>
                <slot>
                    <name>Capa do Produto</name>
                    <description>{title}</description>
{hero_visual}
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/action-acquire/{id}.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>
            <!-- Slot 3 (445,0) 231x130: Product Metadata Sheet -->
            <slotgroup>
                <slot>
                    <name>Detalhes</name>
                    <description>Ficha: {tid_label} | {size_label}</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gameaddon.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/action-details/{id}.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>
            <!-- Slot 4 (0,134) 174x130: Publisher and Version -->
            <slotgroup>
                <slot>
                    <name>Publicador</name>
                    <description>{pub_label} (v{ver})</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_controller.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/action-details/{id}.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>
            <!-- Slot 5 (445,134) 231x130: Price ($0 / Gratis) -->
            <slotgroup>
                <slot>
                    <name>Preco</name>
                    <description>Gratis (0 MSP — Universal Live)</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_gond.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace/action-acquire/{id}.xml?t={nonce}</param>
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
                        <param>{base}/epix/marketplace/active-downloads.xml?t={nonce}</param>
                    </onclick>
                </slot>
            </slotgroup>
            <!-- Slot 8 (445,268) 231x130: Historico de Aquisicoes -->
            <slotgroup>
                <slot>
                    <name>Historico</name>
                    <description>Historico de Aquisicoes</description>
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
        </channeldef>
    </channel>
</manifest>
"##,
        slug = xml_escape(&item.slug),
        title = xml_escape(&item.title),
        action_label = xml_escape(action_label),
        tid_label = xml_escape(&tid_label),
        size_label = xml_escape(&size_label),
        pub_label = xml_escape(&pub_label),
        id = xml_escape(&item.id),
        ver = xml_escape(&item.version),
    )
}

/// Builds the Universal Live LAN & Network Isolation sub-manifest navigated natively inside Metro 17559.
pub fn build_lan_submanifest_xml(snap: &UniversalLiveDashboardSnapshot) -> String {
    let base = format!("http://127.0.0.1:{}/api/v1/universal-live", snap.hub_port);
    format!(
        r##"<manifest>
    <id>universal_lan</id>
    <description>Universal Live - Rede LAN &amp; Isolamento</description>
    <defaultchannelid>LAN</defaultchannelid>
    <channel>
        <id>LAN</id>
        <channeldef layouttemplate="epix://Template20HD.xur">
            <description>Rede LAN ({peers} peers | PIN {pin})</description>
            <slotgroup>
                <slot>
                    <name>LAN Overview</name>
                    <description>Abrir Painel Universal Live</description>
                    <shallowimg>{base}/assets/lan-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Isolation Audit</name>
                    <description>Isolamento Microsoft ({blocked} bloq.)</description>
                    <shallowimg>{base}/assets/isolation-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Social Live</name>
                    <description>Amigos ({friends} online)</description>
                    <shallowimg>{base}/assets/social-live.png</shallowimg>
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
                    <description>Voltar para Inicio</description>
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
        peers = snap.lan_peers_paired,
        pin = xml_escape(&snap.lan_pairing_code),
        blocked = snap.external_blocked_count,
        friends = snap.friends_online,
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
            },
            FeaturedXbox360Game {
                title: "Halo 3".to_string(),
                title_id_hex: Some("4D5307E6".to_string()),
                cover_ext: "jpg".to_string(),
                cover_path: PathBuf::from("halo3.jpg"),
            },
        ];
        let xml = build_dashhome_manifest_xml(&snap);
        assert!(xml.contains("http://127.0.0.1:36090/api/v1/universal-live/covers/home-0.png"));
        assert!(xml.contains("http://127.0.0.1:36090/api/v1/universal-live/covers/home-1.jpg"));
        assert!(xml.contains("http://127.0.0.1:36090/api/v1/universal-live/covers/games-0.png"));
        assert!(xml.contains("http://127.0.0.1:36090/api/v1/universal-live/covers/games-1.jpg"));
        assert!(xml.contains("<description>Minecraft: Xbox 360 Edition</description>"));
        assert!(xml.contains("<description>Halo 3</description>"));
        assert!(!xml.contains("Universal Live"));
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
        assert!(xml.contains("epix://Template3HD.xur"));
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

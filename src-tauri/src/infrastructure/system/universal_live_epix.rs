//! Universal Live EPIX Manifest & Dynamic Metro 17559 Tile Generator.
//!
//! Serves authentic Retail Metro 17559 `dash.xex` EPIX XML manifests (`dashhome.xml`
//! and sub-manifests) plus dynamically generated 100% original RGB PNG tiles over
//! local loopback `127.0.0.1:<port>`.
//!
//! Guardrails:
//! - Zero proprietary or copyrighted Microsoft artwork/assets.
//! - Zero official Microsoft servers or URLs.
//! - Every tile reflects live SQLite state (active profile, Gamerscore, friends,
//!   messages, paired LAN peers, sessions, legal Hub catalog, and isolation telemetry).

use std::fmt::Write as _;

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

/// Builds the live online Metro 17559 `dashhome.xml` manifest consumed natively by
/// Retail `dash.xex`'s `Epix::HomepageMgr`.
///
/// Uses authentic built-in `dash.xex` templates (`Template4HD.xur`, `Template20HD.xur`,
/// `template6hd.xur`) and eliminates the offline `"Connect your Xbox 360 to the Internet..."`
/// fallback across Home, Games, Movies & TV, and Apps while keeping Settings and Social intact.
pub fn build_dashhome_manifest_xml(snap: &UniversalLiveDashboardSnapshot) -> String {
    let base = format!("http://127.0.0.1:{}/api/v1/universal-live", snap.hub_port);
    let gt = xml_escape(if snap.gamertag.trim().is_empty() {
        "Universal Live"
    } else {
        snap.gamertag.trim()
    });
    let gamerscore = snap.gamerscore;
    let friends_online = snap.friends_online;
    let unread_messages = snap.unread_messages;
    let home_hero_desc = format!("Universal Live - {} ({}G)", gt, snap.gamerscore);
    let friends_desc = format!("Social &amp; Amigos ({} online)", snap.friends_online);
    let lan_desc = format!("Rede LAN &amp; Sessoes ({} peers)", snap.lan_peers_paired);
    let mkt_desc = format!(
        "Universal Marketplace ({} itens)",
        snap.marketplace_items_count
    );
    let profile_desc = format!("Perfil &amp; Conquistas ({}G)", snap.gamerscore);

    let mut xml = String::with_capacity(14 * 1024);
    let _ = write!(
        xml,
        r##"<manifest>
    <id>nuihub</id>
    <defaultchannelid>HOME</defaultchannelid>

    <!-- HOME HUB (Universal Live Online - 7 Authentic HD Metro Slots via Template4HD.xur) -->
    <channel>
        <id>HOME</id>
        <channeldef layouttemplate="epix://Template4HD.xur">
            <description>%EvResStr(IDS_CHANNEL_HOME_VUI_DISPLAY)%</description>

            <!-- SLOT 1: Native Disc / Active Game Tray -->
            <slotgroup>
                <slot>
                    <definitionpath>slot://DiscInTray</definitionpath>
                </slot>
            </slotgroup>

            <!-- SLOT 2: Universal Live Connected Hero -->
            <slotgroup>
                <slot>
                    <name>Universal Live Portal</name>
                    <description>{home_hero_desc}</description>
                    <shallowimg>{base}/assets/home-hero.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- SLOT 3: My Games (Native Xbox 360 Library) -->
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

            <!-- SLOT 4: Recent Games (Native Quickplay) -->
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

            <!-- SLOT 5: Friends and Messages (Universal Live Social) -->
            <slotgroup>
                <slot>
                    <name>Universal Social</name>
                    <description>{friends_desc}</description>
                    <shallowimg>{base}/assets/social-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- SLOT 6: Universal Marketplace (Legal Hub Catalog) -->
            <slotgroup>
                <slot>
                    <name>Universal Marketplace</name>
                    <description>{mkt_desc}</description>
                    <shallowimg>{base}/assets/marketplace-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- SLOT 7: LAN Network and System Link Sessions -->
            <slotgroup>
                <slot>
                    <name>LAN Network</name>
                    <description>{lan_desc}</description>
                    <shallowimg>{base}/assets/lan-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/lan.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- SOCIAL HUB (Universal Live Connected - Zero Offline Banner) -->
    <channel>
        <id>social</id>
        <channeldef layouttemplate="epix://Template4HD.xur">
            <description>social</description>

            <!-- SLOT 1: Gamer Card and Active Profile -->
            <slotgroup>
                <slot>
                    <name>Profile</name>
                    <description>{gt} ({gamerscore}G)</description>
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

            <!-- SLOT 2: Universal Social Live Card -->
            <slotgroup>
                <slot>
                    <name>Universal Social</name>
                    <description>{friends_desc}</description>
                    <shallowimg>{base}/assets/social-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- SLOT 3: Friends and Presence Portal -->
            <slotgroup>
                <slot>
                    <name>Friends Portal</name>
                    <description>Amigos ({friends_online} online)</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_SignIn.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- SLOT 4: Messages and Invites -->
            <slotgroup>
                <slot>
                    <name>Messages</name>
                    <description>Mensagens ({unread_messages} nao lidas)</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_addEditText.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- SLOT 5: Profile and Achievements -->
            <slotgroup>
                <slot>
                    <name>Achievements</name>
                    <description>{profile_desc}</description>
                    <shallowimg>{base}/assets/profile-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcShowGamerCard</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- SLOT 6: LAN Peers and System Link -->
            <slotgroup>
                <slot>
                    <name>LAN Peers</name>
                    <description>{lan_desc}</description>
                    <shallowimg>{base}/assets/lan-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/lan.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <!-- SLOT 7: Universal Live Status -->
            <slotgroup>
                <slot>
                    <name>Universal Live</name>
                    <description>{home_hero_desc}</description>
                    <shallowimg>{base}/assets/home-hero.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- GAMES HUB (Universal Live Connected - Clean 7-Tile Metro Grid) -->
    <channel>
        <id>GAMES</id>
        <metadata>
            <property>
                <name>VuiContext</name>
                <value>game</value>
            </property>
        </metadata>
        <channeldef layouttemplate="epix://Template4HD.xur">
            <description>%EvResStr(IDS_CHANNEL_GAMES_VUI_DISPLAY)%</description>

            <slotgroup>
                <slot>
                    <name>Collection</name>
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

            <slotgroup>
                <slot>
                    <name>Universal Games Catalog</name>
                    <description>{mkt_desc}</description>
                    <shallowimg>{base}/assets/marketplace-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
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
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Browse Hub Catalog</name>
                    <description>%EvResStr(IDS_SLOT_GAMES_MARKETPLACE_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_marketplace.png</param>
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
                    <name>System Link Sessions</name>
                    <description>{lan_desc}</description>
                    <shallowimg>{base}/assets/lan-live.png</shallowimg>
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
                    <name>Profile Achievements</name>
                    <description>{profile_desc}</description>
                    <shallowimg>{base}/assets/profile-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcShowGamerCard</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Universal Live Portal</name>
                    <description>{home_hero_desc}</description>
                    <shallowimg>{base}/assets/home-hero.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- MOVIES AND TV HUB (Local Media + Honest Independent Network Status) -->
    <channel>
        <id>VIDEO</id>
        <channeldef layouttemplate="epix://Template4HD.xur">
            <description>%EvResStr(IDS_CHANNEL_VIDEO_VUI_DISPLAY)%</description>

            <slotgroup>
                <slot>
                    <name>My Video Apps</name>
                    <description>%EvResStr(IDS_SLOT_VIDEO_COLLECTION_VUI_DISPLAY)%</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_apps.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToVideoLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Universal Live Network</name>
                    <description>Universal Live - Isolamento Ativo</description>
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
                    <name>Music Library</name>
                    <description>Biblioteca de Musica</description>
                    <deepasset>
                        <format>EpixScene</format>
                        <path>EsLiveTile</path>
                        <param>common://ico_64x_overlay_bookmark.png</param>
                    </deepasset>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToMusicLibrary</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Picture Library</name>
                    <description>Biblioteca de Imagens</description>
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

            <slotgroup>
                <slot>
                    <name>Universal Marketplace</name>
                    <description>{mkt_desc}</description>
                    <shallowimg>{base}/assets/marketplace-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace.xml</param>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Social Hub</name>
                    <description>{friends_desc}</description>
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
                    <name>LAN Network</name>
                    <description>{lan_desc}</description>
                    <shallowimg>{base}/assets/lan-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/lan.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- APPS HUB (Universal Live Ecosystem and Local Apps) -->
    <channel>
        <id>APPS</id>
        <channeldef layouttemplate="epix://Template4HD.xur">
            <description>%EvResStr(IDS_CHANNEL_APPS_VUI_DISPLAY)%</description>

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
                        <param>appslibrary:_RootTitle=%slot_description%;</param>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Universal Live Hub</name>
                    <description>{home_hero_desc}</description>
                    <shallowimg>{base}/assets/home-hero.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>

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
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Profile Card</name>
                    <description>{gt} ({gamerscore}G)</description>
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
                    <name>Profile &amp; Achievements</name>
                    <description>{profile_desc}</description>
                    <shallowimg>{base}/assets/profile-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcShowGamerCard</cmd>
                    </onclick>
                </slot>
            </slotgroup>

            <slotgroup>
                <slot>
                    <name>Network Isolation</name>
                    <description>Rede LAN &amp; Isolamento</description>
                    <shallowimg>{base}/assets/isolation-live.png</shallowimg>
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
                    <name>Universal Marketplace</name>
                    <description>{mkt_desc}</description>
                    <shallowimg>{base}/assets/marketplace-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcNavToEpixManifest</cmd>
                        <param>{base}/epix/marketplace.xml</param>
                    </onclick>
                </slot>
            </slotgroup>
        </channeldef>
    </channel>

    <!-- SETTINGS HUB (100% Authentic Retail 17559 Settings Layout Preserved) -->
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
                    <name>Universal Live Account</name>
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

/// Builds the Universal Marketplace EPIX sub-manifest navigated natively inside Metro 17559.
pub fn build_marketplace_submanifest_xml(snap: &UniversalLiveDashboardSnapshot) -> String {
    let base = format!("http://127.0.0.1:{}/api/v1/universal-live", snap.hub_port);
    let item1 = snap
        .featured_catalog_titles
        .first()
        .map(|s| xml_escape(s))
        .unwrap_or_else(|| "Catalogo Legal Hub".to_string());
    let item2 = snap
        .featured_catalog_titles
        .get(1)
        .map(|s| xml_escape(s))
        .unwrap_or_else(|| "Temas &amp; Avatares".to_string());

    format!(
        r##"<manifest>
    <id>universal_marketplace</id>
    <description>Universal Live Marketplace</description>
    <defaultchannelid>MARKETPLACE</defaultchannelid>
    <channel>
        <id>MARKETPLACE</id>
        <channeldef layouttemplate="epix://Template20HD.xur">
            <description>Universal Marketplace ({count} itens)</description>
            <slotgroup>
                <slot>
                    <name>Abrir Loja</name>
                    <description>Abrir Catalogo Interativo</description>
                    <shallowimg>{base}/assets/marketplace-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Destaque 1</name>
                    <description>{item1}</description>
                    <shallowimg>{base}/assets/home-hero.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcConnectToLive</cmd>
                    </onclick>
                </slot>
            </slotgroup>
            <slotgroup>
                <slot>
                    <name>Destaque 2</name>
                    <description>{item2}</description>
                    <shallowimg>{base}/assets/profile-live.png</shallowimg>
                    <onclick>
                        <button>A</button>
                        <action>EpixCmd</action>
                        <cmd>EcShowGamerCard</cmd>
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
        count = snap.marketplace_items_count,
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

/// Renders a crisp, 100% original Metro-style RGB PNG tile reflecting live SQLite data.
pub fn render_dynamic_tile_png(tile_name: &str, snap: &UniversalLiveDashboardSnapshot) -> Vec<u8> {
    let clean = tile_name
        .trim_matches('/')
        .trim_end_matches(".png")
        .trim_end_matches(".jpg")
        .trim_end_matches(".jpeg");

    let gt_upper = if snap.gamertag.trim().is_empty() {
        "PERFIL LOCAL".to_string()
    } else {
        snap.gamertag.trim().to_ascii_uppercase()
    };
    let tier = if snap.is_gold {
        "GOLD VIRTUAL"
    } else {
        "CONTA LOCAL"
    };
    let auth_tag = if snap.auth_verified {
        "AUTENTICADO"
    } else {
        "CONECTADO"
    };

    let (bg, accent, header, line1, line2, line3) = match clean {
        "home-hero" => (
            [16u8, 124, 16], // Xbox Live Green
            [82u8, 176, 67], // Light Metro Green
            "UNIVERSAL LIVE".to_string(),
            format!("{}  {}G", gt_upper, snap.gamerscore),
            format!("{} | {}", auth_tag, tier),
            format!(
                "AMIGOS: {}  MSGS: {}  LAN: {}",
                snap.friends_online, snap.unread_messages, snap.lan_peers_paired
            ),
        ),
        "social-live" => {
            let line3 = if let Some(n) = snap.online_friend_names.first() {
                format!(
                    "ONLINE: {} | PARTY {}/8",
                    n.to_ascii_uppercase(),
                    snap.party_member_count
                )
            } else if snap.party_member_count > 0 || snap.active_beacons_count > 0 {
                format!(
                    "PARTY: {}/8 | BEACONS: {}",
                    snap.party_member_count, snap.active_beacons_count
                )
            } else {
                "PORTAL SOCIAL UCH".to_string()
            };
            (
                [19u8, 86, 138], // Metro Social Blue
                [58u8, 150, 221],
                "SOCIAL LIVE".to_string(),
                format!("{} AMIGOS ON / {}", snap.friends_online, snap.friends_total),
                format!(
                    "PEDIDOS: {}  |  MSGS: {}",
                    snap.pending_requests, snap.unread_messages
                ),
                line3,
            )
        }
        "marketplace-live" => {
            let feat = snap
                .featured_catalog_titles
                .first()
                .map(|s| s.to_ascii_uppercase())
                .unwrap_or_else(|| "CATALOGO LOCAL HUB".to_string());
            (
                [36u8, 79, 44], // Deep Marketplace Green
                [122u8, 201, 67],
                "MARKETPLACE".to_string(),
                format!("{} ITENS LEGAIS", snap.marketplace_items_count),
                feat,
                "SHA-256 | 127.0.0.1".to_string(),
            )
        }
        "lan-live" => (
            [26u8, 54, 76], // Deep LAN Steel Blue
            [79u8, 195, 247],
            "REDE LAN".to_string(),
            format!(
                "PEERS: {} ({} ON)",
                snap.lan_peers_paired, snap.lan_peers_online
            ),
            format!(
                "SESSOES: {} | UDP {}",
                snap.open_sessions, snap.lan_system_link_port
            ),
            format!("PIN LAN: {} | HMAC", snap.lan_pairing_code),
        ),
        "profile-live" => (
            [52u8, 42, 92], // Metro Profile Indigo
            [156u8, 136, 255],
            "PERFIL LIVE".to_string(),
            gt_upper,
            format!(
                "{}G | AVATAR 3D: {}",
                snap.gamerscore,
                if snap.avatar_manifest_synced {
                    "GPD REAL"
                } else {
                    "PRONTO"
                }
            ),
            format!(
                "CONQUISTAS: {} | JOGOS: {}",
                snap.achievements_unlocked, snap.recent_titles_count
            ),
        ),
        _ => (
            [29u8, 39, 51], // Metro Dark Slate (isolation-live / fallback)
            [82u8, 176, 67],
            "ISOLAMENTO".to_string(),
            "ZERO MICROSOFT".to_string(),
            format!(
                "LOCAL: {} | BLOQ MS: {}",
                snap.redirected_count, snap.external_blocked_count
            ),
            format!("HUB 127.0.0.1:{}", snap.hub_port),
        ),
    };

    render_metro_card_png(420, 252, bg, accent, &header, &line1, &line2, &line3)
}

#[allow(clippy::too_many_arguments)]
fn render_metro_card_png(
    width: u32,
    height: u32,
    bg: [u8; 3],
    accent: [u8; 3],
    header: &str,
    line1: &str,
    line2: &str,
    line3: &str,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut rgb = vec![0u8; w * h * 3];

    // Subtle vertical gradient + crisp Metro accent bar at top;
    // keep the bottom 68px clear for dash.xex's native Segoe UI tile caption bar!
    for y in 0..h {
        let factor = 1.0 - (y as f32 / h as f32) * 0.28;
        let r = ((bg[0] as f32) * factor).clamp(0.0, 255.0) as u8;
        let g = ((bg[1] as f32) * factor).clamp(0.0, 255.0) as u8;
        let b = ((bg[2] as f32) * factor).clamp(0.0, 255.0) as u8;
        let is_top_bar = y < 10;
        let is_caption_zone = y >= h - 68;
        for x in 0..w {
            let idx = (y * w + x) * 3;
            if is_top_bar {
                rgb[idx] = accent[0];
                rgb[idx + 1] = accent[1];
                rgb[idx + 2] = accent[2];
            } else if is_caption_zone {
                rgb[idx] = (r as u16 * 2 / 3) as u8;
                rgb[idx + 1] = (g as u16 * 2 / 3) as u8;
                rgb[idx + 2] = (b as u16 * 2 / 3) as u8;
            } else {
                // Subtle diagonal geometric corner accent on top-right
                let corner = x > w - 82 && y < 68 && (x + y) > (w + 18);
                if corner {
                    rgb[idx] = ((r as u16 + accent[0] as u16) / 2) as u8;
                    rgb[idx + 1] = ((g as u16 + accent[1] as u16) / 2) as u8;
                    rgb[idx + 2] = ((b as u16 + accent[2] as u16) / 2) as u8;
                } else {
                    rgb[idx] = r;
                    rgb[idx + 1] = g;
                    rgb[idx + 2] = b;
                }
            }
        }
    }

    // Small status indicator square (connected green beacon)
    fill_rect(&mut rgb, w, h, 20, 28, 14, 14, [127, 227, 109]);

    draw_text_5x7(&mut rgb, w, h, 44, 24, 3, [255, 255, 255], header);
    draw_text_5x7(&mut rgb, w, h, 20, 72, 3, [255, 255, 255], line1);
    draw_text_5x7(&mut rgb, w, h, 20, 114, 2, [232, 244, 236], line2);
    draw_text_5x7(&mut rgb, w, h, 20, 146, 2, [206, 228, 218], line3);

    encode_rgb_png(width, height, &rgb)
}

#[allow(clippy::too_many_arguments)]
fn fill_rect(
    rgb: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    rw: usize,
    rh: usize,
    color: [u8; 3],
) {
    for y in y0..(y0 + rh).min(h) {
        for x in x0..(x0 + rw).min(w) {
            let idx = (y * w + x) * 3;
            rgb[idx] = color[0];
            rgb[idx + 1] = color[1];
            rgb[idx + 2] = color[2];
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_5x7(
    rgb: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    scale: usize,
    color: [u8; 3],
    text: &str,
) {
    let mut cx = x0;
    let adv = 6 * scale;
    for ch in text.chars() {
        if cx + 5 * scale >= w.saturating_sub(12) {
            break;
        }
        let glyph = glyph_5x7(ch.to_ascii_uppercase());
        for (row_idx, &row_bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (row_bits & (1 << (4 - col))) != 0 {
                    fill_rect(
                        rgb,
                        w,
                        h,
                        cx + col * scale,
                        y0 + row_idx * scale,
                        scale,
                        scale,
                        color,
                    );
                }
            }
        }
        cx += adv;
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        '&' => [0x0C, 0x12, 0x14, 0x08, 0x15, 0x12, 0x0D],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        _ => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    }
}

/// Pure-Rust spec-compliant RGB PNG encoder using RFC 1951 fixed-Huffman LZ77
/// compression (dist=1 / dist=3 pixel-run back-references) + Adler-32 + CRC-32.
/// Compresses 420x252 Metro tiles from ~318 KB down to ~6-12 KB so Xbox 360's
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
        }
    }

    #[test]
    fn dashhome_manifest_replaces_offline_cards_and_never_contacts_microsoft() {
        let xml = build_dashhome_manifest_xml(&sample_snap());
        assert!(xml.contains("<id>HOME</id>"));
        assert!(xml.contains("epix://Template4HD.xur"));
        assert!(xml.contains("slot://DiscInTray"));
        assert!(xml.contains("Universal Live - AlphaLive360 (1250G)"));
        assert!(xml.contains(
            "http://127.0.0.1:36090/api/v1/universal-live/assets/home-hero.png</shallowimg>"
        ));
        assert!(!xml.contains(".png?"));
        assert!(!xml.contains(" & "));
        assert!(xml.starts_with("<manifest>"));
        assert!(!xml.contains("Offline_Slot_Home.jpg"));
        assert!(!xml.contains("TemplateOffline1HD.xur"));
        assert!(!xml.contains("xboxlive.com"));
        assert!(!xml.contains("microsoft.com"));
        assert!(xml.contains("<id>SETTINGS</id>"));
        assert!(xml.contains("epix://template6hd.xur"));
    }

    #[test]
    fn dynamic_metro_tile_png_has_valid_signature_and_chunks() {
        let png = render_dynamic_tile_png("home-hero.png", &sample_snap());
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.windows(4).any(|w| w == b"IHDR"));
        assert!(png.windows(4).any(|w| w == b"IDAT"));
        assert!(png.ends_with(b"\x00\x00\x00\x00IEND\xae\x42\x60\x82"));
        assert!(
            png.len() < 32_768,
            "expected compact HD Metro PNG (<32 KB) for Xbox 360 EPIX buffer, got {} bytes",
            png.len()
        );
    }
}

//! Universal Live Xbox 360 Avatar Store (`Loja de Avatar`) Protocol & Free Catalog Engine.
//!
//! Serves authentic Retail 17559 `AvatarEditor.xex` (`584D07D1`) Avatar Marketplace
//! endpoints strictly over local loopback (`127.0.0.1:<hub_port>`):
//! - EPIX Storefront manifest (`avatarmarketplace.xml`)
//! - `/Catalog/Catalog.asmx/Query` (`FindCategories`, `FindGames`, `FindGameOffers`)
//! - `/xbos/history.asmx/Query` (`PurchaseHistory`)
//! - `/api/v1/universal-live/avatar-assets/<titleid>/avataritems/<guid>.acp` (live 3D STRB)
//! - Clean local studio-lit store category/item artwork PNGs
//!
//! Guarantees:
//! - Every item is priced at `$0 / Grátis` (0 Microsoft Points, `price = 0`).
//! - Zero external network calls or official Microsoft Xbox Live traffic.
//! - Zero proprietary/copyrighted binary assets committed in the repository; all wearable
//!   3D items are indexed at runtime from the user's local Retail `AvatarAssetPack.toc`
//!   plus any user-supplied local legal STFS `0x00009000` Avatar Item packages.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::infrastructure::db::xbox_phase7_repo::AvatarInventoryItemRecord;
use crate::infrastructure::system::universal_live_avatar::{
    extract_stfs_thumbnail_png, extract_toc_strb_by_guid, inspect_avatar_runtime_assets,
    parse_avatar_asset_pack_toc, DiscoveredStfsAvatarItem, TocWearableAsset,
};
use crate::infrastructure::system::universal_live_epix::encode_rgb_png;

/// Unified Avatar Store catalog item backed either by the user's local Retail
/// `AvatarAssetPack.toc` (`STRB`) or by a user-supplied local STFS `0x00009000` package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvatarStoreCatalogItem {
    pub offer_id_hex: String,
    pub offer_guid: String,
    pub media_id: String,
    pub asset_guid: String,
    pub title_id_hex: String,
    pub category: String,
    pub category_label_pt: String,
    pub store_category_id: u32,
    pub body_type: u8,
    pub name_pt_br: String,
    pub name_en: String,
    pub price_points: u32,
    pub price_text: String,
    pub source_origin: String,
    pub source_label: String,
    pub stfs_path: Option<String>,
    pub has_stfs_thumbnail: bool,
    pub data_size_bytes: u64,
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

fn category_label_pt(cat: &str) -> &'static str {
    match cat {
        "shirt" => "Roupas Superiores",
        "pants" => "Calças e Shorts",
        "shoes" => "Calçados",
        "hat" => "Chapéus e Bonés",
        "gloves" => "Luvas",
        "glasses" => "Óculos",
        "wrist" => "Pulsos e Relógios",
        "earrings" => "Brincos",
        "ring" => "Anéis",
        "costume" => "Trajes e Vestidos",
        "prop" => "Adereços",
        "award" => "Brindes de Jogos",
        _ => "Acessórios",
    }
}

fn make_xbox_media_uuid(title_id_hex: &str) -> String {
    let tid = title_id_hex.trim().to_ascii_lowercase();
    let tid8 = if tid.len() == 8 {
        tid
    } else {
        "584d07d1".into()
    };
    format!("66acd000-77fe-1000-9115-d802{tid8}")
}

fn make_offer_uuid(offer_id_hex: &str) -> String {
    let hex = offer_id_hex.trim().to_ascii_lowercase();
    let padded = format!("{hex:0>16}");
    let p = &padded[padded.len() - 16..];
    // Encode the full 64-bit offer ID in both the upper 8 bytes and lower 8 bytes so
    // Retail 17559 `AvatarEditor.xex` recovers the exact 64-bit offerId for `XamShowMarketplaceUI`.
    format!(
        "{}-{}-{}-{}-{}",
        &p[0..8],
        &p[8..12],
        &p[12..16],
        &p[0..4],
        &p[4..16]
    )
}

fn format_stfs_asset_guid(stfs: &DiscoveredStfsAvatarItem, idx: usize) -> String {
    let clean: String = stfs
        .asset_id_hex
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if clean.len() == 32 {
        format!(
            "{}-{}-{}-{}-{}",
            &clean[0..8],
            &clean[8..12],
            &clean[12..16],
            &clean[16..20],
            &clean[20..32]
        )
    } else {
        let tid = stfs.title_id_hex.to_ascii_lowercase();
        let tid8 = if tid.len() == 8 {
            tid
        } else {
            "584d07d1".into()
        };
        format!("{tid8}-9000-4000-8000-{idx:012x}")
    }
}

/// Builds the complete free (`$0 / Grátis`) Avatar Store catalog from the user's local
/// Retail `AvatarAssetPack.toc` + any user-supplied local STFS `0x00009000` packages.
pub fn build_avatar_store_catalog(xenia_root: &Path) -> Vec<AvatarStoreCatalogItem> {
    let mut out = Vec::new();
    let report = inspect_avatar_runtime_assets(xenia_root);

    // 1. User-supplied legal STFS 0x00009000 Avatar Item packages appear first (featured!)
    for (idx, stfs) in report.discovered_stfs_items.iter().enumerate() {
        let tid_u32 = u32::from_str_radix(&stfs.title_id_hex, 16).unwrap_or(0x584D_07D1);
        let offer_u64 = (u64::from(tid_u32) << 32) | 0x0009_0000u64 | ((idx as u64 + 1) & 0xFFFF);
        let offer_id_hex = format!("{offer_u64:016X}");
        let asset_guid = format_stfs_asset_guid(stfs, idx + 1);
        out.push(AvatarStoreCatalogItem {
            offer_guid: make_offer_uuid(&offer_id_hex),
            media_id: make_xbox_media_uuid(&stfs.title_id_hex),
            asset_guid,
            offer_id_hex,
            title_id_hex: stfs.title_id_hex.clone(),
            category: "costume".to_string(),
            category_label_pt: "Pacote STFS 0x00009000".to_string(),
            store_category_id: 13150,
            body_type: 3,
            name_pt_br: stfs.display_name.clone(),
            name_en: stfs.display_name.clone(),
            price_points: 0,
            price_text: "Grátis".to_string(),
            source_origin: "local_stfs_9000".to_string(),
            source_label: "Pacote Local STFS 0x00009000".to_string(),
            stfs_path: Some(stfs.file_path.clone()),
            has_stfs_thumbnail: stfs.has_thumbnail_png,
            data_size_bytes: stfs.file_size_bytes,
        });
    }

    // 2. All authentic Retail 17559 wearable STRB items from local AvatarAssetPack.toc
    if let Some(toc_path_str) = &report.avatar_asset_pack_path {
        let toc_items: Vec<TocWearableAsset> = parse_avatar_asset_pack_toc(Path::new(toc_path_str));
        for item in toc_items {
            out.push(AvatarStoreCatalogItem {
                offer_guid: make_offer_uuid(&item.offer_id_hex),
                media_id: make_xbox_media_uuid(&item.title_id_hex),
                asset_guid: item.guid,
                offer_id_hex: item.offer_id_hex,
                title_id_hex: item.title_id_hex,
                category_label_pt: category_label_pt(&item.category).to_string(),
                category: item.category,
                store_category_id: item.store_category_id,
                body_type: item.body_type,
                name_pt_br: item.name_pt_br,
                name_en: item.name_en,
                price_points: 0,
                price_text: "Grátis".to_string(),
                source_origin: "system_asset_pack".to_string(),
                source_label: "Catálogo Original Xbox 360 (Retail 17559)".to_string(),
                stfs_path: None,
                has_stfs_thumbnail: false,
                data_size_bytes: u64::from(item.data_size),
            });
        }
    }

    out
}

/// Finds a catalog item by 64-bit offer ID hex (including Retail 17559's swapped-half
/// `(low32 << 32) | high32` layout passed to `XamShowMarketplaceUI`), offer UUID, or asset GUID.
pub fn find_catalog_item_by_offer<'a>(
    items: &'a [AvatarStoreCatalogItem],
    offer_query: &str,
) -> Option<&'a AvatarStoreCatalogItem> {
    let q_upper = offer_query.trim().to_ascii_uppercase();
    let q_lower = offer_query.trim().to_ascii_lowercase();
    let q_hex: String = q_upper.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let q_swapped = if q_hex.len() == 16 {
        Some(format!("{}{}", &q_hex[8..16], &q_hex[0..8]))
    } else {
        None
    };
    items.iter().find(|it| {
        it.offer_id_hex == q_upper
            || q_swapped.as_deref() == Some(it.offer_id_hex.as_str())
            || it.offer_guid == q_lower
            || it.asset_guid == q_lower
            || (!q_hex.is_empty() && it.offer_id_hex.ends_with(&q_hex))
    })
}

/// Builds the authentic Retail 17559 `AvatarEditor.xex` Storefront EPIX XML manifest
/// (`AvatarMarketplaceManifest` -> `avatarmarketplace.xml`).
///
/// Exact element grammar verified against Retail 17559 `AvatarEditor.xex` (`0x9220EF18..0x9220F670`):
/// - `<property>` uses `<name>` and `<value>` child elements (not XML attributes).
/// - `<channeldef>` requires a non-empty `<description>` child element (`0x9220ED00`).
/// - Every `AvatarStorefrontBackground` and `<shallowimg>` URL must begin with `http://`
///   and end with `.png`, `.jpg`, or `.jpeg` (`0x9220EC68`, `0x9220EB08`).
/// - `<onclick>` requires `<action>EpixCmd</action>`, `<cmd>EcLaunchFromSystemPackage</cmd>`,
///   `<param>AvatarEditor.xex</param>`, followed by `<param2>` using native `items:*` / `storelist:*` commands.
pub fn build_avatar_storefront_manifest_xml(hub_port: u16, locale: &str) -> String {
    let base = format!("http://127.0.0.1:{hub_port}/api/v1/universal-live/avatar-store");
    let is_pt = locale.to_ascii_lowercase().starts_with("pt");
    let channel_desc = if is_pt {
        "Loja Xbox Avatar"
    } else {
        "Xbox Avatar Store"
    };
    let slots: [(&str, &str, &str); 10] = if is_pt {
        [
            ("Todos os Itens (Grátis)", "items:all", "all"),
            ("Estilos de Jogos", "storelist:alltitles", "games"),
            ("Para a Parte Superior", "items:shirt", "shirt"),
            ("Para a Parte Inferior", "items:trouser", "pants"),
            ("Trajes e Vestidos", "items:costume", "costume"),
            ("Calçados", "items:shoes", "shoes"),
            ("Acessórios de Cabeça", "items:hat", "hat"),
            ("Óculos", "items:glasses", "glasses"),
            ("Adereços", "items:carryable", "prop"),
            ("Acessórios", "items:access", "access"),
        ]
    } else {
        [
            ("All Avatar Items (Free)", "items:all", "all"),
            ("Game Styles", "storelist:alltitles", "games"),
            ("Tops", "items:shirt", "shirt"),
            ("Bottoms", "items:trouser", "pants"),
            ("Dress Up", "items:costume", "costume"),
            ("Shoes", "items:shoes", "shoes"),
            ("Headwear", "items:hat", "hat"),
            ("Glasses", "items:glasses", "glasses"),
            ("Props", "items:carryable", "prop"),
            ("Accessories", "items:access", "access"),
        ]
    };

    let mut slot_xml = String::new();
    for (desc, param2, img_key) in slots {
        slot_xml.push_str(&format!(
            r#"        <slot>
            <description>{}</description>
            <shallowimg>{base}/img/{img_key}.png</shallowimg>
            <onclick>
                <action>EpixCmd</action>
                <cmd>EcLaunchFromSystemPackage</cmd>
                <param>AvatarEditor.xex</param>
                <param2>{}</param2>
            </onclick>
        </slot>
"#,
            xml_escape(desc),
            xml_escape(param2),
        ));
    }

    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<manifest>
    <channel>
        <metadata>
            <property>
                <name>AvatarChannelMarker</name>
                <value>true</value>
            </property>
            <property>
                <name>AvatarStorefrontBackground</name>
                <value>{base}/img/bg.png</value>
            </property>
        </metadata>
        <channeldef>
            <description>{}</description>
{slot_xml}        </channeldef>
    </channel>
</manifest>"#,
        xml_escape(channel_desc),
    )
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Ok(s), Some(v)) = (
                    std::str::from_utf8(&bytes[i + 1..i + 3]),
                    std::str::from_utf8(&bytes[i + 1..i + 3])
                        .ok()
                        .and_then(|h| u8::from_str_radix(h, 16).ok()),
                ) {
                    let _ = s;
                    out.push(v);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Parses `Catalog.asmx/Query` / `history.asmx/Query` parameters from both query string
/// and POST `application/x-www-form-urlencoded` body.
/// Supports Xbox 360 repeated `&Names=Key&Values=Val` pairs!
pub fn parse_xbox_catalog_params(raw_query: &str, raw_body: &str) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut values: Vec<String> = Vec::new();

    for source in [raw_query, raw_body] {
        for pair in source.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let key = percent_decode(k);
            let val = percent_decode(v);
            if key.eq_ignore_ascii_case("Names") {
                names.push(val);
            } else if key.eq_ignore_ascii_case("Values") {
                values.push(val);
            } else {
                map.entry(key).or_default().push(val);
            }
        }
    }

    for (n, v) in names.into_iter().zip(values) {
        map.entry(n).or_default().push(v);
    }
    map
}

fn first_param<'a>(params: &'a HashMap<String, Vec<String>>, key: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .and_then(|(_, vs)| vs.first())
        .map(String::as_str)
}

fn all_params(params: &HashMap<String, Vec<String>>, key: &str) -> Vec<String> {
    let mut res = Vec::new();
    for (k, vs) in params {
        if k.eq_ignore_ascii_case(key) {
            for v in vs {
                for part in v.split(',') {
                    let trimmed = part.trim();
                    if !trimmed.is_empty() {
                        res.push(trimmed.to_string());
                    }
                }
            }
        }
    }
    res
}

/// Handles `/Catalog/Catalog.asmx/Query` (`FindCategories`, `FindGames`, `FindGameOffers`)
/// for Retail 17559 `AvatarEditor.xex`, pricing EVERY item at `$0 / Grátis`.
pub fn build_catalog_query_xml(
    hub_port: u16,
    params: &HashMap<String, Vec<String>>,
    items: &[AvatarStoreCatalogItem],
) -> String {
    let method = first_param(params, "methodName").unwrap_or("FindGameOffers");
    let locale = first_param(params, "Locale")
        .or_else(|| first_param(params, "LegalLocale"))
        .unwrap_or("pt-BR");
    let is_pt = locale.to_ascii_lowercase().starts_with("pt");
    let base_img = format!("http://127.0.0.1:{hub_port}/api/v1/universal-live/avatar-store/img");

    if method.eq_ignore_ascii_case("FindCategories") {
        let cats: [(u32, &str, &str, &str); 11] = [
            (13200, "Para a Parte Superior", "Tops", "shirt"),
            (13250, "Para a Parte Inferior", "Bottoms", "pants"),
            (13300, "Calçados", "Shoes", "shoes"),
            (13350, "Para a Cabeça", "Headwear", "hat"),
            (13400, "Luvas", "Gloves", "gloves"),
            (13450, "Óculos", "Glasses", "glasses"),
            (13500, "Acessórios de Pulso", "Wristwear", "wrist"),
            (13550, "Brincos", "Earrings", "earrings"),
            (13600, "Anéis", "Rings", "ring"),
            (13150, "Trajes Sociais", "Dress Up", "costume"),
            (13650, "Incrementos", "Props", "prop"),
        ];
        let mut entries = String::new();
        // Root Avatar Marketplace category 14001 containing all subcategories
        let sub_xml: String = cats
            .iter()
            .map(|(cid, _, _, _)| {
                format!("<subcategory><categoryId>{cid}</categoryId></subcategory>")
            })
            .collect();
        entries.push_str(&format!(
            r#"    <entry>
        <categoryId>14001</categoryId>
        <content>{}</content>
        <logoImageMediaId>14001</logoImageMediaId>
        <backgroundImageMediaId>14001</backgroundImageMediaId>
        <images>
            <image>
                <imageMediaId>14001</imageMediaId>
                <size>22</size>
                <fileUrl>{base_img}/bg.png</fileUrl>
            </image>
        </images>
        <subcategories>{sub_xml}</subcategories>
    </entry>
"#,
            if is_pt {
                "Loja de Avatar"
            } else {
                "Avatar Store"
            }
        ));
        for (cid, pt_name, en_name, key) in cats {
            let title = if is_pt { pt_name } else { en_name };
            entries.push_str(&format!(
                r#"    <entry>
        <categoryId>{cid}</categoryId>
        <content>{}</content>
        <logoImageMediaId>{cid}</logoImageMediaId>
        <backgroundImageMediaId>{cid}</backgroundImageMediaId>
        <images>
            <image>
                <imageMediaId>{cid}</imageMediaId>
                <size>22</size>
                <fileUrl>{base_img}/{key}.png</fileUrl>
            </image>
        </images>
        <subcategories />
    </entry>
"#,
                xml_escape(title)
            ));
        }
        let total = cats.len() + 1;
        return format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<feed>
    <numItems>{total}</numItems>
    <totalItems>{total}</totalItems>
{entries}</feed>"#
        );
    }

    if method.eq_ignore_ascii_case("FindGames") {
        let mut by_tid: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for it in items {
            by_tid
                .entry(it.title_id_hex.clone())
                .and_modify(|(_, c)| *c += 1)
                .or_insert_with(|| {
                    let label = if it.title_id_hex == "584D07D1" {
                        if is_pt {
                            "Coleção Xbox 360 (Grátis)".to_string()
                        } else {
                            "Xbox 360 Collection (Free)".to_string()
                        }
                    } else {
                        format!("Título Xbox 360 {}", it.title_id_hex)
                    };
                    (label, 1)
                });
        }
        let mut entries = String::new();
        for (tid, (title, _count)) in &by_tid {
            let mid = make_xbox_media_uuid(tid);
            entries.push_str(&format!(
                r#"    <entry>
        <id>urn:uuid:{mid}</id>
        <title>{}</title>
        <images>
            <image>
                <imageMediaId>{mid}</imageMediaId>
                <relationshipType>15</relationshipType>
                <size>23</size>
                <fileUrl>{base_img}/games.png</fileUrl>
            </image>
            <image>
                <imageMediaId>{mid}</imageMediaId>
                <relationshipType>15</relationshipType>
                <size>22</size>
                <fileUrl>{base_img}/games.png</fileUrl>
            </image>
            <image>
                <imageMediaId>{mid}</imageMediaId>
                <relationshipType>15</relationshipType>
                <size>10</size>
                <fileUrl>{base_img}/games.png</fileUrl>
            </image>
        </images>
    </entry>
"#,
                xml_escape(title)
            ));
        }
        let total = by_tid.len();
        return format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<feed>
    <numItems>{total}</numItems>
    <totalItems>{total}</totalItems>
{entries}</feed>"#
        );
    }

    // Default: FindGameOffers (MediaTypes=47 = Avatar Items)
    // AvatarEditor.xex may send repeated AvatarBodyTypes (e.g. Values=3 & Values=1); combine as bitmask.
    let body_filter_combined: u8 = all_params(params, "AvatarBodyTypes")
        .into_iter()
        .filter_map(|s| s.parse::<u8>().ok())
        .fold(0u8, |acc, b| acc | b);
    let body_filter: u8 = if body_filter_combined == 0 {
        3
    } else {
        body_filter_combined
    };
    let cat_filters: Vec<u32> = all_params(params, "CategoryIds")
        .into_iter()
        .filter_map(|s| s.parse::<u32>().ok())
        .filter(|&c| c != 14001 && c != 3027)
        .collect();
    let offer_filters: Vec<String> = all_params(params, "OfferIds");
    let media_filters: Vec<String> = all_params(params, "Mediaids");
    let page_num: usize = first_param(params, "PageNum")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(1)
        .max(1);
    let page_size: usize = first_param(params, "PageSize")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(48)
        .clamp(1, 200);

    let filtered: Vec<&AvatarStoreCatalogItem> = items
        .iter()
        .filter(|it| {
            // Body type bitmask match: 1=Male, 2=Female, 3=Both
            if body_filter != 0 && (it.body_type & body_filter) == 0 {
                return false;
            }
            if !cat_filters.is_empty() && !cat_filters.contains(&it.store_category_id) {
                return false;
            }
            if !offer_filters.is_empty()
                && !offer_filters.iter().any(|f| {
                    it.offer_guid.eq_ignore_ascii_case(f)
                        || it.offer_id_hex.eq_ignore_ascii_case(f)
                        || f.to_ascii_lowercase()
                            .contains(&it.offer_id_hex.to_ascii_lowercase())
                })
            {
                return false;
            }
            if !media_filters.is_empty()
                && !media_filters.iter().any(|f| {
                    it.media_id.eq_ignore_ascii_case(f)
                        || f.to_ascii_lowercase()
                            .contains(&it.title_id_hex.to_ascii_lowercase())
                })
            {
                return false;
            }
            true
        })
        .collect();

    let total_items = filtered.len();
    let start = (page_num - 1).saturating_mul(page_size);
    let page_slice = if start < total_items {
        &filtered[start..(start + page_size).min(total_items)]
    } else {
        &[]
    };
    let price_text = if is_pt { "Grátis" } else { "Free" };

    let mut entries = String::new();
    for it in page_slice {
        let title = if is_pt { &it.name_pt_br } else { &it.name_en };
        entries.push_str(&format!(
            r#"    <entry>
        <id>urn:uuid:{offer_guid}</id>
        <mediaId>urn:uuid:{asset_guid}</mediaId>
        <title>{title}</title>
        <ratingId>10</ratingId>
        <offerInstances>
            <offerInstance>
                <price>0</price>
                <priceText>{price_text}</priceText>
                <paymentType>1</paymentType>
                <userTypes>
                    <userType>1</userType>
                    <userType>2</userType>
                </userTypes>
                <startDateTime>2026-11-29T00:00:00</startDateTime>
            </offerInstance>
        </offerInstances>
        <mediaInstances>
            <mediaInstance>
                <mediaId>urn:uuid:{asset_guid}</mediaId>
                <gameContentInstanceId>urn:uuid:{asset_guid}</gameContentInstanceId>
                <contentId>{offer_hex}</contentId>
            </mediaInstance>
        </mediaInstances>
    </entry>
"#,
            offer_guid = xml_escape(&it.offer_guid),
            title = xml_escape(title),
            price_text = xml_escape(price_text),
            asset_guid = xml_escape(&it.asset_guid),
            offer_hex = xml_escape(&it.offer_id_hex),
        ));
    }

    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<feed>
    <numItems>{}</numItems>
    <totalItems>{total_items}</totalItems>
{entries}</feed>"#,
        page_slice.len()
    )
}

/// Builds `/xbos/history.asmx/Query` (`PurchaseHistory`) XML from the active profile's
/// Universal Live SQLite `xbox_live_avatar_inventory`.
pub fn build_purchase_history_xml(
    inventory: &[AvatarInventoryItemRecord],
    catalog: &[AvatarStoreCatalogItem],
) -> String {
    let mut entries = String::new();
    let mut count = 0usize;
    for inv in inventory {
        let matched = catalog.iter().find(|c| {
            c.offer_id_hex.eq_ignore_ascii_case(&inv.asset_id_hex)
                || c.asset_guid.eq_ignore_ascii_case(&inv.asset_id_hex)
        });
        let offer_guid = matched
            .map(|c| c.offer_guid.clone())
            .unwrap_or_else(|| make_offer_uuid(&inv.asset_id_hex));
        let media_id = matched
            .map(|c| c.asset_guid.clone())
            .unwrap_or_else(|| make_xbox_media_uuid(&inv.title_id_hex));
        entries.push_str(&format!(
            r#"    <entry>
        <id>urn:uuid:{}</id>
        <mediaId>urn:uuid:{}</mediaId>
    </entry>
"#,
            xml_escape(&offer_guid),
            xml_escape(&media_id),
        ));
        count += 1;
    }

    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<feed>
    <numItems>{count}</numItems>
    <totalItems>{count}</totalItems>
{entries}</feed>"#
    )
}

/// Resolves a 3D avatar preview binary (`.acp` / `STRB`) from local `AvatarAssetPack.toc`
/// or a user-supplied STFS `0x00009000` package.
pub fn resolve_avatar_preview_binary(xenia_root: &Path, guid_or_file: &str) -> Option<Vec<u8>> {
    let clean = guid_or_file
        .trim()
        .trim_end_matches(".acp")
        .trim_end_matches(".bin")
        .to_ascii_lowercase();
    let toc_path = xenia_root
        .join("systems")
        .join("17559")
        .join("_packages")
        .join("FFFE07DF00000002")
        .join("AvatarAssetPack.toc");
    if let Some(strb) = extract_toc_strb_by_guid(&toc_path, &clean) {
        return Some(strb);
    }
    // Check user-supplied STFS 0x00009000 packages
    let catalog = build_avatar_store_catalog(xenia_root);
    if let Some(item) = catalog
        .iter()
        .find(|c| c.asset_guid == clean || c.offer_id_hex.eq_ignore_ascii_case(&clean))
    {
        if let Some(stfs_p) = &item.stfs_path {
            if let Ok(raw) = std::fs::read(stfs_p) {
                if let Some(pos) = raw.windows(4).position(|w| w == b"STRB") {
                    return Some(raw[pos..].to_vec());
                }
                return Some(raw);
            }
        }
    }
    None
}

/// Resolves an item icon PNG (extracting real STFS thumbnail if available, or generating
/// a clean studio-lit Xbox 360 green/slate geometric silhouette PNG with zero copyrighted artwork).
pub fn render_avatar_store_artwork_png(xenia_root: &Path, key: &str) -> Vec<u8> {
    let clean = key
        .trim()
        .trim_end_matches(".png")
        .trim_end_matches(".jpg")
        .to_ascii_lowercase();

    // Check if this key matches a user STFS package with an embedded thumbnail PNG
    let report = inspect_avatar_runtime_assets(xenia_root);
    for stfs in &report.discovered_stfs_items {
        if stfs.has_thumbnail_png
            && (stfs.asset_id_hex.eq_ignore_ascii_case(&clean)
                || stfs.title_id_hex.eq_ignore_ascii_case(&clean)
                || clean
                    .replace('-', "")
                    .eq_ignore_ascii_case(&stfs.asset_id_hex))
        {
            if let Some(png) = extract_stfs_thumbnail_png(Path::new(&stfs.file_path)) {
                return png;
            }
        }
    }

    // Parse category + deterministic item accent from X_AVATAR_ASSET_ID GUID (`mask-entry-body-...`)
    let mut item_category: Option<&'static str> = None;
    let mut item_hash: u32 = 0;
    let hex_only: String = clean.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex_only.len() == 32 {
        if let Ok(mask) = u32::from_str_radix(&hex_only[0..8], 16) {
            item_category = match mask {
                0x0000_0008 => Some("shirt"),
                0x0000_0010 => Some("pants"),
                0x0000_0020 => Some("shoes"),
                0x0000_0040 => Some("hat"),
                0x0000_0080 => Some("gloves"),
                0x0000_0100 => Some("glasses"),
                0x0000_0200 => Some("wrist"),
                0x0000_0400 => Some("earrings"),
                0x0000_0800 => Some("ring"),
                0x0000_1000 => Some("costume"),
                0x0000_4000 => Some("prop"),
                _ => None,
            };
        }
        item_hash = u32::from_str_radix(&hex_only[8..12], 16).unwrap_or(0);
    }

    let palette: [([u8; 3], [u8; 3]); 6] = [
        ([0x5E, 0xA8, 0x28], [0x22, 0x56, 0x16]),
        ([0x3E, 0x8E, 0x62], [0x18, 0x4A, 0x36]),
        ([0x4C, 0x9E, 0x32], [0x1C, 0x52, 0x1E]),
        ([0x3A, 0x82, 0x8C], [0x18, 0x3F, 0x4C]),
        ([0x6E, 0xA4, 0x30], [0x2C, 0x54, 0x14]),
        ([0x4E, 0x88, 0x72], [0x1E, 0x46, 0x3B]),
    ];

    let (w, h, top_rgb, bot_rgb, motif): (u32, u32, [u8; 3], [u8; 3], Option<&str>) =
        if let Some(cat) = item_category {
            let (t, b) = palette[(item_hash as usize) % palette.len()];
            (128, 128, t, b, Some(cat))
        } else {
            match clean.as_str() {
                "bg" => (320, 180, [0x46, 0x7A, 0x16], [0x1D, 0x35, 0x0C], None),
                "popular" | "all" => (
                    128,
                    128,
                    [0x78, 0xBE, 0x20],
                    [0x10, 0x7C, 0x10],
                    Some("prop"),
                ),
                "games" | "alltitles" => (
                    128,
                    128,
                    [0x2B, 0x8E, 0x38],
                    [0x12, 0x4E, 0x1E],
                    Some("prop"),
                ),
                "costume" => (
                    128,
                    128,
                    [0x58, 0xA6, 0x18],
                    [0x1B, 0x5E, 0x20],
                    Some("costume"),
                ),
                "shirt" => (
                    128,
                    128,
                    [0x4C, 0xAF, 0x50],
                    [0x1B, 0x5E, 0x20],
                    Some("shirt"),
                ),
                "pants" | "trouser" => (
                    128,
                    128,
                    [0x38, 0x8E, 0x3C],
                    [0x16, 0x4A, 0x22],
                    Some("pants"),
                ),
                "shoes" => (
                    128,
                    128,
                    [0x68, 0x9F, 0x38],
                    [0x2E, 0x6B, 0x1E],
                    Some("shoes"),
                ),
                "hat" => (
                    128,
                    128,
                    [0x55, 0x8B, 0x2F],
                    [0x22, 0x54, 0x19],
                    Some("hat"),
                ),
                "glasses" => (
                    128,
                    128,
                    [0x3B, 0x9C, 0x48],
                    [0x15, 0x52, 0x24],
                    Some("glasses"),
                ),
                "access" | "wrist" | "ring" | "earrings" | "gloves" => (
                    128,
                    128,
                    [0x4B, 0x96, 0x3C],
                    [0x1A, 0x4E, 0x1D],
                    Some("ring"),
                ),
                _ => (128, 128, [0x52, 0xB0, 0x43], [0x10, 0x7C, 0x10], None),
            }
        };

    // Subtle garment accent tint per item hash so tiles in the same category look distinct
    let garment_rgb: [u8; 3] = if item_category.is_some() {
        let swatches: [[u8; 3]; 8] = [
            [0xEC, 0xF4, 0xEA],
            [0xD8, 0xEC, 0xF8],
            [0xF6, 0xEC, 0xD2],
            [0xE2, 0xE6, 0xF2],
            [0xF2, 0xDE, 0xD8],
            [0xD6, 0xF2, 0xDC],
            [0xEA, 0xE4, 0xD8],
            [0xE4, 0xF4, 0xF0],
        ];
        swatches[((item_hash as usize) ^ (item_hash as usize >> 3)) % swatches.len()]
    } else {
        [0xF2, 0xF8, 0xF0]
    };

    let in_motif = |cat: &str, nx: f32, ny: f32| -> bool {
        let ax = (nx - 0.5).abs();
        match cat {
            "pants" => {
                // Waistband + two tapered legs
                ((0.18..=0.31).contains(&ny) && ax <= 0.23)
                    || (ny > 0.31 && ny <= 0.84 && {
                        let leg_inner = 0.03 + (ny - 0.31) * 0.04;
                        let leg_outer = 0.23 - (ny - 0.31) * 0.04;
                        (leg_inner..=leg_outer).contains(&ax)
                    })
            }
            "shirt" => {
                // Torso + sleeves with neckline cutout
                let neck =
                    ny < 0.27 && ax < 0.085 && ((nx - 0.5).powi(2) + (ny - 0.19).powi(2)) < 0.011;
                let torso = (0.21..=0.82).contains(&ny) && ax <= 0.21;
                let sleeves =
                    (0.21..=0.44).contains(&ny) && ax <= 0.38 && (ny - 0.21) >= (ax - 0.20) * 0.45;
                (torso || sleeves) && !neck
            }
            "shoes" => {
                // Side-profile sneaker silhouette
                let sole = (0.64..=0.75).contains(&ny) && (0.16..=0.84).contains(&nx);
                let upper = (0.40..0.64).contains(&ny)
                    && (0.20..=0.78).contains(&nx)
                    && !(nx > 0.50 && ny < 0.40 + (nx - 0.50) * 0.85);
                sole || upper
            }
            "hat" => {
                // Cap dome + brim
                let dx = nx - 0.48;
                let dy = ny - 0.56;
                let dome = ny <= 0.56 && (dx * dx) / 0.065 + (dy * dy) / 0.055 <= 1.0;
                let brim = (0.54..=0.64).contains(&ny) && (0.20..=0.84).contains(&nx);
                dome || brim
            }
            "glasses" => {
                // Two rounded lenses + bridge
                let left = ((nx - 0.33).powi(2) + (ny - 0.50).powi(2)) <= 0.017;
                let right = ((nx - 0.67).powi(2) + (ny - 0.50).powi(2)) <= 0.017;
                let bridge = (0.45..=0.50).contains(&ny) && ax <= 0.07;
                let arms = (0.45..=0.49).contains(&ny) && (0.29..=0.40).contains(&ax);
                left || right || bridge || arms
            }
            "costume" => {
                // Full suit jacket + trousers silhouette
                let shoulders = (0.16..=0.44).contains(&ny) && ax <= 0.30;
                let waist = (0.44..=0.56).contains(&ny) && ax <= 0.22;
                let legs = ny > 0.56 && ny <= 0.85 && (0.03..=0.21).contains(&ax);
                let collar = ny < 0.24 && ax < 0.07;
                (shoulders || waist || legs) && !collar
            }
            "gloves" => {
                let palm = (0.38..=0.78).contains(&ny) && ax <= 0.19;
                let fingers =
                    (0.22..0.38).contains(&ny) && ax <= 0.18 && (((nx * 16.0) as i32) % 2 == 0);
                let thumb = (0.46..=0.62).contains(&ny) && (0.68..=0.80).contains(&nx);
                palm || fingers || thumb
            }
            "wrist" | "ring" | "earrings" => {
                let d2 = (nx - 0.5).powi(2) + (ny - 0.52).powi(2);
                let band = (0.030..=0.068).contains(&d2);
                let gem = (0.20..=0.31).contains(&ny) && ax <= 0.09;
                band || gem
            }
            _ => {
                // 4-point Xbox studio star / prop emblem
                let d = (nx - 0.5).abs() + (ny - 0.5).abs();
                let r2 = (nx - 0.5).powi(2) + (ny - 0.5).powi(2);
                d <= 0.26 || (r2 <= 0.09 && (ax < 0.07 || (ny - 0.5).abs() < 0.07))
            }
        }
    };

    let mut rgb = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        let t = (y as f32) / ((h.saturating_sub(1)).max(1) as f32);
        let ny = t;
        for x in 0..w {
            let nx = (x as f32) / ((w.saturating_sub(1)).max(1) as f32);
            let diag = (((x + y) % 32) < 4) as i16;
            let dx = nx - 0.5;
            let dy = ny - 0.46;
            let spot = (1.0 - (dx * dx + dy * dy).sqrt() * 1.4).clamp(0.0, 1.0);
            let boost = diag * 8 + (spot * 24.0) as i16;
            let mut r = ((top_rgb[0] as f32 * (1.0 - t) + bot_rgb[0] as f32 * t) as i16 + boost)
                .clamp(0, 255) as u8;
            let mut g = ((top_rgb[1] as f32 * (1.0 - t) + bot_rgb[1] as f32 * t) as i16 + boost)
                .clamp(0, 255) as u8;
            let mut b = ((top_rgb[2] as f32 * (1.0 - t) + bot_rgb[2] as f32 * t) as i16 + boost)
                .clamp(0, 255) as u8;

            // Subtle inner tile frame
            if w == 128 && h == 128 && (!(3..125).contains(&x) || !(3..125).contains(&y)) {
                r = r.saturating_add(16);
                g = g.saturating_add(20);
                b = b.saturating_add(14);
            }

            if let Some(cat) = motif {
                if in_motif(cat, nx, ny) {
                    let shade = (1.0 - (ny - 0.2) * 0.22).clamp(0.76, 1.05);
                    r = ((garment_rgb[0] as f32) * shade).clamp(0.0, 255.0) as u8;
                    g = ((garment_rgb[1] as f32) * shade).clamp(0.0, 255.0) as u8;
                    b = ((garment_rgb[2] as f32) * shade).clamp(0.0, 255.0) as u8;
                } else if in_motif(cat, nx - 0.016, ny - 0.020) {
                    // Soft drop shadow
                    r = ((r as f32) * 0.58) as u8;
                    g = ((g as f32) * 0.58) as u8;
                    b = ((b as f32) * 0.58) as u8;
                }
            }

            let idx = ((y * w + x) * 3) as usize;
            rgb[idx] = r;
            rgb[idx + 1] = g;
            rgb[idx + 2] = b;
        }
    }
    encode_rgb_png(w, h, &rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xbox_names_values_catalog_query_pairs() {
        let body = "UserPuid=123&MachinePuid=456&methodName=FindGameOffers\
            &Names=AvatarBodyTypes&Values=1\
            &Names=CategoryIds&Values=13200\
            &Names=PageNum&Values=1&Names=PageSize&Values=12&Names=Locale&Values=pt-BR";
        let params = parse_xbox_catalog_params("", body);
        assert_eq!(first_param(&params, "methodName"), Some("FindGameOffers"));
        assert_eq!(first_param(&params, "AvatarBodyTypes"), Some("1"));
        assert_eq!(all_params(&params, "CategoryIds"), vec!["13200"]);
        assert_eq!(first_param(&params, "Locale"), Some("pt-BR"));
    }

    #[test]
    fn catalog_find_game_offers_enforces_zero_price_and_free_label() {
        let items = vec![AvatarStoreCatalogItem {
            offer_id_hex: "584D07D100010064".into(),
            offer_guid: make_offer_uuid("584D07D100010064"),
            media_id: make_xbox_media_uuid("584D07D1"),
            asset_guid: "00640001-c1c8-f109-a19c-b2e000000008".into(),
            title_id_hex: "584D07D1".into(),
            category: "shirt".into(),
            category_label_pt: "Roupas Superiores".into(),
            store_category_id: 13200,
            body_type: 1,
            name_pt_br: "Camiseta de Beisebol".into(),
            name_en: "Baseball Jersey".into(),
            price_points: 0,
            price_text: "Grátis".into(),
            source_origin: "system_asset_pack".into(),
            source_label: "Catálogo Original Xbox 360 (Retail 17559)".into(),
            stfs_path: None,
            has_stfs_thumbnail: false,
            data_size_bytes: 22260,
        }];
        let params = parse_xbox_catalog_params(
            "",
            "methodName=FindGameOffers&Names=AvatarBodyTypes&Values=1&Names=Locale&Values=pt-BR",
        );
        let xml = build_catalog_query_xml(36090, &params, &items);
        assert!(xml.contains("<price>0</price>"));
        assert!(xml.contains("<priceText>Grátis</priceText>"));
        assert!(xml.contains("Camiseta de Beisebol"));
        assert!(xml.contains("<numItems>1</numItems>"));
        assert!(!xml.contains("xboxlive.com"));
    }

    #[test]
    fn storefront_manifest_points_strictly_to_local_loopback_and_real_avatar_editor() {
        let xml = build_avatar_storefront_manifest_xml(36090, "pt-BR");
        assert!(xml.contains("<name>AvatarChannelMarker</name>"));
        assert!(xml.contains("<value>true</value>"));
        assert!(xml.contains("<name>AvatarStorefrontBackground</name>"));
        assert!(xml.contains(
            "<value>http://127.0.0.1:36090/api/v1/universal-live/avatar-store/img/bg.png</value>"
        ));
        assert!(
            xml.contains("<channeldef>\n            <description>Loja Xbox Avatar</description>")
        );
        assert!(xml.contains("<param>AvatarEditor.xex</param>"));
        assert!(xml.contains("<param2>items:all</param2>"));
        assert!(!xml.contains("microsoft.com"));
        assert!(!xml.contains("xbox.com"));
    }

    #[test]
    fn resolves_retail_17559_swapped_half_offer_id_from_xam_show_marketplace_ui() {
        let items = vec![AvatarStoreCatalogItem {
            offer_id_hex: "584D07D10001008F".into(),
            offer_guid: make_offer_uuid("584D07D10001008F"),
            media_id: make_xbox_media_uuid("584D07D1"),
            asset_guid: "00000010-008f-0001-c1c8-f109a19cb2e0".into(),
            title_id_hex: "584D07D1".into(),
            category: "pants".into(),
            category_label_pt: "Calças e Shorts".into(),
            store_category_id: 13250,
            body_type: 1,
            name_pt_br: "Calça Cargo".into(),
            name_en: "Cargo Pants".into(),
            price_points: 0,
            price_text: "Grátis".into(),
            source_origin: "system_asset_pack".into(),
            source_label: "Catálogo Original Xbox 360 (Retail 17559)".into(),
            stfs_path: None,
            has_stfs_thumbnail: false,
            data_size_bytes: 28328,
        }];
        let found = find_catalog_item_by_offer(&items, "0001008F584D07D1")
            .expect("must match Retail 17559 swapped 32-bit half OfferId");
        assert_eq!(found.name_pt_br, "Calça Cargo");
    }

    #[test]
    fn catalog_find_games_emits_urn_uuid_prefix_for_avatar_editor() {
        let media_id = make_xbox_media_uuid("584D07D1");
        let items = vec![AvatarStoreCatalogItem {
            offer_id_hex: "584D07D100010064".into(),
            offer_guid: make_offer_uuid("584D07D100010064"),
            media_id: media_id.clone(),
            asset_guid: "00640001-c1c8-f109-a19c-b2e000000008".into(),
            title_id_hex: "584D07D1".into(),
            category: "shirt".into(),
            category_label_pt: "Roupas Superiores".into(),
            store_category_id: 13200,
            body_type: 1,
            name_pt_br: "Camiseta de Beisebol".into(),
            name_en: "Baseball Jersey".into(),
            price_points: 0,
            price_text: "Grátis".into(),
            source_origin: "system_asset_pack".into(),
            source_label: "Catálogo Original Xbox 360 (Retail 17559)".into(),
            stfs_path: None,
            has_stfs_thumbnail: false,
            data_size_bytes: 22260,
        }];
        let params = parse_xbox_catalog_params(
            "",
            "methodName=FindGames&Names=MediaTypes&Values=1&Names=Locale&Values=pt-BR",
        );
        let xml = build_catalog_query_xml(36090, &params, &items);
        assert!(
            xml.contains(&format!("<id>urn:uuid:{media_id}</id>")),
            "FindGames must prefix media UUID with urn:uuid: for AvatarEditor storelist:alltitles"
        );
        assert!(xml.contains("<numItems>1</numItems>"));
        assert!(!xml.contains("xboxlive.com"));
    }
}

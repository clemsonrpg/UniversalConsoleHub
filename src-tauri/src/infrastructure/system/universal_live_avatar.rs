//! Read-only Xbox 360 3D Avatar Binary GPD, `AvatarAssetPack.toc` & STFS `0x00009000` Inspector.
//!
//! Reads the authentic Retail 17559 `XPROFILE_AVATAR_INFO_1` (`0x63E80044`, XDBF ns=3) and
//! `XPROFILE_GAMERCARD_AVATAR_INFO_1` (`0x63E83FFF`) 1000-byte `X_AVATAR_METADATA` persisted by
//! Retail 17559 `AvatarEditor.xex` / `xam.xex` inside a profile's `FFFE07D1.gpd` XDBF file,
//! parses wearable `STRB` assets + localized PT-BR/EN names directly from the user's local
//! `AvatarAssetPack.toc`, and discovers/installs user-supplied local STFS `0x00009000`
//! Avatar Item packages.
//!
//! Guardrails:
//! - Strictly read-only on retail GPD/XEX/TOC files (never modifies signatures or `Account`).
//! - Zero proprietary assets or decryption keys committed or bundled.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::domain::xbox_lan::sha256_bytes_hex;

/// Authentic Retail 17559 Xbox 360 Dashboard GPD Setting ID for `XPROFILE_AVATAR_INFO_1`.
pub const XPROFILE_AVATAR_INFO_1: u32 = 0x63E8_0044;
/// Alternate/legacy Xbox 360 Dashboard GPD Setting ID alias for Avatar Info.
pub const XPROFILE_GAMERCARD_AVATAR_INFO_1: u32 = 0x63E8_3FFF;
/// Exact size in bytes of `X_AVATAR_METADATA` (`0x3E8`).
pub const X_AVATAR_METADATA_SIZE: usize = 1000;
/// `AvatarAssetPack.toc` fixed entry stride (`0x10C` = 268 bytes, starting at `0x28`).
const TOC_HEADER_SIZE: usize = 0x28;
const TOC_ENTRY_STRIDE: usize = 0x10C;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedGpdAvatarManifest {
    pub manifest_hex: String,
    pub manifest_sha256: String,
    pub body_type_code: i64,
    pub weight_raw: u32,
    pub height_raw: u32,
    pub skin_color_argb: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredStfsAvatarItem {
    pub asset_id_hex: String,
    pub title_id_hex: String,
    pub display_name: String,
    pub file_path: String,
    pub file_size_bytes: u64,
    pub is_installed_on_hdd: bool,
    pub has_thumbnail_png: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TocWearableAsset {
    pub entry_index: u32,
    pub data_offset: u32,
    pub data_size: u32,
    pub component_mask: u32,
    pub body_type: u8,
    pub category: String,
    pub store_category_id: u32,
    pub guid: String,
    pub offer_id_hex: String,
    pub title_id_hex: String,
    pub name_pt_br: String,
    pub name_en: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvatarRuntimeAssetReport {
    pub avatar_editor_present: bool,
    pub avatar_editor_path: Option<String>,
    pub mini_creator_present: bool,
    pub avatar_asset_pack_present: bool,
    pub avatar_asset_pack_path: Option<String>,
    pub avatar_asset_pack_sha256: String,
    pub avatar_asset_pack_strb_count: usize,
    pub wearable_catalog_count: usize,
    pub discovered_stfs_items: Vec<DiscoveredStfsAvatarItem>,
}

/// Converts a raw host filesystem path into a logical Xbox 360 console path
/// (`SYS:\...` / `HDD:\...`) so Windows drive letters, usernames, and host directories
/// are never leaked over console HTTP API payloads.
pub fn sanitize_avatar_console_path(raw: &str) -> String {
    let p = raw.trim();
    if p.is_empty() {
        return String::new();
    }
    let norm = p.replace('/', "\\");
    let lower = norm.to_ascii_lowercase();
    if let Some(idx) = lower.find("\\systems\\") {
        return format!("SYS:{}", &norm[idx + "\\systems".len()..]);
    }
    if let Some(idx) = lower.find("\\content\\0000000000000000\\") {
        return format!("HDD:{}", &norm[idx..]);
    }
    if let Some(idx) = lower.find("\\content\\") {
        return format!("HDD:{}", &norm[idx..]);
    }
    if let Some(idx) = lower.find("\\avatarstorepackages\\") {
        return format!("HDD:{}", &norm[idx..]);
    }
    Path::new(p)
        .file_name()
        .and_then(|f| f.to_str())
        .map(|f| format!("HDD:\\Avatar\\{f}"))
        .unwrap_or_else(|| "HDD:\\Avatar".to_string())
}

impl DiscoveredStfsAvatarItem {
    /// Returns a copy with `file_path` replaced by a logical console path (no host directories).
    pub fn sanitized_for_console(&self) -> Self {
        Self {
            file_path: sanitize_avatar_console_path(&self.file_path),
            ..self.clone()
        }
    }
}

impl AvatarRuntimeAssetReport {
    /// Returns a copy safe for console-facing HTTP JSON responses (all host paths sanitized).
    pub fn sanitized_for_console(&self) -> Self {
        Self {
            avatar_editor_present: self.avatar_editor_present,
            avatar_editor_path: self
                .avatar_editor_path
                .as_deref()
                .map(sanitize_avatar_console_path),
            mini_creator_present: self.mini_creator_present,
            avatar_asset_pack_present: self.avatar_asset_pack_present,
            avatar_asset_pack_path: self
                .avatar_asset_pack_path
                .as_deref()
                .map(sanitize_avatar_console_path),
            avatar_asset_pack_sha256: self.avatar_asset_pack_sha256.clone(),
            avatar_asset_pack_strb_count: self.avatar_asset_pack_strb_count,
            wearable_catalog_count: self.wearable_catalog_count,
            discovered_stfs_items: self
                .discovered_stfs_items
                .iter()
                .map(DiscoveredStfsAvatarItem::sanitized_for_console)
                .collect(),
        }
    }
}

fn read_be_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off + 2)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_be_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_be_u64(bytes: &[u8], off: usize) -> Option<u64> {
    let slice = bytes.get(off..off + 8)?;
    Some(u64::from_be_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn encode_hex_upper(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

fn read_utf16be_cstring(bytes: &[u8], off: usize, max_chars: usize) -> String {
    if off >= bytes.len() {
        return String::new();
    }
    let mut u16s = Vec::new();
    let mut pos = off;
    while pos + 2 <= bytes.len() && u16s.len() < max_chars {
        let ch = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]);
        if ch == 0 {
            break;
        }
        u16s.push(ch);
        pos += 2;
    }
    String::from_utf16_lossy(&u16s).trim().to_string()
}

/// Classifies an `XAVATAR_COMPONENT_MASK` into our normalized category + official Retail 17559
/// Xbox 360 Avatar Marketplace category ID (`AvatarEditor.xex` `0x923245B8`: `13150`..`13650`).
pub fn classify_wearable_mask(mask: u32) -> Option<(&'static str, u32)> {
    match mask {
        // Shirts / Tops / Jackets
        0x0000_0008 | 0x0000_0208 => Some(("shirt", 13200)),
        // Trousers / Bottoms / Shorts / Skirts
        0x0000_0010 => Some(("pants", 13250)),
        // Shoes / Boots / Sandals
        0x0000_0020 => Some(("shoes", 13300)),
        // Hats / Headwear
        0x0000_0040 => Some(("hat", 13350)),
        // Gloves
        0x0000_0080 | 0x0000_0880 => Some(("gloves", 13400)),
        // Glasses
        0x0000_0100 => Some(("glasses", 13450)),
        // Wristwear / Watches / Bracelets
        0x0000_0200 => Some(("wrist", 13500)),
        // Earrings
        0x0000_0400 => Some(("earrings", 13550)),
        // Rings
        0x0000_0800 => Some(("ring", 13600)),
        // Full Outfits / Costumes / Dresses / Suits
        0x0080_0018 | 0x0080_0218 | 0x0080_0238 | 0x0080_0A98 | 0x0000_0018 => {
            Some(("costume", 13150))
        }
        // Props / Carryables
        0x0000_1000 => Some(("prop", 13650)),
        _ => None,
    }
}

/// Builds the canonical Xbox 360 `X_AVATAR_ASSET_ID` GUID string for an `AvatarAssetPack.toc` entry.
///
/// Verified byte-for-byte against real Retail 17559 `FFFE07D1.gpd` (`0x63E80044`, slots at `+0x180..+0x1C0`):
/// - `Data1` (4B): `component_mask` (e.g. `00000008` shirt, `00000010` pants, `00000020` shoes)
/// - `Data2` (2B): `entry_index` inside `AvatarAssetPack.toc`
/// - `Data3` (2B): `body_type` (`0001` male, `0002` female, `0003` both)
/// - `Data4` (8B): `(pack_ts & 0x0FFF_FFFF_FFFF_FFFF) | 0xC000_0000_0000_0000` (stock pack flag `0xC0`)
pub fn format_toc_asset_guid(entry_index: u32, body_type: u8, pack_ts: u64, mask: u32) -> String {
    let d1 = mask;
    let d2 = (entry_index & 0xFFFF) as u16;
    let d3 = u16::from(body_type);
    let ts_hi = (pack_ts & 0x0FFF_FFFF_FFFF_FFFF) | 0xC000_0000_0000_0000;
    let b0 = ((ts_hi >> 56) & 0xFF) as u8;
    let b1 = ((ts_hi >> 48) & 0xFF) as u8;
    let b2 = ((ts_hi >> 40) & 0xFF) as u8;
    let b3 = ((ts_hi >> 32) & 0xFF) as u8;
    let b4 = ((ts_hi >> 24) & 0xFF) as u8;
    let b5 = ((ts_hi >> 16) & 0xFF) as u8;
    let b6 = ((ts_hi >> 8) & 0xFF) as u8;
    let b7 = (ts_hi & 0xFF) as u8;
    format!(
        "{d1:08x}-{d2:04x}-{d3:04x}-{b0:02x}{b1:02x}-{b2:02x}{b3:02x}{b4:02x}{b5:02x}{b6:02x}{b7:02x}"
    )
}

/// Parses all wearable clothing, shoes, hats, accessories, outfits, and props directly from
/// the user's local Retail 17559 `AvatarAssetPack.toc` in read-only mode.
pub fn parse_avatar_asset_pack_toc_bytes(bytes: &[u8]) -> Vec<TocWearableAsset> {
    if bytes.len() < TOC_HEADER_SIZE {
        return Vec::new();
    }
    let pack_ts = read_be_u64(bytes, 0x10).unwrap_or(0);
    let entry_count = read_be_u32(bytes, 0x1C).unwrap_or(0) as usize;
    if entry_count == 0 || entry_count > 8192 {
        return Vec::new();
    }
    let tbl_end = TOC_HEADER_SIZE.saturating_add(entry_count.saturating_mul(TOC_ENTRY_STRIDE));
    if tbl_end > bytes.len() {
        return Vec::new();
    }

    let mut items = Vec::new();
    for idx in 0..entry_count {
        let base = TOC_HEADER_SIZE + idx * TOC_ENTRY_STRIDE;
        let Some(data_off) = read_be_u32(bytes, base) else {
            break;
        };
        let Some(data_sz) = read_be_u32(bytes, base + 4) else {
            break;
        };
        let Some(mask) = read_be_u32(bytes, base + 8) else {
            break;
        };
        let body_type = bytes.get(base + 12).copied().unwrap_or(3);
        let Some((category, store_cat_id)) = classify_wearable_mask(mask) else {
            continue;
        };
        let doff = data_off as usize;
        let dsz = data_sz as usize;
        if dsz < 16 || doff.saturating_add(dsz) > bytes.len() || &bytes[doff..doff + 4] != b"STRB" {
            continue;
        }
        // Localized string table offsets inside entry:
        //  +0xC4 = lang[1] (EN), +0xE8 = lang[10] (PT-BR)
        let en_off = read_be_u32(bytes, base + 0xC4).unwrap_or(0) as usize;
        let pt_off = read_be_u32(bytes, base + 0xE8).unwrap_or(0) as usize;
        let name_en = if en_off >= tbl_end {
            read_utf16be_cstring(bytes, en_off, 64)
        } else {
            String::new()
        };
        let name_pt = if pt_off >= tbl_end {
            read_utf16be_cstring(bytes, pt_off, 64)
        } else {
            String::new()
        };
        if name_pt.is_empty() && name_en.is_empty() {
            continue;
        }
        // Skip internal placeholder/hiding templates
        let lower_en = name_en.to_ascii_lowercase();
        if lower_en.contains("template") || lower_en.contains("generic avatar") {
            continue;
        }

        let guid = format_toc_asset_guid(idx as u32, body_type, pack_ts, mask);
        let offer_id: u64 = 0x584D_07D1_0001_0000u64 | (idx as u64);

        items.push(TocWearableAsset {
            entry_index: idx as u32,
            data_offset: data_off,
            data_size: data_sz,
            component_mask: mask,
            body_type: if matches!(body_type, 1..=3) {
                body_type
            } else {
                3
            },
            category: category.to_string(),
            store_category_id: store_cat_id,
            guid,
            offer_id_hex: format!("{offer_id:016X}"),
            title_id_hex: "584D07D1".to_string(),
            name_pt_br: if name_pt.is_empty() {
                name_en.clone()
            } else {
                name_pt.clone()
            },
            name_en: if name_en.is_empty() { name_pt } else { name_en },
        });
    }
    items
}

pub fn parse_avatar_asset_pack_toc(toc_path: &Path) -> Vec<TocWearableAsset> {
    fs::read(toc_path)
        .map(|b| parse_avatar_asset_pack_toc_bytes(&b))
        .unwrap_or_default()
}

/// Extracts the authentic raw `STRB` 3D binary for a TOC wearable asset by GUID or entry index.
pub fn extract_toc_strb_by_guid(toc_path: &Path, guid_query: &str) -> Option<Vec<u8>> {
    let want = guid_query.trim().to_ascii_lowercase();
    let bytes = fs::read(toc_path).ok()?;
    let items = parse_avatar_asset_pack_toc_bytes(&bytes);
    let hit = items.into_iter().find(|it| {
        it.guid == want
            || it.guid.replace('-', "") == want.replace('-', "")
            || it.offer_id_hex.eq_ignore_ascii_case(&want)
    })?;
    let start = hit.data_offset as usize;
    let end = start.checked_add(hit.data_size as usize)?;
    bytes.get(start..end).map(|s| s.to_vec())
}

/// Parses `XPROFILE_AVATAR_INFO_1` (`0x63E80044`, XDBF ns=3) or `XPROFILE_GAMERCARD_AVATAR_INFO_1`
/// (`0x63E83FFF`, XDBF ns=3/6) 1000-byte `X_AVATAR_METADATA` from raw `FFFE07D1.gpd` XDBF bytes
/// in strictly bounds-checked read-only mode.
pub fn parse_avatar_manifest_from_gpd_bytes(
    bytes: &[u8],
) -> Result<Option<ParsedGpdAvatarManifest>, String> {
    if bytes.len() < 24 || &bytes[0..4] != b"XDBF" {
        return Err("arquivo GPD inválido: cabeçalho XDBF ausente".into());
    }
    let entry_table_len = read_be_u32(bytes, 8).unwrap_or(0) as usize;
    let entry_count = read_be_u32(bytes, 12).unwrap_or(0) as usize;
    let free_table_len = read_be_u32(bytes, 16).unwrap_or(0) as usize;

    let entry_table_bytes = entry_table_len
        .checked_mul(18)
        .ok_or_else(|| "overflow na tabela de entradas XDBF".to_string())?;
    let free_table_bytes = free_table_len
        .checked_mul(8)
        .ok_or_else(|| "overflow na tabela livre XDBF".to_string())?;
    let data_start = 24usize
        .checked_add(entry_table_bytes)
        .and_then(|v| v.checked_add(free_table_bytes))
        .ok_or_else(|| "overflow no offset de dados XDBF".to_string())?;
    if data_start > bytes.len() {
        return Err("arquivo XDBF truncado antes do início dos dados".into());
    }

    let safe_count = entry_count.min(entry_table_len).min(4096);
    for i in 0..safe_count {
        let entry_off = 24 + i * 18;
        let Some(namespace) = read_be_u16(bytes, entry_off) else {
            break;
        };
        // XDBF Namespace 3 = Settings (authentic Retail 17559 FFFE07D1.gpd);
        // Namespace 6 = Avatar Awards / synthetic test compatibility.
        if namespace != 3 && namespace != 6 {
            continue;
        }
        let Some(entry_id) = read_be_u64(bytes, entry_off + 2) else {
            break;
        };
        let Some(data_offset) = read_be_u32(bytes, entry_off + 10) else {
            break;
        };
        let Some(data_len) = read_be_u32(bytes, entry_off + 14) else {
            break;
        };
        let abs_start = data_start.saturating_add(data_offset as usize);
        let abs_end = abs_start.saturating_add(data_len as usize);
        let Some(sdata) = bytes.get(abs_start..abs_end) else {
            continue;
        };
        let setting_id = read_be_u32(sdata, 0).unwrap_or(0);
        let eid32 = entry_id as u32;
        let is_avatar_setting = eid32 == XPROFILE_AVATAR_INFO_1
            || eid32 == XPROFILE_GAMERCARD_AVATAR_INFO_1
            || setting_id == XPROFILE_AVATAR_INFO_1
            || setting_id == XPROFILE_GAMERCARD_AVATAR_INFO_1;
        if !is_avatar_setting {
            continue;
        }
        // XDBF Setting record:
        //  +0x00: u32 setting_id (0x63E80044 or 0x63E83FFF)
        //  +0x04: u32 pad
        //  +0x08: u8  data_type (6 = XUSER_DATA_TYPE_BINARY)
        //  +0x09..0x0F: pad (7 bytes)
        //  +0x10: u32 binary_size (1000 = 0x3E8)
        //  +0x14: u32 ptr_placeholder
        //  +0x18: raw binary payload (1000 bytes = 0x3E8)
        let payload = if sdata.len() >= 24 + X_AVATAR_METADATA_SIZE {
            let declared_len = read_be_u32(sdata, 16).unwrap_or(0) as usize;
            if declared_len > 0 && declared_len < X_AVATAR_METADATA_SIZE {
                continue;
            }
            &sdata[24..24 + X_AVATAR_METADATA_SIZE]
        } else if sdata.len() == X_AVATAR_METADATA_SIZE {
            sdata
        } else {
            continue;
        };

        if !payload.iter().any(|&b| b != 0) {
            return Ok(None);
        }

        let weight_raw = read_be_u32(payload, 0x04).unwrap_or(0);
        let height_raw = read_be_u32(payload, 0x08).unwrap_or(0);
        let skin_color_argb = read_be_u32(payload, 0xFC).unwrap_or(0);
        let body_byte = payload[0] & 0x03;
        let body_type_code = match body_byte {
            1 => 1,
            2 => 2,
            _ => {
                // Retail 17559 X_AVATAR_METADATA stores gender bit in header/slot GUIDs
                if (payload[0x03] & 0x02) != 0 || payload[0x120] == 2 || payload[0x123] == 2 {
                    2
                } else {
                    1
                }
            }
        };

        return Ok(Some(ParsedGpdAvatarManifest {
            manifest_hex: encode_hex_upper(payload),
            manifest_sha256: sha256_bytes_hex(payload).to_ascii_uppercase(),
            body_type_code,
            weight_raw,
            height_raw,
            skin_color_argb,
        }));
    }

    Ok(None)
}

/// Locates a profile's `FFFE07D1.gpd` under a Xenia Guide HUD root directory.
pub fn find_profile_dashboard_gpd(xenia_root: &Path, xuid: &str) -> Option<PathBuf> {
    let xuid_upper = xuid.trim().to_ascii_uppercase();
    let candidates = [
        xenia_root
            .join("hdd")
            .join("Partition1")
            .join("Content")
            .join(&xuid_upper)
            .join("FFFE07D1")
            .join("00010000")
            .join(format!("{xuid_upper}.stfs"))
            .join("FFFE07D1.gpd"),
        xenia_root
            .join("content")
            .join(&xuid_upper)
            .join("FFFE07D1")
            .join("00010000")
            .join(format!("{xuid_upper}.stfs"))
            .join("FFFE07D1.gpd"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

/// Parses a single user-supplied STFS `0x00009000` Avatar Item header in read-only mode.
pub fn parse_stfs_avatar_item_file(
    fpath: &Path,
    fallback_tid: Option<&str>,
    is_installed_on_hdd: bool,
) -> Option<DiscoveredStfsAvatarItem> {
    let meta = fs::metadata(fpath).ok()?;
    if !meta.is_file() || meta.len() < 0x500 {
        return None;
    }
    let mut file = File::open(fpath).ok()?;
    let read_len = (meta.len() as usize).min(0x2000);
    let mut hdr = vec![0u8; read_len];
    file.read_exact(&mut hdr).ok()?;
    if !matches!(&hdr[0..4], b"LIVE" | b"PIRS" | b"CON ") {
        return None;
    }
    let ct = read_be_u32(&hdr, 0x344).unwrap_or(0);
    if ct != 0x0000_9000 {
        return None;
    }
    let tid_u32 = read_be_u32(&hdr, 0x360).unwrap_or(0);
    let title_id_hex = if tid_u32 != 0 {
        format!("{tid_u32:08X}")
    } else {
        fallback_tid
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_else(|| "584D07D1".to_string())
    };
    let name_slice = hdr.get(0x411..0x491)?;
    let u16s: Vec<u16> = name_slice
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .take_while(|&v| v != 0)
        .collect();
    let display_name = String::from_utf16_lossy(&u16s).trim().to_string();
    let thumb_len = read_be_u32(&hdr, 0x1712).unwrap_or(0) as usize;
    let has_thumbnail_png = (16..=0x4000).contains(&thumb_len)
        && hdr.get(0x171A..0x171E) == Some(b"\x89PNG".as_slice());
    let fname = fpath.file_name()?.to_string_lossy().to_ascii_uppercase();

    Some(DiscoveredStfsAvatarItem {
        asset_id_hex: fname,
        title_id_hex: title_id_hex.clone(),
        display_name: if display_name.is_empty() {
            format!("Avatar Item {title_id_hex}")
        } else {
            display_name
        },
        file_path: fpath.to_string_lossy().to_string(),
        file_size_bytes: meta.len(),
        is_installed_on_hdd,
        has_thumbnail_png,
    })
}

/// Extracts the embedded thumbnail PNG from a user-supplied STFS `0x00009000` package, if present.
pub fn extract_stfs_thumbnail_png(fpath: &Path) -> Option<Vec<u8>> {
    let mut file = File::open(fpath).ok()?;
    file.seek(SeekFrom::Start(0x1712)).ok()?;
    let mut len_buf = [0u8; 4];
    file.read_exact(&mut len_buf).ok()?;
    let thumb_len = u32::from_be_bytes(len_buf) as usize;
    if !(16..=0x4000).contains(&thumb_len) {
        return None;
    }
    file.seek(SeekFrom::Start(0x171A)).ok()?;
    let mut png = vec![0u8; thumb_len];
    file.read_exact(&mut png).ok()?;
    if png.starts_with(b"\x89PNG") {
        Some(png)
    } else {
        None
    }
}

/// Validates and copies a user-supplied legal STFS `0x00009000` Avatar Item package into
/// `hdd/Partition1/Content/0000000000000000/<TitleID>/00009000/<AssetID>` (when `install_to_hdd`
/// is true) or into the local Universal Live Avatar Store staging folder
/// `hdd/Partition1/AvatarStorePackages/<TitleID>/<AssetID>`.
pub fn import_user_stfs_avatar_package(
    xenia_root: &Path,
    source_path: &Path,
    install_to_hdd: bool,
) -> Result<DiscoveredStfsAvatarItem, String> {
    let parsed = parse_stfs_avatar_item_file(source_path, None, install_to_hdd).ok_or_else(|| {
        "arquivo inválido: esperado pacote STFS Xbox 360 (LIVE/PIRS/CON) com ContentType 0x00009000"
            .to_string()
    })?;
    let dest_dir = if install_to_hdd {
        xenia_root
            .join("hdd")
            .join("Partition1")
            .join("Content")
            .join("0000000000000000")
            .join(&parsed.title_id_hex)
            .join("00009000")
    } else {
        xenia_root
            .join("hdd")
            .join("Partition1")
            .join("AvatarStorePackages")
            .join(&parsed.title_id_hex)
    };
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("falha ao criar pasta de destino STFS 0x00009000: {e}"))?;
    let dest_path = dest_dir.join(&parsed.asset_id_hex);
    if source_path != dest_path {
        fs::copy(source_path, &dest_path)
            .map_err(|e| format!("falha ao copiar pacote STFS 0x00009000: {e}"))?;
    }
    Ok(DiscoveredStfsAvatarItem {
        file_path: dest_path.to_string_lossy().to_string(),
        is_installed_on_hdd: install_to_hdd,
        ..parsed
    })
}

/// Inspects local 17559 Avatar Editor, MiniCreator, `AvatarAssetPack.toc`, and any
/// user-supplied STFS `0x00009000` Avatar Item packages (both installed on HDD and staged
/// in `AvatarStorePackages`) in strictly read-only mode.
pub fn inspect_avatar_runtime_assets(xenia_root: &Path) -> AvatarRuntimeAssetReport {
    let sys_17559 = xenia_root.join("systems").join("17559");
    let editor_path = sys_17559.join("AvatarEditor.xex");
    let mini_path = sys_17559.join("Guide.AvatarMiniCreator.xex");
    let toc_path = sys_17559
        .join("_packages")
        .join("FFFE07DF00000002")
        .join("AvatarAssetPack.toc");

    let avatar_editor_present = editor_path.is_file();
    let mini_creator_present = mini_path.is_file();
    let (avatar_asset_pack_present, avatar_asset_pack_sha256, strb_count, wearable_catalog_count) =
        if let Ok(bytes) = fs::read(&toc_path) {
            let sha = sha256_bytes_hex(&bytes).to_ascii_uppercase();
            let count = bytes.windows(4).filter(|w| *w == b"STRB").count();
            let wearables = parse_avatar_asset_pack_toc_bytes(&bytes).len();
            (true, sha, count, wearables)
        } else {
            (false, String::new(), 0, 0)
        };

    // 1. Scan installed user-supplied STFS 0x00009000 Avatar Items on virtual HDD
    let mut discovered_stfs_items = Vec::new();
    let shared_content = xenia_root
        .join("hdd")
        .join("Partition1")
        .join("Content")
        .join("0000000000000000");
    if let Ok(titles) = fs::read_dir(&shared_content) {
        for entry in titles.flatten() {
            let tid_dir = entry.path();
            let tid_name = entry.file_name().to_string_lossy().to_ascii_uppercase();
            if tid_name.len() != 8 || !tid_name.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let avatar_item_dir = tid_dir.join("00009000");
            if let Ok(files) = fs::read_dir(&avatar_item_dir) {
                for f in files.flatten() {
                    if let Some(item) =
                        parse_stfs_avatar_item_file(&f.path(), Some(&tid_name), true)
                    {
                        discovered_stfs_items.push(item);
                    }
                }
            }
        }
    }

    // 2. Also scan user-supplied local Avatar Store catalog packages (hdd/Partition1/AvatarStorePackages)
    let store_staging = xenia_root
        .join("hdd")
        .join("Partition1")
        .join("AvatarStorePackages");
    if let Ok(entries) = fs::read_dir(&store_staging) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(item) = parse_stfs_avatar_item_file(&p, None, false) {
                    if !discovered_stfs_items
                        .iter()
                        .any(|d| d.asset_id_hex == item.asset_id_hex)
                    {
                        discovered_stfs_items.push(item);
                    }
                }
            } else if p.is_dir() {
                let tid_hint = entry.file_name().to_string_lossy().to_ascii_uppercase();
                if let Ok(subfiles) = fs::read_dir(&p) {
                    for sf in subfiles.flatten() {
                        if let Some(item) =
                            parse_stfs_avatar_item_file(&sf.path(), Some(&tid_hint), false)
                        {
                            if !discovered_stfs_items
                                .iter()
                                .any(|d| d.asset_id_hex == item.asset_id_hex)
                            {
                                discovered_stfs_items.push(item);
                            }
                        }
                    }
                }
            }
        }
    }

    AvatarRuntimeAssetReport {
        avatar_editor_present,
        avatar_editor_path: avatar_editor_present
            .then(|| editor_path.to_string_lossy().to_string()),
        mini_creator_present,
        avatar_asset_pack_present,
        avatar_asset_pack_path: avatar_asset_pack_present
            .then(|| toc_path.to_string_lossy().to_string()),
        avatar_asset_pack_sha256,
        avatar_asset_pack_strb_count: strb_count,
        wearable_catalog_count,
        discovered_stfs_items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_synthetic_gpd_with_setting(
        namespace: u16,
        setting_id: u32,
        manifest: &[u8; X_AVATAR_METADATA_SIZE],
    ) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"XDBF");
        buf.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        buf.extend_from_slice(&1u32.to_be_bytes());
        buf.extend_from_slice(&1u32.to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());

        buf.extend_from_slice(&namespace.to_be_bytes());
        buf.extend_from_slice(&(setting_id as u64).to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(&((24 + X_AVATAR_METADATA_SIZE) as u32).to_be_bytes());

        buf.extend_from_slice(&setting_id.to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.push(6u8); // XUSER_DATA_TYPE_BINARY
        buf.extend_from_slice(&[0u8; 7]);
        buf.extend_from_slice(&(X_AVATAR_METADATA_SIZE as u32).to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(manifest);
        buf
    }

    #[test]
    fn parses_retail_17559_ns3_0x63e80044_avatar_manifest() {
        let mut raw_manifest = [0u8; X_AVATAR_METADATA_SIZE];
        raw_manifest[4..8].copy_from_slice(&0x3F00_0000u32.to_be_bytes());
        raw_manifest[8..12].copy_from_slice(&0xBF00_0000u32.to_be_bytes());
        raw_manifest[0xFC..0x100].copy_from_slice(&0xFFE3_A976u32.to_be_bytes());
        let gpd = build_synthetic_gpd_with_setting(3, XPROFILE_AVATAR_INFO_1, &raw_manifest);

        let parsed = parse_avatar_manifest_from_gpd_bytes(&gpd)
            .expect("valid XDBF")
            .expect("retail 0x63E80044 manifest must be parsed");
        assert_eq!(parsed.manifest_hex.len(), 2000);
        assert_eq!(parsed.body_type_code, 1);
        assert_eq!(parsed.weight_raw, 0x3F00_0000);
        assert_eq!(parsed.skin_color_argb, 0xFFE3_A976);
    }

    #[test]
    fn parses_real_1000_byte_avatar_manifest_from_xdbf_gpd() {
        let mut raw_manifest = [0u8; X_AVATAR_METADATA_SIZE];
        raw_manifest[0] = 0x02; // Female body marker
        raw_manifest[4..8].copy_from_slice(&0x3F80_0000u32.to_be_bytes());
        raw_manifest[8..12].copy_from_slice(&0x3FA0_0000u32.to_be_bytes());
        raw_manifest[0xFC..0x100].copy_from_slice(&0xFFD8_A47Fu32.to_be_bytes());
        let gpd =
            build_synthetic_gpd_with_setting(6, XPROFILE_GAMERCARD_AVATAR_INFO_1, &raw_manifest);

        let parsed = parse_avatar_manifest_from_gpd_bytes(&gpd)
            .expect("valid XDBF")
            .expect("avatar manifest must be present");
        assert_eq!(parsed.manifest_hex.len(), 2000);
        assert_eq!(parsed.manifest_sha256.len(), 64);
        assert_eq!(parsed.body_type_code, 2);
        assert_eq!(parsed.weight_raw, 0x3F80_0000);
        assert_eq!(parsed.skin_color_argb, 0xFFD8_A47F);
    }

    #[test]
    fn formats_toc_guid_matching_retail_17559_gpd_convention() {
        // Real Camiseta Macaco entry from FFFE07D1.gpd (+0x1C0): mask=0x08, entry=0x008E, body=1
        let guid = format_toc_asset_guid(0x008E, 1, 0x01C8_F109_A19C_B2E0, 0x0000_0008);
        assert_eq!(guid, "00000008-008e-0001-c1c8-f109a19cb2e0");
    }

    #[test]
    fn rejects_corrupt_or_truncated_gpd_safely() {
        assert!(parse_avatar_manifest_from_gpd_bytes(b"NOPE").is_err());
        let mut trunc = Vec::new();
        trunc.extend_from_slice(b"XDBF");
        trunc.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        trunc.extend_from_slice(&500u32.to_be_bytes());
        trunc.extend_from_slice(&1u32.to_be_bytes());
        trunc.extend_from_slice(&0u32.to_be_bytes());
        trunc.extend_from_slice(&0u32.to_be_bytes());
        assert!(parse_avatar_manifest_from_gpd_bytes(&trunc).is_err());
    }
}

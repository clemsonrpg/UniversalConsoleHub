//! Read-only Xbox 360 3D Avatar Binary GPD & Runtime Asset Inspector (Phase 7).
//!
//! Reads the authentic `XPROFILE_GAMERCARD_AVATAR_INFO_1` (`0x63E83FFF`, 1000-byte
//! `X_AVATAR_METADATA`) persisted by Retail 17559 `AvatarEditor.xex` / `xam.xex` inside
//! a profile's `FFFE07D1.gpd` XDBF file, inspects `AvatarAssetPack.toc` (`STRB` assets),
//! and discovers user-supplied local STFS `0x00009000` Avatar Item packages.
//!
//! Guardrails:
//! - Strictly read-only on retail GPD/XEX/STFS files (never modifies signatures or `Account`).
//! - Zero proprietary assets or decryption keys.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::domain::xbox_lan::sha256_bytes_hex;

/// Xbox 360 Dashboard GPD Setting ID for `XPROFILE_GAMERCARD_AVATAR_INFO_1`.
pub const XPROFILE_GAMERCARD_AVATAR_INFO_1: u32 = 0x63E8_3FFF;
/// Exact size in bytes of `X_AVATAR_METADATA` (`0x3E8`).
pub const X_AVATAR_METADATA_SIZE: usize = 1000;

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
    pub discovered_stfs_items: Vec<DiscoveredStfsAvatarItem>,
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

/// Parses `XPROFILE_GAMERCARD_AVATAR_INFO_1` (`0x63E83FFF`, 1000 bytes) from raw
/// `FFFE07D1.gpd` XDBF bytes in strictly bounds-checked read-only mode.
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
        if namespace != 6 {
            // Namespace 6 = XDBF Settings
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
        if entry_id as u32 != XPROFILE_GAMERCARD_AVATAR_INFO_1
            && setting_id != XPROFILE_GAMERCARD_AVATAR_INFO_1
        {
            continue;
        }
        // XDBF Setting record:
        //  +0x00: u32 setting_id (0x63E83FFF)
        //  +0x04: u32 pad
        //  +0x08: u8  data_type (6 = XUSER_DATA_TYPE_BINARY)
        //  +0x09..0x0F: pad (7 bytes)
        //  +0x10: u32 binary_size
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
        // Body type indicator in Retail Xbox 360 X_AVATAR_METADATA:
        // byte at +0x00 (low bits) or +0x120..0x130; derive deterministic 1=Male / 2=Female
        // conservatively from header flags when present.
        let body_byte = payload[0] & 0x03;
        let body_type_code = match body_byte {
            1 => 1,
            2 => 2,
            _ => {
                if payload[0x120] == 2 || payload[0x123] == 2 {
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

/// Inspects local 17559 Avatar Editor, MiniCreator, `AvatarAssetPack.toc`, and any
/// user-supplied STFS `0x00009000` Avatar Item packages in read-only mode.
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
    let (avatar_asset_pack_present, avatar_asset_pack_sha256, strb_count) =
        if let Ok(bytes) = fs::read(&toc_path) {
            let sha = sha256_bytes_hex(&bytes).to_ascii_uppercase();
            let count = bytes.windows(4).filter(|w| *w == b"STRB").count();
            (true, sha, count)
        } else {
            (false, String::new(), 0)
        };

    // Scan user-supplied local STFS 0x00009000 Avatar Items (strictly read-only)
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
                    let fpath = f.path();
                    if !fpath.is_file() {
                        continue;
                    }
                    if let Ok(meta_bytes) = fs::read(&fpath) {
                        if meta_bytes.len() >= 0x491
                            && matches!(&meta_bytes[0..4], b"LIVE" | b"PIRS" | b"CON ")
                        {
                            let ct = read_be_u32(&meta_bytes, 0x344).unwrap_or(0);
                            if ct == 0x0000_9000 {
                                let name_slice = &meta_bytes[0x411..0x491];
                                let u16s: Vec<u16> = name_slice
                                    .chunks_exact(2)
                                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                                    .take_while(|&v| v != 0)
                                    .collect();
                                let display_name = String::from_utf16_lossy(&u16s);
                                let fname = f.file_name().to_string_lossy().to_ascii_uppercase();
                                discovered_stfs_items.push(DiscoveredStfsAvatarItem {
                                    asset_id_hex: fname,
                                    title_id_hex: tid_name.clone(),
                                    display_name: if display_name.trim().is_empty() {
                                        format!("Avatar Item {tid_name}")
                                    } else {
                                        display_name.trim().to_string()
                                    },
                                    file_path: fpath.to_string_lossy().to_string(),
                                    file_size_bytes: meta_bytes.len() as u64,
                                });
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
        discovered_stfs_items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_synthetic_gpd_with_avatar_manifest(
        manifest: &[u8; X_AVATAR_METADATA_SIZE],
    ) -> Vec<u8> {
        let mut buf = Vec::new();
        // XDBF Header (24 bytes): magic, version, entry_tbl_len=1, entry_cnt=1, free_tbl_len=0, free_cnt=0
        buf.extend_from_slice(b"XDBF");
        buf.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        buf.extend_from_slice(&1u32.to_be_bytes());
        buf.extend_from_slice(&1u32.to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());

        // Entry #0 (18 bytes): ns=6 (Setting), id=0x63E83FFF, offset=0, len=1024
        buf.extend_from_slice(&6u16.to_be_bytes());
        buf.extend_from_slice(&(XPROFILE_GAMERCARD_AVATAR_INFO_1 as u64).to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(&((24 + X_AVATAR_METADATA_SIZE) as u32).to_be_bytes());

        // Setting data (24 + 1000 bytes)
        buf.extend_from_slice(&XPROFILE_GAMERCARD_AVATAR_INFO_1.to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.push(6u8); // XUSER_DATA_TYPE_BINARY
        buf.extend_from_slice(&[0u8; 7]);
        buf.extend_from_slice(&(X_AVATAR_METADATA_SIZE as u32).to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(manifest);
        buf
    }

    #[test]
    fn parses_real_1000_byte_avatar_manifest_from_xdbf_gpd() {
        let mut raw_manifest = [0u8; X_AVATAR_METADATA_SIZE];
        raw_manifest[0] = 0x02; // Female body marker
        raw_manifest[4..8].copy_from_slice(&0x3F80_0000u32.to_be_bytes());
        raw_manifest[8..12].copy_from_slice(&0x3FA0_0000u32.to_be_bytes());
        raw_manifest[0xFC..0x100].copy_from_slice(&0xFFD8_A47Fu32.to_be_bytes());
        let gpd = build_synthetic_gpd_with_avatar_manifest(&raw_manifest);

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

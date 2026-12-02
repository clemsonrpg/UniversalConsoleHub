//! Read-only Xbox 360 STFS / SVOD (`CON `, `LIVE`, `PIRS`) Package Inspector & Scanner.
//!
//! Parses real Xbox 360 content package headers without ever mutating package bytes or
//! bypassing cryptographic signatures/DRM. Extracts authentic Title ID, Media ID, Content ID,
//! Content Type (`0x00000002` DLC, `0x000B0000` TU, `0x00030000` Theme, `0x00009000` Avatar,
//! `0x00080000` Demo, `0x00020000` Gamerpic, `0x00004000`/`0x00007000`/`0x000D0000` Games),
//! version, localized display name/description/publisher, embedded PNG thumbnails, and
//! honest license/compatibility metadata.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::domain::xbox_connected::MarketplaceContentType;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1A\n";
const MAX_THUMB_BYTES: usize = 0x4000;
const HEADER_PROBE_BYTES: usize = 0xB000;

/// Canonical Xbox 360 STFS / XContent package types supported for inspection & installation.
pub const XCONTENT_DLC: u32 = 0x0000_0002;
pub const XCONTENT_INSTALLED_GAME: u32 = 0x0000_4000;
pub const XCONTENT_GAMES_ON_DEMAND: u32 = 0x0000_7000;
pub const XCONTENT_AVATAR_ITEM: u32 = 0x0000_9000;
pub const XCONTENT_GAMER_PICTURE: u32 = 0x0002_0000;
pub const XCONTENT_THEME: u32 = 0x0003_0000;
pub const XCONTENT_GAME_DEMO: u32 = 0x0008_0000;
pub const XCONTENT_TITLE_UPDATE: u32 = 0x000B_0000;
pub const XCONTENT_ARCADE_TITLE: u32 = 0x000D_0000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxPackageMetadata {
    pub magic: String,
    pub volume_type: String,
    pub content_type: u32,
    pub content_type_hex: String,
    pub marketplace_content_type: MarketplaceContentType,
    pub category_pt: String,
    pub install_target_kind: String,
    pub expected_hdd_subdir: String,
    pub content_id_hex: String,
    pub title_id_hex: Option<String>,
    pub media_id_hex: Option<String>,
    pub version: String,
    pub base_version: Option<String>,
    pub profile_id_hex: String,
    pub data_file_count: u32,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub publisher: Option<String>,
    pub title_name: Option<String>,
    pub header_size: u32,
    pub file_size_bytes: u64,
    pub original_filename: String,
    pub license_entries_count: usize,
    pub has_unrestricted_license: bool,
    pub compatibility_status: String,
    pub compatibility_note: String,
    pub has_thumbnail_png: bool,
    pub has_title_thumbnail_png: bool,
    #[serde(skip)]
    pub thumbnail_png: Option<Vec<u8>>,
    #[serde(skip)]
    pub title_thumbnail_png: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredXboxPackage {
    pub file_path: String,
    pub is_installed_on_hdd: bool,
    pub metadata: XboxPackageMetadata,
}

fn read_u32_be(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64_be(bytes: &[u8], off: usize) -> Option<u64> {
    let slice = bytes.get(off..off.checked_add(8)?)?;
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

fn read_utf16be_str(bytes: &[u8], off: usize, max_bytes: usize) -> Option<String> {
    let slice = bytes.get(off..off.checked_add(max_bytes)?)?;
    let mut units = Vec::with_capacity(max_bytes / 2);
    for chunk in slice.chunks_exact(2) {
        let cu = u16::from_be_bytes([chunk[0], chunk[1]]);
        if cu == 0 {
            break;
        }
        units.push(cu);
    }
    if units.is_empty() {
        return None;
    }
    let text = String::from_utf16_lossy(&units)
        .trim()
        .trim_matches('\0')
        .to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn decode_xbox_version(raw: u32) -> Option<String> {
    if raw == 0 {
        return None;
    }
    let major = (raw >> 28) & 0xF;
    let minor = (raw >> 24) & 0xF;
    let build = (raw >> 8) & 0xFFFF;
    let qfe = raw & 0xFF;
    Some(format!("{major}.{minor}.{build}.{qfe}"))
}

/// Maps an Xbox 360 `XContentType` code to our canonical Marketplace content type,
/// Portuguese category label, install target kind, and exact Xbox 360 HDD content subdir.
pub fn classify_stfs_content_type(
    content_type: u32,
) -> (
    MarketplaceContentType,
    &'static str,
    &'static str,
    &'static str,
) {
    match content_type {
        XCONTENT_DLC => (
            MarketplaceContentType::Dlc,
            "Complementos & DLC",
            "xenia_content_package",
            "00000002",
        ),
        XCONTENT_TITLE_UPDATE => (
            MarketplaceContentType::TitleUpdate,
            "Atualizações (Title Updates)",
            "xenia_title_update",
            "000B0000",
        ),
        XCONTENT_THEME => (
            MarketplaceContentType::Theme,
            "Temas",
            "xenia_content_package",
            "00030000",
        ),
        XCONTENT_AVATAR_ITEM => (
            MarketplaceContentType::AvatarItem,
            "Avatares",
            "xenia_content_package",
            "00009000",
        ),
        XCONTENT_GAME_DEMO => (
            MarketplaceContentType::Game,
            "Demonstrações",
            "xenia_content_package",
            "00080000",
        ),
        XCONTENT_GAMER_PICTURE => (
            MarketplaceContentType::Addon,
            "Imagens de Jogador",
            "xenia_content_package",
            "00020000",
        ),
        XCONTENT_INSTALLED_GAME => (
            MarketplaceContentType::Game,
            "Jogos",
            "xenia_game_folder",
            "00004000",
        ),
        XCONTENT_GAMES_ON_DEMAND => (
            MarketplaceContentType::Game,
            "Jogos",
            "xenia_game_folder",
            "00007000",
        ),
        XCONTENT_ARCADE_TITLE => (
            MarketplaceContentType::Game,
            "Jogos Arcade",
            "xenia_content_package",
            "000D0000",
        ),
        _ => (
            MarketplaceContentType::Addon,
            "Complementos",
            "xenia_content_package",
            "00000002",
        ),
    }
}

/// Maps an `install_target_kind` + optional `stfs_content_type_hex` to the exact Xbox 360
/// `Content/0000000000000000/<TitleID>/<subdir>/` folder name.
pub fn resolve_hdd_subdir_for_target(
    install_target_kind: &str,
    stfs_content_type_hex: Option<&str>,
) -> &'static str {
    if let Some(hex) = stfs_content_type_hex {
        if let Ok(code) = u32::from_str_radix(hex.trim(), 16) {
            return classify_stfs_content_type(code).3;
        }
    }
    match install_target_kind {
        "xenia_title_update" => "000B0000",
        "xenia_content_package" => "00000002",
        "xenia_theme_package" => "00030000",
        "xenia_avatar_item" => "00009000",
        "xenia_demo_package" => "00080000",
        "xenia_gamerpic_package" => "00020000",
        "xenia_installed_game" => "00004000",
        "xenia_arcade_package" => "000D0000",
        _ => "00007000",
    }
}

/// Validates that `bytes` is a real, decodable PNG image (`>= 32x32`, `<= 2048x2048`)
/// with valid `IHDR`, `IDAT`, and `IEND` chunks so stub/corrupt STFS thumbnails are
/// never forwarded as `<shallowimg>` to Retail `dash.xex`.
pub fn is_valid_decodable_png(bytes: &[u8]) -> bool {
    // Minimum valid PNG: 8 (sig) + 25 (IHDR) + 12 (IDAT) + 12 (IEND) = 57 bytes
    if bytes.len() < 57 || !bytes.starts_with(PNG_MAGIC) {
        return false;
    }
    // First chunk must be IHDR with length 13
    if bytes.get(8..16) != Some(&[0, 0, 0, 13, b'I', b'H', b'D', b'R']) {
        return false;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if !(32..=2048).contains(&width) || !(32..=2048).contains(&height) {
        return false;
    }
    // Walk PNG chunks safely to confirm IDAT & IEND are structurally present
    let mut pos = 8usize;
    let mut has_idat = false;
    let mut has_iend = false;
    while pos + 12 <= bytes.len() {
        let chunk_len = u32::from_be_bytes([
            bytes[pos],
            bytes[pos + 1],
            bytes[pos + 2],
            bytes[pos + 3],
        ]) as usize;
        let chunk_type = &bytes[pos + 4..pos + 8];
        let Some(next_pos) = pos
            .checked_add(12)
            .and_then(|v| v.checked_add(chunk_len))
        else {
            return false;
        };
        if next_pos > bytes.len() {
            return false;
        }
        if chunk_type == b"IDAT" && chunk_len > 0 {
            has_idat = true;
        } else if chunk_type == b"IEND" && chunk_len == 0 {
            has_iend = true;
            break;
        }
        pos = next_pos;
    }
    has_idat && has_iend
}

/// Validates that `bytes` is a decodable PNG or JPEG cover image suitable for Retail EPIX slots.
pub fn is_valid_decodable_image(bytes: &[u8]) -> bool {
    if is_valid_decodable_png(bytes) {
        return true;
    }
    // JPEG: SOI (FF D8 FF), reasonable minimum payload, and EOI (FF D9)
    bytes.len() >= 256
        && bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        && bytes.windows(2).any(|w| w == [0xFF, 0xD9])
}

/// Parses an Xbox 360 STFS/SVOD (`CON `, `LIVE`, `PIRS`) container header safely in read-only mode.
pub fn parse_xbox_package_bytes(
    bytes: &[u8],
    original_filename: &str,
    file_size_bytes: u64,
) -> Option<XboxPackageMetadata> {
    let magic_bytes = bytes.get(0..4)?;
    if magic_bytes != b"CON " && magic_bytes != b"LIVE" && magic_bytes != b"PIRS" {
        return None;
    }
    let magic = String::from_utf8_lossy(magic_bytes).to_string();

    // License table: 16 entries at 0x22C..0x32C (16 bytes each: licensee_id u64, bits u32, flags u32)
    let mut license_entries_count = 0usize;
    let mut has_unrestricted_license = false;
    for i in 0..16 {
        let off = 0x22C + i * 16;
        let licensee = read_u64_be(bytes, off).unwrap_or(0);
        let bits = read_u32_be(bytes, off + 8).unwrap_or(0);
        if licensee != 0 || bits != 0 {
            license_entries_count += 1;
            if licensee == u64::MAX || bits != 0 {
                has_unrestricted_license = true;
            }
        }
    }

    let content_id_hex = bytes
        .get(0x32C..0x340)
        .map(encode_hex_upper)
        .unwrap_or_default();
    let header_size = read_u32_be(bytes, 0x340).unwrap_or(0xA000);
    let content_type = read_u32_be(bytes, 0x344)?;
    let content_type_hex = format!("{content_type:08X}");
    let metadata_version = read_u32_be(bytes, 0x348).unwrap_or(0);

    // xex2_opt_execution_info starts at 0x354: media_id(4), version(4), base_version(4), title_id(4)
    let media_id_raw = read_u32_be(bytes, 0x354).unwrap_or(0);
    let media_id_hex = (media_id_raw != 0).then(|| format!("{media_id_raw:08X}"));
    let version =
        decode_xbox_version(read_u32_be(bytes, 0x358).unwrap_or(0)).unwrap_or_else(|| "1.0.0".into());
    let base_version = decode_xbox_version(read_u32_be(bytes, 0x35C).unwrap_or(0));
    let title_id_raw = read_u32_be(bytes, 0x360).unwrap_or(0);
    let title_id_hex = (title_id_raw != 0).then(|| format!("{title_id_raw:08X}"));

    let profile_id_raw = read_u64_be(bytes, 0x371).unwrap_or(0);
    let profile_id_hex = format!("{profile_id_raw:016X}");
    let data_file_count = read_u32_be(bytes, 0x39D).unwrap_or(0);
    let volume_type_raw = read_u32_be(bytes, 0x3A9).unwrap_or(0);
    let volume_type = match volume_type_raw {
        0 => "STFS".to_string(),
        1 => "SVOD".to_string(),
        other => format!("UNKNOWN_{other}"),
    };

    // Localized display names: 9 languages * 256 bytes starting at 0x411 (slot 0=EN, slot 8=PT)
    let display_name =
        read_utf16be_str(bytes, 0x411 + 8 * 256, 256).or_else(|| read_utf16be_str(bytes, 0x411, 256));
    let description =
        read_utf16be_str(bytes, 0xD11 + 8 * 256, 256).or_else(|| read_utf16be_str(bytes, 0xD11, 256));
    let publisher = read_utf16be_str(bytes, 0x1611, 128);
    let title_name = read_utf16be_str(bytes, 0x1691, 128);

    // Embedded thumbnails (strictly validated as decodable >= 32x32 PNGs so stub/corrupt
    // headers never surface as broken blank tiles in Retail Dashboard 17559)
    let thumbnail_png = read_u32_be(bytes, 0x1712)
        .and_then(|sz| usize::try_from(sz).ok())
        .filter(|&sz| sz >= PNG_MAGIC.len() && sz <= MAX_THUMB_BYTES)
        .and_then(|sz| {
            let slice = bytes.get(0x171A..0x171Ausize.checked_add(sz)?)?;
            is_valid_decodable_png(slice).then(|| slice.to_vec())
        });

    let title_thumb_off = if metadata_version >= 2 {
        0x541Ausize
    } else {
        0x571Ausize
    };
    let title_thumbnail_png = read_u32_be(bytes, 0x1716)
        .and_then(|sz| usize::try_from(sz).ok())
        .filter(|&sz| sz >= PNG_MAGIC.len() && sz <= MAX_THUMB_BYTES)
        .and_then(|sz| {
            let slice = bytes.get(title_thumb_off..title_thumb_off.checked_add(sz)?)?;
            is_valid_decodable_png(slice).then(|| slice.to_vec())
        });

    let (marketplace_content_type, category_pt, install_target_kind, expected_hdd_subdir) =
        classify_stfs_content_type(content_type);

    let (compatibility_status, compatibility_note) = if volume_type == "SVOD" && data_file_count > 0 {
        (
            "requires_svod_data_dir".to_string(),
            format!(
                "Pacote SVOD ({magic}, tipo {content_type_hex}): requer pasta .data associada com {data_file_count} fragmento(s) preservada ao lado do cabeçalho."
            ),
        )
    } else if magic == "LIVE" && !has_unrestricted_license {
        (
            "drm_license_required".to_string(),
            format!(
                "Pacote LIVE STFS ({content_type_hex}): preserva assinatura/licença original sem contorno de DRM; reconhecimento em jogo depende de licença válida no Xenia/título."
            ),
        )
    } else {
        (
            "compatible_stfs".to_string(),
            format!(
                "Pacote {magic} {volume_type} ({content_type_hex}) validado para instalação em Content/0000000000000000/{}/{expected_hdd_subdir}/ sem alteração de bytes.",
                title_id_hex.as_deref().unwrap_or("00000000")
            ),
        )
    };

    Some(XboxPackageMetadata {
        magic,
        volume_type,
        content_type,
        content_type_hex,
        marketplace_content_type,
        category_pt: category_pt.to_string(),
        install_target_kind: install_target_kind.to_string(),
        expected_hdd_subdir: expected_hdd_subdir.to_string(),
        content_id_hex,
        title_id_hex,
        media_id_hex,
        version,
        base_version,
        profile_id_hex,
        data_file_count,
        display_name,
        description,
        publisher,
        title_name,
        header_size,
        file_size_bytes,
        original_filename: original_filename.to_string(),
        license_entries_count,
        has_unrestricted_license,
        compatibility_status,
        compatibility_note,
        has_thumbnail_png: thumbnail_png.is_some(),
        has_title_thumbnail_png: title_thumbnail_png.is_some(),
        thumbnail_png,
        title_thumbnail_png,
    })
}

/// Inspects a single local file on disk in strictly read-only mode.
pub fn inspect_xbox_package_file(path: &Path) -> Option<XboxPackageMetadata> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() < 0x3B0 {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let cap = usize::try_from(meta.len().min(HEADER_PROBE_BYTES as u64)).ok()?;
    let mut buf = vec![0u8; cap];
    let n = file.read(&mut buf).ok()?;
    buf.truncate(n);
    let fname = path
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or("package");
    parse_xbox_package_bytes(&buf, fname, meta.len())
}

/// Extracts the embedded thumbnail PNG from an Xbox 360 STFS/SVOD package on disk (read-only).
pub fn extract_package_thumbnail_png(path: &Path) -> Option<Vec<u8>> {
    let parsed = inspect_xbox_package_file(path)?;
    parsed.thumbnail_png.or(parsed.title_thumbnail_png)
}

/// Scans user-supplied legal Xbox 360 packages from:
/// 1. `hdd/Partition1/MarketplacePackages/` (staged packages available for acquisition/install)
/// 2. `hdd/Partition1/Content/0000000000000000/` (packages already installed on the virtual HDD)
pub fn scan_local_xbox360_packages(xenia_root: &Path) -> Vec<DiscoveredXboxPackage> {
    let mut out = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    // 1. Staged user-supplied Marketplace packages
    let staging = xenia_root
        .join("hdd")
        .join("Partition1")
        .join("MarketplacePackages");
    collect_packages_recursive(&staging, false, 3, &mut seen_paths, &mut out);

    // 2. Installed packages on virtual Xbox 360 HDD (common 0000000000000000 tree)
    let hdd_common = xenia_root
        .join("hdd")
        .join("Partition1")
        .join("Content")
        .join("0000000000000000");
    if let Ok(title_dirs) = fs::read_dir(&hdd_common) {
        for td in title_dirs.flatten() {
            let tid_name = td.file_name().to_string_lossy().to_ascii_uppercase();
            if tid_name.len() != 8 || !tid_name.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            for subdir in [
                "00000002", "000B0000", "00030000", "00009000", "00080000", "00020000",
                "00007000", "00004000", "000D0000",
            ] {
                let type_dir = td.path().join(subdir);
                if let Ok(entries) = fs::read_dir(&type_dir) {
                    for e in entries.flatten() {
                        let p = e.path();
                        if !p.is_file() {
                            continue;
                        }
                        let fname = e.file_name().to_string_lossy().to_string();
                        if fname.contains(".bak.") || fname.ends_with(".part") {
                            continue;
                        }
                        if let Some(meta) = inspect_xbox_package_file(&p) {
                            let path_str = p.to_string_lossy().to_string();
                            if seen_paths.insert(path_str.clone()) {
                                out.push(DiscoveredXboxPackage {
                                    file_path: path_str,
                                    is_installed_on_hdd: true,
                                    metadata: meta,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    out
}

fn collect_packages_recursive(
    dir: &Path,
    is_installed_on_hdd: bool,
    max_depth: usize,
    seen_paths: &mut std::collections::HashSet<String>,
    out: &mut Vec<DiscoveredXboxPackage>,
) {
    if max_depth == 0 || !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.ends_with(".stfs") || name.ends_with(".data") {
                continue;
            }
            collect_packages_recursive(
                &p,
                is_installed_on_hdd,
                max_depth - 1,
                seen_paths,
                out,
            );
        } else if p.is_file() {
            if let Some(meta) = inspect_xbox_package_file(&p) {
                let path_str = p.to_string_lossy().to_string();
                if seen_paths.insert(path_str.clone()) {
                    out.push(DiscoveredXboxPackage {
                        file_path: path_str,
                        is_installed_on_hdd,
                        metadata: meta,
                    });
                }
            }
        }
    }
}

/// Validates a candidate package filename for safe Xbox 360 HDD storage without path traversal.
pub fn is_safe_xbox_package_filename(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 64
        && trimmed != "."
        && trimmed != ".."
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
        && !trimmed.contains('\0')
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_synthetic_stfs_header(
        magic: &[u8; 4],
        content_type: u32,
        title_id: u32,
        media_id: u32,
        display_name: &str,
        publisher: &str,
        with_thumb: bool,
    ) -> Vec<u8> {
        let mut buf = vec![0u8; 0xA000];
        buf[0..4].copy_from_slice(magic);
        // License 0: unrestricted console license
        buf[0x22C..0x234].copy_from_slice(&u64::MAX.to_be_bytes());
        buf[0x234..0x238].copy_from_slice(&1u32.to_be_bytes());
        // Content ID (20 bytes at 0x32C)
        for i in 0..20u8 {
            buf[0x32C + i as usize] = 0xA0 + i;
        }
        buf[0x340..0x344].copy_from_slice(&0x971Au32.to_be_bytes());
        buf[0x344..0x348].copy_from_slice(&content_type.to_be_bytes());
        buf[0x348..0x34C].copy_from_slice(&2u32.to_be_bytes());
        buf[0x354..0x358].copy_from_slice(&media_id.to_be_bytes());
        // Version 1.2.300.4
        let ver: u32 = (1 << 28) | (2 << 24) | (300 << 8) | 4;
        buf[0x358..0x35C].copy_from_slice(&ver.to_be_bytes());
        buf[0x360..0x364].copy_from_slice(&title_id.to_be_bytes());
        // UTF-16BE display name at 0x411 (EN)
        for (idx, cu) in display_name.encode_utf16().enumerate() {
            let off = 0x411 + idx * 2;
            buf[off..off + 2].copy_from_slice(&cu.to_be_bytes());
        }
        // Publisher at 0x1611
        for (idx, cu) in publisher.encode_utf16().enumerate() {
            let off = 0x1611 + idx * 2;
            buf[off..off + 2].copy_from_slice(&cu.to_be_bytes());
        }
        if with_thumb {
            // Build a structurally valid 64x64 PNG chunk sequence (IHDR + IDAT + IEND)
            let mut valid_png = Vec::new();
            valid_png.extend_from_slice(PNG_MAGIC);
            // IHDR: length 13, 64x64 RGBA
            valid_png.extend_from_slice(&13u32.to_be_bytes());
            valid_png.extend_from_slice(b"IHDR");
            valid_png.extend_from_slice(&64u32.to_be_bytes());
            valid_png.extend_from_slice(&64u32.to_be_bytes());
            valid_png.extend_from_slice(&[8, 6, 0, 0, 0]);
            valid_png.extend_from_slice(&0u32.to_be_bytes()); // CRC placeholder
            // IDAT: 4 bytes payload
            valid_png.extend_from_slice(&4u32.to_be_bytes());
            valid_png.extend_from_slice(b"IDAT");
            valid_png.extend_from_slice(&[0x78, 0x9C, 0x03, 0x00]);
            valid_png.extend_from_slice(&0u32.to_be_bytes());
            // IEND
            valid_png.extend_from_slice(&0u32.to_be_bytes());
            valid_png.extend_from_slice(b"IEND");
            valid_png.extend_from_slice(&[0xAE, 0x42, 0x60, 0x82]);
            buf[0x1712..0x1716].copy_from_slice(&(valid_png.len() as u32).to_be_bytes());
            buf[0x171A..0x171A + valid_png.len()].copy_from_slice(&valid_png);
        }
        buf
    }

    #[test]
    fn rejects_stub_or_tiny_stfs_thumbnail_pngs() {
        let mut raw = build_synthetic_stfs_header(
            b"LIVE",
            XCONTENT_DLC,
            0x5841_11F7,
            0x1234_5678,
            "Pacote DLC Sem Capa Real",
            "Estúdio Legal",
            false,
        );
        let stub_png = b"\x89PNG\r\n\x1A\nFAKE_STFS_THUMB";
        raw[0x1712..0x1716].copy_from_slice(&(stub_png.len() as u32).to_be_bytes());
        raw[0x171A..0x171A + stub_png.len()].copy_from_slice(stub_png);
        let parsed = parse_xbox_package_bytes(&raw, "584111F7_DLC_STUB", raw.len() as u64)
            .expect("header still valid without thumbnail");
        assert!(!parsed.has_thumbnail_png);
        assert!(parsed.thumbnail_png.is_none());
    }

    #[test]
    fn parses_dlc_stfs_header_with_title_id_media_id_content_id_and_png_thumb() {
        let raw = build_synthetic_stfs_header(
            b"LIVE",
            XCONTENT_DLC,
            0x5841_11F7,
            0x1234_5678,
            "Pacote de Mapas Teste",
            "Estúdio Legal",
            true,
        );
        let parsed = parse_xbox_package_bytes(&raw, "584111F7_DLC_TEST", raw.len() as u64)
            .expect("valid STFS header");
        assert_eq!(parsed.magic, "LIVE");
        assert_eq!(parsed.volume_type, "STFS");
        assert_eq!(parsed.content_type_hex, "00000002");
        assert_eq!(parsed.expected_hdd_subdir, "00000002");
        assert_eq!(parsed.marketplace_content_type, MarketplaceContentType::Dlc);
        assert_eq!(parsed.title_id_hex.as_deref(), Some("584111F7"));
        assert_eq!(parsed.media_id_hex.as_deref(), Some("12345678"));
        assert_eq!(parsed.version, "1.2.300.4");
        assert_eq!(parsed.content_id_hex.len(), 40);
        assert_eq!(parsed.display_name.as_deref(), Some("Pacote de Mapas Teste"));
        assert_eq!(parsed.publisher.as_deref(), Some("Estúdio Legal"));
        assert!(parsed.has_thumbnail_png);
        assert!(parsed.has_unrestricted_license);
        assert_eq!(parsed.compatibility_status, "compatible_stfs");
    }

    #[test]
    fn flags_live_package_without_unrestricted_license_honestly() {
        let mut raw = build_synthetic_stfs_header(
            b"LIVE",
            XCONTENT_DLC,
            0x5841_11F7,
            0,
            "DRM DLC",
            "Publisher",
            false,
        );
        // Clear license bits -> console/profile bound license
        raw[0x22C..0x23C].fill(0);
        raw[0x22C..0x234].copy_from_slice(&0x1122_3344_5566_7788u64.to_be_bytes());
        let parsed = parse_xbox_package_bytes(&raw, "DRM_PKG", raw.len() as u64).unwrap();
        assert!(!parsed.has_unrestricted_license);
        assert_eq!(parsed.compatibility_status, "drm_license_required");
    }

    #[test]
    fn rejects_invalid_magic_and_path_traversal_filenames() {
        assert!(parse_xbox_package_bytes(b"NOT_STFS_DATA", "x", 13).is_none());
        assert!(!is_safe_xbox_package_filename("../evil.bin"));
        assert!(!is_safe_xbox_package_filename("sub/file"));
        assert!(!is_safe_xbox_package_filename("a\\b"));
        assert!(is_safe_xbox_package_filename("584111F7_TU_001"));
    }
}

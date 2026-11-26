use std::fs::File;
use std::io::Read;
use std::path::Path;

const XEX2_MAGIC: &[u8; 4] = b"XEX2";
const XEX2_OPT_EXECUTION_INFO: u32 = 0x0004_0006;
const MAX_XEX2_OPT_HEADERS: usize = 256;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1A\n";
const MAX_STFS_ICON_BYTES: usize = 16384;
pub const MAX_HEADER_PROBE_BYTES: usize = 65536;

/// Launchable Xbox 360 STFS title content types (excludes saves `0x00000001`, DLC `0x00000002`,
/// profiles `0x00010000`, and title updates `0x000B0000`).
pub const STFS_CONTENT_GAMES_ON_DEMAND: u32 = 0x0000_7000;
pub const STFS_CONTENT_ARCADE_TITLE: u32 = 0x000D_0000;
pub const STFS_CONTENT_XBOX360_TITLE: u32 = 0x0000_4000;
pub const STFS_CONTENT_GAME_DEMO: u32 = 0x0008_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Xex2Metadata {
    pub title_id: Option<String>,
    pub version: Option<String>,
    pub build_number: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StfsMetadata {
    pub content_type: u32,
    pub title_id: Option<String>,
    pub display_name: Option<String>,
    pub title_name: Option<String>,
    pub icon_png: Option<Vec<u8>>,
}

pub fn is_launchable_stfs_content_type(content_type: u32) -> bool {
    matches!(
        content_type,
        STFS_CONTENT_GAMES_ON_DEMAND
            | STFS_CONTENT_ARCADE_TITLE
            | STFS_CONTENT_XBOX360_TITLE
            | STFS_CONTENT_GAME_DEMO
    )
}

fn read_u32_be(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_utf16_be_string(bytes: &[u8], offset: usize, max_bytes: usize) -> Option<String> {
    let end = offset.checked_add(max_bytes)?;
    let slice = bytes.get(offset..end)?;
    let mut units = Vec::with_capacity(max_bytes / 2);
    for chunk in slice.chunks_exact(2) {
        let code_unit = u16::from_be_bytes([chunk[0], chunk[1]]);
        if code_unit == 0 {
            break;
        }
        units.push(code_unit);
    }
    if units.is_empty() {
        return None;
    }
    let decoded = String::from_utf16_lossy(&units);
    let cleaned = decoded.trim().trim_matches('\0').to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// Parses an Xbox 360 `XEX2` header safely with strict bounds checks (never panics).
pub fn parse_xex2_metadata(bytes: &[u8]) -> Option<Xex2Metadata> {
    if bytes.len() < 24 || bytes.get(0..4)? != XEX2_MAGIC {
        return None;
    }
    let header_count = usize::try_from(read_u32_be(bytes, 20)?).ok()?;
    let capped_count = header_count.min(MAX_XEX2_OPT_HEADERS);

    let mut title_id = None;
    let mut version = None;
    let mut build_number = None;
    for i in 0..capped_count {
        let entry_off = 24usize.checked_add(i.checked_mul(8)?)?;
        let Some(key) = read_u32_be(bytes, entry_off) else {
            break;
        };
        let Some(value_or_offset) = read_u32_be(bytes, entry_off.checked_add(4)?) else {
            break;
        };
        if key == XEX2_OPT_EXECUTION_INFO {
            let exec_off = usize::try_from(value_or_offset).ok()?;
            // Execution Info layout: media_id (4), version (4), base_version (4), title_id (4)
            if let Some(ver_off) = exec_off.checked_add(4) {
                if let Some(ver) = read_u32_be(bytes, ver_off) {
                    if ver != 0 {
                        let major = (ver >> 28) & 0xF;
                        let minor = (ver >> 24) & 0xF;
                        let build = ((ver >> 8) & 0xFFFF) as u16;
                        let qfe = ver & 0xFF;
                        version = Some(format!("{major}.{minor}.{build}.{qfe}"));
                        if build != 0 {
                            build_number = Some(build);
                        }
                    }
                }
            }
            if let Some(tid_off) = exec_off.checked_add(12) {
                if let Some(tid) = read_u32_be(bytes, tid_off) {
                    if tid != 0 {
                        title_id = Some(format!("{tid:08X}"));
                    }
                }
            }
            break;
        }
    }

    Some(Xex2Metadata {
        title_id,
        version,
        build_number,
    })
}

/// Parses an Xbox 360 STFS (`CON `, `LIVE`, `PIRS`) metadata header safely with strict bounds checks.
pub fn parse_stfs_metadata(bytes: &[u8]) -> Option<StfsMetadata> {
    let magic = bytes.get(0..4)?;
    if magic != b"CON " && magic != b"LIVE" && magic != b"PIRS" {
        return None;
    }

    let content_type = read_u32_be(bytes, 0x344)?;
    let title_id_raw = read_u32_be(bytes, 0x360)?;
    let title_id = if title_id_raw != 0 {
        Some(format!("{title_id_raw:08X}"))
    } else {
        None
    };

    let display_name = read_utf16_be_string(bytes, 0x411, 128);
    let title_name = read_utf16_be_string(bytes, 0x1691, 128);

    // Optional embedded thumbnail PNG (size at 0x1712, image bytes at 0x171A)
    let icon_png = read_u32_be(bytes, 0x1712)
        .and_then(|sz| usize::try_from(sz).ok())
        .filter(|&sz| sz >= PNG_MAGIC.len() && sz <= MAX_STFS_ICON_BYTES)
        .and_then(|sz| {
            let end = 0x171Ausize.checked_add(sz)?;
            let slice = bytes.get(0x171A..end)?;
            if slice.starts_with(PNG_MAGIC) {
                Some(slice.to_vec())
            } else {
                None
            }
        });

    Some(StfsMetadata {
        content_type,
        title_id,
        display_name,
        title_name,
        icon_png,
    })
}

pub fn probe_file_header(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let mut buf = Vec::with_capacity(limit.min(4096));
    file.take(limit as u64).read_to_end(&mut buf).ok()?;
    if buf.is_empty() {
        None
    } else {
        Some(buf)
    }
}

pub fn has_stfs_magic(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).is_ok()
        && (&magic == b"CON " || &magic == b"LIVE" || &magic == b"PIRS")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xex2_parser_handles_out_of_bounds_execution_info_offset_without_panic() {
        let mut buf = vec![0u8; 40];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[20..24].copy_from_slice(&1u32.to_be_bytes());
        buf[24..28].copy_from_slice(&XEX2_OPT_EXECUTION_INFO.to_be_bytes());
        buf[28..32].copy_from_slice(&0xFFFF_FFF0u32.to_be_bytes());
        let parsed = parse_xex2_metadata(&buf).expect("valid XEX2 magic");
        assert!(parsed.title_id.is_none());
        assert!(parsed.version.is_none());
    }

    #[test]
    fn xex2_parser_decodes_execution_version_and_title_id() {
        let mut buf = vec![0u8; 64];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[20..24].copy_from_slice(&1u32.to_be_bytes());
        buf[24..28].copy_from_slice(&XEX2_OPT_EXECUTION_INFO.to_be_bytes());
        buf[28..32].copy_from_slice(&40u32.to_be_bytes());
        // version = 2.0.1888.0 -> (2 << 28) | (1888 << 8) = 0x2007_6000
        buf[44..48].copy_from_slice(&0x2007_6000u32.to_be_bytes());
        buf[52..56].copy_from_slice(&0xFFFE_07D1u32.to_be_bytes());

        let parsed = parse_xex2_metadata(&buf).expect("valid XEX2");
        assert_eq!(parsed.title_id.as_deref(), Some("FFFE07D1"));
        assert_eq!(parsed.version.as_deref(), Some("2.0.1888.0"));
        assert_eq!(parsed.build_number, Some(1888));
    }

    #[test]
    fn stfs_parser_ignores_non_png_icon_payload() {
        let mut buf = vec![0u8; 0x1800];
        buf[0..4].copy_from_slice(b"PIRS");
        buf[0x344..0x348].copy_from_slice(&STFS_CONTENT_ARCADE_TITLE.to_be_bytes());
        buf[0x360..0x364].copy_from_slice(&0x5841_0901u32.to_be_bytes());
        buf[0x1712..0x1716].copy_from_slice(&32u32.to_be_bytes());
        buf[0x171A..0x1722].copy_from_slice(b"NOT_PNG!");
        let parsed = parse_stfs_metadata(&buf).expect("valid PIRS");
        assert!(parsed.icon_png.is_none());
        assert_eq!(parsed.title_id.as_deref(), Some("58410901"));
    }
}

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::adapters::xenia_canary::XeniaCanaryAdapter;
use crate::domain::error::DomainError;
use crate::domain::trophy::{
    ParsedTrophyDef, ParsedTrophySet, ParsedTrophyUnlock, TrophyCategory, TrophyReadBatch,
    TrophyReaderPort,
};

pub const XDBF_MAGIC: &[u8; 4] = b"XDBF";
const MAX_GPD_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_XDBF_ENTRIES: usize = 65_536;
const MAX_EMBEDDED_IMAGE_BYTES: usize = 4 * 1024 * 1024;

const NS_ACHIEVEMENT: u16 = 1;
const NS_IMAGE: u16 = 2;
const NS_SETTING: u16 = 3;
const NS_TITLE: u16 = 4;
const NS_STRING: u16 = 5;

const SYNC_LIST_ID: u64 = 0x0000_0001_0000_0000;
const SYNC_DATA_ID: u64 = 0x0000_0002_0000_0000;

const ACH_FLAG_ACHIEVED_ONLINE: u32 = 0x0002_0000;
const ACH_FLAG_ACHIEVED_OFFLINE: u32 = 0x0001_0000;
const ACH_FLAG_SHOW_UNACHIEVED: u32 = 0x0000_0008;

const SETTING_GAMERSCORE: u32 = 0x1004_0006;
const PNG_MAGIC: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedGpdAchievement {
    pub achievement_id: u32,
    pub image_id: u32,
    pub gamerscore: i64,
    pub flags: u32,
    pub is_unlocked: bool,
    pub is_secret: bool,
    pub unlocked_at_utc: Option<String>,
    pub name: String,
    pub unlocked_description: String,
    pub locked_description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedGpdTitle {
    pub title_id_hex: String,
    pub title_name: String,
    pub achievements_earned: i64,
    pub achievements_possible: i64,
    pub gamerscore_earned: i64,
    pub gamerscore_possible: i64,
    pub last_played_at_utc: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedGpdFile {
    pub title_string: Option<String>,
    pub dashboard_gamerscore: Option<i64>,
    pub achievements: Vec<ParsedGpdAchievement>,
    pub titles: Vec<ParsedGpdTitle>,
    pub images: HashMap<u64, Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredXeniaProfileData {
    pub xuid: String,
    pub profile_dir: PathBuf,
    pub dashboard_gpd: Option<ParsedGpdFile>,
    pub title_gpds: BTreeMap<String, ParsedGpdFile>,
    pub diagnostics: Vec<String>,
}

/// Converts a 64-bit Windows FILETIME (100ns ticks since 1601-01-01T00:00:00Z) to UTC RFC3339.
/// Returns `None` for zero, pre-1970, or implausibly distant timestamps.
pub fn filetime_to_utc_rfc3339(filetime: u64) -> Option<String> {
    const EPOCH_DIFF_SECS: u64 = 11_644_473_600;
    if filetime == 0 {
        return None;
    }
    let total_secs = filetime / 10_000_000;
    if total_secs < EPOCH_DIFF_SECS {
        return None;
    }
    let unix_secs = total_secs - EPOCH_DIFF_SECS;
    // Reject absurd future timestamps beyond year 2200
    if unix_secs > 7_258_118_400 {
        return None;
    }
    Some(unix_secs_to_utc_rfc3339(unix_secs))
}

fn unix_secs_to_utc_rfc3339(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil-from-days algorithm (exact Gregorian proleptic UTC date)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn read_be_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off.checked_add(2)?)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_be_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_be_i32(bytes: &[u8], off: usize) -> Option<i32> {
    let slice = bytes.get(off..off.checked_add(4)?)?;
    Some(i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_be_u64(bytes: &[u8], off: usize) -> Option<u64> {
    let slice = bytes.get(off..off.checked_add(8)?)?;
    Some(u64::from_be_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn read_utf16be_cstring(bytes: &[u8], start: usize) -> (String, usize) {
    let mut units = Vec::new();
    let mut pos = start;
    while pos + 1 < bytes.len() {
        let code = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]);
        pos += 2;
        if code == 0 {
            break;
        }
        units.push(code);
    }
    let decoded = String::from_utf16_lossy(&units).trim().to_string();
    (decoded, pos)
}

/// Strictly read-only, bounds-checked Xbox 360 XDBF/GPD binary parser.
/// Never panics on truncated, oversized, or corrupted inputs.
pub fn parse_xdbf_gpd(bytes: &[u8]) -> Result<ParsedGpdFile, DomainError> {
    if bytes.len() < 24 || &bytes[0..4] != XDBF_MAGIC {
        return Err(DomainError::Validation(
            "arquivo GPD inválido: cabeçalho XDBF ausente ou truncado".to_string(),
        ));
    }
    let entry_table_len = read_be_u32(bytes, 8).unwrap_or(0) as usize;
    let entry_count = read_be_u32(bytes, 12).unwrap_or(0) as usize;
    let free_table_len = read_be_u32(bytes, 16).unwrap_or(0) as usize;

    if entry_table_len > MAX_XDBF_ENTRIES || free_table_len > MAX_XDBF_ENTRIES {
        return Err(DomainError::Validation(
            "tabela XDBF excede o limite de segurança".to_string(),
        ));
    }

    let entry_bytes = entry_table_len.checked_mul(18).ok_or_else(|| {
        DomainError::Validation("overflow na tabela de entradas XDBF".to_string())
    })?;
    let free_bytes = free_table_len
        .checked_mul(8)
        .ok_or_else(|| DomainError::Validation("overflow na tabela livre XDBF".to_string()))?;
    let data_base = 24usize
        .checked_add(entry_bytes)
        .and_then(|v| v.checked_add(free_bytes))
        .ok_or_else(|| DomainError::Validation("overflow no offset base XDBF".to_string()))?;

    if data_base > bytes.len() {
        return Err(DomainError::Validation(
            "arquivo GPD truncado antes do início dos dados XDBF".to_string(),
        ));
    }

    let count = entry_count.min(entry_table_len);
    let mut parsed = ParsedGpdFile::default();

    for idx in 0..count {
        let Some(rec_off) = 24usize.checked_add(idx * 18) else {
            break;
        };
        let (Some(ns), Some(eid), Some(rel_off), Some(length)) = (
            read_be_u16(bytes, rec_off),
            read_be_u64(bytes, rec_off + 2),
            read_be_u32(bytes, rec_off + 10),
            read_be_u32(bytes, rec_off + 14),
        ) else {
            break;
        };

        if eid == SYNC_LIST_ID || eid == SYNC_DATA_ID || length == 0 {
            continue;
        }
        let Some(start) = data_base.checked_add(rel_off as usize) else {
            continue;
        };
        let Some(end) = start.checked_add(length as usize) else {
            continue;
        };
        let Some(payload) = bytes.get(start..end) else {
            continue;
        };

        match ns {
            NS_ACHIEVEMENT => {
                if let Some(ach) = parse_achievement_entry(payload) {
                    parsed.achievements.push(ach);
                }
            }
            NS_IMAGE => {
                if payload.len() >= 8
                    && payload.len() <= MAX_EMBEDDED_IMAGE_BYTES
                    && payload[0..8] == PNG_MAGIC
                {
                    parsed.images.insert(eid, payload.to_vec());
                }
            }
            NS_SETTING => {
                if payload.len() >= 20 {
                    let setting_id = read_be_u32(payload, 0).unwrap_or(0);
                    if setting_id == SETTING_GAMERSCORE {
                        if let Some(gs) = read_be_i32(payload, 16) {
                            if gs >= 0 {
                                parsed.dashboard_gamerscore = Some(i64::from(gs));
                            }
                        }
                    }
                }
            }
            NS_TITLE => {
                if let Some(title) = parse_title_entry(payload) {
                    parsed.titles.push(title);
                }
            }
            NS_STRING if eid == 0x8000 => {
                let (s, _) = read_utf16be_cstring(payload, 0);
                if !s.is_empty() {
                    parsed.title_string = Some(s);
                }
            }
            _ => {}
        }
    }

    parsed.achievements.sort_by_key(|a| a.achievement_id);
    Ok(parsed)
}

fn parse_achievement_entry(payload: &[u8]) -> Option<ParsedGpdAchievement> {
    if payload.len() < 28 {
        return None;
    }
    let struct_size = read_be_u32(payload, 0)? as usize;
    if struct_size < 28 || struct_size > payload.len() {
        return None;
    }
    let achievement_id = read_be_u32(payload, 4)?;
    let image_id = read_be_u32(payload, 8)?;
    let cred = read_be_i32(payload, 12)?;
    let flags = read_be_u32(payload, 16)?;
    let unlock_ft = read_be_u64(payload, 20)?;

    let (name, p1) = read_utf16be_cstring(payload, struct_size);
    let (unlocked_desc, p2) = read_utf16be_cstring(payload, p1);
    let (locked_desc, _) = read_utf16be_cstring(payload, p2);

    if name.is_empty() {
        return None;
    }

    let is_unlocked = (flags & (ACH_FLAG_ACHIEVED_ONLINE | ACH_FLAG_ACHIEVED_OFFLINE)) != 0;
    let is_secret = (flags & ACH_FLAG_SHOW_UNACHIEVED) == 0;
    let unlocked_at_utc = if is_unlocked {
        filetime_to_utc_rfc3339(unlock_ft)
    } else {
        None
    };

    Some(ParsedGpdAchievement {
        achievement_id,
        image_id,
        gamerscore: i64::from(cred.max(0)),
        flags,
        is_unlocked,
        is_secret,
        unlocked_at_utc,
        name,
        unlocked_description: unlocked_desc,
        locked_description: locked_desc,
    })
}

fn parse_title_entry(payload: &[u8]) -> Option<ParsedGpdTitle> {
    if payload.len() < 40 {
        return None;
    }
    let title_id = read_be_u32(payload, 0)?;
    if title_id == 0 || title_id == 0xFFFE_07D1 {
        return None;
    }
    let ach_possible = read_be_i32(payload, 4)?.max(0);
    let ach_earned = read_be_i32(payload, 8)?.max(0);
    let cred_possible = read_be_i32(payload, 12)?.max(0);
    let cred_earned = read_be_i32(payload, 16)?.max(0);
    let last_loaded_ft = read_be_u64(payload, 32)?;
    let (title_name, _) = read_utf16be_cstring(payload, 40);
    let title_id_hex = format!("{title_id:08X}");

    Some(ParsedGpdTitle {
        title_name: if title_name.is_empty() {
            format!("Xbox 360 Title {title_id_hex}")
        } else {
            title_name
        },
        title_id_hex,
        achievements_earned: i64::from(ach_earned),
        achievements_possible: i64::from(ach_possible),
        gamerscore_earned: i64::from(cred_earned),
        gamerscore_possible: i64::from(cred_possible),
        last_played_at_utc: filetime_to_utc_rfc3339(last_loaded_ft),
    })
}

fn read_gpd_file_bounded(path: &Path) -> Result<ParsedGpdFile, DomainError> {
    let meta = fs::metadata(path).map_err(|e| DomainError::Io(e.to_string()))?;
    if meta.len() > MAX_GPD_FILE_BYTES {
        return Err(DomainError::Validation(format!(
            "arquivo GPD '{}' excede o limite de {} MB",
            path.display(),
            MAX_GPD_FILE_BYTES / (1024 * 1024)
        )));
    }
    let file = File::open(path).map_err(|e| DomainError::Io(e.to_string()))?;
    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_GPD_FILE_BYTES)
        .read_to_end(&mut buf)
        .map_err(|e| DomainError::Io(e.to_string()))?;
    parse_xdbf_gpd(&buf)
}

fn extract_xuid_from_dir_name(name: &str) -> Option<String> {
    let stripped = name
        .strip_suffix(".stfs")
        .or_else(|| name.strip_suffix(".STFS"))
        .or_else(|| name.strip_suffix(".dir"))
        .or_else(|| name.strip_suffix(".DIR"))
        .unwrap_or(name);
    if stripped.len() == 16
        && stripped.chars().all(|c| c.is_ascii_hexdigit())
        && !stripped.eq_ignore_ascii_case("0000000000000000")
    {
        Some(stripped.to_ascii_uppercase())
    } else {
        None
    }
}

fn scan_gpd_directory(
    dir: &Path,
    xuid: &str,
    out: &mut BTreeMap<String, DiscoveredXeniaProfileData>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let entry_slot = out
        .entry(xuid.to_string())
        .or_insert_with(|| DiscoveredXeniaProfileData {
            xuid: xuid.to_string(),
            profile_dir: dir.to_path_buf(),
            dashboard_gpd: None,
            title_gpds: BTreeMap::new(),
            diagnostics: Vec::new(),
        });

    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() || !ft.is_file() {
            continue;
        }
        let path = entry.path();
        let is_gpd = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("gpd"));
        if !is_gpd {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem.len() != 8 || !stem.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let title_id_hex = stem.to_ascii_uppercase();
        match read_gpd_file_bounded(&path) {
            Ok(parsed) => {
                if title_id_hex == "FFFE07D1" {
                    entry_slot.dashboard_gpd = Some(parsed);
                } else {
                    entry_slot.title_gpds.insert(title_id_hex, parsed);
                }
            }
            Err(err) => {
                entry_slot
                    .diagnostics
                    .push(format!("GPD '{}' ignorado ({err}).", path.display()));
            }
        }
    }
}

/// Scans all read-only Xenia Canary / Guide LLE profile directories under `emulator_root_dir`
/// and parses every `FFFE07D1.gpd` and `<TitleID>.gpd` cleanly (ignoring `PEC.stfs` duplicates).
pub fn discover_xenia_profile_gpds(emulator_root_dir: &Path) -> Vec<DiscoveredXeniaProfileData> {
    let layout = XeniaCanaryAdapter::resolve_storage_layout(emulator_root_dir);
    let mut content_roots: Vec<PathBuf> = Vec::new();
    if let Some(hdd_content) = layout.virtual_hdd_content_dir {
        if hdd_content.is_dir() {
            content_roots.push(hdd_content);
        }
    }
    if layout.content_dir.is_dir() && !content_roots.iter().any(|p| p == &layout.content_dir) {
        content_roots.push(layout.content_dir);
    }

    let mut by_xuid: BTreeMap<String, DiscoveredXeniaProfileData> = BTreeMap::new();

    for content_root in content_roots {
        // 1. Flat layout: <content>/FFFE07D1/00010000/<XUID>.stfs | <XUID>.dir | <XUID>/
        for sub in ["00010000", "00000001"] {
            let folder = content_root.join("FFFE07D1").join(sub);
            if let Ok(entries) = fs::read_dir(&folder) {
                for entry in entries.flatten() {
                    if entry
                        .file_type()
                        .is_ok_and(|ft| !ft.is_symlink() && ft.is_dir())
                    {
                        if let Some(name) = entry.file_name().to_str() {
                            if let Some(xuid) = extract_xuid_from_dir_name(name) {
                                scan_gpd_directory(&entry.path(), &xuid, &mut by_xuid);
                            }
                        }
                    }
                }
            }
        }

        // 2. Nested Xenia Guide LLE layout: <content>/<XUID>/FFFE07D1/00010000/<XUID>.stfs/
        if let Ok(entries) = fs::read_dir(&content_root) {
            for entry in entries.flatten() {
                if !entry
                    .file_type()
                    .is_ok_and(|ft| !ft.is_symlink() && ft.is_dir())
                {
                    continue;
                }
                let Some(dir_name) = entry.file_name().to_str().map(str::to_string) else {
                    continue;
                };
                let Some(parent_xuid) = extract_xuid_from_dir_name(&dir_name) else {
                    continue;
                };
                let nested = entry.path().join("FFFE07D1").join("00010000");
                if let Ok(sub_entries) = fs::read_dir(&nested) {
                    for sub in sub_entries.flatten() {
                        if sub
                            .file_type()
                            .is_ok_and(|ft| !ft.is_symlink() && ft.is_dir())
                        {
                            if let Some(sub_name) = sub.file_name().to_str() {
                                let xuid = extract_xuid_from_dir_name(sub_name)
                                    .unwrap_or_else(|| parent_xuid.clone());
                                scan_gpd_directory(&sub.path(), &xuid, &mut by_xuid);
                            }
                        }
                    }
                }
            }
        }
    }

    by_xuid.into_values().collect()
}

#[derive(Debug, Default, Clone)]
pub struct XeniaGpdTrophyReader;

impl XeniaGpdTrophyReader {
    pub fn new() -> Self {
        Self
    }
}

impl TrophyReaderPort for XeniaGpdTrophyReader {
    fn console_slug(&self) -> &'static str {
        "xbox360"
    }

    fn read_trophy_sets(&self, emulator_root_dir: &Path) -> TrophyReadBatch {
        let profiles = discover_xenia_profiles_and_merge(emulator_root_dir);
        let mut batch = TrophyReadBatch::default();

        for profile in profiles {
            batch.diagnostics.extend(profile.diagnostics);
            let title_names_from_dash: HashMap<String, String> = profile
                .dashboard_gpd
                .as_ref()
                .map(|d| {
                    d.titles
                        .iter()
                        .map(|t| (t.title_id_hex.clone(), t.title_name.clone()))
                        .collect()
                })
                .unwrap_or_default();

            for (title_id_hex, gpd) in profile.title_gpds {
                if gpd.achievements.is_empty() {
                    continue;
                }
                let title = gpd
                    .title_string
                    .clone()
                    .or_else(|| title_names_from_dash.get(&title_id_hex).cloned())
                    .unwrap_or_else(|| format!("Xbox 360 Title {title_id_hex}"));

                let set_icon_png = gpd.images.get(&0x8000).cloned();
                let total_gs: i64 = gpd.achievements.iter().map(|a| a.gamerscore).sum();
                let detail = format!(
                    "Conquistas Xbox 360 (Title ID {title_id_hex} · {total_gs}G possíveis)"
                );

                let mut trophies = Vec::with_capacity(gpd.achievements.len());
                let mut unlocks = Vec::new();
                for ach in &gpd.achievements {
                    let ext_id = format!("{:04}", ach.achievement_id);
                    let description = if ach.is_unlocked && !ach.unlocked_description.is_empty() {
                        ach.unlocked_description.clone()
                    } else if !ach.locked_description.is_empty() {
                        ach.locked_description.clone()
                    } else {
                        ach.unlocked_description.clone()
                    };
                    let icon_png = gpd.images.get(&u64::from(ach.image_id)).cloned();
                    trophies.push(ParsedTrophyDef {
                        external_trophy_id: ext_id.clone(),
                        name: ach.name.clone(),
                        description,
                        category: TrophyCategory::XboxAchievement,
                        points: ach.gamerscore,
                        is_hidden: ach.is_secret,
                        icon_path: None,
                        embedded_icon_png: icon_png,
                    });
                    if ach.is_unlocked {
                        unlocks.push(ParsedTrophyUnlock {
                            external_trophy_id: ext_id,
                            unlocked_at_utc: ach
                                .unlocked_at_utc
                                .clone()
                                .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string()),
                            native_user_key: profile.xuid.clone(),
                        });
                    }
                }

                batch.sets.push(ParsedTrophySet {
                    console_slug: "xbox360".to_string(),
                    native_user_key: profile.xuid.clone(),
                    external_set_id: format!("XBOX360_{title_id_hex}"),
                    title,
                    detail,
                    icon_path: None,
                    embedded_icon_png: set_icon_png,
                    trophies,
                    unlocks,
                });
            }
        }

        if batch.sets.is_empty() {
            batch.diagnostics.push(
                "Nenhum arquivo .gpd de título com conquistas encontrado no armazenamento do Xenia Canary."
                    .to_string(),
            );
        }
        batch
    }
}

fn discover_xenia_profiles_and_merge(emulator_root_dir: &Path) -> Vec<DiscoveredXeniaProfileData> {
    discover_xenia_profile_gpds(emulator_root_dir)
}

/// Pure helper that builds a synthetic, 100% non-proprietary Xbox 360 XDBF/GPD binary buffer
/// for automated unit and real backend integration tests.
pub fn build_synthetic_xdbf_gpd(
    title_name: Option<&str>,
    achievements: &[ParsedGpdAchievement],
    titles: &[ParsedGpdTitle],
    images: &[(u64, &[u8])],
) -> Vec<u8> {
    let mut entries: Vec<(u16, u64, Vec<u8>)> = Vec::new();

    if let Some(name) = title_name {
        let mut payload = Vec::new();
        for u in name.encode_utf16() {
            payload.extend_from_slice(&u.to_be_bytes());
        }
        payload.extend_from_slice(&0u16.to_be_bytes());
        entries.push((NS_STRING, 0x8000, payload));
    }

    for ach in achievements {
        let mut payload = Vec::new();
        payload.extend_from_slice(&28u32.to_be_bytes());
        payload.extend_from_slice(&ach.achievement_id.to_be_bytes());
        payload.extend_from_slice(&ach.image_id.to_be_bytes());
        payload.extend_from_slice(&(ach.gamerscore as i32).to_be_bytes());
        let mut flags = ach.flags;
        if ach.is_unlocked && (flags & (ACH_FLAG_ACHIEVED_OFFLINE | ACH_FLAG_ACHIEVED_ONLINE)) == 0
        {
            flags |= ACH_FLAG_ACHIEVED_OFFLINE;
        }
        if !ach.is_secret {
            flags |= ACH_FLAG_SHOW_UNACHIEVED;
        } else {
            flags &= !ACH_FLAG_SHOW_UNACHIEVED;
        }
        payload.extend_from_slice(&flags.to_be_bytes());
        let ft = if ach.is_unlocked {
            // 2026-11-27T12:00:00Z in Windows FILETIME ticks
            134_402_544_000_000_000u64
        } else {
            0u64
        };
        payload.extend_from_slice(&ft.to_be_bytes());
        for s in [
            &ach.name,
            &ach.unlocked_description,
            &ach.locked_description,
        ] {
            for u in s.encode_utf16() {
                payload.extend_from_slice(&u.to_be_bytes());
            }
            payload.extend_from_slice(&0u16.to_be_bytes());
        }
        entries.push((NS_ACHIEVEMENT, u64::from(ach.achievement_id), payload));
    }

    for title in titles {
        let tid = u32::from_str_radix(&title.title_id_hex, 16).unwrap_or(0x5841_0001);
        let mut payload = Vec::new();
        payload.extend_from_slice(&tid.to_be_bytes());
        payload.extend_from_slice(&(title.achievements_possible as i32).to_be_bytes());
        payload.extend_from_slice(&(title.achievements_earned as i32).to_be_bytes());
        payload.extend_from_slice(&(title.gamerscore_possible as i32).to_be_bytes());
        payload.extend_from_slice(&(title.gamerscore_earned as i32).to_be_bytes());
        payload.extend_from_slice(&[0u8; 12]);
        payload.extend_from_slice(&134_402_544_000_000_000u64.to_be_bytes());
        for u in title.title_name.encode_utf16() {
            payload.extend_from_slice(&u.to_be_bytes());
        }
        payload.extend_from_slice(&0u16.to_be_bytes());
        entries.push((NS_TITLE, u64::from(tid), payload));
    }

    for (img_id, png_bytes) in images {
        entries.push((NS_IMAGE, *img_id, png_bytes.to_vec()));
    }

    let entry_count = entries.len() as u32;
    let mut out = Vec::new();
    out.extend_from_slice(XDBF_MAGIC);
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&entry_count.to_be_bytes());
    out.extend_from_slice(&entry_count.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());

    let mut data_blob = Vec::new();
    for (ns, eid, payload) in &entries {
        let rel_offset = data_blob.len() as u32;
        out.extend_from_slice(&ns.to_be_bytes());
        out.extend_from_slice(&eid.to_be_bytes());
        out.extend_from_slice(&rel_offset.to_be_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        data_blob.extend_from_slice(payload);
    }
    out.extend_from_slice(&data_blob);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D,
    ];

    #[test]
    fn parses_synthetic_xdbf_gpd_achievements_titles_and_png_icons() {
        let raw = build_synthetic_xdbf_gpd(
            Some("Synthetic Adventure 360"),
            &[
                ParsedGpdAchievement {
                    achievement_id: 1,
                    image_id: 101,
                    gamerscore: 25,
                    flags: ACH_FLAG_ACHIEVED_OFFLINE | ACH_FLAG_SHOW_UNACHIEVED,
                    is_unlocked: true,
                    is_secret: false,
                    unlocked_at_utc: None,
                    name: "First Steps".to_string(),
                    unlocked_description: "Completed the prologue.".to_string(),
                    locked_description: "Complete the prologue.".to_string(),
                },
                ParsedGpdAchievement {
                    achievement_id: 2,
                    image_id: 102,
                    gamerscore: 50,
                    flags: 0,
                    is_unlocked: false,
                    is_secret: true,
                    unlocked_at_utc: None,
                    name: "Hidden Boss".to_string(),
                    unlocked_description: "Defeated the hidden boss.".to_string(),
                    locked_description: "Secret achievement.".to_string(),
                },
            ],
            &[ParsedGpdTitle {
                title_id_hex: "584111F7".to_string(),
                title_name: "Synthetic Adventure 360".to_string(),
                achievements_earned: 1,
                achievements_possible: 2,
                gamerscore_earned: 25,
                gamerscore_possible: 75,
                last_played_at_utc: None,
            }],
            &[(0x8000, TINY_PNG), (101, TINY_PNG)],
        );

        let parsed = parse_xdbf_gpd(&raw).expect("parse synthetic gpd");
        assert_eq!(
            parsed.title_string.as_deref(),
            Some("Synthetic Adventure 360")
        );
        assert_eq!(parsed.achievements.len(), 2);
        assert!(parsed.achievements[0].is_unlocked);
        assert!(!parsed.achievements[0].is_secret);
        assert_eq!(parsed.achievements[0].gamerscore, 25);
        assert!(parsed.achievements[0].unlocked_at_utc.is_some());
        assert!(!parsed.achievements[1].is_unlocked);
        assert!(parsed.achievements[1].is_secret);
        assert_eq!(parsed.titles.len(), 1);
        assert_eq!(parsed.titles[0].title_id_hex, "584111F7");
        assert_eq!(
            parsed.images.get(&0x8000).map(Vec::as_slice),
            Some(TINY_PNG)
        );
    }

    #[test]
    fn rejects_corrupt_or_truncated_gpd_without_panicking() {
        assert!(parse_xdbf_gpd(b"").is_err());
        assert!(parse_xdbf_gpd(b"NOT_XDBF_HEADER_DATA_123456").is_err());
        let mut truncated = Vec::from(&b"XDBF"[..]);
        truncated.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        truncated.extend_from_slice(&50u32.to_be_bytes());
        truncated.extend_from_slice(&50u32.to_be_bytes());
        truncated.extend_from_slice(&0u32.to_be_bytes());
        truncated.extend_from_slice(&0u32.to_be_bytes());
        assert!(parse_xdbf_gpd(&truncated).is_err());
    }

    #[test]
    fn converts_windows_filetime_to_exact_utc_rfc3339() {
        // 1970-01-01T00:00:00Z = 116444736000000000
        assert_eq!(
            filetime_to_utc_rfc3339(116_444_736_000_000_000).as_deref(),
            Some("1970-01-01T00:00:00Z")
        );
        assert_eq!(filetime_to_utc_rfc3339(0), None);
        // 2026-11-27T12:00:00Z
        assert_eq!(
            filetime_to_utc_rfc3339(134_402_544_000_000_000).as_deref(),
            Some("2026-11-27T12:00:00Z")
        );
    }
}

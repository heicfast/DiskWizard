//! $FILE_NAME (0x30): parent reference, four NTFS timestamps, sizes,
//! namespace, UTF-16LE name. Layout: parent u64 @0, times @8/0x10/0x18/0x20,
//! allocated @0x28, real @0x30, flags @0x38, reserved @0x3C, name length
//! (chars) @0x40, namespace @0x41, name @0x42 (REF-NTFS-DEEP.md —
//! ntfs-recover / mft-rescue; REF-FORENSIC.md — TSK ntfs.c).

use super::{read_u32, read_u64};
use crate::error::{Error, Result};

pub const NAMESPACE_POSIX: u8 = 0;
pub const NAMESPACE_WIN32: u8 = 1;
pub const NAMESPACE_DOS: u8 = 2;
pub const NAMESPACE_WIN32_AND_DOS: u8 = 3;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct FileTimes {
    pub created: Option<i64>,
    pub modified: Option<i64>,
    pub mft_modified: Option<i64>,
    pub accessed: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct FileName {
    pub parent_reference: u64,
    pub times: FileTimes,
    pub allocated_size: u64,
    pub real_size: u64,
    pub flags: u32,
    pub name: String,
    pub namespace: u8,
}

fn ts(v: u64) -> Option<i64> {
    super::ntfs_to_unix_millis(v)
}

pub fn parse(content: &[u8]) -> Result<FileName> {
    if content.len() < 0x42 {
        return Err(Error::parse("$FILE_NAME content below 0x42 bytes", 0));
    }
    let parent_reference = read_u64(content, 0)?;
    let times = FileTimes {
        created: ts(read_u64(content, 8)?),
        modified: ts(read_u64(content, 0x10)?),
        mft_modified: ts(read_u64(content, 0x18)?),
        accessed: ts(read_u64(content, 0x20)?),
    };
    let allocated_size = read_u64(content, 0x28)?;
    let real_size = read_u64(content, 0x30)?;
    let flags = read_u32(content, 0x38)?;
    let name_len = content[0x40] as usize;
    let namespace = content[0x41];
    let end = 0x42usize
        .checked_add(name_len * 2)
        .ok_or_else(|| Error::parse("$FILE_NAME name length overflow", 0x40))?;
    if end > content.len() {
        return Err(Error::parse("$FILE_NAME name overruns attribute", 0x42));
    }
    let units: Vec<u16> = (0..name_len)
        .map(|i| u16::from_le_bytes([content[0x42 + 2 * i], content[0x42 + 2 * i + 1]]))
        .collect();
    Ok(FileName {
        parent_reference,
        times,
        allocated_size,
        real_size,
        flags,
        name: String::from_utf16_lossy(&units),
        namespace,
    })
}

/// Display-name preference: Win32 long name first, then POSIX, then the
/// Win32+DOS alias, then DOS (see REF-NTFS-DEEP.md for the alternative
/// mft-rescue ordering — this engine documents its choice).
pub fn namespace_rank(namespace: u8) -> u8 {
    match namespace {
        NAMESPACE_WIN32 => 0,
        NAMESPACE_POSIX => 1,
        NAMESPACE_WIN32_AND_DOS => 2,
        NAMESPACE_DOS => 3,
        _ => 4,
    }
}

pub fn choose(candidates: &[FileName]) -> Option<&FileName> {
    candidates
        .iter()
        .min_by_key(|f| (namespace_rank(f.namespace), f.name.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(name: &str, parent: u64, namespace: u8) -> Vec<u8> {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut c = vec![0u8; 0x42 + units.len() * 2];
        c[0..8].copy_from_slice(&parent.to_le_bytes());
        c[8..16].copy_from_slice(&1164447360000000u64.to_le_bytes()); // created (1970-01-01)
        c[0x10..0x18].copy_from_slice(&1164447361000000u64.to_le_bytes()); // modified (+100ms)
        c[0x28..0x30].copy_from_slice(&100u64.to_le_bytes());
        c[0x30..0x38].copy_from_slice(&90u64.to_le_bytes());
        c[0x40] = units.len() as u8;
        c[0x41] = namespace;
        for (i, u) in units.iter().enumerate() {
            c[0x42 + 2 * i..0x44 + 2 * i].copy_from_slice(&u.to_le_bytes());
        }
        c
    }

    #[test]
    fn parses_name_parent_and_namespace() {
        let f = parse(&content("photo.jpg", 5, NAMESPACE_WIN32)).unwrap();
        assert_eq!(f.name, "photo.jpg");
        assert_eq!(f.parent_reference, 5);
        assert_eq!(f.real_size, 90);
        assert_eq!(f.times.created, Some(0)); // 100ns → 1601-01-01 → epoch millis
        assert_eq!(f.times.modified, Some(100));
    }

    #[test]
    fn chooses_win32_over_dos_alias() {
        let a = parse(&content("PHOTO~1.JPG", 5, NAMESPACE_WIN32_AND_DOS)).unwrap();
        let b = parse(&content("photo.jpg", 5, NAMESPACE_WIN32)).unwrap();
        let candidates = [a, b];
        let chosen = choose(&candidates).unwrap();
        assert_eq!(chosen.name, "photo.jpg");
    }

    #[test]
    fn truncated_name_rejected() {
        let mut c = content("longname.txt", 5, NAMESPACE_WIN32);
        c.truncate(c.len() - 2); // chop one char
        assert!(parse(&c).is_err());
    }
}

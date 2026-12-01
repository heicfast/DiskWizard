//! Metafile identification (the reference engine's name+flags test).
//!
//! The reference's metafile test requires BOTH signals on the record
//! (NTFSSearchDLL: FUN_180040d70 @ decompile :51895-51940 — a
//! $STANDARD_INFORMATION attribute with the hidden+system flag bits 0x2|0x4
//! AND a $FILE_NAME whose name matches the metafile table via
//! FUN_180040f20 @ :52006-52011); the batch loop additionally drops any
//! record whose chosen name starts with `$` (FUN_18001acc0 @ :21186) — the
//! catch-all that covers metafiles beyond the table.
//!
//! The table's full 15 entries are not enumerated in the corpus (REF-NTFS
//! §5); the documented literal set is listed here and the `$`-prefix filter
//! (also cited) covers the class. Nothing beyond the documented set is
//! invented.

use super::attribute::{AttrData, Attribute, ATTR_FILE_NAME, ATTR_STANDARD_INFORMATION};
use super::filename;

/// Metafile names documented in the corpus's engine ([SD] name literals:
/// :51875-52113, :5295-5316, :19641, :19761 — see worklog/REF-NTFS.md
/// §Port-relevant constants). `$Tops` is byte-exact in the decompile and
/// matches no real NTFS metafile; it is preserved as-is.
pub const METAFILE_NAMES: &[&str] = &[
    "$MFT",
    "$MFTMirr",
    "$LogFile",
    "$Volume",
    "$AttrDef",
    "$Bitmap",
    "$Boot",
    "$BadClus",
    "$Secure",
    "$UpCase",
    "$Extend",
    "$UsnJrnl",
    "$TxfLog",
    "$RmMetadata",
    "$Repair",
    "$Tops",
];

/// $STANDARD_INFORMATION DOS permission flags (resident content, +0x20).
pub const SI_FLAG_SYSTEM: u32 = 0x4;
pub const SI_FLAG_HIDDEN: u32 = 0x2;

/// The hidden+system pair the reference requires of metafiles
/// (FUN_180040d70 @ :51914-51918).
pub const SI_FLAG_METAFILE: u32 = SI_FLAG_HIDDEN | SI_FLAG_SYSTEM;

/// Read the $STANDARD_INFORMATION flags (resident content, u32 @ +0x20) if
/// the record carries one.
pub fn standard_information_flags(buf: &[u8], attrs: &[Attribute]) -> Option<u32> {
    for a in attrs {
        if a.attr_type != ATTR_STANDARD_INFORMATION {
            continue;
        }
        if let AttrData::Resident(r) = &a.data {
            let end = r.content_offset.checked_add(r.content_len as usize)?;
            let c = buf.get(r.content_offset..end)?;
            // flags live at +0x20 of the $SI content (NTFS layout; the
            // reference reads the DOS permission flags through the 0x10
            // attribute's resident content)
            let f = c.get(0x20..0x24)?;
            return Some(u32::from_le_bytes([f[0], f[1], f[2], f[3]]));
        }
    }
    None
}

/// True when one of the record's $FILE_NAME attributes carries `name` and
/// the record is hidden+system flagged — the reference's two-signal metafile
/// test (FUN_180040e40 wraps FUN_180040d70 @ :51945-51955).
pub fn is_named_metafile(buf: &[u8], attrs: &[Attribute], name: &str) -> bool {
    match standard_information_flags(buf, attrs) {
        Some(flags) if flags & SI_FLAG_METAFILE == SI_FLAG_METAFILE => {}
        _ => return false,
    }
    has_file_name(buf, attrs, name)
}

/// True when any resident $FILE_NAME attribute carries exactly `name`
/// (any namespace).
pub fn has_file_name(buf: &[u8], attrs: &[Attribute], name: &str) -> bool {
    for a in attrs {
        if a.attr_type != ATTR_FILE_NAME {
            continue;
        }
        if let AttrData::Resident(r) = &a.data {
            let end = match r.content_offset.checked_add(r.content_len as usize) {
                Some(e) if e <= buf.len() => e,
                _ => continue,
            };
            if let Ok(f) = filename::parse(&buf[r.content_offset..end]) {
                if f.name == name {
                    return true;
                }
            }
        }
    }
    false
}

/// True when the name is that of a known metafile (the two-signal test
/// against the table).
pub fn is_metafile_name(name: &str) -> bool {
    METAFILE_NAMES.contains(&name)
}

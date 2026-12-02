//! NTFS on-disk types and the volume facade.
//!
//! Layouts verified against Microsoft docs where public (worklog/PLATFORM-DOCS.md,
//! 2026-11-30) and against reference implementations where docs do not go
//! (TSK `ntfs.c` — worklog/REF-FORENSIC.md; ntfs-3g — worklog/REF-NTFS-DEEP.md).

pub mod attribute;
pub mod bitmap;
pub mod boot;
pub mod filename;
pub mod lznt1;
pub mod metafiles;
pub mod mft;
pub mod record;
pub mod runlist;
pub mod volume_check;

pub use attribute::{AttrData, Attribute, Resident};
pub use boot::BootSector;
pub use filename::{FileName, FileTimes};
pub use mft::MftReader;
pub use runlist::DataRun;

use crate::device::Device;
use crate::error::{Error, Result};
use std::sync::Arc;

pub const ROOT_RECORD: u64 = 5;
pub const BITMAP_RECORD: u64 = 6;
/// The `$Volume` metadata record (volume name + version/flags).
pub const VOLUME_RECORD: u64 = 3;

/// MFT record reference: low 48 bits record number, high 16 sequence
/// (REF-FORENSIC.md — TSK; REF-NTFS-DEEP.md — parent-ref decoding).
pub fn record_number(reference: u64) -> u64 {
    reference & 0x0000_FFFF_FFFF_FFFF
}

/// NTFS timestamps: 100ns units since 1601-01-01 UTC (PLATFORM-DOCS.md §3).
pub fn ntfs_to_unix_millis(t: u64) -> Option<i64> {
    let millis = t / 10_000;
    let unix = millis as i128 - 116_444_736_000i128;
    if unix > i64::MAX as i128 || unix < i64::MIN as i128 {
        None
    } else {
        Some(unix as i64)
    }
}

pub fn read_u16(buf: &[u8], off: usize) -> Result<u16> {
    let b = take(buf, off, 2)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

pub fn read_u32(buf: &[u8], off: usize) -> Result<u32> {
    let b = take(buf, off, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn read_u64(buf: &[u8], off: usize) -> Result<u64> {
    let b = take(buf, off, 8)?;
    Ok(u64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

fn take(buf: &[u8], off: usize, n: usize) -> Result<&[u8]> {
    let end = off
        .checked_add(n)
        .ok_or_else(|| Error::parse("offset overflow", off))?;
    if end > buf.len() {
        return Err(Error::parse("read past end of buffer", off));
    }
    Ok(&buf[off..end])
}

/// Open NTFS volume: boot sector → $MFT bootstrap → record addressing.
pub struct NtfsVolume {
    pub device: Arc<dyn Device>,
    pub boot: BootSector,
    pub mft: MftReader,
}

impl NtfsVolume {
    pub fn open(device: Arc<dyn Device>) -> Result<Self> {
        let mut sector = vec![0u8; 512];
        device.read_at(0, &mut sector)?;
        let boot = BootSector::parse(&sector)?;
        let mft = MftReader::from_boot(&*device, &boot)?;
        Ok(Self { device, boot, mft })
    }

    pub fn cluster_size(&self) -> u64 {
        self.boot.cluster_size
    }

    pub fn read_record(&self, record: u64, buf: &mut Vec<u8>) -> Result<()> {
        self.mft.read_record(&*self.device, record, buf)
    }

    /// The volume label: record 3's resident `$VOLUME_NAME` (type 0x70),
    /// UTF-16LE. `None` when the volume carries no label (an unnamed
    /// volume is a legal real-world state) or the record is unreadable.
    /// Used for the `.rsf` auto-save name the same way the reference uses
    /// the volume name (corpus rsf-format--scan-session.md §5.5,
    /// sanitizer FUN_140286930).
    pub fn volume_label(&self) -> Option<String> {
        let mut buf = Vec::new();
        self.mft
            .read_record_with_mirr(&*self.device, VOLUME_RECORD, &mut buf)
            .ok()?;
        record::validate_and_fixup(&mut buf, self.boot.bytes_per_sector).ok()?;
        let hdr = record::parse_header(&buf).ok()?;
        let attrs =
            attribute::iterate(&buf, hdr.attributes_offset as usize, hdr.used_size as usize)
                .ok()?;
        for a in attrs {
            if a.attr_type != 0x70 {
                continue;
            }
            if let AttrData::Resident(r) = a.data {
                let start = r.content_offset;
                let end = start
                    .checked_add(r.content_len as usize)
                    .unwrap_or(buf.len())
                    .min(buf.len());
                if start >= end || (end - start) % 2 != 0 {
                    return None;
                }
                let units: Vec<u16> = buf[start..end]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let label = String::from_utf16_lossy(&units);
                let trimmed = label.trim_matches(|c: char| c == '\0' || c.is_whitespace());
                if trimmed.is_empty() {
                    return None;
                }
                return Some(trimmed.to_string());
            }
        }
        None
    }
}

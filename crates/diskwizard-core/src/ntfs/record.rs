//! MFT record header + USA fixup.
//!
//! Fixup semantics (REF-NTFS-DEEP.md; REF-FORENSIC.md — TSK
//! ntfs_dinode_load, where the fixup check IS the corruption test): the last
//! u16 of every sector is overwritten with the USN; USA[0] holds the USN and
//! USA[1+i] the original values. A mismatched USN means a torn record —
//! rejected, never swallowed (ntfs-recover's mft_record.rs:104-109 bug must
//! not be reproduced).

use super::{read_u16, read_u32, read_u64};
use crate::error::{Error, Result};

pub const RECORD_MAGIC: [u8; 4] = *b"FILE";
pub const CORRUPT_MAGIC: [u8; 4] = *b"BAAD";
pub const FLAG_IN_USE: u16 = 0x0001;
pub const FLAG_DIRECTORY: u16 = 0x0002;

#[derive(Debug, Clone)]
pub struct RecordHeader {
    pub usa_offset: u16,
    pub usa_count: u16,
    pub sequence: u16,
    pub attributes_offset: u16,
    pub in_use: bool,
    pub is_directory: bool,
    pub used_size: u32,
    pub allocated_size: u32,
    pub base_record: u64,
    pub next_attr_id: u16,
}

pub fn parse_header(buf: &[u8]) -> Result<RecordHeader> {
    if buf.len() < 48 {
        return Err(Error::parse("MFT record shorter than 48-byte header", 0));
    }
    if buf[0..4] != RECORD_MAGIC {
        return Err(Error::parse("record magic is not FILE", 0));
    }
    let usa_offset = read_u16(buf, 4)?;
    let usa_count = read_u16(buf, 6)?;
    let sequence = read_u16(buf, 16)?;
    let attributes_offset = read_u16(buf, 20)?;
    let flags = read_u16(buf, 22)?;
    let used_size = read_u32(buf, 24)?;
    let allocated_size = read_u32(buf, 28)?;
    let base_record = read_u64(buf, 32)?;
    let next_attr_id = read_u16(buf, 40)?;
    if usa_offset < 48 {
        return Err(Error::parse("USA offset inside header", 4));
    }
    if usa_count < 1 {
        return Err(Error::parse("USA count is zero", 6));
    }
    if attributes_offset as usize > buf.len() {
        return Err(Error::parse("attributes offset beyond record", 20));
    }
    if used_size > allocated_size {
        return Err(Error::parse("used size exceeds allocated size", 24));
    }
    if allocated_size as usize > buf.len() {
        return Err(Error::parse("allocated size beyond record", 28));
    }
    Ok(RecordHeader {
        usa_offset,
        usa_count,
        sequence,
        attributes_offset,
        in_use: flags & FLAG_IN_USE != 0,
        is_directory: flags & FLAG_DIRECTORY != 0,
        used_size,
        allocated_size,
        base_record,
        next_attr_id,
    })
}

/// Apply the update sequence fixup in place. `sector_size` is the volume
/// bytes-per-sector from the boot sector. Any USN mismatch rejects the
/// record as torn (Error::TornRecord) — torn data is never passed on.
pub fn apply_fixup(buf: &mut [u8], sector_size: u16) -> Result<()> {
    let header = parse_header(buf)?;
    let ss = sector_size as usize;
    if ss < 256 || !ss.is_power_of_two() {
        return Err(Error::parse("implausible sector size for fixup", 0));
    }
    if !buf.len().is_multiple_of(ss) {
        return Err(Error::parse("record size not a multiple of sector size", 0));
    }
    let sectors = buf.len() / ss;
    if header.usa_count as usize != sectors + 1 {
        return Err(Error::parse("USA count does not cover every sector", 6));
    }
    let usn = read_u16(buf, header.usa_offset as usize)?;
    for i in 0..sectors {
        let tail = i * ss + ss - 2;
        if read_u16(buf, tail)? != usn {
            return Err(Error::TornRecord);
        }
        let original = read_u16(buf, header.usa_offset as usize + 2 * (i + 1))?;
        buf[tail] = original as u8;
        buf[tail + 1] = (original >> 8) as u8;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a 1024-byte record body with a valid USA at offset 48 (tests
    /// share this with the testkit via the documented layout).
    fn record_with_tails(tail_values: [u16; 2]) -> Vec<u8> {
        let mut b = vec![0u8; 1024];
        b[0..4].copy_from_slice(&RECORD_MAGIC);
        b[4..6].copy_from_slice(&48u16.to_le_bytes()); // usa_offset
        b[6..8].copy_from_slice(&3u16.to_le_bytes()); // usa_count = 2 sectors + 1
        b[16..18].copy_from_slice(&7u16.to_le_bytes()); // sequence
        b[20..22].copy_from_slice(&56u16.to_le_bytes()); // attributes_offset
        b[22..24].copy_from_slice(&FLAG_IN_USE.to_le_bytes());
        b[24..28].copy_from_slice(&1024u32.to_le_bytes()); // used
        b[28..32].copy_from_slice(&1024u32.to_le_bytes()); // allocated
                                                           // USA at 48: [usn=3, orig0, orig1]
        b[48..50].copy_from_slice(&3u16.to_le_bytes());
        b[50..52].copy_from_slice(&tail_values[0].to_le_bytes());
        b[52..54].copy_from_slice(&tail_values[1].to_le_bytes());
        // sector tails carry the USN
        b[510..512].copy_from_slice(&3u16.to_le_bytes());
        b[1022..1024].copy_from_slice(&3u16.to_le_bytes());
        b
    }

    #[test]
    fn fixup_restores_originals() {
        let mut b = record_with_tails([0xABCD, 0x1234]);
        apply_fixup(&mut b, 512).unwrap();
        assert_eq!(&b[510..512], &0xABCDu16.to_le_bytes());
        assert_eq!(&b[1022..1024], &0x1234u16.to_le_bytes());
    }

    #[test]
    fn torn_record_rejected() {
        let mut b = record_with_tails([0xABCD, 0x1234]);
        b[511] ^= 0xFF; // corrupt the USN tail of sector 0
        assert!(matches!(apply_fixup(&mut b, 512), Err(Error::TornRecord)));
    }

    #[test]
    fn header_fields_and_magic_validation() {
        let b = record_with_tails([0, 0]);
        let h = parse_header(&b).unwrap();
        assert!(h.in_use);
        assert_eq!(h.sequence, 7);
        assert_eq!(h.usa_count, 3);
        let mut bad = b.clone();
        bad[0] = b'X';
        assert!(parse_header(&bad).is_err());
    }

    #[test]
    fn bad_usa_count_rejected() {
        let mut b = record_with_tails([0, 0]);
        b[6..8].copy_from_slice(&4u16.to_le_bytes()); // wrong count
        assert!(apply_fixup(&mut b, 512).is_err());
    }
}

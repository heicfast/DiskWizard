//! MFT record header + USA fixup.
//!
//! Fixup semantics (clean-room port from the reference engine — NTFSSearchDLL,
//! worklog/REF-NTFS.md §2; the previous strict model came from the
//! ntfs-recover reference, a different codebase whose swallowed-mismatch bug
//! shaped the original "reject any torn record" rule):
//!
//! - The USN is compared on **only the first two sector tails** (reference
//!   FUN_1800411f0 @ decompile :52129-52134 — loop bound
//!   `(usa_count − 1) && 2`); tails beyond the first two are not USN-checked.
//! - The fixup replaces every covered sector tail with the original from the
//!   USA array, but only when the USN check passed (reference FUN_180041a20 @
//!   :52442-52468 runs the check first; failure ⇒ no apply).
//! - Record acceptance rides the **attribute walk** (reference FUN_180041bb0
//!   @ :52513-52543): valid iff the walk validates. A USN mismatch is
//!   swallowed when the walk passes — salvage-over-purity; the record is then
//!   accepted in its on-disk form (`Fixup::ToleratedRaw`). A record whose walk
//!   fails is rejected regardless of its USNs.
//! - Header plausibility gates precede the fixup (reference FUN_180046160 @
//!   :55187-55227): USA count < 0x11, allocated size a 0x400 multiple and
//!   ≤ 0x1000, allocated/0x200 ≥ USA count − 1, USA offset within bounds.

use super::{read_u16, read_u32, read_u64};
use crate::error::{Error, Result};

pub const RECORD_MAGIC: [u8; 4] = *b"FILE";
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

/// Outcome of record validation + fixup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixup {
    /// USN verified on the checked tails; every covered sector tail restored
    /// from the USA array.
    Applied,
    /// A covered tail failed the USN check, so the fixup was NOT applied —
    /// but the attribute walk validated the record on its raw bytes. The
    /// record is accepted in on-disk form: its sector tails still carry the
    /// USN in place of the original bytes (bounded: two bytes per covered
    /// sector). Reference FUN_180041bb0 @ :52513-52543 (salvage-over-purity,
    /// worklog/REF-LOADERS.md §validation).
    ToleratedRaw,
}

/// Validate and fix up one MFT record buffer in place (the reference's
/// record-validator model — see the module docs for the citation chain).
/// `sector_size` is the volume bytes-per-sector from the boot sector.
///
/// Returns `Ok(Fixup::Applied)` when the fixup was applied, or
/// `Ok(Fixup::ToleratedRaw)` when a tail failed the USN check but the
/// attribute walk validated the record anyway. Any failure — implausible
/// header, broken attribute walk, USA out of range — is an `Err`.
pub fn validate_and_fixup(buf: &mut [u8], sector_size: u16) -> Result<Fixup> {
    let header = parse_header(buf)?;
    let ss = sector_size as usize;
    if ss < 256 || !ss.is_power_of_two() {
        return Err(Error::parse("implausible sector size for fixup", 0));
    }
    if !buf.len().is_multiple_of(ss) {
        return Err(Error::parse("record size not a multiple of sector size", 0));
    }
    let sectors = buf.len() / ss;
    // Header-plausibility gate (reference FUN_180046160 @ :55187-55227).
    // (The USA offset lower bound here is parse_header's >= 48, stricter than
    // the reference's 0x2A — real NTFS records carry 48; documented in
    // docs/PARITY-DELTAS.md D12.)
    if header.usa_count >= 0x11 {
        return Err(Error::parse("USA count implausible", 6));
    }
    if header.allocated_size % 0x400 != 0 {
        return Err(Error::parse("allocated size not a 0x400 multiple", 28));
    }
    if header.allocated_size > 0x1000 {
        return Err(Error::parse("allocated size above record bound", 28));
    }
    if (header.allocated_size as u64) / 0x200 < (header.usa_count as u64).saturating_sub(1) {
        return Err(Error::parse("USA count exceeds allocated sectors", 6));
    }
    if header.usa_offset > 0x100 {
        return Err(Error::parse("USA offset implausible", 4));
    }
    let covered = (header.usa_count as usize).saturating_sub(1).min(sectors);
    let usn = read_u16(buf, header.usa_offset as usize)?;
    // USN check: only the first two covered tails (reference FUN_1800411f0 @
    // :52129-52134).
    let usn_ok = (0..covered.min(2)).all(|i| {
        let tail = i * ss + ss - 2;
        match read_u16(buf, tail) {
            Ok(v) => v == usn,
            Err(_) => false,
        }
    });
    if usn_ok {
        // Apply: every covered tail (reference FUN_180041a20 @ :52442-52468).
        for i in 0..covered {
            let tail = i * ss + ss - 2;
            let original = read_u16(buf, header.usa_offset as usize + 2 * (i + 1))?;
            buf[tail] = original as u8;
            buf[tail + 1] = (original >> 8) as u8;
        }
    }
    // Attribute walk on the (possibly raw) buffer — the acceptance gate
    // (reference FUN_180041bb0 @ :52513-52543: valid iff the walk passes).
    super::attribute::iterate(
        buf,
        header.attributes_offset as usize,
        header.used_size as usize,
    )?;
    if usn_ok {
        Ok(Fixup::Applied)
    } else {
        Ok(Fixup::ToleratedRaw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a 1024-byte record body with a valid USA at offset 48 and an
    /// attribute END terminator at 56 (so the attribute walk validates).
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
        b[56..60].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // END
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
        assert!(matches!(
            validate_and_fixup(&mut b, 512),
            Ok(Fixup::Applied)
        ));
        assert_eq!(&b[510..512], &0xABCDu16.to_le_bytes());
        assert_eq!(&b[1022..1024], &0x1234u16.to_le_bytes());
    }

    #[test]
    fn torn_tail_with_valid_walk_is_tolerated_raw() {
        // Reference FUN_180041bb0 @ :52513-52543: the USN mismatch is
        // swallowed when the attribute walk passes — the record is accepted
        // in on-disk form (tails keep their raw bytes, fixup not applied).
        let mut b = record_with_tails([0xABCD, 0x1234]);
        b[511] ^= 0xFF; // corrupt the USN tail of sector 0
        assert!(matches!(
            validate_and_fixup(&mut b, 512),
            Ok(Fixup::ToleratedRaw)
        ));
        // The fixup was NOT applied: sector 1's tail still carries the USN.
        assert_eq!(&b[1022..1024], &3u16.to_le_bytes());
    }

    #[test]
    fn torn_tail_with_broken_walk_is_rejected() {
        // The walk is the acceptance gate: when it fails, the record is
        // rejected regardless of the USN state.
        let mut b = record_with_tails([0xABCD, 0x1234]);
        b[511] ^= 0xFF; // torn tail
        b[56] = 0x00; // break the END marker -> attr walk fails
        assert!(validate_and_fixup(&mut b, 512).is_err());
    }

    #[test]
    fn broken_walk_with_clean_usn_is_rejected() {
        let mut b = record_with_tails([0, 0]);
        // Destroy the END terminator and leave zeros: attr type 0 with a
        // zero length fails the minimum-length walk check.
        b[56..60].copy_from_slice(&0u32.to_le_bytes());
        assert!(validate_and_fixup(&mut b, 512).is_err());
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
    fn plausibility_bounds_rejected() {
        // USA count beyond the ratio bound (4 covered sectors claimed by a
        // 2-sector record): rejected (reference FUN_180046160).
        let mut b = record_with_tails([0, 0]);
        b[6..8].copy_from_slice(&5u16.to_le_bytes());
        assert!(validate_and_fixup(&mut b, 512).is_err());
        // Allocated size not a 0x400 multiple.
        let mut b = record_with_tails([0, 0]);
        b[28..32].copy_from_slice(&1025u32.to_le_bytes());
        assert!(validate_and_fixup(&mut b, 512).is_err());
        // Allocated size above the 0x1000 bound.
        let mut b = record_with_tails([0, 0]);
        b[28..32].copy_from_slice(&8192u32.to_le_bytes());
        assert!(validate_and_fixup(&mut b, 512).is_err());
    }

    #[test]
    fn partial_usa_coverage_is_reference_tolerated() {
        // A record whose USA covers fewer sectors than the buffer: the
        // reference's apply loop is bounded by usa_count−1, not by the
        // buffer (FUN_180041a20 @ :52457-52463) — accepted, only the covered
        // tails are touched.
        let mut b = vec![0u8; 2048];
        b[..1024].copy_from_slice(&record_with_tails([0xABCD, 0x1234]));
        // usa_count stays 3 (covers 2 sectors of the 4-sector buffer); the
        // last two sector tails carry garbage USNs — not covered, not
        // checked, not applied.
        b[1534..1536].copy_from_slice(&0xDEADu16.to_le_bytes());
        b[2046..2048].copy_from_slice(&0xBEEFu16.to_le_bytes());
        assert!(matches!(
            validate_and_fixup(&mut b, 512),
            Ok(Fixup::Applied)
        ));
        assert_eq!(&b[510..512], &0xABCDu16.to_le_bytes());
        // Uncovered tails untouched.
        assert_eq!(&b[1534..1536], &0xDEADu16.to_le_bytes());
        assert_eq!(&b[2046..2048], &0xBEEFu16.to_le_bytes());
    }
}

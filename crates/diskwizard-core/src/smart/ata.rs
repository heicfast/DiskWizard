//! Pure parser for the 512-byte ATA SMART READ DATA attribute table
//! (command 0xB0 / feature 0xD0 response; worklog/REF-ATA-SMART.md §4).
//!
//! Layout is ATA-spec/community-documented (NOT a Microsoft structure —
//! the sheet records exactly which parts come from where): 2-byte version
//! at offset 0, then 30 entries × 12 bytes starting at offset 2, each
//! entry `id, flags(2 LE), current, worst, raw[6 LE], reserved`; id 0
//! terminates the table. Runs on every platform; the Windows provider
//! (smart::win::ata) obtains the bytes via SMART_RCV_DRIVE_DATA and hands
//! the 512-byte bBuffer tail to [`parse_ata_smart_table`].

use super::{known_ata_name, AtaAttribute};
use crate::error::{Error, Result};

/// Size of the READ DATA response sector (REF-ATA-SMART §1 buffer rule:
/// output ≥ sizeof(SENDCMDOUTPARAMS) - 1 + 512).
pub const ATA_SMART_TABLE_BYTES: usize = 512;

/// Attribute entries the table can hold: 30 × 12 bytes after the 2-byte
/// version word (REF-ATA-SMART §4).
pub const ATA_ATTRIBUTE_CAPACITY: usize = 30;

/// Offset of the first attribute entry (after the version word).
const OFF_FIRST_ATTRIBUTE: usize = 2;
/// One attribute entry: id(1) flags(2) current(1) worst(1) raw(6) resv(1).
const ATA_ATTRIBUTE_ENTRY_BYTES: usize = 12;

/// Version-word sanity bounds: the SMART READ DATA version lives at
/// offset 0-1 (little-endian). Observed values across vendors are small
/// (commonly 0x0000-0x0040 family); a word with either byte ≥ 0x80 is
/// treated as "not a SMART table" — the parse fails typed rather than
/// returning garbage entries (bounds chosen from the community-documented
/// value family, REF-ATA-SMART §4; deliberately permissive).
const ATA_VERSION_MAX_BYTE: u8 = 0x7f;

/// Parse the 512-byte attribute table.
///
/// Entries are consumed until id 0 (the terminator) or the 30th entry;
/// whichever comes first. Current/worst of 0 mean "not reported" for the
/// normalized-value semantics and are carried as `None` — never a fake 0
/// health value (REF-ATA-SMART §4 raw semantics).
///
/// # Errors
/// `Error::Parse` when the buffer is shorter than 512 bytes or the
/// version word fails the sanity bound.
pub fn parse_ata_smart_table(table: &[u8]) -> Result<Vec<AtaAttribute>> {
    if table.len() < ATA_SMART_TABLE_BYTES {
        return Err(Error::parse(
            "ata smart table: buffer shorter than 512",
            table.len(),
        ));
    }
    let version_lo = table[0];
    let version_hi = table[1];
    if version_lo > ATA_VERSION_MAX_BYTE || version_hi > ATA_VERSION_MAX_BYTE {
        return Err(Error::parse("ata smart table: implausible version word", 0));
    }

    let mut attrs = Vec::new();
    for n in 0..ATA_ATTRIBUTE_CAPACITY {
        let base = OFF_FIRST_ATTRIBUTE + n * ATA_ATTRIBUTE_ENTRY_BYTES;
        let id = table[base];
        if id == 0 {
            break; // terminator per the spec layout
        }
        let flags = u16::from_le_bytes([table[base + 1], table[base + 2]]);
        let current = table[base + 3];
        let worst = table[base + 4];
        let mut raw_bytes = [0u8; 6];
        raw_bytes.copy_from_slice(&table[base + 5..base + 11]);
        let raw = raw_bytes
            .iter()
            .enumerate()
            .fold(0u64, |acc, (i, &b)| acc | (b as u64) << (8 * i));
        // Normalized current/worst are 0-254 by spec (255 = vendor); 0 is
        // "not reported" for most vendors' current — carried as None.
        let current = if current == 0 { None } else { Some(current) };
        let worst = if worst == 0 { None } else { Some(worst) };
        attrs.push(AtaAttribute {
            id,
            flags,
            current,
            worst,
            // Thresholds are NOT part of the READ DATA response (they need
            // feature 0xD1, whose response layout Microsoft does not
            // document — REF-ATA-SMART §6): None unless a real threshold
            // read is ever added.
            threshold: None,
            raw,
            raw_bytes,
            name: known_ata_name(id).map(|s| s.to_string()),
        });
    }
    Ok(attrs)
}

/// Sum of the raw values of the "media damage" attributes the unified
/// model derives `media_errors` from: 5 Reallocated, 197 Current Pending,
/// 198 Offline Uncorrectable (SMART-PLAN §1.1). Attributes absent from
/// the table contribute nothing. The derivation itself is recorded in the
/// provenance map by the provider — this function is pure arithmetic.
pub fn derived_media_errors(attrs: &[AtaAttribute]) -> u64 {
    attrs
        .iter()
        .filter(|a| matches!(a.id, 5 | 197 | 198))
        .map(|a| a.raw)
        .sum()
}

/// Raw power-on hours (attribute 9) if present — carried verbatim; vendor
/// encodings vary and the UI shows the raw value (SMART-PLAN §1.1: ATA
/// attr 9 semantics vary, no re-encoding).
pub fn raw_power_on_hours(attrs: &[AtaAttribute]) -> Option<u64> {
    attrs.iter().find(|a| a.id == 9).map(|a| a.raw)
}

/// Raw temperature from attribute 194 (preferred) or 190 (Airflow
/// Temperature, the legacy variant) — the choice is visible to callers
/// via the returned attribute id (SMART-PLAN §1.1).
pub fn raw_temperature(attrs: &[AtaAttribute]) -> Option<(u8, u64)> {
    attrs
        .iter()
        .find(|a| a.id == 194)
        .or_else(|| attrs.iter().find(|a| a.id == 190))
        .map(|a| (a.id, a.raw))
}

/// The packed SENDCMDINPARAMS input for SMART_RCV_DRIVE_DATA, built
/// byte-wise (packed struct: no references into it anywhere). Layout
/// from the documented declaration (REF-ATA-SMART §b, verbatim C in the
/// sheet):
///
/// ```text
/// off  len  field
/// 0    4    cBufferSize (ULONG)        = 512
/// 4    8    irDriveRegs (IDEREGS):
///        4    bFeaturesReg             = SMART_READ_DATA 0xD0
///        5    bSectorCountReg          = 1 (one 512-byte sector; smartmontools practice)
///        6    bSectorNumberReg         = 0
///        7    bCylLowReg               = 0x4F SMART_CYL_LOW
///        8    bCylHighReg              = 0xC2 SMART_CYL_HI
///        9    bDriveHeadReg            = 0xA0 (LBA + drive 0; community value, marked UNVERIFIED in the sheet)
///        10   bCommandReg              = 0xB0 SMART_CMD   <-- NOTE offset 10, NOT 9
///        11   bReserved                = 0
/// 12   1    bDriveNumber (opaque per MS; the OS uses the handle)
/// 13   3    bReserved[3]
/// 16   16   dwReserved[4]
/// 32   1    bBuffer[1]
/// = 33 bytes total
/// ```
///
/// The register ORDER is the documented IDEREGS declaration order — an
/// earlier win.rs builder wrote bCommandReg at offset 9 (bDriveHeadReg)
/// and the Windows CI run (46832947573) caught both that and a
/// usize/u32 copy panic; the layout now lives here where Linux tests
/// pin every byte.
pub fn sendcmd_in_params_smart_read_data(drive_number: u8) -> [u8; 33] {
    let mut buf = [0u8; 33];
    // cBufferSize: the 512-byte READ DATA sector (ULONG — 4 bytes LE,
    // never the platform usize width).
    buf[0..4].copy_from_slice(&(SMART_BUFFER_SECTOR as u32).to_le_bytes());
    buf[4] = SMART_READ_DATA; // bFeaturesReg
    buf[5] = 1; // bSectorCountReg
    buf[6] = 0; // bSectorNumberReg
    buf[7] = SMART_CYL_LOW; // bCylLowReg = 0x4F
    buf[8] = SMART_CYL_HI; // bCylHighReg = 0xC2
    buf[9] = 0xA0; // bDriveHeadReg (community value, UNVERIFIED in sheet)
    buf[10] = SMART_CMD; // bCommandReg = 0xB0
    buf[11] = 0; // bReserved
    buf[12] = drive_number; // bDriveNumber (opaque per Microsoft)
    buf
}

/// SMART READ DATA feature value (ATA subcommand 0xD0). The windows
/// crate carries no such constant (REF-ATA-SMART §f); value from
/// smartmontools atacmds.h `ATA_SMART_READ_VALUES 0xd0`; Microsoft
/// documents the name (READ_ATTRIBUTES on the IDEREGS page) without a
/// value.
pub const SMART_READ_DATA: u8 = 0xD0;
/// SMART_CYL_LOW = 0x4F (windows crate `SMART_CYL_LOW: u32 = 79`;
/// smartmontools SMART_CYL_LOW; required for SMART commands).
pub const SMART_CYL_LOW: u8 = 0x4F;
/// SMART_CYL_HI = 0xC2 (windows crate value 194; smartmontools
/// SMART_CYL_HI).
pub const SMART_CYL_HI: u8 = 0xC2;
/// SMART_CMD = 0xB0 (windows crate `SMART_CMD: u32 = 176`).
pub const SMART_CMD: u8 = 0xB0;
/// The 512-byte READ DATA sector size (READ_ATTRIBUTE_BUFFER_SIZE in
/// the crate = 512, matching the MS output-buffer rule).
pub const SMART_BUFFER_SECTOR: usize = 512;

#[cfg(test)]
mod tests {
    use super::*;

    /// A realistic 4-entry table: 9 Power-On Hours, 194 Temperature,
    /// 197 Pending, 231 vendor SSD attribute (unnamed passthrough),
    /// then the id-0 terminator.
    /// Byte-pin the SENDCMDINPARAMS layout: every register at its
    /// documented IDEREGS offset. The Windows CI run (46832947573)
    /// caught the win.rs builder writing bCommandReg at offset 9 — this
    /// test makes that class of bug a Linux test failure, not a
    /// runtime-only discovery.
    #[test]
    fn sendcmd_in_params_layout_is_pinned_byte_by_byte() {
        let p = sendcmd_in_params_smart_read_data(3);
        // cBufferSize = 512 as ULONG (4 bytes LE — the usize panic bug).
        assert_eq!(&p[0..4], &512u32.to_le_bytes());
        assert_eq!(p[4], 0xD0, "bFeaturesReg = SMART_READ_DATA");
        assert_eq!(p[5], 1, "bSectorCountReg");
        assert_eq!(p[6], 0, "bSectorNumberReg");
        assert_eq!(p[7], 0x4F, "bCylLowReg = SMART_CYL_LOW");
        assert_eq!(p[8], 0xC2, "bCylHighReg = SMART_CYL_HI");
        assert_eq!(p[9], 0xA0, "bDriveHeadReg (community value)");
        assert_eq!(p[10], 0xB0, "bCommandReg = SMART_CMD at IDEREGS offset 6");
        assert_eq!(p[11], 0, "IDEREGS.bReserved");
        assert_eq!(p[12], 3, "bDriveNumber passthrough");
        assert!(p[13..33].iter().all(|&b| b == 0), "reserved tail zeroed");
        assert_eq!(p.len(), 33, "sizeof(SENDCMDINPARAMS) packed = 33");
    }

    #[test]
    fn smart_constants_match_the_verified_values() {
        assert_eq!(SMART_READ_DATA, 0xD0);
        assert_eq!(SMART_CYL_LOW, 0x4F);
        assert_eq!(SMART_CYL_HI, 0xC2);
        assert_eq!(SMART_CMD, 0xB0);
        assert_eq!(SMART_BUFFER_SECTOR, 512);
    }

    fn synthetic_table() -> [u8; ATA_SMART_TABLE_BYTES] {
        let mut t = [0u8; ATA_SMART_TABLE_BYTES];
        t[0] = 0x10; // version word LE = 0x0010 (plausible family value)
        t[1] = 0x00;
        let entries: [(u8, u16, u8, u8, [u8; 6]); 5] = [
            (
                9,
                0x0022,
                98,
                98,
                8760u64.to_le_bytes()[..6].try_into().unwrap(),
            ),
            (
                194,
                0x0022,
                65,
                45,
                33u64.to_le_bytes()[..6].try_into().unwrap(),
            ),
            (
                197,
                0x0032,
                100,
                100,
                2u64.to_le_bytes()[..6].try_into().unwrap(),
            ),
            (
                5,
                0x0032,
                100,
                100,
                7u64.to_le_bytes()[..6].try_into().unwrap(),
            ),
            (
                231,
                0x000d,
                95,
                95,
                250u64.to_le_bytes()[..6].try_into().unwrap(),
            ),
        ];
        for (n, (id, flags, current, worst, raw)) in entries.iter().enumerate() {
            let base = OFF_FIRST_ATTRIBUTE + n * ATA_ATTRIBUTE_ENTRY_BYTES;
            t[base] = *id;
            t[base + 1..base + 3].copy_from_slice(&flags.to_le_bytes());
            t[base + 3] = *current;
            t[base + 4] = *worst;
            t[base + 5..base + 11].copy_from_slice(raw);
            t[base + 11] = 0;
        }
        // Entry 6 is the id-0 terminator (already zero).
        t
    }

    #[test]
    fn parses_entries_until_the_id0_terminator() {
        let attrs = parse_ata_smart_table(&synthetic_table()).unwrap();
        assert_eq!(attrs.len(), 5);
        assert_eq!(attrs[0].id, 9);
        assert_eq!(attrs[0].name.as_deref(), Some("Power-On Hours"));
        assert_eq!(attrs[0].current, Some(98));
        assert_eq!(attrs[0].worst, Some(98));
        assert_eq!(attrs[0].raw, 8_760);
        assert_eq!(attrs[1].id, 194);
        assert_eq!(attrs[1].name.as_deref(), Some("Temperature"));
        assert_eq!(attrs[1].raw, 33);
        // Vendor attribute passes through unnamed with raw bytes intact.
        let v = &attrs[4];
        assert_eq!(v.id, 231);
        assert_eq!(v.name, None);
        assert_eq!(v.raw, 250);
        assert_eq!(v.raw_bytes, 250u64.to_le_bytes()[..6]);
    }

    #[test]
    fn thresholds_are_none_by_policy() {
        let attrs = parse_ata_smart_table(&synthetic_table()).unwrap();
        assert!(attrs.iter().all(|a| a.threshold.is_none()));
    }

    #[test]
    fn short_buffer_is_a_typed_parse_error() {
        let err = parse_ata_smart_table(&[0u8; 511]).unwrap_err();
        assert!(matches!(err, Error::Parse { .. }), "{err:?}");
    }

    #[test]
    fn implausible_version_word_is_a_typed_parse_error() {
        let mut t = synthetic_table();
        t[0] = 0xff;
        t[1] = 0xff;
        let err = parse_ata_smart_table(&t).unwrap_err();
        assert!(matches!(err, Error::Parse { .. }), "{err:?}");
    }

    #[test]
    fn full_30_entry_table_parses_without_overflow() {
        let mut t = [0u8; ATA_SMART_TABLE_BYTES];
        t[0] = 0x10;
        for n in 0..ATA_ATTRIBUTE_CAPACITY {
            let base = OFF_FIRST_ATTRIBUTE + n * ATA_ATTRIBUTE_ENTRY_BYTES;
            t[base] = (n + 1) as u8; // ids 1..=30, no terminator
            t[base + 5] = 1;
        }
        let attrs = parse_ata_smart_table(&t).unwrap();
        assert_eq!(attrs.len(), ATA_ATTRIBUTE_CAPACITY);
    }

    #[test]
    fn derived_media_errors_sums_5_197_198() {
        let attrs = parse_ata_smart_table(&synthetic_table()).unwrap();
        // 197 raw 2 + 5 raw 7; table has no 198.
        assert_eq!(derived_media_errors(&attrs), 9);
    }

    #[test]
    fn raw_temperature_prefers_194_over_190() {
        let attrs = parse_ata_smart_table(&synthetic_table()).unwrap();
        assert_eq!(raw_temperature(&attrs), Some((194, 33)));
        // A table with only 190 falls back and reports which id it used.
        let mut t = [0u8; ATA_SMART_TABLE_BYTES];
        t[0] = 0x10;
        t[OFF_FIRST_ATTRIBUTE] = 190;
        t[OFF_FIRST_ATTRIBUTE + 5] = 41;
        let attrs = parse_ata_smart_table(&t).unwrap();
        assert_eq!(raw_temperature(&attrs), Some((190, 41)));
    }

    #[test]
    fn zero_current_worst_become_none() {
        let mut t = synthetic_table();
        // Zero out current/worst of the first entry (id 9).
        let base = OFF_FIRST_ATTRIBUTE;
        t[base + 3] = 0;
        t[base + 4] = 0;
        let attrs = parse_ata_smart_table(&t).unwrap();
        assert_eq!(attrs[0].current, None);
        assert_eq!(attrs[0].worst, None);
        assert_eq!(attrs[0].raw, 8_760); // raw still carried
    }
}

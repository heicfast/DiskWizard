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

#[cfg(test)]
mod tests {
    use super::*;

    /// A realistic 4-entry table: 9 Power-On Hours, 194 Temperature,
    /// 197 Pending, 231 vendor SSD attribute (unnamed passthrough),
    /// then the id-0 terminator.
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

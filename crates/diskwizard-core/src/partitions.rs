//! Partition layer: MBR (including extended EBR chains) and GPT
//! enumeration — enough to locate NTFS volumes on a whole-disk device
//! (`\\.\PhysicalDriveN`).
//!
//! Re-implemented from documented layouts (Microsoft "Disk Partition Types",
//! UEFI spec §5.3 GPT header / §5.3.3 partition entries) and from the
//! reference behaviors extracted in worklog/REF-PARTITION-EXT.md (Agent F,
//! 2026-12-02): the EBR chain walk (FUN_18002de80 @
//! Partition_decompiled.c :32060-32133), the extended-type set {0x05, 0x0F,
//! 0x85} (FUN_18002e150 @ :32165-32178), the EBR structural rule (exactly
//! one data entry, ≤1 link — FUN_18000a110 @ :6457-6508), the
//! bad-signature MBR = empty-table rule (FUN_180009d40 @ :6332-6361), GPT
//! header validation + CRC32 (FUN_1800078d0 @ :4805-4856;
//! GPT_ChksumCrc32 @ :3977-4005, poly 0xEDB88320), the backup-GPT
//! detection (IsGPTDisk @ :4166-4234 — primary or last-LBA header suffices),
//! the entry-array CRC (FUN_180007b50 @ :4861-4878), the 128-entry clamp
//! (FUN_180002bd0 @ :1295-1300), and the sorted-non-overlapping entry walk
//! (FUN_180007720 @ :4727-4771). No code is copied.

use crate::device::Device;
use crate::error::{Error, Result};
use crate::ntfs::read_u16;
use std::sync::OnceLock;

pub const MBR_SIGNATURE: u16 = 0xAA55; // bytes 55 AA at LBA+510, read little-endian
/// MBR partition type 0x07: NTFS (and IFS/HPFS/exFAT — the boot-sector probe
/// is authoritative for NTFS detection).
pub const MBR_NTFS_OR_IFS: u8 = 0x07;
/// MBR type 0xEE: protective MBR entry → the disk uses GPT.
pub const MBR_GPT_PROTECTIVE: u8 = 0xEE;

/// GPT "basic data partition" type GUID (Windows filesystem partitions).
pub const GPT_BASIC_DATA: &str = "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7";

/// The reference's GPT entry-count clamp: NumberOfPartitionEntries ≤ 0x80
/// (FUN_180002bd0 @ :1295-1300).
const GPT_MAX_ENTRIES: usize = 0x80;
/// GPT entry size must be 0x80 exactly (FUN_1800078d0 @ :4833).
const GPT_ENTRY_SIZE: usize = 0x80;
/// GPT header size (the CRC covers exactly this many bytes, :4834-4845).
const GPT_HEADER_SIZE: usize = 0x5C;
/// The EBR-chain iteration cap: `iter > 0x31` breaks the walk — at most 50
/// MBR/EBR sectors processed (FUN_18002de80 @ :32099).
const EBR_CHAIN_CAP: usize = 0x31;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PartitionStyle {
    Mbr,
    Gpt,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartitionEntry {
    pub index: usize,
    pub style: PartitionStyle,
    /// MBR type byte (hex, e.g. "0x07") or GPT type GUID.
    pub type_id: String,
    pub start_lba: u64,
    pub size_lba: u64,
    pub offset_bytes: u64,
    pub size_bytes: u64,
    /// Boot-sector probe says the partition starts with an NTFS volume.
    pub ntfs: bool,
}

/// Parse the partition table of a whole-disk device. Returns entries in disk
/// order: primary MBR entries, then the EBR chain's logical volumes (the
/// reference emits them as the walk proceeds, container-relative starts).
///
/// A readable LBA 0 with a bad MBR signature yields an EMPTY table, not an
/// error (CMBR::Load zeroes every entry — FUN_180009d40 @ :6347-6357); only
/// device read failures are errors.
pub fn parse_partitions(device: &dyn Device) -> Result<Vec<PartitionEntry>> {
    let ss = device.sector_size() as u64;
    if ss < 512 {
        return Err(Error::device("device sector below 512 bytes", 0));
    }
    let mut sector = vec![0u8; ss as usize];
    device.read_at(0, &mut sector)?;
    if sector.len() < 511 || read_u16(&sector, 510)? != MBR_SIGNATURE {
        // Bad signature → zeroed entries → nothing used (FUN_180009d40).
        return Ok(Vec::new());
    }
    // Protective MBR (type 0xEE in the first entry) → GPT disk
    // (IsGPTDisk @ :4186-4221: hybrid-MBR nuance below).
    if sector[446 + 4] == MBR_GPT_PROTECTIVE {
        if is_hybrid_not_gpt(&sector, device, ss) {
            return parse_mbr(device, &sector, ss);
        }
        match parse_gpt(device, ss) {
            Ok(parts) => Ok(parts),
            // Neither a valid primary nor a valid backup GPT header → the
            // reference concludes "not GPT" and walks the MBR instead
            // (IsGPTDisk @ :4186-4221); the protective entry is emitted as
            // an ordinary entry and the boot probe filters it.
            Err(_) => parse_mbr(device, &sector, ss),
        }
    } else {
        parse_mbr(device, &sector, ss)
    }
}

/// The hybrid-MBR "not GPT" rule (IsGPTDisk @ :4186-4221): when entry 1 is a
/// real partition (type non-zero, ≠ 0xEE — a hybrid layout) and the
/// protective entry's sector count × 2 is below the disk size, the disk is
/// NOT GPT. The firmware-boot-disk + BIOS sub-rule that precedes it reads
/// HKLM registry + the BCD hive (out of the engine's portable scope —
/// recorded in PARITY-DELTAS; the ×2 rule is the portable half).
fn is_hybrid_not_gpt(sector: &[u8], device: &dyn Device, ss: u64) -> bool {
    let entry1_type = sector[446 + 16 + 4];
    if entry1_type == 0 || entry1_type == MBR_GPT_PROTECTIVE {
        return false;
    }
    let protective_sectors = u32::from_le_bytes([
        sector[446 + 12],
        sector[446 + 13],
        sector[446 + 14],
        sector[446 + 15],
    ]) as u64;
    protective_sectors * 2 < device.size() / ss
}

/// One 16-byte MBR entry, raw.
#[derive(Clone, Copy)]
struct RawEntry<'a>(&'a [u8]);

impl RawEntry<'_> {
    /// IsUsed = size ≠ 0 ∧ type ≠ 0 (FUN_18002e110 @ :32148-32160).
    fn is_used(&self) -> bool {
        self.0[4] != 0 && self.0[12..16] != [0, 0, 0, 0]
    }
    /// IsExtended: type ∈ {0x05, 0x0F, 0x85} (FUN_18002e150 @ :32165-32178).
    fn is_extended(&self) -> bool {
        matches!(self.0[4], 0x05 | 0x0F | 0x85)
    }
    fn start_lba(&self) -> u64 {
        u32::from_le_bytes([self.0[8], self.0[9], self.0[10], self.0[11]]) as u64
    }
    fn sector_count(&self) -> u64 {
        u32::from_le_bytes([self.0[12], self.0[13], self.0[14], self.0[15]]) as u64
    }
    fn type_byte(&self) -> u8 {
        self.0[4]
    }
}

fn mbr_entries(sector: &[u8]) -> Vec<RawEntry<'_>> {
    (0..4usize)
        .map(|i| RawEntry(&sector[446 + i * 16..446 + i * 16 + 16]))
        .collect()
}

/// The MBR path with the extended-chain walk (FUN_18002de80 @
/// :32060-32133). Primary entries emit with absolute starts (container LBA
/// 0); each EBR's non-extended used entries emit with
/// `container LBA + entry.start`; EBR links resolve against the chain base
/// (the first EBR's LBA, fixed after the first hop).
fn parse_mbr(device: &dyn Device, sector: &[u8], ss: u64) -> Result<Vec<PartitionEntry>> {
    let entries = mbr_entries(sector);
    // MBR structural validation: at most ONE used extended entry
    // (FUN_1800097d0 @ :6116-6154 — ≥2 is a corrupt table).
    let extended_used = entries
        .iter()
        .filter(|e| e.is_used() && e.is_extended())
        .count();
    if extended_used >= 2 {
        return Err(Error::parse("MBR carries multiple extended entries", 446));
    }
    let mut out = Vec::new();
    for (slot, e) in entries.iter().enumerate() {
        if e.is_used() && !e.is_extended() {
            out.push(mbr_entry(slot, e, 0, ss));
        }
    }
    // The chain: follow the (single) used extended entry.
    let Some(link) = entries.iter().find(|e| e.is_used() && e.is_extended()) else {
        return Ok(out); // no extended entry — primaries only
    };
    let mut base: u64 = 0; // :32086 — the first hop is absolute
    let mut next = link.start_lba();
    let mut logical_index = 4usize; // Windows numbering: logical volumes 5+
    let mut iter = 0usize;
    loop {
        // The reference's `iter > 0x31` cap counts the MBR as iteration 0
        // (:32099); this loop starts at EBR1 (its iteration 1), so the cap
        // fires at iter == 0x31 — 49 EBRs walk under the MBR's iteration.
        if iter >= EBR_CHAIN_CAP {
            break;
        }
        let mut ebr = vec![0u8; ss as usize];
        if device.read_at(next * ss, &mut ebr).is_err() {
            break; // read failure → the walk stops (:29981-29989)
        }
        if read_u16(&ebr, 510)? != MBR_SIGNATURE {
            break; // zeroed entries → no data, no link → terminator
        }
        let ebr_lba = next;
        let sub = mbr_entries(&ebr);
        // EBR structural rule: exactly one data entry and ≤1 link entry —
        // ≥2 of either is an invalid EBR that stops the chain
        // (FUN_18000a110 @ :6457-6508; the walk's `< 0` stop, :32105-32106).
        let data_count = sub
            .iter()
            .filter(|e| e.is_used() && !e.is_extended())
            .count();
        let link_count = sub
            .iter()
            .filter(|e| e.is_used() && e.is_extended())
            .count();
        if data_count >= 2 || link_count >= 2 {
            break;
        }
        // Emit this EBR's logical volume (start = container LBA + entry
        // start — FUN_18002b280 @ :30139-30155).
        for e in sub.iter() {
            if e.is_used() && !e.is_extended() {
                let mut entry = mbr_entry(logical_index, e, ebr_lba, ss);
                logical_index += 1;
                entry.index = logical_index - 1;
                out.push(entry);
            }
        }
        // Find the next link (first used extended entry); none = the chain
        // terminator (FUN_18002a570 @ :29882-29887).
        let Some(next_link) = sub.iter().find(|e| e.is_used() && e.is_extended()) else {
            break;
        };
        // The chain base is the first EBR's LBA — set when that EBR loads,
        // BEFORE the next hop resolves against it (:32119-32121 → the
        // next `load(base + e.startLBA)` at :29893-29894).
        if base == 0 {
            base = ebr_lba;
        }
        let target = base + next_link.start_lba();
        // Self-loop cycle guard: the next EBR's LBA equals the previous
        // record's LBA — the EBR that owns this link (:32111-32115).
        if target == ebr_lba {
            break;
        }
        next = target;
        iter += 1;
    }
    Ok(out)
}

fn mbr_entry(index: usize, e: &RawEntry<'_>, container_lba: u64, ss: u64) -> PartitionEntry {
    let start = container_lba + e.start_lba();
    let size = e.sector_count();
    PartitionEntry {
        index,
        style: PartitionStyle::Mbr,
        type_id: format!("0x{:02x}", e.type_byte()),
        start_lba: start,
        size_lba: size,
        offset_bytes: start * ss,
        size_bytes: size * ss,
        ntfs: false,
    }
}

/// The GPT path: primary header at LBA 1; if it does not validate, the
/// backup header at the last LBA (IsGPTDisk @ :4186-4221 — either
/// suffices). Both failing is the caller's "not GPT" fall-through.
fn parse_gpt(device: &dyn Device, ss: u64) -> Result<Vec<PartitionEntry>> {
    let disk_sectors = device.size() / ss;
    if disk_sectors == 0 {
        return Err(Error::device("device reports no sectors", 0));
    }
    let header = match validate_gpt_header(device, ss, 1, disk_sectors) {
        Ok(h) => h,
        Err(_) => validate_gpt_header(device, ss, disk_sectors - 1, disk_sectors)?,
    };
    let count = header.num_entries;
    let entry_size = header.entry_size;
    let mut table = vec![0u8; count * entry_size];
    let table_offset = header
        .entries_lba
        .checked_mul(ss)
        .ok_or_else(|| Error::parse("GPT table LBA overflow", 72))?;
    device.read_at(table_offset, &mut table)?;
    // Entries-array CRC (FUN_180007b50 @ :4861-4878).
    if crc32(&table) != header.entries_crc {
        return Err(Error::parse("GPT entries-array CRC mismatch", 88));
    }
    let mut out = Vec::new();
    let mut last_end: Option<u64> = None;
    for i in 0..count {
        let e = &table[i * entry_size..(i + 1) * entry_size];
        let type_id = guid_le(e, 0);
        if type_id == "00000000-0000-0000-0000-000000000000" {
            continue;
        }
        let start = crate::ntfs::read_u64(e, 32)?;
        let end = crate::ntfs::read_u64(e, 40)?;
        if end < start {
            return Err(Error::parse("GPT entry end LBA below start", 40));
        }
        // Overlap rule: entries are walked in order and each start must be
        // ≥ the previous entry's end ("Partition overlapped!",
        // FUN_180007720 @ :4727-4771).
        if let Some(prev) = last_end {
            if start < prev {
                return Err(Error::parse("GPT entries overlap", 32));
            }
        }
        last_end = Some(end);
        let size = end - start + 1;
        out.push(PartitionEntry {
            index: i,
            style: PartitionStyle::Gpt,
            type_id,
            start_lba: start,
            size_lba: size,
            offset_bytes: start * ss,
            size_bytes: size * ss,
            ntfs: false,
        });
    }
    Ok(out)
}

struct GptHeader {
    entries_lba: u64,
    num_entries: usize,
    entry_size: usize,
    entries_crc: u32,
}

/// GPT header validation (FUN_1800078d0 @ :4805-4856) for the header at
/// `lba` (primary when `lba == 1`, backup when it is the last LBA):
/// signature, revision 0x00010000, HeaderSize 0x5C, reserved 0; the
/// MyLBA/AlternateLBA pair; usable-LBA bounds against the disk size; the
/// entries LBA outside the usable area; entry size == 0x80 exactly; the
/// header CRC32 (over 0x5C bytes with the CRC field zeroed). The count
/// clamp ≤ 0x80 rides along (FUN_180002bd0 @ :1295-1300).
fn validate_gpt_header(
    device: &dyn Device,
    ss: u64,
    lba: u64,
    disk_sectors: u64,
) -> Result<GptHeader> {
    let mut header = vec![0u8; ss as usize];
    device.read_at(lba * ss, &mut header)?;
    if &header[0..8] != b"EFI PART" {
        return Err(Error::parse("GPT header signature missing", 1));
    }
    let revision = crate::ntfs::read_u32(&header, 8)?;
    if revision != 0x0001_0000 {
        return Err(Error::parse("GPT revision is not 0x00010000", 8));
    }
    let header_size = crate::ntfs::read_u32(&header, 12)? as usize;
    if header_size != GPT_HEADER_SIZE {
        return Err(Error::parse("GPT header size is not 0x5C", 12));
    }
    if crate::ntfs::read_u32(&header, 20)? != 0 {
        return Err(Error::parse("GPT header reserved field non-zero", 20));
    }
    let my_lba = crate::ntfs::read_u64(&header, 24)?;
    let alternate_lba = crate::ntfs::read_u64(&header, 32)?;
    let last_lba = disk_sectors - 1;
    if lba == 1 {
        // Primary: MyLBA == 1 ∧ AlternateLBA == lastLBA (:4815-4827).
        if my_lba != 1 || alternate_lba != last_lba {
            return Err(Error::parse("GPT primary MyLBA/AlternateLBA mismatch", 24));
        }
    } else {
        // Backup: MyLBA == lastLBA ∧ AlternateLBA == 1 (:4815-4827).
        if my_lba != last_lba || alternate_lba != 1 {
            return Err(Error::parse("GPT backup MyLBA/AlternateLBA mismatch", 24));
        }
    }
    let first_usable = crate::ntfs::read_u64(&header, 40)?;
    let last_usable = crate::ntfs::read_u64(&header, 48)?;
    if first_usable >= disk_sectors || first_usable >= last_usable || last_usable >= disk_sectors {
        return Err(Error::parse("GPT usable-LBA bounds violated", 40));
    }
    let entries_lba = crate::ntfs::read_u64(&header, 72)?;
    // The entry array must not overlap partition space (:4831-4832).
    if entries_lba >= first_usable && entries_lba <= last_usable {
        return Err(Error::parse("GPT entries LBA inside the usable area", 72));
    }
    let num_entries = crate::ntfs::read_u32(&header, 80)? as usize;
    let entry_size = crate::ntfs::read_u32(&header, 84)? as usize;
    if entry_size != GPT_ENTRY_SIZE {
        // :4833 — entry size == 0x80 exactly.
        return Err(Error::parse("GPT entry size is not 0x80", 84));
    }
    // The reference's clamp (FUN_180002bd0 @ :1295-1300).
    let num_entries = num_entries.min(GPT_MAX_ENTRIES);
    let stored_crc = crate::ntfs::read_u32(&header, 16)?;
    let mut for_crc = header[..GPT_HEADER_SIZE].to_vec();
    for_crc[16..20].fill(0);
    if crc32(&for_crc) != stored_crc {
        // "Checksum GPT HEADER sector failed." (:4834-4845)
        return Err(Error::parse("GPT header CRC mismatch", 16));
    }
    let entries_crc = crate::ntfs::read_u32(&header, 88)?;
    Ok(GptHeader {
        entries_lba,
        num_entries,
        entry_size,
        entries_crc,
    })
}

/// CRC32, reflected polynomial 0xEDB88320 (GPT_ChksumCrc32 + the table init
/// @ :3977-4005) — the standard CRC-32.
fn crc32(data: &[u8]) -> u32 {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *slot = c;
        }
        t
    });
    let mut crc = 0xFFFF_FFFFu32;
    for b in data {
        crc = table[((crc ^ *b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

/// Boot-probe every entry: an entry is NTFS iff its first sector carries the
/// NTFS boot sector (OEM `NTFS    ` + 0x55AA). The probe is authoritative —
/// MBR 0x07 also covers exFAT/IFS, and GPT basic-data carries anything.
pub fn with_ntfs_probes(
    device: &dyn Device,
    mut entries: Vec<PartitionEntry>,
) -> Result<Vec<PartitionEntry>> {
    for e in &mut entries {
        e.ntfs = probe_ntfs(device, e.offset_bytes);
    }
    Ok(entries)
}

/// True when a valid NTFS boot sector sits at `offset_bytes`.
pub fn probe_ntfs(device: &dyn Device, offset_bytes: u64) -> bool {
    let mut b = vec![0u8; 512];
    if device.read_at(offset_bytes, &mut b).is_err() {
        return false;
    }
    &b[3..11] == b"NTFS    "
        && read_u16(&b, 510)
            .map(|v| v == MBR_SIGNATURE)
            .unwrap_or(false)
}

/// Format a GPT GUID from mixed-endian on-disk bytes (Data1 u32 LE, Data2
/// u16 LE, Data3 u16 LE, Data4 8 bytes verbatim).
fn guid_le(buf: &[u8], off: usize) -> String {
    if buf.len() < off + 16 {
        return "00000000-0000-0000-0000-000000000000".to_string();
    }
    let d1 = u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]);
    let d2 = u16::from_le_bytes([buf[off + 4], buf[off + 5]]);
    let d3 = u16::from_le_bytes([buf[off + 6], buf[off + 7]]);
    let d4 = &buf[off + 8..off + 16];
    format!(
        "{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{}",
        d4[0],
        d4[1],
        d4[2..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::ImageDevice;

    fn ntfs_boot_sector() -> Vec<u8> {
        let mut b = vec![0u8; 512];
        b[0..3].copy_from_slice(&[0xEB, 0x52, 0x90]);
        b[3..11].copy_from_slice(b"NTFS    ");
        b[0x0B..0x0D].copy_from_slice(&512u16.to_le_bytes());
        b[0x0D] = 1;
        b[0x28..0x30].copy_from_slice(&100u64.to_le_bytes());
        b[0x30..0x38].copy_from_slice(&4u64.to_le_bytes());
        b[510] = 0x55;
        b[511] = 0xAA;
        b
    }

    /// Whole image: MBR + NTFS boot at LBA 1 + filler.
    fn mbr_image() -> Vec<u8> {
        let mut img = vec![0u8; 512 * 100];
        // MBR
        img[510] = 0x55;
        img[511] = 0xAA;
        let e = 446; // first entry
        img[e + 4] = MBR_NTFS_OR_IFS;
        img[e + 8..e + 12].copy_from_slice(&1u32.to_le_bytes()); // start LBA 1
        img[e + 12..e + 16].copy_from_slice(&99u32.to_le_bytes()); // 99 sectors
                                                                   // NTFS boot at LBA 1
        let boot = ntfs_boot_sector();
        img[512..1024].copy_from_slice(&boot);
        img
    }

    /// A GPT header block with correct structural fields (MyLBA, AlternateLBA,
    /// usable bounds, entries LBA, count, entry size) and BOTH CRCs computed
    /// over the payload.
    fn gpt_header_block(
        lba: u64,
        alternate: u64,
        entries_lba: u64,
        first_usable: u64,
        last_usable: u64,
        count: u32,
        entries_crc: u32,
    ) -> Vec<u8> {
        let mut h = vec![0u8; 512];
        h[0..8].copy_from_slice(b"EFI PART");
        h[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes()); // revision
        h[12..16].copy_from_slice(&0x5Cu32.to_le_bytes()); // HeaderSize
        h[16..20].copy_from_slice(&0u32.to_le_bytes()); // CRC (patched below)
        h[24..32].copy_from_slice(&lba.to_le_bytes()); // MyLBA
        h[32..40].copy_from_slice(&alternate.to_le_bytes()); // AlternateLBA
        h[40..48].copy_from_slice(&first_usable.to_le_bytes());
        h[48..56].copy_from_slice(&last_usable.to_le_bytes());
        h[72..80].copy_from_slice(&entries_lba.to_le_bytes());
        h[80..84].copy_from_slice(&count.to_le_bytes());
        h[84..88].copy_from_slice(&128u32.to_le_bytes()); // entry size 0x80
        h[88..92].copy_from_slice(&entries_crc.to_le_bytes());
        let crc = crc32(&h[..0x5C]);
        h[16..20].copy_from_slice(&crc.to_le_bytes());
        h
    }

    /// One GPT entry (0x80 bytes): basic-data GUID + start/end LBA.
    fn gpt_entry(start: u64, end: u64) -> Vec<u8> {
        let mut e = vec![0u8; 0x80];
        e[0..4].copy_from_slice(&0xEBD0A0A2u32.to_le_bytes());
        e[4..6].copy_from_slice(&0xB9E5u16.to_le_bytes());
        e[6..8].copy_from_slice(&0x4433u16.to_le_bytes());
        e[8..16].copy_from_slice(&[0x87, 0xC0, 0x68, 0xB6, 0xB7, 0x26, 0x99, 0xC7]);
        e[32..40].copy_from_slice(&start.to_le_bytes());
        e[40..48].copy_from_slice(&end.to_le_bytes());
        e
    }

    /// Whole image: protective MBR + GPT header + one basic-data entry
    /// covering LBA 34..67, NTFS boot at LBA 34 (entries at LBA 2).
    fn gpt_image() -> Vec<u8> {
        let total = 128u64;
        let mut img = vec![0u8; (total * 512) as usize];
        // Protective MBR: entry 0 type 0xEE, start 1, size 127.
        img[510] = 0x55;
        img[511] = 0xAA;
        img[446 + 4] = MBR_GPT_PROTECTIVE;
        img[446 + 8..446 + 12].copy_from_slice(&1u32.to_le_bytes());
        img[446 + 12..446 + 16].copy_from_slice(&127u32.to_le_bytes());
        // The entry array at LBA 2 (one basic-data partition, LBA 34..67);
        // the CRC covers the FULL declared array (count × 0x80 bytes).
        let entry = gpt_entry(34, 66);
        img[1024..1024 + 0x80].copy_from_slice(&entry);
        let entries_crc = crc32(&img[1024..1024 + 4 * 0x80]);
        // Primary header at LBA 1 (MyLBA 1, Alternate 127).
        let header = gpt_header_block(1, total - 1, 2, 34, total - 34, 4, entries_crc);
        img[512..1024].copy_from_slice(&header);
        // Backup header at the last LBA (MyLBA 127, Alternate 1) — the same
        // entry array CRC.
        let backup = gpt_header_block(total - 1, 1, 2, 34, total - 34, 4, entries_crc);
        let at = ((total - 1) * 512) as usize;
        img[at..at + 512].copy_from_slice(&backup);
        // NTFS boot at LBA 34
        let boot = ntfs_boot_sector();
        let at34 = 34 * 512;
        img[at34..at34 + 512].copy_from_slice(&boot);
        img
    }

    fn write_temp(name: &str, data: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("dw-part-{}-{}", std::process::id(), name));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("img.raw");
        std::fs::write(&p, data).unwrap();
        p
    }

    #[test]
    fn mbr_entry_parses_and_boot_probes_ntfs() {
        let p = write_temp("mbr", &mbr_image());
        let dev = ImageDevice::open(&p).unwrap();
        let parts = with_ntfs_probes(&dev, parse_partitions(&dev).unwrap()).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].style, PartitionStyle::Mbr);
        assert_eq!(parts[0].type_id, "0x07");
        assert_eq!(parts[0].start_lba, 1);
        assert_eq!(parts[0].size_lba, 99);
        assert_eq!(parts[0].offset_bytes, 512);
        assert!(parts[0].ntfs, "boot probe must identify the NTFS partition");
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn gpt_entry_parses_and_boot_probes_ntfs() {
        let p = write_temp("gpt", &gpt_image());
        let dev = ImageDevice::open(&p).unwrap();
        let parts = with_ntfs_probes(&dev, parse_partitions(&dev).unwrap()).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].style, PartitionStyle::Gpt);
        assert_eq!(parts[0].type_id, GPT_BASIC_DATA);
        assert_eq!(parts[0].start_lba, 34);
        assert_eq!(parts[0].size_lba, 33);
        assert_eq!(parts[0].offset_bytes, 34 * 512);
        assert!(parts[0].ntfs);
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn crc32_matches_the_standard_check_value() {
        // The standard CRC-32 check vector (the algorithm the corpus's
        // 0xEDB88320 table implements — GPT_ChksumCrc32 @ :3977-4005).
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn bad_mbr_signature_yields_an_empty_table_not_an_error() {
        // FUN_180009d40 @ :6347-6357: a bad signature zeroes every entry —
        // an empty table, not an error. (Previously a parse error; the
        // reference's observable behavior is the empty walk.)
        let img = vec![7u8; 512 * 4];
        let p = write_temp("nombr", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = parse_partitions(&dev).unwrap();
        assert!(parts.is_empty());
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn non_ntfs_mbr_disk_probes_fail_closed() {
        let mut img = vec![0u8; 512 * 4];
        img[510] = 0x55;
        img[511] = 0xAA;
        img[446 + 4] = 0x83; // Linux FS type, no GPT
        img[446 + 8..446 + 12].copy_from_slice(&1u32.to_le_bytes());
        img[446 + 12..446 + 16].copy_from_slice(&2u32.to_le_bytes());
        let p = write_temp("plain", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = parse_partitions(&dev).unwrap();
        assert_eq!(parts.len(), 1);
        assert!(!parts[0].ntfs, "probe of a non-NTFS boot must fail closed");
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    /// An EBR at `lba` built from raw bytes: one data entry (start/size
    /// relative to the EBR) plus an optional link entry to
    /// `link_rel` (chain-base-relative).
    fn ebr_sector(data_start: u32, data_size: u32, link_rel: Option<u32>) -> Vec<u8> {
        let mut s = vec![0u8; 512];
        s[510] = 0x55;
        s[511] = 0xAA;
        // Entry 0: the logical volume (data), relative to this EBR.
        s[446 + 4] = MBR_NTFS_OR_IFS;
        s[446 + 8..446 + 12].copy_from_slice(&data_start.to_le_bytes());
        s[446 + 12..446 + 16].copy_from_slice(&data_size.to_le_bytes());
        // Entry 1: the link (extended), relative to the chain base.
        if let Some(rel) = link_rel {
            s[446 + 16 + 4] = 0x05;
            s[446 + 16 + 8..446 + 16 + 12].copy_from_slice(&rel.to_le_bytes());
            s[446 + 16 + 12..446 + 16 + 16].copy_from_slice(&1u32.to_le_bytes());
        }
        s
    }

    /// MBR with one primary (LBA 1, 99 sectors) + an extended entry at LBA
    /// 100 (size 200). EBR1 at 100: data at rel 1 (size 20), link to EBR2
    /// at rel 100. EBR2 at 200: data at rel 1 (size 20), no link (the
    /// chain terminator).
    fn ebr_image() -> Vec<u8> {
        let mut img = vec![0u8; 512 * 400];
        img[510] = 0x55;
        img[511] = 0xAA;
        // Entry 0: primary NTFS at LBA 1.
        img[446 + 4] = MBR_NTFS_OR_IFS;
        img[446 + 8..446 + 12].copy_from_slice(&1u32.to_le_bytes());
        img[446 + 12..446 + 16].copy_from_slice(&99u32.to_le_bytes());
        // Entry 1: extended container at LBA 100, 200 sectors.
        img[446 + 16 + 4] = 0x05;
        img[446 + 16 + 8..446 + 16 + 12].copy_from_slice(&100u32.to_le_bytes());
        img[446 + 16 + 12..446 + 16 + 16].copy_from_slice(&200u32.to_le_bytes());
        // EBR1 at LBA 100: data rel 1 (size 20) + link rel 100 (→ EBR2 at
        // LBA 200 — chain base 100 + 100).
        let ebr1 = ebr_sector(1, 20, Some(100));
        img[100 * 512..100 * 512 + 512].copy_from_slice(&ebr1);
        // EBR2 at LBA 200: data rel 1 (size 20), no link.
        let ebr2 = ebr_sector(1, 20, None);
        img[200 * 512..200 * 512 + 512].copy_from_slice(&ebr2);
        // NTFS boots at the two logical volume starts (101 and 201).
        let boot = ntfs_boot_sector();
        img[101 * 512..101 * 512 + 512].copy_from_slice(&boot);
        img[201 * 512..201 * 512 + 512].copy_from_slice(&boot);
        img
    }

    #[test]
    fn ebr_chain_walks_two_logical_volumes() {
        let p = write_temp("ebr", &ebr_image());
        let dev = ImageDevice::open(&p).unwrap();
        let parts = with_ntfs_probes(&dev, parse_partitions(&dev).unwrap()).unwrap();
        // Primary + 2 logical volumes.
        assert_eq!(parts.len(), 3, "parts: {parts:?}");
        assert_eq!(parts[0].start_lba, 1); // primary, absolute
                                           // Logical volume 1: EBR1 (LBA 100) + data rel 1 → LBA 101
                                           // (container-relative — FUN_18002b280 @ :30139-30155).
        assert_eq!(parts[1].index, 4); // Windows numbering: logical = 5th
        assert_eq!(parts[1].start_lba, 101);
        assert_eq!(parts[1].size_lba, 20);
        // Logical volume 2: EBR2 (LBA 200) + data rel 1 → LBA 201; the
        // link resolved chain-base-relative (100 + 100 = 200).
        assert_eq!(parts[2].index, 5);
        assert_eq!(parts[2].start_lba, 201);
        assert!(parts[1].ntfs && parts[2].ntfs, "logical boots probe NTFS");
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn ebr_self_loop_stops_the_chain() {
        // EBR1 links back to its own base-relative position → the next
        // EBR's LBA equals the current record's LBA → the cycle guard fires
        // (:32111-32115). The first logical volume stays listed.
        let mut img = vec![0u8; 512 * 300];
        img[510] = 0x55;
        img[511] = 0xAA;
        img[446 + 16 + 4] = 0x05; // extended at LBA 100
        img[446 + 16 + 8..446 + 16 + 12].copy_from_slice(&100u32.to_le_bytes());
        img[446 + 16 + 12..446 + 16 + 16].copy_from_slice(&100u32.to_le_bytes());
        // EBR1 at 100: data rel 1 + a link whose target equals EBR1 itself
        // (base 100 + rel 0 = 100 == prev LBA → self-loop).
        let ebr = ebr_sector(1, 20, Some(0));
        img[100 * 512..100 * 512 + 512].copy_from_slice(&ebr);
        let p = write_temp("ebrloop", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = parse_partitions(&dev).unwrap();
        assert_eq!(parts.len(), 1, "the self-loop must stop the chain");
        assert_eq!(parts[0].start_lba, 101);
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn ebr_iteration_cap_limits_the_chain_to_50_sectors() {
        // 60 chained EBRs: the walk processes at most 50 MBR/EBR sectors
        // (iter > 0x31 breaks — :32099) → 49 logical volumes from EBRs 1..49.
        let mut img = vec![0u8; 512 * 700];
        img[510] = 0x55;
        img[511] = 0xAA;
        img[446 + 16 + 4] = 0x05;
        img[446 + 16 + 8..446 + 16 + 12].copy_from_slice(&100u32.to_le_bytes());
        img[446 + 16 + 12..446 + 16 + 16].copy_from_slice(&600u32.to_le_bytes());
        for i in 0..60u32 {
            let at = (100 + i) as usize;
            // Each EBR's link targets the NEXT EBR (chain base 100 + rel
            // i+1 → LBA 100+i+1) — a consecutive chain of 60.
            let ebr = ebr_sector(1, 1, Some(i + 1));
            img[at * 512..at * 512 + 512].copy_from_slice(&ebr);
        }
        let p = write_temp("ebrcap", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = parse_partitions(&dev).unwrap();
        assert_eq!(
            parts.len(),
            49,
            "the 0x31 iteration cap truncates the chain"
        );
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn invalid_ebr_stops_the_chain_and_keeps_prior_volumes() {
        // EBR2 carries TWO data entries → the CExtendMBR rule (≥2 data →
        // invalid, FUN_18000a110) stops the walk; EBR1's volume stays.
        let mut img = vec![0u8; 512 * 300];
        img[510] = 0x55;
        img[511] = 0xAA;
        img[446 + 16 + 4] = 0x05;
        img[446 + 16 + 8..446 + 16 + 12].copy_from_slice(&100u32.to_le_bytes());
        img[446 + 16 + 12..446 + 16 + 16].copy_from_slice(&100u32.to_le_bytes());
        // EBR1 at 100: data rel 1 + link rel 100.
        let ebr1 = ebr_sector(1, 20, Some(100));
        img[100 * 512..100 * 512 + 512].copy_from_slice(&ebr1);
        // EBR2 at 200: TWO data entries (invalid).
        let mut ebr2 = ebr_sector(1, 20, None);
        ebr2[446 + 16 + 4] = MBR_NTFS_OR_IFS;
        ebr2[446 + 16 + 8..446 + 16 + 12].copy_from_slice(&1u32.to_le_bytes());
        ebr2[446 + 16 + 12..446 + 16 + 16].copy_from_slice(&2u32.to_le_bytes());
        img[200 * 512..200 * 512 + 512].copy_from_slice(&ebr2);
        let p = write_temp("ebrbad", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = parse_partitions(&dev).unwrap();
        assert_eq!(
            parts.len(),
            1,
            "invalid EBR stops the chain, EBR1's volume stays"
        );
        assert_eq!(parts[0].start_lba, 101);
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn mbr_with_two_extended_entries_is_a_corrupt_table() {
        // FUN_1800097d0 @ :6116-6154: at most ONE used extended entry.
        let mut img = vec![0u8; 512 * 8];
        img[510] = 0x55;
        img[511] = 0xAA;
        for i in 0..2 {
            let e = 446 + i * 16;
            img[e + 4] = 0x05;
            img[e + 8..e + 12].copy_from_slice(&1u32.to_le_bytes());
            img[e + 12..e + 16].copy_from_slice(&2u32.to_le_bytes());
        }
        let p = write_temp("mbrext2", &img);
        let dev = ImageDevice::open(&p).unwrap();
        assert!(parse_partitions(&dev).is_err());
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn gpt_backup_header_serves_a_damaged_primary() {
        // Zero the primary header (LBA 1); the backup at the last LBA must
        // carry the table (IsGPTDisk @ :4186-4221 — either header suffices).
        let mut img = gpt_image();
        for b in img[512..1024].iter_mut() {
            *b = 0;
        }
        let p = write_temp("gptbackup", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = with_ntfs_probes(&dev, parse_partitions(&dev).unwrap()).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].start_lba, 34);
        assert!(parts[0].ntfs);
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn gpt_with_damaged_primary_and_backup_falls_back_to_mbr() {
        // Both GPT headers zeroed: the reference concludes "not GPT" and
        // walks the MBR — the protective 0xEE entry is emitted as an
        // ordinary entry and the boot probe filters it.
        let mut img = gpt_image();
        for b in img[512..1024].iter_mut() {
            *b = 0;
        }
        let last = img.len() - 512;
        for b in img[last..last + 512].iter_mut() {
            *b = 0;
        }
        let p = write_temp("gptdead", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = with_ntfs_probes(&dev, parse_partitions(&dev).unwrap()).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].type_id, "0xee");
        assert!(!parts[0].ntfs, "the protective entry carries no NTFS boot");
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn gpt_header_crc_mismatch_is_rejected() {
        // A valid structure with a wrong header CRC: the primary is
        // rejected; the backup (valid) serves the table. Then break BOTH
        // CRCs → the MBR fallback.
        let mut img = gpt_image();
        img[512 + 16] ^= 0xFF; // corrupt the primary header CRC
        let p = write_temp("gptcrc", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = parse_partitions(&dev).unwrap();
        assert_eq!(parts.len(), 1, "the backup header serves the table");
        // Now corrupt the backup CRC too.
        let mut img2 = gpt_image();
        img2[512 + 16] ^= 0xFF;
        let last = img2.len() - 512;
        img2[last + 16] ^= 0xFF;
        let p2 = write_temp("gptcrc2", &img2);
        let dev2 = ImageDevice::open(&p2).unwrap();
        let parts2 = parse_partitions(&dev2).unwrap();
        assert_eq!(parts2.len(), 1, "both CRCs bad → the MBR fallback");
        assert_eq!(parts2[0].type_id, "0xee");
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
        std::fs::remove_dir_all(p2.parent().unwrap()).ok();
    }

    #[test]
    fn gpt_entries_crc_mismatch_is_rejected() {
        // Corrupt the entry-array CRC stored in the header: primary and
        // backup both fail the entries CRC → the MBR fallback.
        let mut img = gpt_image();
        img[512 + 88] ^= 0xFF; // entries CRC field of the primary
        let last = img.len() - 512;
        img[last + 88] ^= 0xFF; // same field in the backup
        let p = write_temp("gptecrc", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = parse_partitions(&dev).unwrap();
        assert_eq!(parts[0].type_id, "0xee", "entries CRC bad → MBR fallback");
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn gpt_entry_size_must_be_0x80() {
        // FUN_1800078d0 @ :4833 — entry size == 0x80 exactly (the previous
        // 92..1024 tolerance was looser than the reference).
        let mut img = gpt_image();
        img[512 + 84..512 + 88].copy_from_slice(&92u32.to_le_bytes());
        let last = img.len() - 512;
        img[last + 84..last + 88].copy_from_slice(&92u32.to_le_bytes());
        let p = write_temp("gptsize", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = parse_partitions(&dev).unwrap();
        assert_eq!(
            parts[0].type_id, "0xee",
            "entry size != 0x80 → MBR fallback"
        );
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }

    #[test]
    fn gpt_overlapping_entries_are_rejected() {
        // FUN_180007720 @ :4727-4771 — "Partition overlapped!": each entry
        // must start at or after the previous entry's end.
        let mut img = gpt_image();
        let second = gpt_entry(34, 40); // starts inside entry 0's 34..66
        img[1024 + 0x80..1024 + 2 * 0x80].copy_from_slice(&second);
        // Recompute the entries CRC over the full declared array, patch
        // both headers.
        let entries_crc = crc32(&img[1024..1024 + 4 * 0x80]);
        let header = gpt_header_block(1, 127, 2, 34, 94, 4, entries_crc);
        img[512..1024].copy_from_slice(&header);
        let backup = gpt_header_block(127, 1, 2, 34, 94, 4, entries_crc);
        let last = img.len() - 512;
        img[last..last + 512].copy_from_slice(&backup);
        let p = write_temp("gptoverlap", &img);
        let dev = ImageDevice::open(&p).unwrap();
        let parts = parse_partitions(&dev).unwrap();
        assert_eq!(
            parts[0].type_id, "0xee",
            "overlap → both headers reject → MBR fallback"
        );
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
    }
}

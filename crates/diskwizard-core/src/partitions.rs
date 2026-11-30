//! Partition layer: MBR and GPT enumeration — enough to locate NTFS volumes
//! on a whole-disk device (`\\.\PhysicalDriveN`).
//!
//! Re-implemented from documented layouts (Microsoft "Disk Partition Types",
//! UEFI spec §5.3 GPT header / §5.3.3 partition entries; layered model and
//! reference parsers cited in worklog/REF-FORENSIC.md — TSK mmio.c/dos.c
//! walk, TestDisk's partition probing). No code is copied. Extended (EBR)
//! chains are out of scope for v1 and skipped with a recorded reason —
//! primary partitions and GPT cover every realistic Windows NTFS layout.

use crate::device::Device;
use crate::error::{Error, Result};
use crate::ntfs::read_u16;

pub const MBR_SIGNATURE: u16 = 0xAA55; // bytes 55 AA at LBA+510, read little-endian
/// MBR partition type 0x07: NTFS (and IFS/HPFS/exFAT — the boot-sector probe
/// is authoritative for NTFS detection).
pub const MBR_NTFS_OR_IFS: u8 = 0x07;
/// MBR type 0xEE: protective MBR entry → the disk uses GPT.
pub const MBR_GPT_PROTECTIVE: u8 = 0xEE;

/// GPT "basic data partition" type GUID (Windows filesystem partitions).
pub const GPT_BASIC_DATA: &str = "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7";

/// Bounds: a GPT table larger than this is corrupt input, not a disk.
const GPT_MAX_ENTRIES: usize = 1024;
const GPT_MIN_ENTRY_SIZE: usize = 92;
const GPT_MAX_ENTRY_SIZE: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PartitionStyle {
    Mbr,
    Gpt,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PartitionEntry {
    pub index: usize,
    pub style: PartitionStyle,
    /// MBR type byte (hex, e.g. "0x07") or GPT type GUID.
    pub type_id: String,
    pub start_lba: u64,
    pub size_lba: u64,
    #[serde(rename = "offsetBytes")]
    pub offset_bytes: u64,
    #[serde(rename = "sizeBytes")]
    pub size_bytes: u64,
    /// Boot-sector probe says the partition starts with an NTFS volume.
    pub ntfs: bool,
}

/// Parse the partition table of a whole-disk device. Returns entries in disk
/// order; extended-container (EBR) entries are skipped — primary + GPT only,
/// recorded here as the v1 scope.
pub fn parse_partitions(device: &dyn Device) -> Result<Vec<PartitionEntry>> {
    let ss = device.sector_size() as u64;
    if ss < 512 {
        return Err(Error::parse("device sector below 512 bytes", 0));
    }
    let mut sector = vec![0u8; ss as usize];
    device.read_at(0, &mut sector)?;
    if sector.len() < 511 || read_u16(&sector, 510)? != MBR_SIGNATURE {
        return Err(Error::parse("MBR signature 0x55AA missing", 510));
    }
    // Protective MBR (type 0xEE in the first entry) → GPT disk.
    if sector[446 + 4] == MBR_GPT_PROTECTIVE {
        parse_gpt(device, ss)
    } else {
        Ok(parse_mbr(&sector, ss))
    }
}

fn parse_mbr(sector: &[u8], ss: u64) -> Vec<PartitionEntry> {
    let mut out = Vec::new();
    for i in 0..4usize {
        let base = 446 + i * 16;
        let status = sector[base];
        let ptype = sector[base + 4];
        let Some(start) = read_u32_opt(sector, base + 8) else {
            continue;
        };
        let Some(size) = read_u32_opt(sector, base + 12) else {
            continue;
        };
        let start = start as u64;
        let size = size as u64;
        if ptype == 0 || size == 0 {
            continue;
        }
        // Extended containers (0x05/0x0F) chain through EBRs — v1 skips them
        // (recorded scope; see module docs).
        if ptype == 0x05 || ptype == 0x0F {
            continue;
        }
        let _ = status;
        out.push(PartitionEntry {
            index: i,
            style: PartitionStyle::Mbr,
            type_id: format!("0x{ptype:02x}"),
            start_lba: start,
            size_lba: size,
            offset_bytes: start * ss,
            size_bytes: size * ss,
            ntfs: false,
        });
    }
    out
}

fn parse_gpt(device: &dyn Device, ss: u64) -> Result<Vec<PartitionEntry>> {
    let mut header = vec![0u8; ss as usize];
    device.read_at(ss, &mut header)?;
    if &header[0..8] != b"EFI PART" {
        return Err(Error::parse("GPT header signature missing", 1));
    }
    let entries_lba = read_u64_le(&header, 72)?;
    let num_entries = read_u32_le(&header, 80)? as usize;
    let entry_size = read_u32_le(&header, 84)? as usize;
    if num_entries > GPT_MAX_ENTRIES {
        return Err(Error::parse("GPT entry count beyond bound", 80));
    }
    if !(GPT_MIN_ENTRY_SIZE..=GPT_MAX_ENTRY_SIZE).contains(&entry_size) {
        return Err(Error::parse("GPT entry size out of bounds", 84));
    }
    let table_len = num_entries
        .checked_mul(entry_size)
        .ok_or_else(|| Error::parse("GPT table size overflow", 0))?;
    let mut table = vec![0u8; table_len];
    device.read_at(
        entries_lba
            .checked_mul(ss)
            .ok_or_else(|| Error::parse("GPT table LBA overflow", 72))?,
        &mut table,
    )?;
    let mut out = Vec::new();
    for i in 0..num_entries {
        let e = &table[i * entry_size..(i + 1) * entry_size];
        let type_id = guid_le(e, 0);
        if type_id == "00000000-0000-0000-0000-000000000000" {
            continue;
        }
        let start = read_u64_le(e, 32)?;
        let end = read_u64_le(e, 40)?;
        if end < start {
            return Err(Error::parse("GPT entry end LBA below start", 40));
        }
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
        "{d1:08x}-{d2:04x}-{d3:04x}-{}-{}",
        hex_byte_pair(d4[0], d4[1]),
        d4[2..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    )
}

fn hex_byte_pair(a: u8, b: u8) -> String {
    format!("{a:02x}{b:02x}")
}

fn read_u32_opt(buf: &[u8], off: usize) -> Option<u32> {
    if off.checked_add(4)? <= buf.len() {
        Some(u32::from_le_bytes([
            buf[off],
            buf[off + 1],
            buf[off + 2],
            buf[off + 3],
        ]))
    } else {
        None
    }
}

fn read_u32_le(buf: &[u8], off: usize) -> Result<u32> {
    crate::ntfs::read_u32(buf, off)
}

fn read_u64_le(buf: &[u8], off: usize) -> Result<u64> {
    crate::ntfs::read_u64(buf, off)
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

    /// Whole image: protective MBR + GPT header + one basic-data entry
    /// covering LBA 34..67, NTFS boot at LBA 34.
    fn gpt_image() -> Vec<u8> {
        let mut img = vec![0u8; 512 * 128];
        // Protective MBR: entry 0 type 0xEE, start 1, size 127.
        img[510] = 0x55;
        img[511] = 0xAA;
        img[446 + 4] = MBR_GPT_PROTECTIVE;
        img[446 + 8..446 + 12].copy_from_slice(&1u32.to_le_bytes());
        img[446 + 12..446 + 16].copy_from_slice(&127u32.to_le_bytes());
        // GPT header at LBA 1
        img[512..520].copy_from_slice(b"EFI PART");
        img[512 + 72..512 + 80].copy_from_slice(&2u64.to_le_bytes()); // entries at LBA 2
        img[512 + 80..512 + 84].copy_from_slice(&4u32.to_le_bytes()); // 4 slots
        img[512 + 84..512 + 88].copy_from_slice(&128u32.to_le_bytes()); // 128-byte entries
                                                                        // Entry 0 at LBA 2 (offset 1024): basic data partition LBA 34..67.
        let e0 = 1024;
        img[e0..e0 + 4].copy_from_slice(&0xEBD0A0A2u32.to_le_bytes());
        img[e0 + 4..e0 + 6].copy_from_slice(&0xB9E5u16.to_le_bytes());
        img[e0 + 6..e0 + 8].copy_from_slice(&0x4433u16.to_le_bytes());
        img[e0 + 8..e0 + 16].copy_from_slice(&[0x87, 0xC0, 0x68, 0xB6, 0xB7, 0x26, 0x99, 0xC7]);
        img[e0 + 32..e0 + 40].copy_from_slice(&34u64.to_le_bytes());
        img[e0 + 40..e0 + 48].copy_from_slice(&66u64.to_le_bytes());
        // NTFS boot at LBA 34
        let boot = ntfs_boot_sector();
        let at = 34 * 512;
        img[at..at + 512].copy_from_slice(&boot);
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
    fn non_mbr_disk_is_rejected_not_guessed() {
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
        let img_no_mbr = vec![7u8; 512 * 4];
        let p2 = write_temp("nombr", &img_no_mbr);
        let dev2 = ImageDevice::open(&p2).unwrap();
        assert!(parse_partitions(&dev2).is_err());
        std::fs::remove_dir_all(p.parent().unwrap()).ok();
        std::fs::remove_dir_all(p2.parent().unwrap()).ok();
    }
}

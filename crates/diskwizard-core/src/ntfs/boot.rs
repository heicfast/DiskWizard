//! NTFS boot sector / BPB. Field offsets verified: "NTFS    " OEM at 0x03,
//! MFT LCN 0x30, MFTMirr LCN 0x38, signed clusters-per-file-record at 0x40
//! (worklog/PLATFORM-DOCS.md §3, Microsoft TechNet NTFS technical reference).

use super::{read_u16, read_u32, read_u64};
use crate::error::{Error, Result};

pub const OEM_ID: [u8; 8] = *b"NTFS    ";

#[derive(Debug, Clone)]
pub struct BootSector {
    pub bytes_per_sector: u16,
    pub sectors_per_cluster: u8,
    pub cluster_size: u64,
    pub total_sectors: u64,
    pub mft_lcn: u64,
    pub mftmirr_lcn: u64,
    pub record_size: u64,
    pub index_block_size: u64,
    pub volume_serial: u64,
}

fn signed_size(v: u8, cluster_size: u64) -> Option<u64> {
    // 0x40 encoding: 0x00-0x7F = clusters per unit; 0x80-0xFF = 2^(256-v).
    let s = v as i8;
    if s >= 0 {
        if s == 0 {
            return None;
        }
        Some(s as u64 * cluster_size)
    } else {
        let shift = -s as u32;
        if shift > 16 {
            return None;
        }
        Some(1u64 << shift)
    }
}

fn is_pow2(v: u64) -> bool {
    v > 0 && (v & (v - 1)) == 0
}

impl BootSector {
    pub fn parse(sector: &[u8]) -> Result<Self> {
        if sector.len() < 512 {
            return Err(Error::parse("boot sector shorter than 512 bytes", 0));
        }
        if sector[510] != 0x55 || sector[511] != 0xAA {
            return Err(Error::parse("missing 0x55AA boot signature", 510));
        }
        if sector[3..11] != OEM_ID {
            return Err(Error::parse("OEM ID is not 'NTFS    '", 3));
        }
        let bytes_per_sector = read_u16(sector, 0x0B)?;
        if !is_pow2(bytes_per_sector as u64) || !(256..=4096).contains(&bytes_per_sector) {
            return Err(Error::parse("implausible bytes-per-sector", 0x0B));
        }
        let sectors_per_cluster = sector[0x0D];
        if !is_pow2(sectors_per_cluster as u64) {
            return Err(Error::parse("sectors-per-cluster not a power of two", 0x0D));
        }
        let cluster_size = bytes_per_sector as u64 * sectors_per_cluster as u64;
        let total_32 = read_u32(sector, 0x20)? as u64;
        let total_64 = read_u64(sector, 0x28)?;
        let total_sectors = if total_64 != 0 { total_64 } else { total_32 };
        if total_sectors == 0 {
            return Err(Error::parse("volume size is zero", 0x28));
        }
        let mft_lcn = read_u64(sector, 0x30)?;
        let mftmirr_lcn = read_u64(sector, 0x38)?;
        if mft_lcn == 0 {
            return Err(Error::parse("$MFT LCN is zero", 0x30));
        }
        let record_size = signed_size(sector[0x40], cluster_size)
            .ok_or_else(|| Error::parse("invalid clusters-per-file-record", 0x40))?;
        if !is_pow2(record_size) || !(512..=65_536).contains(&record_size) {
            return Err(Error::parse("implausible MFT record size", 0x40));
        }
        let index_block_size = signed_size(sector[0x44], cluster_size)
            .ok_or_else(|| Error::parse("invalid clusters-per-index-block", 0x44))?;
        let volume_serial = read_u64(sector, 0x48)?;
        Ok(Self {
            bytes_per_sector,
            sectors_per_cluster,
            cluster_size,
            total_sectors,
            mft_lcn,
            mftmirr_lcn,
            record_size,
            index_block_size,
            volume_serial,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boot_bytes() -> Vec<u8> {
        let mut b = vec![0u8; 512];
        b[0..3].copy_from_slice(&[0xEB, 0x52, 0x90]);
        b[3..11].copy_from_slice(&OEM_ID);
        b[0x0B..0x0D].copy_from_slice(&512u16.to_le_bytes());
        b[0x0D] = 1;
        b[0x20..0x24].copy_from_slice(&0u32.to_le_bytes());
        b[0x28..0x30].copy_from_slice(&2048u64.to_le_bytes());
        b[0x30..0x38].copy_from_slice(&4u64.to_le_bytes());
        b[0x38..0x40].copy_from_slice(&64u64.to_le_bytes());
        b[0x40] = 0xF6; // 2^10 = 1024-byte records
        b[0x44] = 0x01;
        b[0x48..0x50].copy_from_slice(&0xDEAD_BEEFu64.to_le_bytes());
        b[510] = 0x55;
        b[511] = 0xAA;
        b
    }

    #[test]
    fn parses_valid_boot() {
        let boot = BootSector::parse(&boot_bytes()).unwrap();
        assert_eq!(boot.cluster_size, 512);
        assert_eq!(boot.mft_lcn, 4);
        assert_eq!(boot.mftmirr_lcn, 64);
        assert_eq!(boot.record_size, 1024);
        assert_eq!(boot.index_block_size, 512);
        assert_eq!(boot.total_sectors, 2048);
    }

    #[test]
    fn rejects_wrong_oem() {
        let mut b = boot_bytes();
        b[3..11].copy_from_slice(b"FAT32   ");
        assert!(BootSector::parse(&b).is_err());
    }

    #[test]
    fn rejects_bogus_record_size() {
        let mut b = boot_bytes();
        b[0x40] = 0xE1; // 2^31 — out of bounds
        assert!(BootSector::parse(&b).is_err());
    }

    #[test]
    fn positive_clusters_per_record_path() {
        let mut b = boot_bytes();
        b[0x40] = 2; // 2 clusters × 512 = 1024
        let boot = BootSector::parse(&b).unwrap();
        assert_eq!(boot.record_size, 1024);
    }
}

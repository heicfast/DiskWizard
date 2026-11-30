//! $MFT bootstrap + extent-addressed record reads.
//!
//! Bootstrap: record 0 lives at `mft_lcn * cluster_size`; its unnamed $DATA
//! runlist describes the MFT itself. If the primary bootstrap is torn or
//! unparsable, the same record is re-read from $MFTMirr (which duplicates at
//! least the first four records — PLATFORM-DOCS.md §3; TestDisk repair_MFT
//! compares them functionally — REF-FORENSIC.md).
//!
//! Records are addressed through extents; a record straddling two extents is
//! REFUSED rather than stitched from the wrong place (BUILD-PLAN §5;
//! REF-NTFS-DEEP.md). $ATTRIBUTE_LIST *following* (extension records) is a
//! documented roadmap item — see docs/ROADMAP.md and worklog.md remaining
//! scope; parse support + entry decoding are below and unit-tested.

use super::attribute::{self, AttrData, ATTR_DATA};
use super::record;
use super::runlist::{self, DataRun};
use super::BootSector;
use crate::device::Device;
use crate::error::{Error, Result};

/// $ATTRIBUTE_LIST entry (REF-NTFS-DEEP.md; TSK ntfs.c).
#[derive(Debug, Clone)]
pub struct AttrListEntry {
    pub attr_type: u32,
    pub vcn: u64,
    pub base_reference: u64,
    pub attr_id: u16,
}

pub fn parse_attr_list(content: &[u8]) -> Result<Vec<AttrListEntry>> {
    let mut out = Vec::new();
    let mut off = 0usize;
    while off + 0x1A <= content.len() {
        let attr_type = super::read_u32(content, off)?;
        let entry_len = super::read_u16(content, off + 4)? as usize;
        let name_len = content[off + 6] as usize;
        let name_off = content[off + 7] as usize;
        if entry_len < 0x1A {
            return Err(Error::parse("attribute-list entry below minimum size", off));
        }
        if off + entry_len > content.len() {
            return Err(Error::parse("attribute-list entry overruns attribute", off));
        }
        if name_len > 0 && name_off + name_len * 2 > entry_len {
            return Err(Error::parse("attribute-list name overruns entry", off + 7));
        }
        let vcn = super::read_u64(content, off + 8)?;
        let base_reference = super::read_u64(content, off + 0x10)?;
        let attr_id = super::read_u16(content, off + 0x18)?;
        out.push(AttrListEntry {
            attr_type,
            vcn,
            base_reference,
            attr_id,
        });
        if out.len() > 4096 {
            return Err(Error::parse(
                "attribute-list entry count exceeds bound",
                off,
            ));
        }
        off += entry_len;
    }
    Ok(out)
}

pub struct MftReader {
    runs: Vec<DataRun>,
    pub record_size: u64,
    cluster_size: u64,
    pub total_records: u64,
    mirr_lcn: u64,
    mirr_records: u64,
}

impl MftReader {
    fn data_runs_of_record0(buf: &mut [u8], sector_size: u16) -> Result<(Vec<DataRun>, u64)> {
        record::apply_fixup(buf, sector_size)?;
        let hdr = record::parse_header(buf)?;
        let attrs =
            attribute::iterate(buf, hdr.attributes_offset as usize, hdr.used_size as usize)?;
        for a in attrs {
            if a.attr_type == ATTR_DATA && a.is_unnamed() {
                match &a.data {
                    AttrData::NonResident(n) => {
                        let runs = runlist::decode(
                            &buf[n.runlist_offset..n.runlist_offset + n.runlist_len],
                        )?;
                        return Ok((runs, n.real_size));
                    }
                    AttrData::Resident(_) => {
                        return Err(Error::parse("$MFT $DATA is resident — unsupported", 0));
                    }
                }
            }
        }
        Err(Error::parse("$MFT record has no unnamed $DATA", 0))
    }

    pub fn from_boot(dev: &dyn Device, boot: &BootSector) -> Result<Self> {
        let rs = boot.record_size;
        let cs = boot.cluster_size;
        let mut buf = vec![0u8; rs as usize];
        let primary = (|| -> Result<(Vec<DataRun>, u64)> {
            dev.read_at(boot.mft_lcn * cs, &mut buf)?;
            Self::data_runs_of_record0(&mut buf, boot.bytes_per_sector)
        })();
        let (runs, real_size) = match primary {
            Ok(v) => v,
            Err(primary_err) => {
                tracing::warn!(error = %primary_err, "$MFT bootstrap failed; falling back to $MFTMirr");
                let mut mirr = vec![0u8; rs as usize];
                dev.read_at(boot.mftmirr_lcn * cs, &mut mirr)?;
                Self::data_runs_of_record0(&mut mirr, boot.bytes_per_sector)?
            }
        };
        let total_records = real_size / rs;
        if total_records == 0 {
            return Err(Error::parse("$MFT data size below one record", 0));
        }
        Ok(Self {
            runs,
            record_size: rs,
            cluster_size: cs,
            total_records,
            mirr_lcn: boot.mftmirr_lcn,
            mirr_records: 4,
        })
    }

    /// Read one MFT record by number into `buf` (resized to record_size).
    pub fn read_record(&self, dev: &dyn Device, n: u64, buf: &mut Vec<u8>) -> Result<()> {
        if n >= self.total_records {
            return Err(Error::device("MFT record number beyond $MFT size", 0));
        }
        let rs = self.record_size;
        let cs = self.cluster_size;
        if buf.len() != rs as usize {
            buf.clear();
            buf.resize(rs as usize, 0);
        }
        let byte_off = n
            .checked_mul(rs)
            .ok_or_else(|| Error::device("record offset overflow", 0))?;
        let vcn0 = byte_off / cs;
        let vcn1 = (byte_off + rs - 1) / cs;
        let run = self
            .runs
            .iter()
            .find(|r| vcn0 >= r.vcn && vcn0 < r.vcn + r.clusters)
            .ok_or_else(|| Error::parse("MFT VCN not covered by $MFT runs", 0))?;
        if vcn1 >= run.vcn + run.clusters {
            return Err(Error::parse(
                "MFT record straddles extents — refusing to stitch",
                byte_off as usize,
            ));
        }
        let lcn = run
            .lcn
            .ok_or_else(|| Error::parse("MFT mapped onto a sparse run", 0))?;
        let within = byte_off - run.vcn * cs;
        dev.read_at(lcn * cs + within, buf)?;
        Ok(())
    }

    /// Read a record with $MFTMirr fallback (records 0..4 only).
    pub fn read_record_with_mirr(&self, dev: &dyn Device, n: u64, buf: &mut Vec<u8>) -> Result<()> {
        match self.read_record(dev, n, buf) {
            Ok(()) => Ok(()),
            Err(_primary) if n < self.mirr_records && self.mirr_lcn > 0 => {
                let cs = self.cluster_size;
                let rs = self.record_size;
                let mut mirr = vec![0u8; rs as usize];
                dev.read_at(self.mirr_lcn * cs + n * rs, &mut mirr)?;
                *buf = mirr;
                Ok(())
            }
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attr_list_entries_decode_and_bounded() {
        // entry: type=$DATA(0x80), len 0x1A, no name, vcn 5, ref record 9 seq 1, id 2
        let mut c = vec![0u8; 0x1A];
        c[0..4].copy_from_slice(&0x80u32.to_le_bytes());
        c[4..6].copy_from_slice(&0x1Au16.to_le_bytes());
        c[6] = 0;
        c[7] = 0;
        c[8..16].copy_from_slice(&5u64.to_le_bytes());
        c[16..24].copy_from_slice(&(9u64 | (1u64 << 48)).to_le_bytes()); // record 9, seq 1
        c[24..26].copy_from_slice(&2u16.to_le_bytes());
        let entries = parse_attr_list(&c).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].attr_type, 0x80);
        assert_eq!(entries[0].vcn, 5);
        assert_eq!(super::super::record_number(entries[0].base_reference), 9);
        // undersized entry rejected
        assert!(parse_attr_list(&c[..10]).unwrap().is_empty());
        // bad length rejected
        let mut bad = c.clone();
        bad[4..6].copy_from_slice(&5u16.to_le_bytes());
        assert!(parse_attr_list(&bad).is_err());
    }
}

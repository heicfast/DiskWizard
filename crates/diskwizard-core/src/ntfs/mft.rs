//! $MFT bootstrap + extent-addressed record reads.
//!
//! Bootstrap (reference: NTFSSearchDLL FUN_18001a3c0 @ decompile :20718-20762,
//! worklog/REF-NTFS.md §1): read record 0 at `mft_lcn * cluster_size`, sanity-gate
//! it as $MFT by name ($STANDARD_INFORMATION hidden+system flags AND a $FILE_NAME
//! equal to "$MFT" — FUN_1800411d0 @ :52109 wrapping FUN_180040e40/FUN_180040d70 @
//! :51895-51955), then take its unnamed non-resident $DATA runlist. If the primary
//! bootstrap fails any step, the same record is re-read from $MFTMirr (which
//! duplicates at least the first four records — PLATFORM-DOCS.md §3;
//! REF-FORENSIC.md).
//!
//! Fragmented $MFT (reference: FUN_18001a540 @ :20769-20870, REF-NTFS.md §9): when
//! record 0 carries an $ATTRIBUTE_LIST (probe FUN_180041850(buf, 0x20, 0) @
//! :20741), the entry chain is followed — each referenced extension record is read
//! through the extent map built so far, re-validated (fixup), and its $DATA
//! segment installed into the map, repeating until no new coverage lands
//! (merge-until-stable). General per-file $ATTRIBUTE_LIST following (for
//! regular files' $DATA runs) is NOT documented on this path in the corpus and
//! stays a roadmap item (docs/ROADMAP.md; PORT-MATRIX §5.1).
//!
//! Records are addressed through extents; a record straddling two extents is
//! REFUSED rather than stitched from the wrong place (BUILD-PLAN §5;
//! REF-NTFS-DEEP.md). Total record count derives from the sum of the $MFT's own
//! run lengths (reference: [SD] :17906-17908), not from the header's real size
//! alone — the two agree on healthy volumes; runs are what is actually readable.

use super::attribute::{self, AttrData, Attribute, ATTR_ATTRIBUTE_LIST, ATTR_DATA};
use super::metafiles;
use super::record;
use super::runlist::{self, DataRun};
use super::BootSector;
use crate::device::Device;
use crate::error::{Error, Result};
use std::collections::HashSet;

/// Bound on extension records followed through the $ATTRIBUTE_LIST chain (the
/// reference's merge-until-stable loop over the entry set; entries themselves are
/// bounded at 4096 by `parse_attr_list`).
const MAX_EXTENSION_FOLLOWS: usize = 1024;

/// $ATTRIBUTE_LIST content read bound for the bootstrap (the reference reads the
/// attribute's content through its own runlist with VCN bounds, FUN_180042a80 @
/// :53044-53163; a $MFT $ATTRIBUTE_LIST beyond this bound is refused rather than
/// buffered unbounded).
const MAX_ATTR_LIST_BYTES: usize = 1 << 20;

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

/// Record-0 parse result: the $MFT's own $DATA runlist and the
/// $ATTRIBUTE_LIST attribute when record 0 carries one (the fragmented-$MFT
/// signal — reference probe FUN_180041850(buf, 0x20, 0) @ :20741). The total
/// record count is NOT taken from the $DATA real size: it derives from the
/// sum of the merged run lengths (reference: [SD] :17906-17908) — the runs
/// are what is actually addressable, and run lengths agree with the header
/// sizes on healthy volumes.
struct Record0 {
    runs: Vec<DataRun>,
    attr_list: Option<Attribute>,
}

/// Parse and sanity-gate a record-0 buffer as $MFT (fixup, header, the
/// name+flags metafile test, then the unnamed non-resident $DATA runlist).
fn parse_record0(buf: &mut [u8], sector_size: u16) -> Result<Record0> {
    record::validate_and_fixup(buf, sector_size)?;
    let hdr = record::parse_header(buf)?;
    let attrs = attribute::iterate(buf, hdr.attributes_offset as usize, hdr.used_size as usize)?;
    // Reference sanity gate: the record must BE $MFT — hidden+system
    // $STANDARD_INFORMATION plus a $FILE_NAME of "$MFT" ([SD] FUN_1800411d0 @
    // :52109, FUN_180040d70 @ :51895-51940). A buffer that parses but is not
    // $MFT must not bootstrap the MFT.
    if !metafiles::is_named_metafile(buf, &attrs, "$MFT") {
        return Err(Error::parse("record 0 failed the $MFT name sanity gate", 0));
    }
    let mut attr_list = None;
    for a in attrs {
        if a.attr_type == ATTR_ATTRIBUTE_LIST && a.is_unnamed() && attr_list.is_none() {
            attr_list = Some(a.clone());
            continue;
        }
        if a.attr_type == ATTR_DATA && a.is_unnamed() {
            match &a.data {
                AttrData::NonResident(n) => {
                    let runs =
                        runlist::decode(&buf[n.runlist_offset..n.runlist_offset + n.runlist_len])?;
                    return Ok(Record0 { runs, attr_list });
                }
                AttrData::Resident(_) => {
                    return Err(Error::parse("$MFT $DATA is resident — unsupported", 0));
                }
            }
        }
    }
    Err(Error::parse("$MFT record has no unnamed $DATA", 0))
}

/// Read the $ATTRIBUTE_LIST attribute's content: resident content is taken from
/// the record buffer; non-resident content is read through the attribute's OWN
/// runlist (reference FUN_180042a80 @ :53044-53163 — the content's location is
/// independent of $MFT's own $DATA map being built).
fn attr_list_content(
    dev: &dyn Device,
    buf: &[u8],
    attr: &Attribute,
    cluster_size: u64,
) -> Result<Vec<u8>> {
    match &attr.data {
        AttrData::Resident(r) => {
            let end = r
                .content_offset
                .checked_add(r.content_len as usize)
                .ok_or_else(|| Error::parse("attribute-list content overflow", 0))?;
            let slice = buf
                .get(r.content_offset..end)
                .ok_or_else(|| Error::parse("attribute-list content beyond record", 0))?;
            Ok(slice.to_vec())
        }
        AttrData::NonResident(n) => {
            if n.real_size as usize > MAX_ATTR_LIST_BYTES {
                return Err(Error::parse("attribute-list content exceeds bound", 0));
            }
            let runs = runlist::decode(&buf[n.runlist_offset..n.runlist_offset + n.runlist_len])?;
            let mut out = vec![0u8; n.real_size as usize];
            let cs = cluster_size as usize;
            let mut pos = 0usize;
            while pos < out.len() {
                let want = cs.min(out.len() - pos);
                match runlist::physical_offset(&runs, cluster_size, pos as u64) {
                    Ok(Some(lcn)) => dev.read_at(lcn * cluster_size, &mut out[pos..pos + want])?,
                    // Sparse hole: zeros.
                    Ok(None) => {}
                    Err(_) => return Err(Error::parse("attribute-list read past its runs", 0)),
                }
                pos += want;
            }
            Ok(out)
        }
    }
}

/// Install extension-record $DATA runs into the extent map: runs whose VCN
/// range already has coverage are dropped (the reference dedupes on install —
/// FUN_180044ab0 @ :20798/:20850), the rest extend the map.
fn install_runs(map: &mut Vec<DataRun>, new_runs: Vec<DataRun>, rebase_vcn: u64) -> bool {
    let mut installed = false;
    for mut r in new_runs {
        r.vcn = r.vcn.saturating_add(rebase_vcn);
        let covered = map
            .iter()
            .any(|m| r.vcn < m.vcn + m.clusters && m.vcn < r.vcn + r.clusters);
        if !covered {
            map.push(r);
            installed = true;
        }
    }
    if installed {
        map.sort_by_key(|r| r.vcn);
    }
    installed
}

/// Follow the $ATTRIBUTE_LIST entry chain for the $MFT bootstrap: every entry of
/// type $DATA referencing an extension record (base-reference record != 0) is
/// followed — the record is read through the map built so far, re-validated
/// (fixup + header + attribute walk), and its unnamed non-resident $DATA segment
/// installed, rebased to the segment's start VCN. Repeats until a full pass
/// installs nothing new (the reference's merge-until-stable loop,
/// FUN_18001a540 @ :20824-20865).
fn follow_mft_attribute_list(
    dev: &dyn Device,
    boot: &BootSector,
    rec0_buf: &[u8],
    attr_list: &Attribute,
    map: &mut Vec<DataRun>,
) -> Result<()> {
    let rs = boot.record_size;
    let cs = boot.cluster_size;
    let content = attr_list_content(dev, rec0_buf, attr_list, cs)?;
    let entries = parse_attr_list(&content)?;
    // Extension record numbers referenced for $DATA segments (low 48 bits of
    // the entry's base reference; entry VCN consumption is not documented on
    // this engine path — REF-NTFS.md §9 gap 11).
    let refs: Vec<u64> = {
        let mut v: Vec<u64> = entries
            .iter()
            .filter(|e| e.attr_type == ATTR_DATA)
            .map(|e| super::record_number(e.base_reference))
            .filter(|n| *n != 0)
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    if refs.is_empty() {
        return Ok(());
    }
    let mut followed: HashSet<u64> = HashSet::new();
    let mut follows = 0usize;
    loop {
        let pending: Vec<u64> = refs
            .iter()
            .copied()
            .filter(|n| !followed.contains(n))
            .collect();
        if pending.is_empty() {
            break;
        }
        let mut changed = false;
        for n in pending {
            follows += 1;
            if follows > MAX_EXTENSION_FOLLOWS {
                return Err(Error::Limit(
                    "extension-record chain exceeds the follow bound",
                ));
            }
            followed.insert(n);
            let mut buf = vec![0u8; rs as usize];
            // Extension records live inside the already-mapped early $MFT
            // fragments; a record the current map cannot address yet is
            // retried after the next install pass (or dropped when stable).
            if read_through_map(dev, map, rs, cs, n, &mut buf).is_err() {
                continue;
            }
            if record::validate_and_fixup(&mut buf, boot.bytes_per_sector).is_err() {
                continue;
            }
            let hdr = match record::parse_header(&buf) {
                Ok(h) => h,
                Err(_) => continue,
            };
            // The extension record's own base must be record 0.
            if super::record_number(hdr.base_record) != 0 {
                continue;
            }
            let attrs = match attribute::iterate(
                &buf,
                hdr.attributes_offset as usize,
                hdr.used_size as usize,
            ) {
                Ok(a) => a,
                Err(_) => continue,
            };
            for a in attrs {
                if a.attr_type != ATTR_DATA || !a.is_unnamed() {
                    continue;
                }
                if let AttrData::NonResident(nres) = &a.data {
                    if let Ok(runs) = runlist::decode(
                        &buf[nres.runlist_offset..nres.runlist_offset + nres.runlist_len],
                    ) {
                        // The segment's runs continue at the attribute's
                        // start VCN (absolute VCN, rebased on install).
                        if nres.start_vcn > 0 && install_runs(map, runs, nres.start_vcn) {
                            changed = true;
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    Ok(())
}

/// Read one record through a raw extent map (the map lookup half of
/// `read_record`, usable while the map is still being assembled).
fn read_through_map(
    dev: &dyn Device,
    runs: &[DataRun],
    rs: u64,
    cs: u64,
    n: u64,
    buf: &mut [u8],
) -> Result<()> {
    if buf.len() != rs as usize {
        return Err(Error::device("record buffer size mismatch", 0));
    }
    let byte_off = n
        .checked_mul(rs)
        .ok_or_else(|| Error::device("record offset overflow", 0))?;
    let vcn0 = byte_off / cs;
    let vcn1 = (byte_off + rs - 1) / cs;
    let run = runs
        .iter()
        .find(|r| vcn0 >= r.vcn && vcn0 < r.vcn + r.clusters)
        .ok_or_else(|| Error::parse("record VCN not covered by the MFT map", 0))?;
    if vcn1 >= run.vcn + run.clusters {
        return Err(Error::parse(
            "record straddles extents — refusing to stitch",
            byte_off as usize,
        ));
    }
    let lcn = run
        .lcn
        .ok_or_else(|| Error::parse("record mapped onto a sparse run", 0))?;
    let within = byte_off - run.vcn * cs;
    dev.read_at(lcn * cs + within, buf)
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
    pub fn from_boot(dev: &dyn Device, boot: &BootSector) -> Result<Self> {
        let rs = boot.record_size;
        let cs = boot.cluster_size;
        let mut buf = vec![0u8; rs as usize];
        let primary = (|| -> Result<Record0> {
            dev.read_at(boot.mft_lcn * cs, &mut buf)?;
            parse_record0(&mut buf, boot.bytes_per_sector)
        })();
        let rec0 = match primary {
            Ok(v) => v,
            Err(primary_err) => {
                tracing::warn!(error = %primary_err, "$MFT bootstrap failed; falling back to $MFTMirr");
                let mut mirr = vec![0u8; rs as usize];
                // The mirror duplicates the first records at its own start:
                // record 0's twin sits at mftmirr_lcn.
                dev.read_at(boot.mftmirr_lcn * cs, &mut mirr)?;
                // The buffer that produced the parse must be the one the
                // $ATTRIBUTE_LIST content is read from below.
                buf = mirr;
                parse_record0(&mut buf, boot.bytes_per_sector)?
            }
        };
        let mut runs = rec0.runs;
        if let Some(attr_list) = &rec0.attr_list {
            follow_mft_attribute_list(dev, boot, &buf, attr_list, &mut runs)?;
        }
        // Total records derive from the sum of the $MFT's own run lengths
        // (reference: [SD] :17906-17908) — what is actually addressable; the
        // $DATA real size covers the same span on healthy volumes.
        let covered_bytes: u64 = runs.iter().map(|r| r.clusters).sum::<u64>() * cs;
        let total_records = covered_bytes / rs;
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
        read_through_map(dev, &self.runs, rs, cs, n, buf)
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

    #[test]
    fn install_runs_dedupes_on_vcn_overlap_and_rebases() {
        let mut map = vec![DataRun {
            vcn: 0,
            lcn: Some(4),
            clusters: 4,
        }];
        // Overlapping coverage (vcn 3..6 vs 0..4): dropped entirely.
        assert!(!install_runs(
            &mut map,
            vec![DataRun {
                vcn: 3,
                lcn: Some(9),
                clusters: 3,
            }],
            0
        ));
        assert_eq!(map.len(), 1);
        // Extension segment decoded at vcn 0, rebased to start VCN 4: extends.
        assert!(install_runs(
            &mut map,
            vec![DataRun {
                vcn: 0,
                lcn: Some(40),
                clusters: 4,
            }],
            4
        ));
        assert_eq!(map.len(), 2);
        assert_eq!(map[1].vcn, 4);
        assert_eq!(map[1].lcn, Some(40));
        // Sorted by VCN.
        assert!(map[0].vcn < map[1].vcn);
    }

    #[test]
    fn read_through_map_refuses_straddling_and_sparse() {
        let runs = vec![
            DataRun {
                vcn: 0,
                lcn: Some(4),
                clusters: 4,
            },
            DataRun {
                vcn: 4,
                lcn: None,
                clusters: 4,
            },
        ];
        let mut buf = vec![0u8; 1024];
        // Record 0 (vcn 0..2): inside run 0.
        assert!(read_through_map(&NullDev, &runs, 1024, 512, 0, &mut buf).is_ok());
        // Record 2 (vcn 4..6) lives on the sparse run: refused.
        assert!(read_through_map(&NullDev, &runs, 1024, 512, 2, &mut buf).is_err());
        // Record beyond the map: refused.
        assert!(read_through_map(&NullDev, &runs, 1024, 512, 8, &mut buf).is_err());

        // A record straddling two runs is refused, not stitched.
        let straddle = vec![
            DataRun {
                vcn: 0,
                lcn: Some(4),
                clusters: 3,
            },
            DataRun {
                vcn: 3,
                lcn: Some(20),
                clusters: 3,
            },
        ];
        // Record 1 (vcn 2..4) spans the run boundary at vcn 3: refused.
        assert!(read_through_map(&NullDev, &straddle, 1024, 512, 1, &mut buf).is_err());
    }

    /// Zero-length device for map-only lookups.
    struct NullDev;
    impl Device for NullDev {
        fn size(&self) -> u64 {
            1 << 20
        }
        fn sector_size(&self) -> u32 {
            512
        }
        fn physical_sector_size(&self) -> u32 {
            512
        }
        fn read_at(&self, _offset: u64, buf: &mut [u8]) -> crate::error::Result<()> {
            buf.fill(0);
            Ok(())
        }
        fn descriptor(&self) -> crate::device::DeviceDescriptor {
            crate::device::DeviceDescriptor {
                id: "null".into(),
                path: "null".into(),
                size: 1 << 20,
                sector_size: 512,
                physical_sector_size: 512,
                kind: "test",
            }
        }
    }
}

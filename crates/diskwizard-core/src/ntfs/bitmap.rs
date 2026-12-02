//! $Bitmap: one bit per cluster; 1 = allocated. Used for deleted-extent
//! viability (the reference's deleted-viability model —
//! NTFSSearchDLL FUN_18001acc0 @ decompile :21190-21263) and honest
//! confidence grading.

use super::attribute::{AttrData, Attribute, ATTR_BITMAP, ATTR_DATA};
use super::runlist::DataRun;
use super::{NtfsVolume, BITMAP_RECORD};
use crate::error::{Error, Result};

const MAX_BITMAP_BYTES: u64 = 256 * 1024 * 1024;

/// The loaded cluster bits plus the volume-absolute (offset, length) of
/// every non-sparse data segment actually read.
type CarrierBits = (Vec<u8>, Vec<(u64, u64)>);

pub struct ClusterBitmap {
    bits: Vec<u8>,
    /// Volume-absolute (offset, byte-length) of every non-sparse $Bitmap data
    /// segment actually read (sparse segments are zero/free — no location).
    data_locations: Vec<(u64, u64)>,
}

impl ClusterBitmap {
    /// Three-stage location, most-cited first:
    ///
    /// 1. record 6 passing the reference's two-signal name test — the fast
    ///    path on every healthy volume;
    /// 2. the bounded MFT name scan (survives a renumbered or swapped MFT);
    /// 3. record 6 STRUCTURALLY: a bitmap-sized unnamed non-resident data
    ///    carrier, name signals not required.
    ///
    /// Stage 3 preserves the pre-T9 load surface (record 6 by number) for
    /// volumes whose record 6 lacks the name signals — the corpus documents
    /// the name test in its volume-verify phase but not how the bitmap BUILD
    /// locates the record (CNTFSBuildVolumeBitmap's loop is doc-only —
    /// REF-NTFS §5), so the record-6-by-number surface is kept as the last
    /// fallback (docs/PARITY-DELTAS.md D18).
    pub fn load(volume: &NtfsVolume) -> Result<Self> {
        Self::from_record(volume, BITMAP_RECORD)
            .or_else(|_| Self::scan_for_named_bitmap(volume))
            .or_else(|_| Self::from_record_structural(volume, BITMAP_RECORD))
    }

    fn scan_for_named_bitmap(volume: &NtfsVolume) -> Result<Self> {
        for n in 0..volume.mft.total_records {
            if n == BITMAP_RECORD {
                continue;
            }
            if let Ok(b) = Self::from_record(volume, n) {
                return Ok(b);
            }
        }
        Err(Error::parse(
            "no hidden+system $Bitmap record found in the MFT",
            0,
        ))
    }

    /// The pre-T9 load surface: record 6 by number, no name signals — the
    /// bitmap is recognized by its data carrier alone (unnamed, non-resident,
    /// 0x80 or 0xB0) with a size bound that keeps a foreign record from
    /// masquerading as $Bitmap (docs/PARITY-DELTAS.md D18).
    fn from_record_structural(volume: &NtfsVolume, record_no: u64) -> Result<Self> {
        let mut buf = Vec::new();
        volume
            .mft
            .read_record_with_mirr(&*volume.device, record_no, &mut buf)?;
        super::record::validate_and_fixup(&mut buf, volume.boot.bytes_per_sector)?;
        let hdr = super::record::parse_header(&buf)?;
        let attrs = super::attribute::iterate(
            &buf,
            hdr.attributes_offset as usize,
            hdr.used_size as usize,
        )?;
        let total_clusters = volume.boot.total_sectors / volume.boot.sectors_per_cluster as u64;
        let needed = total_clusters
            .checked_add(7)
            .ok_or_else(|| Error::device("cluster count overflow", 0))?
            / 8;
        // ceil(clusters/8) rounded up to at most two clusters of formatter
        // slack — a real $Bitmap's carrier real_size lands inside this on
        // every formatter (Windows: exactly needed; mkntfs: exactly needed).
        let cs = volume.cluster_size();
        let bounds = (needed, needed + 2 * cs);
        let (bits, data_locations) =
            Self::carriers_bits(volume, &buf, &attrs, needed, Some(bounds))?;
        Ok(Self {
            bits,
            data_locations,
        })
    }

    fn from_record(volume: &NtfsVolume, record_no: u64) -> Result<Self> {
        let mut buf = Vec::new();
        volume
            .mft
            .read_record_with_mirr(&*volume.device, record_no, &mut buf)?;
        super::record::validate_and_fixup(&mut buf, volume.boot.bytes_per_sector)?;
        let hdr = super::record::parse_header(&buf)?;
        let attrs = super::attribute::iterate(
            &buf,
            hdr.attributes_offset as usize,
            hdr.used_size as usize,
        )?;
        if !super::metafiles::is_named_metafile(&buf, &attrs, "$Bitmap") {
            return Err(Error::parse("record is not the $Bitmap metafile", 0));
        }
        let total_clusters = volume.boot.total_sectors / volume.boot.sectors_per_cluster as u64;
        let needed = total_clusters
            .checked_add(7)
            .ok_or_else(|| Error::device("cluster count overflow", 0))?
            / 8;
        if needed > MAX_BITMAP_BYTES {
            return Err(Error::Limit("volume $Bitmap exceeds engine bound"));
        }
        let (bits, data_locations) = Self::carriers_bits(volume, &buf, &attrs, needed, None)?;
        Ok(Self {
            bits,
            data_locations,
        })
    }

    /// Read the cluster bits out of a record's unnamed non-resident data
    /// carriers. Real NTFS stores $Bitmap's cluster bits in the record's
    /// UNNAMED $DATA (0x80) — the shape every real Windows volume carries
    /// (verified on the real-volume device-e2e run 46596436834; TSK's
    /// loader likewise walks the $Bitmap record for its $DATA,
    /// REF-FORENSIC.md §2.5 `ntfs_load_bmap` @ ntfs.c:3287-3303; mkntfs's
    /// record-6 builder and the kernel ntfs3 reader agree — the $Bitmap
    /// inode's unnamed $DATA stream). A typed 0xB0 bitmap attribute is
    /// accepted as well — the $I30-style typed carrier of indexed-attribute
    /// views. Either shape loads; the first matching unnamed non-resident
    /// carrier wins. `bounds`, when given, is the acceptable (min, max)
    /// real_size of the carrier (the structural record-6 path's
    /// plausibility gate).
    fn carriers_bits(
        volume: &NtfsVolume,
        buf: &[u8],
        attrs: &[Attribute],
        needed: u64,
        bounds: Option<(u64, u64)>,
    ) -> Result<CarrierBits> {
        if needed > MAX_BITMAP_BYTES {
            return Err(Error::Limit("volume $Bitmap exceeds engine bound"));
        }
        let mut bits = vec![0u8; needed as usize];
        let mut data_locations = Vec::new();
        let carriers = [
            (ATTR_BITMAP, "typed 0xB0 bitmap attribute"),
            (ATTR_DATA, "unnamed $DATA (real-volume shape)"),
        ];
        for (carrier_type, _carrier_label) in carriers {
            for a in attrs {
                if a.attr_type == carrier_type && a.is_unnamed() {
                    if let AttrData::NonResident(n) = &a.data {
                        if let Some((lo, hi)) = bounds {
                            if n.real_size < lo || n.real_size > hi {
                                return Err(Error::parse(
                                    "record 6 data carrier is not bitmap-sized",
                                    0,
                                ));
                            }
                        }
                        let runs = super::runlist::decode(
                            &buf[n.runlist_offset..n.runlist_offset + n.runlist_len],
                        )?;
                        let cs = volume.cluster_size();
                        let mut filled = 0u64;
                        for run in runs {
                            if filled >= needed {
                                break;
                            }
                            let want = (run.clusters * cs).min(needed - filled) as usize;
                            match run.lcn {
                                Some(lcn) => {
                                    volume.device.read_at(
                                        lcn * cs,
                                        &mut bits[filled as usize..filled as usize + want],
                                    )?;
                                    data_locations.push((lcn * cs, want as u64));
                                }
                                None => { /* sparse run: bits stay zero (free) */ }
                            }
                            filled += want as u64;
                        }
                        return Ok((bits, data_locations));
                    }
                }
            }
        }
        Err(Error::parse(
            "record is $Bitmap but carries no unnamed non-resident bitmap data \
             (neither typed 0xB0 nor $DATA)",
            0,
        ))
    }

    /// Volume-absolute (offset, byte-length) of the loaded $Bitmap data
    /// segments — where the cluster-claim bits live on disk (test tooling
    /// uses this to simulate real deletions through the backing image).
    pub fn data_locations(&self) -> &[(u64, u64)] {
        &self.data_locations
    }

    /// `None` = beyond the loaded bitmap.
    /// Count of allocated clusters (popcount over the loaded bitmap bytes).
    pub fn allocated_count(&self) -> u64 {
        self.bits.iter().map(|b| b.count_ones() as u64).sum()
    }

    pub fn is_allocated(&self, cluster: u64) -> Option<bool> {
        let byte = (cluster / 8) as usize;
        if byte >= self.bits.len() {
            return None;
        }
        Some(self.bits[byte] & (1 << (cluster % 8)) != 0)
    }

    /// Cluster states for `runs`: (free, total-checked). `None` if beyond bitmap.
    pub fn free_ratio(&self, runs: &[super::runlist::DataRun]) -> Option<(u64, u64)> {
        let mut free = 0u64;
        let mut total = 0u64;
        for run in runs {
            let lcn = run.lcn?;
            for c in 0..run.clusters {
                match self.is_allocated(lcn + c) {
                    Some(true) => total += 1,
                    Some(false) => {
                        total += 1;
                        free += 1;
                    }
                    None => return None,
                }
            }
        }
        Some((free, total))
    }
}

/// Live-extent claim map: the reference's secondary claim layer
/// (NTFSSearchDLL FUN_18001acc0 @ decompile :21224-21229 — a deleted run is
/// claimed when the $Bitmap bit is set OR the secondary map claims it; the
/// cross-record extent-claim checks FUN_18001bf30 @ :22233-22252 test another
/// record's first run the same way). Built during the scan walk from live
/// records' data runs; on a healthy volume $Bitmap already covers every live
/// extent, so this layer only adds claims when $Bitmap is stale or damaged.
pub struct ClaimMap {
    bits: Vec<u8>,
}

impl ClaimMap {
    /// `None` when the volume exceeds the engine's bitmap bound — the claim
    /// layer is skipped and $Bitmap carries the viability decision alone.
    pub fn new(total_clusters: u64) -> Option<Self> {
        let needed = total_clusters.checked_add(7)? / 8;
        if needed > MAX_BITMAP_BYTES {
            return None;
        }
        Some(Self {
            bits: vec![0u8; needed as usize],
        })
    }

    /// Mark every cluster of the runs' extents as claimed (sparse runs have
    /// no extent to claim).
    pub fn mark_runs(&mut self, runs: &[DataRun]) {
        for run in runs {
            let Some(lcn) = run.lcn else { continue };
            for c in 0..run.clusters {
                self.mark_cluster(lcn + c);
            }
        }
    }

    fn mark_cluster(&mut self, cluster: u64) {
        let byte = (cluster / 8) as usize;
        if byte < self.bits.len() {
            self.bits[byte] |= 1 << (cluster % 8);
        }
    }

    /// True when any live record's extent claims the cluster.
    pub fn is_claimed(&self, cluster: u64) -> bool {
        let byte = (cluster / 8) as usize;
        byte < self.bits.len() && self.bits[byte] & (1 << (cluster % 8)) != 0
    }
}

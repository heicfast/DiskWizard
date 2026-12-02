//! $Bitmap: one bit per cluster; 1 = allocated. Used for deleted-extent
//! viability (the reference's deleted-viability model —
//! NTFSSearchDLL FUN_18001acc0 @ decompile :21190-21263) and honest
//! confidence grading.

use super::attribute::{AttrData, ATTR_BITMAP, ATTR_DATA};
use super::runlist::DataRun;
use super::{NtfsVolume, BITMAP_RECORD};
use crate::error::{Error, Result};

const MAX_BITMAP_BYTES: u64 = 256 * 1024 * 1024;

pub struct ClusterBitmap {
    bits: Vec<u8>,
    /// Volume-absolute (offset, byte-length) of every non-sparse $Bitmap data
    /// segment actually read (sparse segments are zero/free — no location).
    data_locations: Vec<(u64, u64)>,
}

impl ClusterBitmap {
    pub fn load(volume: &NtfsVolume) -> Result<Self> {
        // Reference locates $Bitmap BY NAME ([SD] FUN_1800410e0 @ decompile
        // :52049-52074 → FUN_180040d70 @ :51895-51940: hidden+system flags
        // plus the $FILE_NAME "$Bitmap" — survives a damaged or renumbered
        // MFT). Record 6 is the fast path on every healthy volume; when it is
        // not $Bitmap, fall back to a bounded name scan over the MFT.
        Self::from_record(volume, BITMAP_RECORD).or_else(|_| Self::scan_for_named_bitmap(volume))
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
        let mut bits = vec![0u8; needed as usize];
        let mut data_locations = Vec::new();
        // Real NTFS stores $Bitmap's cluster bits in the record's UNNAMED
        // $DATA (0x80) — the shape every real Windows volume carries
        // (verified on the real-volume device-e2e run 46596436834; TSK's
        // loader likewise walks the $Bitmap record for its $DATA,
        // REF-FORENSIC.md §2.5 `ntfs_load_bmap` @ ntfs.c:3287-3303). A typed
        // 0xB0 bitmap attribute is accepted as well — the $I30-style typed
        // carrier of indexed-attribute views and this product's synthetic
        // fixtures. Either shape loads; the first matching unnamed
        // non-resident carrier wins.
        let carriers = [
            (ATTR_BITMAP, "typed 0xB0 bitmap attribute"),
            (ATTR_DATA, "unnamed $DATA (real-volume shape)"),
        ];
        for (carrier_type, _carrier_label) in carriers {
            for a in &attrs {
                if a.attr_type == carrier_type && a.is_unnamed() {
                    if let AttrData::NonResident(n) = &a.data {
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
                        return Ok(Self {
                            bits,
                            data_locations,
                        });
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

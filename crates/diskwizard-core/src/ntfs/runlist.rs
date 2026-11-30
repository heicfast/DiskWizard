//! Runlist decoding: header nibbles are length/offset field sizes; LCN deltas
//! are signed big-endian; offset-field-size 0 marks a sparse run.
//! Algorithm re-implemented from TSK ntfs.c (REF-FORENSIC.md) and
//! ntfs-recover data_runs.rs (REF-NTFS-DEEP.md), with our must-fix list
//! applied: field-size bounds, run-count bound, checked accumulation.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

pub const MAX_RUNS: usize = 16_384;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataRun {
    pub vcn: u64,
    /// `None` = sparse run (reads as zeros).
    pub lcn: Option<u64>,
    pub clusters: u64,
}

fn read_be(buf: &[u8], off: usize, n: usize) -> Result<u64> {
    if off.checked_add(n).is_none_or(|e| e > buf.len()) {
        return Err(Error::Runlist("run field truncated"));
    }
    let mut v: u64 = 0;
    for i in 0..n {
        v = (v << 8) | buf[off + i] as u64;
    }
    Ok(v)
}

pub fn decode(buf: &[u8]) -> Result<Vec<DataRun>> {
    let mut runs = Vec::new();
    let mut off = 0usize;
    let mut lcn: i128 = 0;
    let mut vcn: u64 = 0;
    loop {
        if off >= buf.len() {
            return Err(Error::Runlist("runlist missing terminator"));
        }
        let header = buf[off];
        off += 1;
        if header == 0 {
            break;
        }
        let len_size = (header & 0x0F) as usize;
        let off_size = (header >> 4) as usize;
        if len_size == 0 || len_size > 8 {
            return Err(Error::Runlist("run length field size out of 1..=8"));
        }
        if off_size > 8 {
            return Err(Error::Runlist("run offset field size out of 0..=8"));
        }
        let clusters = read_be(buf, off, len_size)?;
        if clusters == 0 {
            return Err(Error::Runlist("zero-length run"));
        }
        off += len_size;
        let lcn_field = if off_size == 0 {
            None
        } else {
            let raw = read_be(buf, off, off_size)? as i128;
            off += off_size;
            // Sign-extend the most significant byte of the field.
            let bits = (off_size * 8) as u32;
            let sign_bit = 1i128 << (bits - 1);
            let delta = if (raw & sign_bit) != 0 {
                raw - (1i128 << bits)
            } else {
                raw
            };
            Some(delta)
        };
        let run = if let Some(delta) = lcn_field {
            lcn += delta;
            if lcn < 0 {
                return Err(Error::Runlist("negative absolute LCN"));
            }
            if lcn > u64::MAX as i128 {
                return Err(Error::Runlist("LCN overflow"));
            }
            DataRun {
                vcn,
                lcn: Some(lcn as u64),
                clusters,
            }
        } else {
            DataRun {
                vcn,
                lcn: None,
                clusters,
            }
        };
        vcn = vcn
            .checked_add(clusters)
            .ok_or(Error::Runlist("VCN accumulation overflow"))?;
        runs.push(run);
        if runs.len() > MAX_RUNS {
            return Err(Error::Runlist("run count exceeds engine bound"));
        }
    }
    Ok(runs)
}

pub fn total_clusters(runs: &[DataRun]) -> Option<u64> {
    runs.iter()
        .try_fold(0u64, |acc, r| acc.checked_add(r.clusters))
}

/// Map a byte offset within the runlist into a physical device offset.
/// Returns `None` for sparse regions. Refuses offsets beyond the mapping.
pub fn physical_offset(
    runs: &[DataRun],
    cluster_size: u64,
    byte_offset: u64,
) -> Result<Option<u64>> {
    let total = total_clusters(runs).ok_or(Error::Runlist("total clusters overflow"))?;
    if byte_offset
        >= total
            .checked_mul(cluster_size)
            .ok_or(Error::Runlist("size overflow"))?
    {
        return Err(Error::Runlist("byte offset beyond runlist mapping"));
    }
    let vcn = byte_offset / cluster_size;
    for r in runs {
        if vcn < r.vcn + r.clusters {
            return match r.lcn {
                Some(lcn) => Ok(Some(
                    (lcn + (vcn - r.vcn)) * cluster_size + byte_offset % cluster_size,
                )),
                None => Ok(None),
            };
        }
    }
    Err(Error::Runlist("VCN not covered by any run"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_run() {
        // header: len 1 byte, offset 1 byte; 4 clusters at delta +5
        let runs = decode(&[0x11, 4, 5, 0]).unwrap();
        assert_eq!(
            runs,
            vec![DataRun {
                vcn: 0,
                lcn: Some(5),
                clusters: 4
            }]
        );
        assert_eq!(total_clusters(&runs), Some(4));
    }

    #[test]
    fn negative_delta_run() {
        // delta 0xF0 sign-extends to -16: 5 - 16 < 0 -> whole runlist rejected
        assert!(decode(&[0x11, 4, 5, 0x11, 4, 0xF0]).is_err());
    }

    #[test]
    fn negative_delta_overall() {
        // delta -16 from LCN 5 → negative absolute → must be rejected
        assert!(decode(&[0x11, 4, 5, 0x11, 1, 0xF0]).is_err());
    }

    #[test]
    fn sparse_run() {
        // header 0x01: length field only → sparse run of 8 clusters
        let runs = decode(&[0x01, 8, 0]).unwrap();
        assert_eq!(runs[0].lcn, None);
        assert_eq!(runs[0].clusters, 8);
        assert_eq!(physical_offset(&runs, 512, 100).unwrap(), None);
    }

    #[test]
    fn physical_offset_maps_through_runs() {
        let runs = decode(&[0x11, 4, 5, 0x11, 4, 3, 0]).unwrap();
        // run 0: vcn 0..4 @ lcn 5; run 1: vcn 4..8 @ lcn 5+3=8
        assert_eq!(physical_offset(&runs, 512, 0).unwrap(), Some(5 * 512));
        assert_eq!(physical_offset(&runs, 512, 4 * 512).unwrap(), Some(8 * 512));
        assert_eq!(
            physical_offset(&runs, 512, 4 * 512 + 5).unwrap(),
            Some(8 * 512 + 5)
        );
        assert!(physical_offset(&runs, 512, 8 * 512).is_err());
    }

    #[test]
    fn rejects_bad_field_sizes_and_terminator() {
        assert!(decode(&[0x21, 1, 2]).is_err()); // missing terminator
        assert!(decode(&[0x91, 1, 2, 0]).is_err()); // length field size 9
        assert!(decode(&[0x01, 0, 0]).is_err()); // zero-length run
    }
}

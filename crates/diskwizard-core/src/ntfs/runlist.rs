//! Runlist decoding: header nibbles are length/offset field sizes; both the
//! length and the offset fields are LITTLE-ENDIAN (NTFS is a little-endian
//! format throughout — the runlist fields follow, TSK `ntfs.c:660-718` per
//! REF-FORENSIC.md §2.4; ntfs-recover `data_runs.rs` per REF-NTFS-DEEP.md
//! §4.2; mft-rescue `_decode_runlist` per §4.3 — three independent
//! references agree); the offset field is sign-extended from its top bit
//! and is a delta relative to the previous run's LCN; offset-field-size 0
//! marks a sparse run.
//!
//! Endianness was wrong until the production-hardening session: the
//! decoder read big-endian (matching the testkit's big-endian encoder —
//! every synthetic round-trip passed) and worked on no real volume until
//! device-e2e ran against a REAL Windows-formatted NTFS VHD (phase 1 at
//! 9011918: "scan failed: runlist error: negative absolute LCN" — a
//! big-endian read of a little-endian field is garbage whenever the
//! field's low byte has its high bit set). Fixed here: little-endian
//! fields everywhere, verified against all three cited references; the
//! encoder writes little-endian to match the real format.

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

/// Read `n` little-endian bytes as an unsigned value.
fn read_le(buf: &[u8], off: usize, n: usize) -> Result<u64> {
    if off.checked_add(n).is_none_or(|e| e > buf.len()) {
        return Err(Error::runlist("run field truncated", off));
    }
    let mut v: u64 = 0;
    for i in 0..n {
        v |= (buf[off + i] as u64) << (i * 8);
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
            return Err(Error::runlist("runlist missing terminator", off));
        }
        let header_pos = off;
        let header = buf[off];
        off += 1;
        if header == 0 {
            break;
        }
        let len_size = (header & 0x0F) as usize;
        let off_size = (header >> 4) as usize;
        if len_size == 0 || len_size > 8 {
            return Err(Error::runlist(
                "run length field size out of 1..=8",
                header_pos,
            ));
        }
        if off_size > 8 {
            return Err(Error::runlist(
                "run offset field size out of 0..=8",
                header_pos,
            ));
        }
        let clusters = read_le(buf, off, len_size)?;
        if clusters == 0 {
            return Err(Error::runlist("zero-length run", header_pos));
        }
        off += len_size;
        let lcn_field = if off_size == 0 {
            None
        } else {
            // Little-endian signed field: sign-extend from the top bit of
            // the field's most significant (last) byte.
            let raw = read_le(buf, off, off_size)? as i128;
            off += off_size;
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
                return Err(Error::runlist("negative absolute LCN", header_pos));
            }
            if lcn > u64::MAX as i128 {
                return Err(Error::runlist("LCN overflow", header_pos));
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
            .ok_or_else(|| Error::runlist("VCN accumulation overflow", header_pos))?;
        runs.push(run);
        if runs.len() > MAX_RUNS {
            return Err(Error::runlist("run count exceeds engine bound", header_pos));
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
    let total = total_clusters(runs)
        .ok_or_else(|| Error::runlist("total clusters overflow", byte_offset as usize))?;
    let mapped_size = total
        .checked_mul(cluster_size)
        .ok_or_else(|| Error::runlist("size overflow", byte_offset as usize))?;
    if byte_offset >= mapped_size {
        return Err(Error::runlist(
            "byte offset beyond runlist mapping",
            byte_offset as usize,
        ));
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
    Err(Error::runlist(
        "VCN not covered by any run",
        byte_offset as usize,
    ))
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
    fn multi_byte_fields_are_little_endian() {
        // Length 0x0100 = 256 clusters (2-byte LE field: 00 01), delta
        // +0x0C80 = 3200 (2-byte LE field: 80 0C — a low byte with its high
        // bit set, exactly the real-volume failure shape: device-e2e phase 1
        // at 9011918 read such fields big-endian, got 0x800C, sign-extended
        // it to a negative LCN, and the whole scan failed on a volume
        // Windows itself had just formatted).
        let runs = decode(&[0x22, 0x00, 0x01, 0x80, 0x0C, 0]).unwrap();
        assert_eq!(
            runs,
            vec![DataRun {
                vcn: 0,
                lcn: Some(3200),
                clusters: 256
            }]
        );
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
    fn multi_byte_negative_delta_sign_extends_from_top_bit() {
        // 2-byte LE offset field F0 FF = 0xFFF0 → sign-extend from bit 15 →
        // -16; LCN 5 - 16 < 0 → rejected. (Header 0x21: len 1 byte, off 2.)
        assert!(decode(&[0x21, 4, 0xF0, 0xFF, 0]).is_err());
        // Same negative delta from a big enough base stays valid: 33 - 16.
        let runs = decode(&[0x11, 4, 33, 0x21, 1, 0xF0, 0xFF, 0]).unwrap();
        assert_eq!(runs[1].lcn, Some(33 - 16));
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

//! NTFS volume validation — the reference's verdict surfaces over a
//! volume (worklog/REF-VOLUME-CHECK.md, Agent D, 2026-12-02; clean-room
//! from understanding, never copied):
//!
//! - `strict_dbr_validate` — RawFixer's strict DBR structural validator
//!   (`FUN_1800637c0` @ RawFixer_decompiled.c :68170-68246): full 8-byte
//!   OEM, 512-multiple bytes-per-sector, reserved zero,
//!   sectors-per-cluster ∈ powers of two {1..0x80}, non-zero total
//!   sectors, the zero-padding fields, and the 0x55AA signature.
//! - `loose_ntfs_recognize` — `CNtfsVolume::IsNtfsPartition` (NTFSLib
//!   L :19182-19192): the loose recognition triple (OEM "NTFS", sector
//!   multiple, MFT-LCN sanity against total sectors — no signature test).
//! - `check_volume` — `CCheckNTFSVolume::CheckVolume`'s 6-step check
//!   (`FUN_1800045a0` @ FileSystemCheck_decompiled.c :2758-3049) with
//!   the reference's error codes (0x1001 size, 0x1008 $MFT record,
//!   0x1009 $MFTMirr, 0x100b $Bitmap). Steps 4 (NTFS version —
//!   `CNTFSLib::GetNTFSVersion`'s extraction is not decoded in the
//!   corpus) and 6 (data-location collection — `FUN_180004d80` not
//!   decoded) are UNRESOLVED and deliberately absent, never invented.
//! - `check_mft_assessment` — RawFixer's `CheckMFT`
//!   (`FUN_180062bd0` @ R :67742-67966): the $MFT LCN and $MFTMirr LCN
//!   re-derived from the records' own $DATA runs (never trusted from the
//!   DBR), the record-size decode, and `IsValidRootDir`
//!   (`FUN_180063480` @ R :68035-68125).
//! - `total_sectors_from_bitmap` — `GetTotalSectors`
//!   (`FUN_180063410` @ R :68011-68030): the volume size re-derived from
//!   $Bitmap's $DATA size × 8 × spc, with the partition size as fallback.
//!
//! The fix ops (`FixFromDBR` / `UpdateDBR` / `Undo` / `FixByScanSector`)
//! are WRITES to the source device and stay out of this read-only module
//! — precise scope in docs/ROADMAP.md.

use crate::error::Result;
use crate::ntfs::attribute::{AttrData, ATTR_BITMAP, ATTR_DATA, ATTR_FILE_NAME};
use crate::ntfs::bitmap::ClusterBitmap;
use crate::ntfs::record;
use crate::ntfs::NtfsVolume;
use crate::ntfs::ROOT_RECORD;

/// Strict-DBR failure classes — one variant per documented field rule
/// (`FUN_1800637c0` returns field-derived patterns; the port keeps the
/// class structure, per the sheet's port note).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrictDbrError {
    /// OEM label at +3 must be the full 8 bytes "NTFS    " (:68182).
    OemLabel,
    /// bytes-per-sector at +0x0B must be a 512 multiple (:68184).
    SectorSizeMultiple,
    /// Reserved u16 at +0x0E must be zero (:68185).
    Reserved,
    /// spc at +0x0D must be a positive power of two in {1..0x80}
    /// (:68186-68190).
    SectorsPerCluster,
    /// Total sectors u64 at +0x28 must be non-zero (:68192).
    TotalSectorsZero,
    /// The zero-padding fields (+0x10..0x14, u16@0x16, u32@0x20) carry
    /// data (:68196-68207).
    Padding,
    /// The 0x55AA signature at +0x1FE/:0x1FF (:68208-68210).
    Signature,
}

impl std::fmt::Display for StrictDbrError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::OemLabel => "OEM label is not 'NTFS    '",
            Self::SectorSizeMultiple => "bytes-per-sector is not a 512 multiple",
            Self::Reserved => "reserved field non-zero",
            Self::SectorsPerCluster => "sectors-per-cluster is not a power of two in 1..=0x80",
            Self::TotalSectorsZero => "total sectors is zero",
            Self::Padding => "boot-sector padding fields carry data",
            Self::Signature => "0x55AA signature missing",
        };
        f.write_str(s)
    }
}

impl std::error::Error for StrictDbrError {}

/// RawFixer's strict DBR validator (`FUN_1800637c0` @ R :68170-68246) —
/// the pre-repair gate, far stricter than the loose recognizer.
pub fn strict_dbr_validate(boot: &[u8]) -> std::result::Result<(), StrictDbrError> {
    if boot.len() < 512 {
        // The caller reads one sector; a short buffer is the read layer's
        // failure, reported as the closest field class.
        return Err(StrictDbrError::SectorSizeMultiple);
    }
    if &boot[3..11] != b"NTFS    " {
        return Err(StrictDbrError::OemLabel);
    }
    let bps = u16::from_le_bytes([boot[0x0B], boot[0x0C]]);
    if bps & 0x1FF != 0 {
        return Err(StrictDbrError::SectorSizeMultiple);
    }
    if u16::from_le_bytes([boot[0x0E], boot[0x0F]]) != 0 {
        return Err(StrictDbrError::Reserved);
    }
    if !matches!(boot[0x0D], 1 | 2 | 4 | 8 | 0x10 | 0x20 | 0x40 | 0x80) {
        return Err(StrictDbrError::SectorsPerCluster);
    }
    if u64::from_le_bytes([
        boot[0x28], boot[0x29], boot[0x2A], boot[0x2B], boot[0x2C], boot[0x2D], boot[0x2E],
        boot[0x2F],
    ]) == 0
    {
        return Err(StrictDbrError::TotalSectorsZero);
    }
    if boot[0x10..0x15].iter().any(|b| *b != 0)
        || u16::from_le_bytes([boot[0x16], boot[0x17]]) != 0
        || u32::from_le_bytes([boot[0x20], boot[0x21], boot[0x22], boot[0x23]]) != 0
    {
        return Err(StrictDbrError::Padding);
    }
    if boot[0x1FE] != 0x55 || boot[0x1FF] != 0xAA {
        return Err(StrictDbrError::Signature);
    }
    Ok(())
}

/// `CNtfsVolume::IsNtfsPartition` (NTFSLib L :19182-19192) — the LOOSE
/// recognizer: OEM "NTFS" (first 4 bytes), 512-multiple bytes-per-sector,
/// and `spc × MFT_LCN < totalSectors` with the UNSIGNED spc byte. No
/// 0x55AA test, no reserved tests.
pub fn loose_ntfs_recognize(boot: &[u8]) -> bool {
    if boot.len() < 0x34 {
        return false;
    }
    let oem = &boot[3..7] == b"NTFS";
    let bps = u16::from_le_bytes([boot[0x0B], boot[0x0C]]);
    let bps_ok = bps & 0x1FF == 0;
    let spc = boot[0x0D] as u64;
    let mft_lcn = u64::from_le_bytes([
        boot[0x30], boot[0x31], boot[0x32], boot[0x33], boot[0x34], boot[0x35], boot[0x36],
        boot[0x37],
    ]);
    let total = u64::from_le_bytes([
        boot[0x28], boot[0x29], boot[0x2A], boot[0x2B], boot[0x2C], boot[0x2D], boot[0x2E],
        boot[0x2F],
    ]);
    oem && bps_ok && spc * mft_lcn < total
}

/// The 6-step check's error codes (the reference's numeric identity, kept
/// for the audit trail; step 4 version and step 6 data-collection are
/// UNRESOLVED in the corpus and not ported).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeCheckCode {
    /// 0x1001 — the partition is smaller than the volume claims
    /// (FUN_1800045a0 :2832-2835).
    SizeMismatch,
    /// 0x1008 — the $MFT record failed (record read/fixup/parse, or the
    /// $FILE_NAME is not exactly "$MFT", :2909-2912).
    MftRecord,
    /// 0x1009 — the record at the $MFTMirr position is not a
    /// "$MFT"-named record (the mirror's first record must be a copy of
    /// record 0, :2921-2979).
    MftMirror,
    /// 0x100b — $Bitmap failed to load (:3006-3009).
    Bitmap,
}

impl VolumeCheckCode {
    pub fn reference_code(self) -> u32 {
        match self {
            Self::SizeMismatch => 0x1001,
            Self::MftRecord => 0x1008,
            Self::MftMirror => 0x1009,
            Self::Bitmap => 0x100B,
        }
    }
}

/// The record's $FILE_NAME must be exactly `"$MFT"` — the reference's
/// byte-level gate: nameLen@0x40 == 4, the u64 at name+0x42 equals
/// 0x540046004d0024 ("$MFT" UTF-16LE), and the u16 at name+0x4a is the
/// terminator (FUN_1800045a0 :2909-2912). Ported through the filename
/// parser (same semantics).
fn file_name_is_mft(buf: &[u8]) -> Result<bool> {
    let hdr = record::parse_header(buf)?;
    let attrs = crate::ntfs::attribute::iterate(
        buf,
        hdr.attributes_offset as usize,
        hdr.used_size as usize,
    )?;
    for a in &attrs {
        if a.attr_type == ATTR_FILE_NAME {
            if let AttrData::Resident(r) = &a.data {
                let end = (r.content_offset + r.content_len as usize).min(buf.len());
                let name = crate::ntfs::filename::parse(&buf[r.content_offset..end])?;
                return Ok(name.name == "$MFT");
            }
            // Non-resident $FILE_NAME also fails the step (:2900-2905).
            return Ok(false);
        }
    }
    Ok(false)
}

/// `IsValidRootDir` (`FUN_180063480` @ R :68035-68125): the record must
/// carry the FILE magic, the directory and in-use flags, and a $FILE_NAME
/// of exactly ".".
pub fn is_valid_root_dir(buf: &[u8]) -> Result<bool> {
    if buf.len() < 0x30 {
        return Ok(false);
    }
    let magic_ok = &buf[0..4] == b"FILE";
    let hdr = record::parse_header(buf)?;
    let flags_ok = hdr.is_directory && hdr.in_use;
    if !magic_ok || !flags_ok {
        return Ok(false);
    }
    let attrs = crate::ntfs::attribute::iterate(
        buf,
        hdr.attributes_offset as usize,
        hdr.used_size as usize,
    )?;
    for a in &attrs {
        if a.attr_type == ATTR_FILE_NAME {
            if let AttrData::Resident(r) = &a.data {
                let end = (r.content_offset + r.content_len as usize).min(buf.len());
                let name = crate::ntfs::filename::parse(&buf[r.content_offset..end])?;
                return Ok(name.name == ".");
            }
            return Ok(false);
        }
    }
    Ok(false)
}

/// The `CheckMFT` assessment (`FUN_180062bd0` @ R :67742-67966): LCNs
/// re-derived from the records' own $DATA runs — the values
/// `UpdateDBR` would install, never the (possibly damaged) DBR's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MftAssessment {
    /// Record 0's $DATA run[0] LCN — the $MFT's actual start
    /// (:67875-67876).
    pub mft_lcn: Option<u64>,
    /// Record 1's $DATA run[0] LCN — $MFTMirr's actual start
    /// (:67912-67913).
    pub mirr_lcn: Option<u64>,
    /// Record 0's $FILE_NAME is exactly "$MFT" (the 0x1008 gate).
    pub mft_record_ok: bool,
    /// Record 5 passed `IsValidRootDir` (:67918-67924).
    pub root_dir_ok: bool,
}

/// Run the CheckMFT assessment over an already-bootstrapped volume (the
/// product's MFT bootstrap has already located and validated record 0's
/// run list; this reads the reference's verdict fields from it).
pub fn check_mft_assessment(volume: &NtfsVolume) -> MftAssessment {
    let mut assessment = MftAssessment {
        mft_lcn: None,
        mirr_lcn: None,
        mft_record_ok: false,
        root_dir_ok: false,
    };
    // Record 0: "$MFT"-named + its own $DATA run[0] LCN.
    let mut buf = Vec::new();
    if volume.read_record(0, &mut buf).is_ok() {
        if let Ok(hdr) = record::parse_header(&buf) {
            if let Ok(attrs) = crate::ntfs::attribute::iterate(
                &buf,
                hdr.attributes_offset as usize,
                hdr.used_size as usize,
            ) {
                for a in &attrs {
                    match a.attr_type {
                        ATTR_FILE_NAME => {
                            if let AttrData::Resident(r) = &a.data {
                                let end =
                                    (r.content_offset + r.content_len as usize).min(buf.len());
                                if let Ok(name) =
                                    crate::ntfs::filename::parse(&buf[r.content_offset..end])
                                {
                                    assessment.mft_record_ok = name.name == "$MFT";
                                }
                            }
                        }
                        ATTR_DATA if a.is_unnamed() => {
                            if let AttrData::NonResident(nr) = &a.data {
                                if let Ok(runs) = crate::ntfs::runlist::decode(
                                    &buf[nr.runlist_offset..nr.runlist_offset + nr.runlist_len],
                                ) {
                                    // run[0].LCN — re-derived (:67875-67876).
                                    assessment.mft_lcn = runs.iter().find_map(|r| r.lcn);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    // Record 1: its $DATA run[0] LCN = $MFTMirr's start (:67912-67913).
    let mut rec1 = Vec::new();
    if volume.read_record(1, &mut rec1).is_ok() {
        if let Ok(hdr) = record::parse_header(&rec1) {
            if let Ok(attrs) = crate::ntfs::attribute::iterate(
                &rec1,
                hdr.attributes_offset as usize,
                hdr.used_size as usize,
            ) {
                for a in &attrs {
                    if a.attr_type == ATTR_DATA && a.is_unnamed() {
                        if let AttrData::NonResident(nr) = &a.data {
                            if let Ok(runs) = crate::ntfs::runlist::decode(
                                &rec1[nr.runlist_offset..nr.runlist_offset + nr.runlist_len],
                            ) {
                                assessment.mirr_lcn = runs.iter().find_map(|r| r.lcn);
                            }
                        }
                    }
                }
            }
        }
    }
    // Record 5: the root-directory verdict.
    let mut rec5 = Vec::new();
    if volume.read_record(ROOT_RECORD, &mut rec5).is_ok() {
        assessment.root_dir_ok = is_valid_root_dir(&rec5).unwrap_or(false);
    }
    assessment
}

/// `GetTotalSectors` (`FUN_180063410` @ R :68011-68030): the volume size
/// re-derived from $Bitmap's $DATA size (resident content length or the
/// non-resident real size — FUN_18005ea10 @ R :65345-65373) as
/// `bitmapBytes × 8 × spc`; zero falls back to the partition's sector
/// count. The reference combines the two via an UNRESOLVED op — the port
/// takes the conservative minimum when both are non-zero (PARITY-DELTAS).
pub fn total_sectors_from_bitmap(volume: &NtfsVolume, partition_sectors: u64) -> u64 {
    let mut bitmap_bytes: Option<u64> = None;
    let mut buf = Vec::new();
    if volume
        .read_record(crate::ntfs::BITMAP_RECORD, &mut buf)
        .is_ok()
    {
        if let Ok(hdr) = record::parse_header(&buf) {
            if let Ok(attrs) = crate::ntfs::attribute::iterate(
                &buf,
                hdr.attributes_offset as usize,
                hdr.used_size as usize,
            ) {
                for a in &attrs {
                    if (a.attr_type == ATTR_BITMAP || a.attr_type == ATTR_DATA)
                        && (a.is_unnamed() || a.attr_type == ATTR_BITMAP)
                    {
                        match &a.data {
                            AttrData::Resident(r) => {
                                bitmap_bytes = Some(r.content_len as u64);
                            }
                            AttrData::NonResident(nr) => {
                                bitmap_bytes = Some(nr.real_size);
                            }
                        }
                    }
                }
            }
        }
    }
    let spc = volume.boot.cluster_size / volume.boot.bytes_per_sector as u64;
    match bitmap_bytes {
        Some(b) if b > 0 => {
            let derived = b * 8 * spc;
            if derived == 0 {
                partition_sectors
            } else {
                derived.min(partition_sectors)
            }
        }
        _ => partition_sectors,
    }
}

/// The 6-step volume check (`FUN_1800045a0` @ F :2758-3049) over an
/// open volume. Steps with corpus-documented field semantics run; steps 4
/// (NTFS version) and 6 (data-location collection) are UNRESOLVED and
/// absent — never invented.
pub fn check_volume(volume: &NtfsVolume, partition_sectors: u64) -> Vec<VolumeCheckCode> {
    let mut codes = Vec::new();
    // Step 1: the volume must fit the partition (0x1001, :2832-2835).
    if partition_sectors < volume.boot.total_sectors {
        codes.push(VolumeCheckCode::SizeMismatch);
    }
    // Step 2: $MFT record 0 is "$MFT"-named (0x1008, :2909-2912).
    let mut rec0 = Vec::new();
    let mft_ok = volume
        .read_record(0, &mut rec0)
        .and_then(|_| file_name_is_mft(&rec0))
        .unwrap_or(false);
    if !mft_ok {
        codes.push(VolumeCheckCode::MftRecord);
    }
    // Step 3: the record AT the $MFTMirr LCN must be a "$MFT"-named
    // record — the mirror's first record is a copy of record 0 (0x1009,
    // :2921-2979). Read at `mirr_lcn × spc`, record-size sectors.
    let cs = volume.boot.cluster_size;
    let bps = volume.boot.bytes_per_sector as u64;
    let rec_sectors = volume.boot.record_size / bps;
    let mut mirror = vec![0u8; (rec_sectors * bps) as usize];
    let mirror_pos = volume.boot.mftmirr_lcn * cs;
    let mirror_ok = volume
        .device
        .read_at(mirror_pos, &mut mirror)
        .ok()
        .and_then(|_| record::validate_and_fixup(&mut mirror, volume.boot.bytes_per_sector).ok())
        .and_then(|_| file_name_is_mft(&mirror).ok())
        .unwrap_or(false);
    if !mirror_ok {
        codes.push(VolumeCheckCode::MftMirror);
    }
    // Step 5: $Bitmap loads (0x100b, :3006-3009) — the product's bitmap
    // loader is the equivalent surface.
    if ClusterBitmap::load(volume).is_err() {
        codes.push(VolumeCheckCode::Bitmap);
    }
    codes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::ImageDevice;
    use diskwizard_testkit::{build, SeedFile};
    use std::sync::Arc;

    fn valid_boot() -> Vec<u8> {
        let mut b = vec![0u8; 512];
        b[0..3].copy_from_slice(&[0xEB, 0x52, 0x90]);
        b[3..11].copy_from_slice(b"NTFS    ");
        b[0x0B..0x0D].copy_from_slice(&512u16.to_le_bytes());
        b[0x0D] = 1;
        b[0x28..0x30].copy_from_slice(&100u64.to_le_bytes());
        b[0x30..0x38].copy_from_slice(&4u64.to_le_bytes());
        b[0x40] = 0xF6;
        b[0x44] = 0x01;
        b[510] = 0x55;
        b[511] = 0xAA;
        b
    }

    fn volume_on(image: Vec<u8>) -> (std::path::PathBuf, NtfsVolume) {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "dw-vc-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("image.raw");
        std::fs::write(&p, &image).unwrap();
        let dev: Arc<dyn crate::device::Device> = Arc::new(ImageDevice::open(&p).unwrap());
        (dir, NtfsVolume::open(dev).unwrap())
    }

    #[test]
    fn strict_validator_accepts_a_spec_valid_boot() {
        assert_eq!(strict_dbr_validate(&valid_boot()), Ok(()));
    }

    #[test]
    fn strict_validator_rejects_each_field_class() {
        // OEM (:68182)
        let mut b = valid_boot();
        b[3] = b'X';
        assert_eq!(strict_dbr_validate(&b), Err(StrictDbrError::OemLabel));
        // bytes-per-sector multiple (:68184)
        let mut b = valid_boot();
        b[0x0B..0x0D].copy_from_slice(&513u16.to_le_bytes());
        assert_eq!(
            strict_dbr_validate(&b),
            Err(StrictDbrError::SectorSizeMultiple)
        );
        // Reserved (:68185)
        let mut b = valid_boot();
        b[0x0E] = 1;
        assert_eq!(strict_dbr_validate(&b), Err(StrictDbrError::Reserved));
        // spc power-of-two set (:68186-68190)
        let mut b = valid_boot();
        b[0x0D] = 3;
        assert_eq!(
            strict_dbr_validate(&b),
            Err(StrictDbrError::SectorsPerCluster)
        );
        // Total sectors zero (:68192)
        let mut b = valid_boot();
        b[0x28..0x30].copy_from_slice(&0u64.to_le_bytes());
        assert_eq!(
            strict_dbr_validate(&b),
            Err(StrictDbrError::TotalSectorsZero)
        );
        // Padding (:68196-68207)
        let mut b = valid_boot();
        b[0x10] = 1;
        assert_eq!(strict_dbr_validate(&b), Err(StrictDbrError::Padding));
        let mut b = valid_boot();
        b[0x16] = 1;
        assert_eq!(strict_dbr_validate(&b), Err(StrictDbrError::Padding));
        let mut b = valid_boot();
        b[0x20] = 1;
        assert_eq!(strict_dbr_validate(&b), Err(StrictDbrError::Padding));
        // Signature (:68208-68210)
        let mut b = valid_boot();
        b[511] = 0x00;
        assert_eq!(strict_dbr_validate(&b), Err(StrictDbrError::Signature));
    }

    #[test]
    fn loose_recognizer_tests_the_triple() {
        assert!(loose_ntfs_recognize(&valid_boot()));
        // OEM leg.
        let mut b = valid_boot();
        b[3] = b'F';
        assert!(!loose_ntfs_recognize(&b));
        // spc × MFT_LCN < totalSectors leg (spc unsigned byte — L :19182-19192).
        let mut b = valid_boot();
        b[0x28..0x30].copy_from_slice(&4u64.to_le_bytes()); // total 4
        b[0x30..0x38].copy_from_slice(&8u64.to_le_bytes()); // MFT LCN 8
        assert!(!loose_ntfs_recognize(&b));
        // bps multiple leg.
        let mut b = valid_boot();
        b[0x0B..0x0D].copy_from_slice(&513u16.to_le_bytes());
        assert!(!loose_ntfs_recognize(&b));
    }

    #[test]
    fn six_step_check_passes_on_a_healthy_volume() {
        let seeded = build(&[SeedFile::new("note.txt", 60, true)]);
        let (_dir, volume) = volume_on(seeded.image);
        let partition_sectors = volume.boot.total_sectors;
        assert!(check_volume(&volume, partition_sectors).is_empty());
    }

    #[test]
    fn six_step_reports_the_size_mismatch_code() {
        let seeded = build(&[SeedFile::new("note.txt", 60, true)]);
        let (_dir, volume) = volume_on(seeded.image);
        // 0x1001: the partition smaller than the volume claims (:2832-2835).
        let codes = check_volume(&volume, volume.boot.total_sectors - 1);
        assert!(codes.contains(&VolumeCheckCode::SizeMismatch));
        assert_eq!(codes[0].reference_code(), 0x1001);
    }

    #[test]
    fn six_step_reports_a_broken_mirror_position() {
        let mut seeded = build(&[SeedFile::new("note.txt", 60, true)]);
        // Point $MFTMirr's LCN at an unwritten area beyond the image end —
        // the record at the mirror position is no longer a "$MFT"-named
        // copy (0x1009, :2921-2979).
        let bogus = seeded.total_clusters + 64;
        seeded.image[0x38..0x40].copy_from_slice(&bogus.to_le_bytes());
        let (_dir, volume) = volume_on(seeded.image);
        let codes = check_volume(&volume, volume.boot.total_sectors);
        assert!(codes.contains(&VolumeCheckCode::MftMirror));
        assert_eq!(
            codes
                .iter()
                .find(|c| **c == VolumeCheckCode::MftMirror)
                .unwrap()
                .reference_code(),
            0x1009
        );
    }

    #[test]
    fn check_mft_assessment_rederives_the_lcn_pair() {
        let seeded = build(&[SeedFile::new("note.txt", 60, true)]);
        let (_dir, volume) = volume_on(seeded.image);
        let a = check_mft_assessment(&volume);
        // Record 0's own $DATA run[0] LCN — the $MFT's actual start
        // (:67875-67876), which on the seeded image IS the DBR's value.
        assert_eq!(a.mft_lcn, Some(seeded.mft_lcn));
        // Record 1's $DATA run[0] LCN — $MFTMirr's actual start (:67912-67913).
        assert_eq!(a.mirr_lcn, Some(seeded.mirr_lcn));
        assert!(a.mft_record_ok, "record 0 is $MFT-named");
        assert!(a.root_dir_ok, "record 5 passes IsValidRootDir");
    }

    #[test]
    fn is_valid_root_dir_tests_the_documented_gates() {
        let seeded = build(&[SeedFile::new("note.txt", 60, true)]);
        let (_dir, volume) = volume_on(seeded.image);
        let mut root = Vec::new();
        volume.read_record(ROOT_RECORD, &mut root).unwrap();
        assert!(is_valid_root_dir(&root).unwrap());
        // Clear the directory flag → the flags&2 gate fails
        // (FUN_180063480 @ R :68035-68125).
        let mut broken = root.clone();
        let flags = u16::from_le_bytes([broken[0x16], broken[0x17]]);
        let cleared = flags & !0x0002;
        broken[0x16..0x18].copy_from_slice(&cleared.to_le_bytes());
        assert!(!is_valid_root_dir(&broken).unwrap());
    }

    #[test]
    fn total_sectors_rederives_from_the_bitmap() {
        // FUN_180063410 @ R :68011-68030: $Bitmap's $DATA size × 8 × spc.
        let seeded = build(&[SeedFile::new("note.txt", 60, true)]);
        let partition = seeded.image.len() as u64 / 512;
        let (_dir, volume) = volume_on(seeded.image);
        let derived = total_sectors_from_bitmap(&volume, partition);
        // The bitmap rounds the cluster count up to 8 bits; the conservative
        // minimum rides on the partition size.
        let bitmap_bytes = (seeded.total_clusters as usize).div_ceil(8) as u64;
        let expected = (bitmap_bytes * 8).min(partition);
        assert_eq!(derived, expected);
    }
}

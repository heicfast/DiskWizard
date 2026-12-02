//! Seeded NTFS images: deterministic on-disk structures written per the
//! documented layouts (worklog/PLATFORM-DOCS.md), with a ground-truth
//! manifest (name, size, SHA-256, deleted). This builder writes REAL NTFS
//! structures (valid boot sector, USA fixups, runlists, $Bitmap) that the
//! engine parses back — it is the Linux test vehicle; the Windows runner
//! additionally exercises real mkfs/deletions through the filesystem.
//!
//! Deletion here is on-disk-state surgery: in-use bit cleared and the file's
//! clusters freed in $Bitmap — byte-identical to the state a real deletion
//! leaves behind (documented limitation: the filesystem's own bookkeeping
//! like $LogFile entries is not replayed; Windows CI covers the full path).

use sha2::{Digest, Sha256};

pub mod seed;

/// $Bitmap state of a deleted seed's clusters: the on-disk state a real
/// deletion leaves (freed), or a reallocated file (all clusters back in
/// use — the reference viability model destroys the record), or partial
/// reallocation (only the first run claimed — partially overwritten).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reclaim {
    #[default]
    Freed,
    All,
    FirstRunOnly,
}

pub struct SeedFile {
    pub name: String,
    pub size: u64,
    pub resident: bool,
    pub deleted: bool,
    pub fragments: u32,
    pub reclaim: Reclaim,
    /// Compressed $DATA: the on-disk runs hold an LZNT1 stream (the
    /// fixture encoder: diskwizard-core ntfs::lznt1); the recovery
    /// read-through must decode it back to the logical content.
    pub compressed: bool,
}

impl SeedFile {
    pub fn new(name: &str, size: u64, resident: bool) -> Self {
        Self {
            name: name.to_string(),
            size,
            resident,
            deleted: false,
            fragments: 1,
            reclaim: Reclaim::Freed,
            compressed: false,
        }
    }
    pub fn deleted(mut self) -> Self {
        self.deleted = true;
        self
    }
    pub fn fragmented(mut self) -> Self {
        self.fragments = 2;
        self
    }
    /// Every cluster reallocated: the deleted record is destroyed by the
    /// reference viability model (FUN_18001acc0 @ :21190-21263).
    pub fn reclaimed(mut self) -> Self {
        self.reclaim = Reclaim::All;
        self
    }
    /// Only the first run's clusters reallocated: partially overwritten —
    /// the record stays listed.
    pub fn reclaimed_first_run(mut self) -> Self {
        self.reclaim = Reclaim::FirstRunOnly;
        self
    }
    /// Compressed $DATA: the runs carry an LZNT1 stream built by the
    /// fixture encoder; `size` stays the LOGICAL size (what recovery must
    /// produce). The on-disk content is a repeating pattern so the stream
    /// carries real copy tokens.
    pub fn compressed(mut self) -> Self {
        self.compressed = true;
        self
    }
}

/// Deterministic, compressible content for the compressed-$DATA fixtures:
/// a repeating 64-byte cycle (real copy tokens in the LZNT1 stream, unlike
/// the incompressible xorshift bytes).
fn content_bytes_compressible(seed: u64, len: usize) -> Vec<u8> {
    let cycle: Vec<u8> = (0..64u8)
        .map(|i| i.wrapping_add(seed as u8) ^ 0xA5)
        .collect();
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let take = (len - out.len()).min(cycle.len());
        out.extend_from_slice(&cycle[..take]);
    }
    out
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ManifestEntry {
    pub name: String,
    pub size: u64,
    pub sha256: String,
    pub deleted: bool,
    pub resident: bool,
}

#[derive(Debug, Clone)]
pub struct SeededImage {
    pub image: Vec<u8>,
    pub manifest: Vec<ManifestEntry>,
    pub total_clusters: u64,
    pub record_size: u64,
    pub mft_lcn: u64,
    pub mirr_lcn: u64,
}

/// Deterministic content (xorshift64*) so image, manifest, and recovery
/// verification all derive from the same seed.
pub fn content_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut state = if seed == 0 { 0x9E3779B97F4A7C15 } else { seed };
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let bytes = state.to_le_bytes();
        for b in bytes {
            if out.len() == len {
                break;
            }
            out.push(b);
        }
    }
    out
}

fn le_minimal(v: u64) -> Vec<u8> {
    // Little-endian minimal byte encoding without trailing zero bytes (the
    // runlist fields are little-endian on real NTFS volumes — see
    // diskwizard-core runlist.rs module docs; the seeded images must encode
    // exactly what Windows would, so they can never again diverge from the
    // real format the way the original big-endian encoder did).
    let b = v.to_le_bytes();
    let significant = b.iter().rposition(|x| *x != 0).map(|i| i + 1).unwrap_or(1);
    b[..significant.max(1)].to_vec()
}

fn encode_runs(runs: &[(u64, u64)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut prev_lcn: u64 = 0;
    for (lcn, clusters) in runs {
        let delta = if prev_lcn > 0 {
            lcn.wrapping_sub(prev_lcn)
        } else {
            *lcn
        };
        let mut delta_bytes = le_minimal(delta);
        // Reserve the sign bit: if the most significant byte (the LAST byte
        // in little-endian) has its high bit set, append a zero byte so the
        // decoder's sign extension stays positive.
        if *delta_bytes.last().unwrap() & 0x80 != 0 {
            delta_bytes.push(0);
        }
        let len_bytes = le_minimal(*clusters);
        out.push(((delta_bytes.len() as u8) << 4) | len_bytes.len() as u8);
        out.extend_from_slice(&len_bytes);
        out.extend_from_slice(&delta_bytes);
        prev_lcn = *lcn;
    }
    out.push(0); // terminator
    out
}

fn attr_header_common(
    out: &mut Vec<u8>,
    attr_type: u32,
    len: u32,
    non_resident: bool,
    flags: u16,
    id: u16,
) {
    out.extend_from_slice(&attr_type.to_le_bytes());
    out.extend_from_slice(&len.to_le_bytes());
    out.push(if non_resident { 1 } else { 0 });
    out.push(0); // name length
    out.extend_from_slice(&0x18u16.to_le_bytes()); // name offset
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
}

fn attr_file_name(name: &str, parent: u64, id: u16) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut content = Vec::new();
    content.extend_from_slice(&parent.to_le_bytes());
    for t in [1164447360000000u64; 4] {
        content.extend_from_slice(&t.to_le_bytes());
    }
    content.extend_from_slice(&0u64.to_le_bytes()); // allocated
    content.extend_from_slice(&0u64.to_le_bytes()); // real
    content.extend_from_slice(&0u32.to_le_bytes()); // flags
    content.extend_from_slice(&0u32.to_le_bytes()); // reparse/reserved
    content.push(units.len() as u8);
    content.push(1); // namespace WIN32
    for u in units {
        content.extend_from_slice(&u.to_le_bytes());
    }
    let mut out = Vec::new();
    let len = 0x18 + content.len();
    attr_header_common(&mut out, 0x30, len as u32, false, 0, id);
    out.extend_from_slice(&(content.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x18u16.to_le_bytes()); // content offset
    out.extend_from_slice(&[0u8; 2]); // pad: resident content begins at 0x18 (24-byte header)
    out.extend_from_slice(&content);
    out
}

fn attr_resident_data(content: &[u8], id: u16) -> Vec<u8> {
    attr_resident_typed(0x80, content, id)
}

/// The volume label every seeded image carries in record 3's $VOLUME_NAME
/// (read back by `NtfsVolume::volume_label`; asserted by the engine and
/// bridge suites).
pub const VOLUME_LABEL: &str = "Seeded NTFS";

/// Resident `$VOLUME_NAME` (0x70): the volume label as UTF-16LE — the
/// real on-disk form Windows writes (read by `NtfsVolume::volume_label`).
fn attr_volume_name(name: &str) -> Vec<u8> {
    let mut content = Vec::new();
    for u in name.encode_utf16() {
        content.extend_from_slice(&u.to_le_bytes());
    }
    attr_resident_typed(0x70, &content, 5)
}

/// Resident attribute of any type ($STANDARD_INFORMATION 0x10,
/// $ATTRIBUTE_LIST 0x20, $DATA 0x80, ...).
fn attr_resident_typed(attr_type: u32, content: &[u8], id: u16) -> Vec<u8> {
    let mut out = Vec::new();
    let len = 0x18 + content.len();
    attr_header_common(&mut out, attr_type, len as u32, false, 0, id);
    out.extend_from_slice(&(content.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x18u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 2]); // pad: resident content begins at 0x18
    out.extend_from_slice(content);
    out
}

/// $STANDARD_INFORMATION (0x10): four timestamps, DOS flags at +0x20, total
/// 0x48 bytes of resident content. Metafiles carry hidden|system (0x06),
/// regular files archive (0x20) — the flags the engine's metafile tests read.
fn attr_standard_information(flags: u32, id: u16) -> Vec<u8> {
    let mut c = vec![0u8; 0x48];
    for i in 0..4 {
        c[i * 8..i * 8 + 8].copy_from_slice(&1164447360000000u64.to_le_bytes());
    }
    c[0x20..0x24].copy_from_slice(&flags.to_le_bytes());
    attr_resident_typed(0x10, &c, id)
}

/// $ATTRIBUTE_LIST (0x20) with resident entries — the fragmented-$MFT signal
/// (engine port: NTFSSearchDLL FUN_18001a540 @ :20769).
fn attr_attribute_list(entries: &[(u32, u64, u64, u16)], id: u16) -> Vec<u8> {
    let mut c = Vec::new();
    for (attr_type, vcn, base_reference, attr_id) in entries {
        c.extend_from_slice(&attr_type.to_le_bytes());
        c.extend_from_slice(&0x1Au16.to_le_bytes()); // entry length
        c.push(0); // name length
        c.push(0); // name offset
        c.extend_from_slice(&vcn.to_le_bytes());
        c.extend_from_slice(&base_reference.to_le_bytes());
        c.extend_from_slice(&attr_id.to_le_bytes());
        // Unnamed entries are exactly 0x1A bytes — no tail padding.
    }
    attr_resident_typed(0x20, &c, id)
}

fn attr_nonres_data(runs: &[(u64, u64)], allocated: u64, real: u64, init: u64, id: u16) -> Vec<u8> {
    attr_nonres_data_at(0, runs, allocated, real, init, id)
}

/// Non-resident $DATA continuing at `start_vcn` (an MFT extension record's
/// segment carries the VCN it continues from — absolute VCN).
#[allow(clippy::too_many_arguments)]
fn attr_nonres_data_at(
    start_vcn: u64,
    runs: &[(u64, u64)],
    allocated: u64,
    real: u64,
    init: u64,
    id: u16,
) -> Vec<u8> {
    let runlist = encode_runs(runs);
    let total_clusters: u64 = runs.iter().map(|r| r.1).sum();
    let last_vcn = if total_clusters > 0 {
        start_vcn + total_clusters - 1
    } else {
        start_vcn
    };
    let mut out = Vec::new();
    let len = 0x40 + runlist.len();
    attr_header_common(&mut out, 0x80, len as u32, true, 0, id);
    out.extend_from_slice(&start_vcn.to_le_bytes()); // start VCN
    out.extend_from_slice(&last_vcn.to_le_bytes()); // last VCN
    out.extend_from_slice(&0x40u16.to_le_bytes()); // runlist offset
    out.extend_from_slice(&0u16.to_le_bytes()); // compression unit
    out.extend_from_slice(&0u32.to_le_bytes()); // padding
    out.extend_from_slice(&allocated.to_le_bytes());
    out.extend_from_slice(&real.to_le_bytes());
    out.extend_from_slice(&init.to_le_bytes());
    out.extend_from_slice(&runlist);
    out
}

/// Compressed non-resident $DATA: flags 0x0001 (ATTR_FLAG_COMPRESSED),
/// the compression-unit field at +0x22 set to `compression_unit` (the
/// default real-volume value is 4 = 16 clusters — REF-NTFSLIB §3.1;
/// the recover read-through derives the unit as 2^field × cluster size).
#[allow(clippy::too_many_arguments)]
fn attr_nonres_data_compressed(
    runs: &[(u64, u64)],
    allocated: u64,
    real: u64,
    init: u64,
    compression_unit: u16,
    id: u16,
) -> Vec<u8> {
    let runlist = encode_runs(runs);
    let total_clusters: u64 = runs.iter().map(|r| r.1).sum();
    let last_vcn = if total_clusters > 0 {
        total_clusters - 1
    } else {
        0
    };
    let mut out = Vec::new();
    let len = 0x40 + runlist.len();
    attr_header_common(&mut out, 0x80, len as u32, true, 0x0001, id);
    out.extend_from_slice(&0u64.to_le_bytes()); // start VCN
    out.extend_from_slice(&last_vcn.to_le_bytes()); // last VCN
    out.extend_from_slice(&0x40u16.to_le_bytes()); // runlist offset
    out.extend_from_slice(&compression_unit.to_le_bytes()); // compression unit
    out.extend_from_slice(&0u32.to_le_bytes()); // padding
    out.extend_from_slice(&allocated.to_le_bytes());
    out.extend_from_slice(&real.to_le_bytes());
    out.extend_from_slice(&init.to_le_bytes());
    out.extend_from_slice(&runlist);
    out
}

/// Assemble one MFT record with the given attributes, then apply the USA
/// fixup (USN at the tail of each 512-byte sector, originals in the USA).
/// The base-record reference defaults to 0 (a base record).
fn build_record(sequence: u16, flags: u16, attrs: &[Vec<u8>]) -> Vec<u8> {
    build_record_with_base(sequence, flags, 0, attrs)
}

fn build_record_with_base(
    sequence: u16,
    flags: u16,
    base_record: u64,
    attrs: &[Vec<u8>],
) -> Vec<u8> {
    let mut b = vec![0u8; 1024];
    b[0..4].copy_from_slice(b"FILE");
    b[4..6].copy_from_slice(&48u16.to_le_bytes());
    b[6..8].copy_from_slice(&3u16.to_le_bytes());
    b[16..18].copy_from_slice(&sequence.to_le_bytes());
    let mut off = 56usize;
    b[20..22].copy_from_slice(&(off as u16).to_le_bytes());
    b[22..24].copy_from_slice(&flags.to_le_bytes());
    b[32..40].copy_from_slice(&base_record.to_le_bytes());
    for a in attrs {
        b[off..off + a.len()].copy_from_slice(a);
        off += a.len();
    }
    b[off..off + 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    off += 4;
    b[24..28].copy_from_slice(&(off as u32).to_le_bytes());
    b[28..32].copy_from_slice(&1024u32.to_le_bytes());
    // USA fixup: usn = 3, originals captured from sector tails
    let usn: u16 = 3;
    b[48..50].copy_from_slice(&usn.to_le_bytes());
    let t0 = u16::from_le_bytes([b[510], b[511]]);
    let t1 = u16::from_le_bytes([b[1022], b[1023]]);
    b[50..52].copy_from_slice(&t0.to_le_bytes());
    b[52..54].copy_from_slice(&t1.to_le_bytes());
    b[510..512].copy_from_slice(&usn.to_le_bytes());
    b[1022..1024].copy_from_slice(&usn.to_le_bytes());
    b
}

fn boot_sector(total_sectors: u64, mft_lcn: u64, mirr_lcn: u64) -> Vec<u8> {
    let mut b = vec![0u8; 512];
    b[0..3].copy_from_slice(&[0xEB, 0x52, 0x90]);
    b[3..11].copy_from_slice(b"NTFS    ");
    b[0x0B..0x0D].copy_from_slice(&512u16.to_le_bytes());
    b[0x0D] = 1; // sectors per cluster
    b[0x28..0x30].copy_from_slice(&total_sectors.to_le_bytes());
    b[0x30..0x38].copy_from_slice(&mft_lcn.to_le_bytes());
    b[0x38..0x40].copy_from_slice(&mirr_lcn.to_le_bytes());
    b[0x40] = 0xF6; // 2^10 = 1024-byte records
    b[0x44] = 0x01; // 1 cluster index blocks (512)
    b[0x48..0x50].copy_from_slice(&0x1234_5678_9ABC_DEF0u64.to_le_bytes());
    b[510] = 0x55;
    b[511] = 0xAA;
    b
}

pub fn build(files: &[SeedFile]) -> SeededImage {
    build_impl(files, None, false)
}

/// Seeded image that also models the post-recycle state of a real Windows
/// volume: a hidden+system "$RECYCLE.BIN" directory (the reference's
/// recycle-folder recognition, NTFSSearchDLL FUN_18002e5b0 @ decompile
/// :37388-37403) holding an "S-1-5-…" SID subfolder with the "$R…"/"$I…"
/// restore pair and a desktop.ini — the "$R…" twin carries real, recoverable
/// content — plus a hidden+system "System Volume Information" directory as
/// the filter's non-recycle control group (it must stay out of results).
pub fn build_with_recycle_bin(files: &[SeedFile]) -> SeededImage {
    build_impl(files, None, true)
}

/// Seeded image with a FRAGMENTED $MFT: records `0..fragment1_records` live
/// in fragment 1 (the only run record 0's own $DATA describes), the rest in
/// fragment 2 — reachable only through record 0's $ATTRIBUTE_LIST pointing
/// at an extension record inside fragment 1. This is the fragmented-$MFT
/// bootstrap shape the engine follows (reference NTFSSearchDLL
/// FUN_18001a540 @ decompile :20769).
///
/// `fragment1_records` must be at least 8 (the seven metadata records plus
/// the extension record must be reachable in fragment 1) and leave at least
/// one file record in fragment 2.
pub fn build_fragmented_mft(files: &[SeedFile], fragment1_records: u64) -> SeededImage {
    build_impl(files, Some(fragment1_records), false)
}

fn build_impl(files: &[SeedFile], fragment1_records: Option<u64>, recycle: bool) -> SeededImage {
    const CS: u64 = 512;
    const RS: u64 = 1024;
    const SI_META: u32 = 0x06; // hidden|system — the metafile flag pair
    const SI_FILE: u32 = 0x20; // archive — regular files
    const RECYCLE_RECORDS: u64 = 6; // $RECYCLE.BIN, SID, $R twin, $I twin, desktop.ini, SVI
    let extension_record: u64 = 7;
    let fragmented = fragment1_records.is_some();
    assert!(
        !recycle || !fragmented,
        "the recycle-bin fixture is only built on the unfragmented form"
    );
    let first_file_record = if fragmented { 8 } else { 7 };
    let n_records = (first_file_record + files.len()) as u64 + RECYCLE_RECORDS * recycle as u64;
    let frag1_records = fragment1_records.unwrap_or(n_records);
    assert!(
        frag1_records > extension_record,
        "fragment 1 must hold the metadata records and the extension record"
    );
    if fragmented {
        assert!(
            frag1_records < n_records,
            "fragment 2 must hold at least one record"
        );
    }
    let mft_lcn = 4u64;
    let frag1_clusters = frag1_records * (RS / CS);
    let frag2_clusters = (n_records - frag1_records) * (RS / CS);
    let mirr_lcn = mft_lcn + frag1_clusters + 1;
    let mirr_clusters = 4 * (RS / CS); // first four records
    let bitmap_lcn = mirr_lcn + mirr_clusters + 1;
    // 8 clusters = 4096 bytes of bitmap covers volumes up to 32768 clusters
    // (16 MiB at 512 B/cluster) — real volumes have multi-cluster bitmaps.
    let bitmap_clusters = 8u64;
    let data_lcn = bitmap_lcn + bitmap_clusters;

    // Data allocation. Fragmented files split into two runs; second fragments
    // are placed after all first fragments (true fragmentation).
    // Compressed files allocate for their LZNT1 streams (typically smaller
    // than the logical size); the unit is 16 clusters × cluster size (the
    // default real-volume form, REF-NTFSLIB §1.4/§7).
    let unit = (16 * CS) as usize;
    let mut compressed_streams: Vec<Option<Vec<u8>>> = Vec::with_capacity(files.len());
    for (idx, f) in files.iter().enumerate() {
        if f.compressed && !f.resident && f.size > 0 {
            let content = content_bytes_compressible(idx as u64 + 1, f.size as usize);
            let stream = diskwizard_core::ntfs::lznt1::encode_stream_for_fixtures(&content, unit);
            compressed_streams.push(Some(stream));
        } else {
            compressed_streams.push(None);
        }
    }
    let mut runs_per_file: Vec<Option<Vec<(u64, u64)>>> = Vec::new();
    let mut next1 = data_lcn;
    let mut next2;
    for (idx, f) in files.iter().enumerate() {
        if f.resident || f.size == 0 {
            runs_per_file.push(None);
            continue;
        }
        let on_disk_len: u64 = if let Some(s) = &compressed_streams[idx] {
            s.len() as u64
        } else {
            f.size
        };
        let clusters = on_disk_len.div_ceil(CS);
        if f.fragments >= 2 && clusters >= 2 {
            let first = clusters.div_ceil(2);
            let second = clusters - first;
            runs_per_file.push(Some(vec![(next1, first), (0, second)])); // second lcn patched below
            next1 += first;
        } else {
            runs_per_file.push(Some(vec![(next1, clusters)]));
            next1 += clusters;
        }
    }
    next2 = next1;
    for r in runs_per_file.iter_mut().flatten() {
        if r.len() == 2 {
            let second = r[1].1;
            r[1].0 = next2;
            next2 += second;
        }
    }
    // The recycle fixture's $R restore twin: two clusters of real content,
    // allocated after the seed data (recoverable like any live file).
    let recycle_twin_runs: Option<Vec<(u64, u64)>> = recycle.then(|| {
        let runs = vec![(next2, 2u64)];
        next2 += 2;
        runs
    });
    let mft2_lcn = next2 + 4; // fragment 2 of the MFT, after the data area
    let total_clusters = mft2_lcn + frag2_clusters + 4; // slack
    assert!(
        total_clusters <= bitmap_clusters * CS * 8,
        "image exceeds 1-cluster bitmap"
    );

    let mut image = vec![0u8; (total_clusters * CS) as usize];
    let boot = boot_sector(total_clusters, mft_lcn, mirr_lcn);
    image[0..512].copy_from_slice(&boot);
    // The NTFS backup boot sector at the volume's LAST sector — the
    // real-volume shape the reference's dual DBR probe checks
    // (FixFromDBR's backup source at GetTotalSectors()−1,
    // worklog/REF-VOLUME-CHECK.md §4.2).
    let last = image.len() - 512;
    image[last..last + 512].copy_from_slice(&boot);

    // Metadata records
    let in_use_dir = 0x0001 | 0x0002;
    let in_use = 0x0001u16;
    let full_mft_bytes = n_records * RS;
    let mft_runs: Vec<(u64, u64)> = if fragmented {
        vec![(mft_lcn, frag1_clusters)] // fragment 2 lives behind the attr-list chain
    } else {
        vec![(mft_lcn, n_records * (RS / CS))]
    };
    let mut rec0_attrs = vec![
        attr_standard_information(SI_META, 3),
        attr_file_name("$MFT", 5, 1),
    ];
    if fragmented {
        let frag2_start_vcn = frag1_records * (RS / CS);
        rec0_attrs.push(attr_attribute_list(
            &[
                // the base $DATA segment (record 0's own)
                (0x80, 0, 1u64 << 48, 2),
                // the extension segment: record `extension_record`, seq 1
                (0x80, frag2_start_vcn, extension_record | (1u64 << 48), 2),
            ],
            4,
        ));
    }
    rec0_attrs.push(attr_nonres_data(
        &mft_runs,
        full_mft_bytes,
        full_mft_bytes,
        full_mft_bytes,
        2,
    ));
    let mut records: Vec<Vec<u8>> = Vec::with_capacity(first_file_record + files.len());
    records.push(build_record(1, in_use, &rec0_attrs));
    records.push(build_record(
        1,
        in_use,
        &[
            attr_standard_information(SI_META, 3),
            attr_file_name("$MFTMirr", 5, 1),
            attr_nonres_data(
                &[(mirr_lcn, mirr_clusters)],
                mirr_clusters * CS,
                4 * RS,
                4 * RS,
                2,
            ),
        ],
    ));
    records.push(build_record(
        1,
        in_use,
        &[
            attr_standard_information(SI_META, 3),
            attr_file_name("$LogFile", 5, 1),
            attr_resident_data(&[0u8; 16], 2),
        ],
    ));
    records.push(build_record(
        1,
        in_use,
        &[
            attr_standard_information(SI_META, 3),
            attr_file_name("$Volume", 5, 1),
            // The real form: a resident $VOLUME_NAME (0x70) carrying the
            // label as UTF-16LE (read by NtfsVolume::volume_label — the
            // .rsf auto-save naming source).
            attr_volume_name(VOLUME_LABEL),
            attr_resident_data(&[0u8; 8], 2),
        ],
    ));
    records.push(build_record(
        1,
        in_use,
        &[
            attr_standard_information(SI_META, 3),
            attr_file_name("$AttrDef", 5, 1),
            attr_resident_data(&[0u8; 8], 2),
        ],
    ));
    records.push(build_record(
        1,
        in_use_dir,
        &[
            attr_standard_information(SI_META, 3),
            attr_file_name(".", 5, 1),
        ],
    ));
    let bitmap_len = (total_clusters as usize).div_ceil(8);
    records.push(build_record(
        1,
        in_use,
        &[
            attr_standard_information(SI_META, 3),
            attr_file_name("$Bitmap", 5, 1),
            // The real-Windows form: $Bitmap's cluster data is the record's
            // unnamed non-resident $DATA (0x80) attribute — Windows, mkntfs
            // (insert_non_resident_attr_in_mft_record(…, AT_DATA, …)) and the
            // kernel ntfs3 reader (the $Bitmap inode's unnamed $DATA stream)
            // all write/read this form. The typed 0xB0 encoding is a legacy
            // alternate the loader still accepts (tested by byte-patching
            // record 6's attribute type).
            attr_nonres_data(
                &[(bitmap_lcn, bitmap_clusters)],
                bitmap_clusters * CS,
                bitmap_len as u64,
                bitmap_len as u64,
                2,
            ),
        ],
    ));
    // The $MFT extension record (fragmented images only): nameless, base
    // record 0, carrying fragment 2's $DATA segment continuing at the
    // fragment-2 start VCN.
    if fragmented {
        let frag2_start_vcn = frag1_records * (RS / CS);
        records.push(build_record_with_base(
            1,
            in_use,
            1u64 << 48, // base = record 0, sequence 1
            &[
                attr_standard_information(SI_META, 3),
                attr_nonres_data_at(
                    frag2_start_vcn,
                    &[(mft2_lcn, frag2_clusters)],
                    frag2_clusters * CS,
                    frag2_clusters * CS,
                    frag2_clusters * CS,
                    2,
                ),
            ],
        ));
    }

    // File records + data + manifest
    let mut manifest = Vec::new();
    for (i, f) in files.iter().enumerate() {
        let record_no = (first_file_record + i) as u64;
        let content: Vec<u8> = if f.compressed {
            content_bytes_compressible(i as u64 + 1, f.size as usize)
        } else {
            content_bytes(record_no, f.size as usize)
        };
        let mut attrs = vec![
            attr_standard_information(SI_FILE, 3),
            attr_file_name(&f.name, 5, 1),
        ];
        if f.resident {
            assert!(f.size as usize <= 400, "resident seed too large");
            attrs.push(attr_resident_data(&content, 2));
        } else if f.compressed {
            let runs = runs_per_file[i].clone().unwrap_or_default();
            let total: u64 = runs.iter().map(|r| r.1).sum();
            // The unit field: log2(16 clusters) = 4 — the default
            // real-volume compression unit (REF-NTFSLIB §1.4).
            attrs.push(attr_nonres_data_compressed(
                &runs,
                total * CS,
                f.size,
                f.size,
                4,
                2,
            ));
        } else {
            let runs = runs_per_file[i].clone().unwrap_or_default();
            let total: u64 = runs.iter().map(|r| r.1).sum();
            attrs.push(attr_nonres_data(&runs, total * CS, f.size, f.size, 2));
        }
        let flags = if f.deleted { 0 } else { in_use };
        records.push(build_record((record_no + 1) as u16, flags, &attrs));
        let sha = hex::encode(Sha256::digest(&content));
        manifest.push(ManifestEntry {
            name: f.name.clone(),
            size: f.size,
            sha256: sha,
            deleted: f.deleted,
            resident: f.resident,
        });
        // Write data at its runs (deleted files too: extents remain intact).
        // Compressed files write their LZNT1 STREAM at the runs — the
        // logical content is what recovery must decode back.
        let on_disk: &[u8] = if f.compressed {
            compressed_streams[i].as_deref().unwrap_or(&content)
        } else {
            &content
        };
        if !f.resident {
            if let Some(runs) = &runs_per_file[i] {
                let mut pos = 0usize;
                for (lcn, clusters) in runs {
                    if pos >= on_disk.len() {
                        break;
                    }
                    // Write only what this run covers (cursor walk: the last
                    // cluster of a file is usually partially filled).
                    let want = ((*clusters as usize) * (CS as usize)).min(on_disk.len() - pos);
                    let off = (lcn * CS) as usize;
                    image[off..off + want].copy_from_slice(&on_disk[pos..pos + want]);
                    pos += want;
                }
            }
        }
    }

    // The recycle-bin fixture (see build_with_recycle_bin): the post-recycle
    // state of a real Windows volume.
    if recycle {
        let recycle_rec = records.len() as u64;
        let sid_rec = recycle_rec + 1;
        let twin_rec = sid_rec + 1;
        records.push(build_record(
            1,
            in_use_dir,
            &[
                attr_standard_information(SI_META, 3),
                attr_file_name("$RECYCLE.BIN", 5, 1),
            ],
        ));
        records.push(build_record(
            1,
            in_use_dir,
            &[
                attr_standard_information(SI_META, 3),
                attr_file_name("S-1-5-21-100-200-300-1000", recycle_rec, 1),
            ],
        ));
        // The $R restore twin: real, recoverable, non-resident content.
        let twin_size = 1024u64;
        let twin_content = content_bytes(twin_rec, twin_size as usize);
        let twin_runs = recycle_twin_runs.clone().unwrap_or_default();
        records.push(build_record(
            (twin_rec + 1) as u16,
            in_use,
            &[
                attr_standard_information(SI_FILE, 3),
                attr_file_name("$RKRNLBY1.jpg", sid_rec, 1),
                attr_nonres_data(&twin_runs, twin_size, twin_size, twin_size, 2),
            ],
        ));
        // The $I info twin: resident — the REAL $I stream shape the
        // recycle flow parses (version-2 DWORD, the unread 20-byte
        // size/FILETIME region, then the drive-absolute UTF-16 original
        // path — FUN_1800365f0 @ decompile :43318-43483,
        // RECYCLE-SEMANTICS Q1: the reference never reads +8/+0x10).
        let mut info_content = 2u32.to_le_bytes().to_vec();
        info_content.extend_from_slice(&[0u8; 20]);
        for unit in "C:\\Users\\tester\\beach-sunset.jpg".encode_utf16() {
            info_content.extend_from_slice(&unit.to_le_bytes());
        }
        records.push(build_record(
            (twin_rec + 2) as u16,
            in_use,
            &[
                attr_standard_information(SI_FILE, 3),
                attr_file_name("$IKRNLBY1.jpg", sid_rec, 1),
                attr_resident_data(&info_content, 2),
            ],
        ));
        let ini_content = content_bytes(twin_rec + 2, 24);
        records.push(build_record(
            (twin_rec + 3) as u16,
            in_use,
            &[
                attr_standard_information(SI_FILE, 3),
                attr_file_name("desktop.ini", sid_rec, 1),
                attr_resident_data(&ini_content, 2),
            ],
        ));
        // The non-recycle control group: hidden+system, plain name — the
        // filters must keep dropping it.
        records.push(build_record(
            1,
            in_use_dir,
            &[
                attr_standard_information(SI_META, 3),
                attr_file_name("System Volume Information", 5, 1),
            ],
        ));
        // Write the twin's content at its run.
        if let Some((twin_lcn, twin_clusters)) = twin_runs.first().copied() {
            let off = (twin_lcn * CS) as usize;
            let want = ((twin_clusters * CS) as usize).min(twin_content.len());
            image[off..off + want].copy_from_slice(&twin_content[..want]);
        }
    }

    // Place MFT records: fragment 1 from mft_lcn, fragment 2 from mft2_lcn
    for (i, rec) in records.iter().enumerate() {
        let off = if (i as u64) < frag1_records {
            (mft_lcn * CS + i as u64 * RS) as usize
        } else {
            (mft2_lcn * CS + (i as u64 - frag1_records) * RS) as usize
        };
        image[off..off + 1024].copy_from_slice(rec);
    }
    // $MFTMirr: first four records (inside fragment 1)
    for (i, rec) in records.iter().take(4).enumerate() {
        let off = (mirr_lcn * CS + i as u64 * RS) as usize;
        image[off..off + 1024].copy_from_slice(rec);
    }
    // $Bitmap: mark live clusters
    let mut bits = vec![0u8; (bitmap_clusters * CS) as usize];
    let mark = |bits: &mut Vec<u8>, lcn: u64| {
        bits[(lcn / 8) as usize] |= 1 << (lcn % 8);
    };
    mark(&mut bits, 0); // boot
    for c in mft_lcn..mft_lcn + frag1_clusters {
        mark(&mut bits, c);
    }
    for c in mft2_lcn..mft2_lcn + frag2_clusters {
        mark(&mut bits, c);
    }
    for c in mirr_lcn..mirr_lcn + mirr_clusters {
        mark(&mut bits, c);
    }
    mark(&mut bits, bitmap_lcn);
    if let Some(runs) = &recycle_twin_runs {
        for (lcn, clusters) in runs {
            for c in *lcn..lcn + clusters {
                mark(&mut bits, c);
            }
        }
    }
    for (i, f) in files.iter().enumerate() {
        if f.resident || f.size == 0 {
            continue;
        }
        let Some(runs) = &runs_per_file[i] else {
            continue;
        };
        // Deleted seeds leave their clusters freed in $Bitmap (the state a
        // real deletion leaves) unless the fixture asks for reallocation
        // (the reference viability model's destroyed/partial shapes).
        let mark_all = if f.deleted {
            match f.reclaim {
                Reclaim::Freed => continue,
                Reclaim::All => true,
                Reclaim::FirstRunOnly => {
                    for (lcn, clusters) in runs.iter().take(1) {
                        for c in *lcn..lcn + clusters {
                            mark(&mut bits, c);
                        }
                    }
                    continue;
                }
            }
        } else {
            true
        };
        if mark_all {
            for (lcn, clusters) in runs {
                for c in *lcn..lcn + clusters {
                    mark(&mut bits, c);
                }
            }
        }
    }
    let off = (bitmap_lcn * CS) as usize;
    image[off..off + bitmap_len].copy_from_slice(&bits[..bitmap_len]);

    SeededImage {
        image,
        manifest,
        total_clusters,
        record_size: RS,
        mft_lcn,
        mirr_lcn,
    }
}

/// Classification of a recovered buffer against the manifest ground truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveredClass {
    /// Byte-identical to the seeded hash.
    Identical,
    /// Exactly-sized all-zero bytes: the storage stack returned trimmed
    /// extents for the freed clusters (OS-delete on trim-enabled media —
    /// observed on the device-e2e runners even with NTFS
    /// DisableDeleteNotify=1 set before mount; the setting is boot-time
    /// there. Runs 46529066159 and 46531558524: every OS-deleted
    /// non-resident file recovered as an exactly-sized all-zero buffer
    /// while live files were byte-identical and the resident deleted file
    /// survived inside its MFT record).
    TrimmedZero,
    /// Neither — an engine defect (wrong bytes, wrong size).
    Mismatch,
}

/// Classify recovered bytes against the measured ground-truth hash.
pub fn classify_recovered(
    expected_sha256: &str,
    recovered_sha256: &str,
    bytes: &[u8],
    expected_size: u64,
) -> RecoveredClass {
    if expected_sha256.eq_ignore_ascii_case(recovered_sha256) {
        return RecoveredClass::Identical;
    }
    if bytes.len() as u64 == expected_size && bytes.iter().all(|&b| b == 0) {
        return RecoveredClass::TrimmedZero;
    }
    RecoveredClass::Mismatch
}

#[cfg(test)]
mod classify_tests {
    use super::*;

    const SHA_A: &str = "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2";
    const SHA_B: &str = "0000000000000000000000000000000000000000000000000000000000000000";

    #[test]
    fn identical_hash_classifies_identical() {
        assert_eq!(
            classify_recovered(SHA_A, &SHA_A.to_uppercase(), &[1, 2, 3], 3),
            RecoveredClass::Identical
        );
    }

    #[test]
    fn exactly_sized_zero_buffer_classifies_trimmed() {
        let zeros = vec![0u8; 4096];
        assert_eq!(
            classify_recovered(SHA_A, SHA_B, &zeros, 4096),
            RecoveredClass::TrimmedZero
        );
    }

    #[test]
    fn zero_buffer_of_wrong_size_is_a_mismatch() {
        let zeros = vec![0u8; 2048];
        assert_eq!(
            classify_recovered(SHA_A, SHA_B, &zeros, 4096),
            RecoveredClass::Mismatch
        );
    }

    #[test]
    fn nonzero_bytes_with_wrong_hash_is_a_mismatch() {
        let data = vec![7u8; 4096];
        assert_eq!(
            classify_recovered(SHA_A, SHA_B, &data, 4096),
            RecoveredClass::Mismatch
        );
    }
}

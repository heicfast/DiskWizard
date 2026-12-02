//! Quick scan: MFT walk streaming live + deleted files, tree reconstruction,
//! monotonic progress, clean cancellation.
//!
//! Streaming cadence references: sectorforge (engine throttle 200 ms, batches
//! of 2000 rows / 80 ms — REF-UX-STREAMING.md); this library layer streams
//! every node through the callback; the IPC boundary applies the batching.

use crate::classify;
use crate::error::Result;
use crate::ntfs::attribute::{
    self, AttrData, ATTR_DATA, ATTR_FILE_NAME, ATTR_STANDARD_INFORMATION,
};
use crate::ntfs::bitmap::{ClaimMap, ClusterBitmap};
use crate::ntfs::filename::{self, FileName, FileTimes};
use crate::ntfs::metafiles;
use crate::ntfs::record;
use crate::ntfs::runlist::DataRun;
use crate::ntfs::{NtfsVolume, ROOT_RECORD};

pub mod recycle;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::Instant;

pub const PROGRESS_INTERVAL_RECORDS: u64 = 128;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    pub record: u64,
    pub sequence: u16,
    pub parent_record: u64,
    pub name: String,
    pub is_directory: bool,
    pub deleted: bool,
    pub size: u64,
    /// For non-resident data: the $DATA `initialized_size` as reported by the
    /// record. Informational only — NOT the extraction budget: Windows
    /// zeroes this field on deleted records, proven on a real volume
    /// (device-e2e run 46526525092 artifact: every deleted file recovered as
    /// 0 bytes while every live file was byte-identical, because the budget
    /// was initialized_size; the references budget real_size only —
    /// REF-NTFS-DEEP §4.2 + must-fix #10).
    pub initialized: u64,
    pub runs: Option<Vec<DataRun>>,
    pub resident: Option<(usize, u32)>,
    /// The unnamed $DATA attribute carries the compressed flag (0x0001) and
    /// is non-resident: the recovery read-through runs the LZNT1 decoder
    /// over the staged stream (worklog/REF-NTFSLIB.md §1/§7 — the .mo line's
    /// own compressed-copy driver).
    pub compressed: bool,
    /// Raw compression-unit field from the non-resident $DATA header
    /// (+0x22, GetCompressionUnitSize @ [NL]:6854-6866).
    pub compression_unit: u16,
    pub times: FileTimes,
    pub confidence: Confidence,
    pub category: String,
    /// The recycle flow restored this node's original name from its `$I`
    /// twin (the reference flags the restore twin `node+0x74 |= 4` —
    /// FUN_1800365f0 @ decompile :43463/:43476, RECYCLE-SEMANTICS Q2).
    pub recycled: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Stage {
    Quick,
    Deep,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ScanProgress {
    pub stage: Stage,
    pub records_done: u64,
    pub records_total: u64,
    pub fraction: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Default)]
pub struct ScanSummary {
    pub total_records: u64,
    pub live: u64,
    pub deleted: u64,
    pub corrupt: u64,
    pub unused: u64,
    /// Structurally valid records that carry nothing to list or recover on
    /// their own: $Bitmap-style metadata (data in a typed 0xB0 attribute,
    /// no $DATA), extension records (attributes live on the base record),
    /// or nameless records. Not corruption — parse/fixup failures count in
    /// `corrupt`/`torn` (first observed as the healthy-volume 'corrupt 8'
    /// on real-device validation: every metadata record with no $DATA of
    /// its own landed in `corrupt`).
    pub skipped: u64,
    /// Deleted non-directory records whose every data run's first cluster is
    /// claimed (allocated in $Bitmap or by a live extent): the reference's
    /// viability model destroys them — not listed, not corruption, the data
    /// is fully reallocated by definition (NTFSSearchDLL FUN_18001acc0 @
    /// decompile :21190-21263, worklog/REF-NTFS.md §6).
    pub destroyed: u64,
    pub torn: u64,
    pub cancelled: bool,
    pub elapsed_ms: u128,
}

/// Cooperative scan control: pause holds the loop without consuming records;
/// cancellation always wins so a paused scan can still be stopped cleanly.
#[derive(Debug, Default)]
pub struct ScanControl {
    pub cancel: std::sync::atomic::AtomicBool,
    pub pause: std::sync::atomic::AtomicBool,
}

impl ScanControl {
    pub fn new() -> Self {
        Self::default()
    }
}

pub struct ScanCallbacks<'a> {
    pub on_node: &'a mut dyn FnMut(FileNode),
    pub on_progress: &'a mut dyn FnMut(ScanProgress),
}

/// Quick scan: parse every MFT record, stream every parseable file, rebuild
/// nothing here (caller assembles trees from the stream). Monotonic progress
/// from records processed vs total (BUILD-PLAN §5).
pub fn quick_scan(
    volume: &NtfsVolume,
    control: &ScanControl,
    cb: &mut ScanCallbacks,
) -> Result<ScanSummary> {
    let total = volume.mft.total_records;
    let bitmap = ClusterBitmap::load(volume).ok();
    // Secondary live-extent claim layer (reference FUN_18001acc0 @
    // :21224-21229 — claimed = $Bitmap bit OR secondary map): built during
    // the walk from live records' data runs.
    let total_clusters = volume.boot.total_sectors / volume.boot.sectors_per_cluster as u64;
    let mut claims = ClaimMap::new(total_clusters);
    let mut summary = ScanSummary {
        total_records: total,
        ..ScanSummary::default()
    };
    let started = Instant::now();
    let mut buf: Vec<u8> = Vec::new();
    for n in 0..total {
        // Pause holds the loop; cancellation always wins so a paused scan
        // can still be stopped cleanly.
        while control.pause.load(Ordering::Relaxed) && !control.cancel.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        if control.cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        if volume
            .mft
            .read_record_with_mirr(&*volume.device, n, &mut buf)
            .is_err()
        {
            summary.corrupt += 1;
            continue;
        }
        // Real volumes carry thousands of never-used MFT slots: zero-filled.
        // They are unused records, not corrupt ones (first observed on
        // real-device validation — worklog/VALIDATION/).
        if buf.len() >= 16 && buf[..16].iter().all(|&b| b == 0) {
            summary.unused += 1;
            continue;
        }
        if record::validate_and_fixup(&mut buf, volume.boot.bytes_per_sector).is_err() {
            // Record validation failed: implausible header, broken attribute
            // walk, or USA out of range (torn) — rejected, never swallowed
            // (reference FUN_180041bb0 @ :52513-52543; a USN mismatch alone
            // is tolerated when the walk validates — see record.rs).
            summary.torn += 1;
            continue;
        }
        match record_outcome(n, &buf, bitmap.as_ref()) {
            RecordOutcome::Node(node, live) => {
                if live {
                    if let Some(c) = claims.as_mut() {
                        c.mark_runs(node.runs.as_deref().unwrap_or_default());
                    }
                    summary.live += 1;
                    (cb.on_node)(*node);
                } else {
                    // Reference deleted-record viability gate (NTFSSearchDLL
                    // FUN_18001acc0 @ :21190-21263): fully-reallocated
                    // deleted files are destroyed (not listed); partially
                    // overwritten and small files stay listed.
                    match viability(&node, bitmap.as_ref(), claims.as_ref()) {
                        Viability::Listed => {
                            summary.deleted += 1;
                            (cb.on_node)(*node);
                        }
                        Viability::Destroyed => summary.destroyed += 1,
                    }
                }
            }
            // Nothing listable/recoverable in this record on its own —
            // NOT corruption. Corruption is a parse or fixup failure,
            // counted in `corrupt`/`torn` before this point.
            RecordOutcome::Contentless => summary.skipped += 1,
            // Header or attribute iteration failed on a fixup-valid record.
            RecordOutcome::Uninterpretable => summary.corrupt += 1,
        }
        if n % PROGRESS_INTERVAL_RECORDS == 0 || n + 1 == total {
            (cb.on_progress)(ScanProgress {
                stage: Stage::Quick,
                records_done: n + 1,
                records_total: total,
                fraction: (n + 1) as f64 / total as f64,
            });
        }
    }
    summary.elapsed_ms = started.elapsed().as_millis();
    Ok(summary)
}

/// The recycle-folder names the reference recognizes, byte-exact and
/// case-insensitive (NTFSSearchDLL FUN_18002e5b0 @ decompile :37388-37403:
/// `_stricmp` against all four, directories only). "$RECYCLE.BI0" is
/// byte-exact in the decompile — the reference's corrupted-name variant —
/// and is preserved like the "$Tops" literal.
pub const RECYCLE_FOLDER_NAMES: [&str; 4] =
    ["Recycler", "Recycled", "$Recycle.Bin", "$RECYCLE.BI0"];

/// True when a record belongs to the recycle-bin family the reference
/// surfaces through its dedicated recycle flow: a directory named as one of
/// the recycle folders, a `S-`-prefixed SID subfolder (FUN_180044490 @
/// :53987: names of at least four bytes whose first two are `S-`/`s-`), or a
/// `$I`/`$R` info/restore twin FILE (the pair the recycle flow restores —
/// "IRecycleBinNode2UI surfaces recycle-bin items … including the
/// $I…/$R… info/restore", fat-exfat-engine-internals.md:39).
///
/// The twin branch carries the observed twin name grammar: `$R`/`$I` + a
/// random segment + the original extension — real twins always carry an
/// extension dot and/or at least six random characters (observed on
/// device-e2e real volumes: `$RRGKMVX.jpg`, `$RRCPQIL.jpg`). Without the
/// grammar the branch over-matches `$R`-prefixed metafile FILES —
/// `$RmMetadata/$Repair` surfaced as a phantom on the quick-format rescan
/// (device-e2e run 46798738685, phase 3). Metafile directories
/// ("$RmMetadata", "$Reparse"…) stay filtered: the branch is file-scoped.
///
/// The reference's walk-side filters are unconditional (:21186-21189) and the
/// corpus does not document how recycle records reach the dedicated recycle
/// surface — this engine bridges that gap by exempting the family from the
/// listing filters (docs/PARITY-DELTAS.md D19), keeping recycle content
/// reachable in results (the recycle recovery surface).
pub fn is_recycle_family_name(name: &str, is_directory: bool) -> bool {
    if is_directory
        && RECYCLE_FOLDER_NAMES
            .iter()
            .any(|f| name.eq_ignore_ascii_case(f))
    {
        return true;
    }
    if name.len() >= 4 && (name.starts_with("S-") || name.starts_with("s-")) {
        return true;
    }
    if is_directory {
        return false;
    }
    let twin = name.starts_with("$R") || name.starts_with("$I");
    twin && (name.contains('.') || name.len() >= 8)
}

/// Viability of a deleted record's data (the reference's listing gate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Viability {
    Listed,
    Destroyed,
}

/// The reference deleted-record viability model (NTFSSearchDLL
/// FUN_18001acc0 @ decompile :21190-21263; worklog/REF-NTFS.md §6; errata
/// #1/#2/#7): applies to deleted non-directory files with non-resident data
/// only. Files of size <= 0x3FF take the fast path (listed unconditionally —
/// erratum #7: the gate is STRICT `0x3ff < size`; no 0xFFF resident cap
/// exists — erratum #1). Sparse runs are excluded from BOTH counters; every
/// remaining run counts toward `total` and toward `claimed` when its first
/// cluster is allocated in $Bitmap or claimed by a live extent (the
/// secondary map, FUN_18001acc0 @ :21224-21229). The record is DESTROYED
/// (not listed) only when `0 < total && claimed == total` — partially
/// overwritten files stay listed; a fully-reallocated file's bytes are gone
/// by definition.
fn viability(
    node: &FileNode,
    bitmap: Option<&ClusterBitmap>,
    claims: Option<&ClaimMap>,
) -> Viability {
    // Directories are never viability-gated (props 0x10 = directory, from
    // $FILE_NAME flags & 0x10000000 — REF-NTFS §6 resolves the bit's
    // provenance). Resident files and files with no runs keep the fast
    // path: no extents to lose.
    if node.is_directory || node.size <= 0x3ff {
        return Viability::Listed;
    }
    let Some(runs) = node.runs.as_ref() else {
        return Viability::Listed;
    };
    let mut total = 0u64;
    let mut claimed = 0u64;
    for run in runs {
        // Sparse runs (the reference's LCN −1) are excluded from both
        // counters (FUN_18001acc0 @ :21220).
        let Some(lcn) = run.lcn else { continue };
        total += 1;
        let bit_claimed = bitmap.is_some_and(|b| b.is_allocated(lcn) == Some(true));
        let live_claimed = claims.is_some_and(|c| c.is_claimed(lcn));
        if bit_claimed || live_claimed {
            claimed += 1;
        }
    }
    if 0 < total && claimed == total {
        Viability::Destroyed
    } else {
        Viability::Listed
    }
}

/// What the scanner made of one fixup-valid MFT record.
enum RecordOutcome {
    /// A node plus its live/deleted state (boxed: the other variants are
    /// unit-sized and clippy::large_enum_variant guards the hot loop).
    Node(Box<FileNode>, bool),
    /// Structurally valid but carrying nothing to list or recover on its
    /// own: an extension record (attributes belong to its base record;
    /// $ATTRIBUTE_LIST following is a documented roadmap item), a nameless
    /// record, or $Bitmap-style metadata whose data lives in a typed (0xB0)
    /// attribute rather than $DATA. Not corruption.
    Contentless,
    /// The record failed to parse after fixup: uninterpretable content.
    Uninterpretable,
}

fn record_outcome(n: u64, buf: &[u8], bitmap: Option<&ClusterBitmap>) -> RecordOutcome {
    let hdr = match record::parse_header(buf) {
        Ok(h) => h,
        Err(_) => return RecordOutcome::Uninterpretable,
    };
    if hdr.base_record != 0 {
        // Extension record: attributes belong to its base record; extension
        // following via $ATTRIBUTE_LIST is a documented roadmap item.
        return RecordOutcome::Contentless;
    }
    let attrs =
        match attribute::iterate(buf, hdr.attributes_offset as usize, hdr.used_size as usize) {
            Ok(a) => a,
            Err(_) => return RecordOutcome::Uninterpretable,
        };
    let mut names: Vec<FileName> = Vec::new();
    let mut times = FileTimes::default();
    let mut runs: Option<Vec<DataRun>> = None;
    let mut resident: Option<(usize, u32)> = None;
    let mut size = 0u64;
    let mut initialized = 0u64;
    let mut sparse = false;
    let mut compressed = false;
    let mut compression_unit: u16 = 0;
    for a in &attrs {
        match a.attr_type {
            ATTR_FILE_NAME => {
                if let AttrData::Resident(r) = &a.data {
                    if let Ok(f) = filename::parse(
                        &buf[r.content_offset..r.content_offset + r.content_len as usize],
                    ) {
                        names.push(f);
                    }
                }
            }
            ATTR_STANDARD_INFORMATION => {
                if let AttrData::Resident(r) = &a.data {
                    let c = &buf[r.content_offset..r.content_offset + r.content_len as usize];
                    if c.len() >= 0x20 {
                        times = FileTimes {
                            created: crate::ntfs::ntfs_to_unix_millis(u64::from_le_bytes([
                                c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7],
                            ])),
                            modified: crate::ntfs::ntfs_to_unix_millis(u64::from_le_bytes([
                                c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15],
                            ])),
                            mft_modified: crate::ntfs::ntfs_to_unix_millis(u64::from_le_bytes([
                                c[16], c[17], c[18], c[19], c[20], c[21], c[22], c[23],
                            ])),
                            accessed: crate::ntfs::ntfs_to_unix_millis(u64::from_le_bytes([
                                c[24], c[25], c[26], c[27], c[28], c[29], c[30], c[31],
                            ])),
                        };
                    }
                }
            }
            ATTR_DATA if a.is_unnamed() => match &a.data {
                AttrData::Resident(r) => {
                    resident = Some((r.content_offset, r.content_len));
                    size = r.content_len as u64;
                    initialized = r.content_len as u64;
                }
                AttrData::NonResident(nr) => {
                    runs = crate::ntfs::runlist::decode(
                        &buf[nr.runlist_offset..nr.runlist_offset + nr.runlist_len],
                    )
                    .ok();
                    if runs.is_some() {
                        size = nr.real_size;
                        initialized = nr.initialized_size;
                        sparse = nr.sparse;
                        compressed = nr.compressed;
                        compression_unit = nr.compression_unit;
                    }
                }
            },
            _ => {}
        }
    }
    // No usable name: nothing to list or recover by path. Recorded as
    // contentless (a deleted record scavenged of its name is the common
    // case); outright name corruption shows up in parse failures above.
    let best = match filename::choose(&names) {
        Some(b) => b,
        None => return RecordOutcome::Contentless,
    };
    // Reference listing filters (NTFSSearchDLL FUN_18001acc0 @ decompile
    // :21186: props flags & 4, NULL name, name[0] == '$'; metafile name-table
    // test FUN_180040ea0 → FUN_180040f20 @ :51960-52014 — name-in-table AND
    // $STANDARD_INFORMATION flags 4|2): metafiles, system-flagged records,
    // and nameless records never appear in results. Contentless (skipped), not
    // corrupt — these records are valid, just not listable.
    // The volume-root record (5, ".") is exempt from the system-flag filter:
    // it IS hidden+system on every real volume, and the corpus does not
    // document the root record's fate in the reference's result stream
    // (UNRESOLVED — worklog/PORT-MATRIX.md §5.11) — the product's existing
    // surface keeps it as the tree's structural root.
    let si_flags = metafiles::standard_information_flags(buf, &attrs);
    let filtered = !is_recycle_family_name(&best.name, hdr.is_directory)
        && (best.name.starts_with('$')
            || (metafiles::is_metafile_name(&best.name)
                && si_flags.is_some_and(|f| {
                    f & metafiles::SI_FLAG_METAFILE == metafiles::SI_FLAG_METAFILE
                }))
            || (n != ROOT_RECORD && si_flags.is_some_and(|f| f & metafiles::SI_FLAG_SYSTEM != 0)));
    if filtered {
        return RecordOutcome::Contentless;
    }
    // Recoverable-via-MFT means data to show: a directory (tree structure) or a
    // file with a $DATA description. Metadata records like $Bitmap keep their
    // data in typed attributes (0xB0) — no $DATA, nothing to list or recover.
    if !hdr.is_directory && runs.is_none() && resident.is_none() {
        return RecordOutcome::Contentless;
    }
    // $STANDARD_INFORMATION times win; fall back to $FILE_NAME times when
    // SI did not provide them.
    if times.created.is_none() {
        times = best.times.clone();
    }
    let confidence = if hdr.in_use {
        Confidence::High
    } else {
        confidence_for(runs.as_deref(), resident.is_some(), sparse, bitmap, size)
    };
    let live = hdr.in_use;
    RecordOutcome::Node(
        Box::new(FileNode {
            record: n,
            sequence: hdr.sequence,
            parent_record: crate::ntfs::record_number(best.parent_reference),
            name: best.name.clone(),
            is_directory: hdr.is_directory,
            deleted: !hdr.in_use,
            size,
            initialized,
            runs,
            resident,
            compressed,
            compression_unit,
            times,
            confidence,
            category: classify::category(&best.name).to_string(),
            recycled: false,
        }),
        live,
    )
}

/// Deleted-file confidence — the reference's verified recovery-chance inputs
/// (DRWUI CRecoverability, FUN_14038ac90 @ decompile :605686: size < 1 → Low;
/// the NTFS deep pass FUN_14038b0e0 @ :605920-605925: the small-file fast path
/// size < 0x400 → High; worklog/REF-GRADING.md §2; plan: PORT-MATRIX.md §1.7b):
/// size < 1 → Low first (nothing to recover), then resident → High (data in
/// the record), then the < 0x400 small-file fast path → High. The middle
/// bands ride the product's bitmap-verified heuristic (all-free → High,
/// majority-free → Medium, else Low) — the reference's deep-pass probes
/// behind the middle are UNRESOLVED (PORT-MATRIX §5.5; PARITY-DELTAS D7).
/// Grade placement is engine-side here, UI-side in the reference
/// (PARITY-DELTAS D8).
fn confidence_for(
    runs: Option<&[DataRun]>,
    resident: bool,
    sparse: bool,
    bitmap: Option<&ClusterBitmap>,
    size: u64,
) -> Confidence {
    if size < 1 {
        return Confidence::Low; // reference: size < 1 → Low
    }
    if resident {
        return Confidence::High; // data is in the MFT record itself
    }
    if size < 0x400 {
        return Confidence::High; // small-file fast path (verified input)
    }
    if sparse {
        return Confidence::Low;
    }
    let runs = match runs {
        Some(r) if !r.is_empty() => r,
        _ => return Confidence::Medium,
    };
    match bitmap {
        None => Confidence::Medium,
        Some(b) => match b.free_ratio(runs) {
            None => Confidence::Medium,
            Some((free, total)) if total > 0 => {
                if free == total {
                    Confidence::High
                } else if free * 2 >= total {
                    Confidence::Medium
                } else {
                    Confidence::Low
                }
            }
            Some(_) => Confidence::Medium,
        },
    }
}

type PathResult = std::result::Result<String, ()>;

#[derive(Debug, Clone, Serialize)]
pub struct PathEntry {
    pub path: String,
    pub node: FileNode,
}

#[derive(Debug, Clone, Copy, Serialize, Default)]
pub struct TreeStats {
    pub orphans: u64,
    pub cycles: u64,
    pub resolved: u64,
}

/// Reconstruct paths from parent chains. Orphaned chains (missing parent) go
/// to `File Path Lost` (the reference engine's lost-file root — NTFSSearchDLL
/// FUN_180037ea0 @ decompile :44708-44713); cycles break there too; recursion is bounded
/// by MAX_DEPTH (REF-NTFS-DEEP orphan/cycle handling; BUILD-PLAN §5).
pub fn build_paths(nodes: Vec<FileNode>) -> (Vec<PathEntry>, TreeStats) {
    const MAX_DEPTH: usize = 128;
    let mut by_record: HashMap<u64, FileNode> = HashMap::new();
    for n in nodes {
        by_record.insert(n.record, n);
    }
    let mut stats = TreeStats::default();
    let mut out: Vec<PathEntry> = Vec::new();
    let mut memo: HashMap<u64, PathResult> = HashMap::new();
    let records: Vec<u64> = by_record.keys().copied().collect();
    for record in records {
        let mut visited: HashSet<u64> = HashSet::new();
        let path = resolve_path(
            &by_record,
            record,
            &mut visited,
            &mut memo,
            MAX_DEPTH,
            &mut stats,
        );
        let node = by_record.get(&record).cloned().unwrap();
        match path {
            Ok(p) => {
                // resolve_path returns the full path INCLUDING this node's own
                // name; the root record resolves to "" and is not emitted.
                if !p.is_empty() && record != ROOT_RECORD {
                    stats.resolved += 1;
                    out.push(PathEntry { path: p, node });
                }
            }
            Err(()) => {
                let orphan = format!("File Path Lost/{}", node.name);
                out.push(PathEntry { path: orphan, node });
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    (out, stats)
}

fn resolve_path(
    by_record: &HashMap<u64, FileNode>,
    record: u64,
    visited: &mut HashSet<u64>,
    memo: &mut HashMap<u64, PathResult>,
    depth_left: usize,
    stats: &mut TreeStats,
) -> PathResult {
    if let Some(cached) = memo.get(&record) {
        return cached.clone();
    }
    if record == ROOT_RECORD {
        return Ok(String::new());
    }
    if depth_left == 0 {
        stats.cycles += 1;
        return Err(());
    }
    if !visited.insert(record) {
        stats.cycles += 1;
        memo.insert(record, Err(()));
        return Err(());
    }
    let result = (|| -> PathResult {
        let node = by_record.get(&record).ok_or(())?;
        let parent = node.parent_record;
        let parent_path = resolve_path(by_record, parent, visited, memo, depth_left - 1, stats)?;
        let mut p = parent_path;
        if !p.is_empty() {
            p.push('/');
        }
        p.push_str(&node.name);
        Ok(p)
    })();
    visited.remove(&record);
    if result.is_err() && by_record.contains_key(&record) {
        stats.orphans += 1;
    }
    memo.insert(record, result.clone());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The recycle-family name matrix (PARITY-DELTAS D19): the reference's
    /// recognition tests (FUN_18002e5b0 folder literals, FUN_180044490 S-
    /// pattern, the $I/$R restore pair) vs the metafiles that must stay
    /// filtered — including the $Repair metafile FILE that the bare
    /// $R-prefix rule resurrected as a quick-format phantom (device-e2e
    /// run 46798738685, phase 3).
    #[test]
    fn recycle_family_name_matrix() {
        // Recycle folders (directories, case-insensitive) — the folder-literal
        // branch is directory-scoped; a plain non-$ file never matches.
        assert!(is_recycle_family_name("$RECYCLE.BIN", true));
        assert!(is_recycle_family_name("$Recycle.Bin", true));
        assert!(is_recycle_family_name("Recycler", true));
        assert!(is_recycle_family_name("RECYCLED", true));
        assert!(!is_recycle_family_name("notes.md", false));
        assert!(!is_recycle_family_name("Photos", true));
        // SID subfolders.
        assert!(is_recycle_family_name("S-1-5-21-100-200-300-1000", true));
        assert!(is_recycle_family_name("s-1-5-21", true));
        assert!(!is_recycle_family_name("S-", true));
        // Twin files: the observed grammar is $R/$I + random + extension.
        assert!(is_recycle_family_name("$RKRNLBY1.jpg", false));
        assert!(is_recycle_family_name("$IRGKMVX.jpg", false));
        assert!(is_recycle_family_name("$RABCD12", false)); // 8 bytes, no ext
                                                            // Metafile files that must stay filtered (the $Repair phantom).
        assert!(!is_recycle_family_name("$Repair", false));
        assert!(!is_recycle_family_name("$RmMetadata", true));
        assert!(!is_recycle_family_name("$Reparse", true));
        // Metafile directories never take the twin branch.
        assert!(!is_recycle_family_name("$RKRNLBY1.jpg", true));
    }
}

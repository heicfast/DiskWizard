//! The recycle-bin recovery flow — a clean-room port of the reference's
//! dedicated recycle surface (the D19 follow-up; evidence:
//! worklog/RECYCLE-SEMANTICS.md, dug from the corpus this session).
//!
//! Corpus citations (NTFSSearchDLL_decompiled.c at
//! re-workspace/reversed/ghidra-searchdll/, line-verified in RECYCLE-SEMANTICS
//! and cross-checked against the RetDec twin):
//! - The `$I` reader `FUN_1800365f0` @ :43318-43483: reads
//!   `min(0x400, filesize)` bytes, version = first DWORD accepted only for
//!   {1, 2} (:43398), the original path is UTF-16 located dynamically (a
//!   backward scan from wchar 511 for the last `L'\\'`, a forward gate for
//!   `':'`+`'\\'` — the drive-absolute form), and the original name is the
//!   substring after the last backslash (converted to UTF-8, CP 65001). The
//!   `+8` size and `+0x10` FILETIME fields are NEVER read — omitted here.
//! - The twin pairer `FUN_1800362f0` @ :43170: names equal
//!   case-insensitively (NTFS) with char[1] flipped `I`↔`R`, the full
//!   remainder (including the extension) matched; linear first-match-wins,
//!   CONSUMING (a matched `$I` leaves the pool); the partitioner's insert
//!   gate is `name[0] ∈ {'$', '#'}`.
//! - The partitioner `FUN_1800369e0` @ :43544: recycle descendants are found
//!   by the parent chain passing the four-literal recycle-folder test
//!   (`FUN_18002e5b0` @ :37355-37403, case-insensitive, directories only);
//!   the list merge walks the result tree.
//! - The restored name is set on the `$R` twin's properties (vtable slot 1,
//!   `node+0x74 |= 4` — the recycle flag, @ :43463/:43476).
//!
//! UNRESOLVED (RECYCLE-SEMANTICS §7, recorded — never invented): the
//! walk→recycle bridge (D19's gap; the port applies the flow as a scan
//! post-pass on the rebuilt paths), the result-group layout contract
//! (prose-level only — the product surfaces the restored name and the
//! `recycled` flag without inventing a group UI), and the unpaired-twin
//! failure path (leftovers stay listed).

use std::collections::HashSet;

use crate::ntfs::{
    attribute::{iterate, AttrData, ATTR_DATA},
    record, NtfsVolume,
};
use crate::scan::{FileNode, PathEntry, RECYCLE_FOLDER_NAMES};
use crate::Error;

/// How much of an `$I` stream the reference reads (FUN_1800365f0 @ :43346:
/// `min(0x400, filesize)` into a 0x418-byte buffer).
pub const I_READ_LIMIT: u64 = 0x400;

/// The `$I` stream's recoverable content — exactly the fields the reference
/// extracts. The size and FILETIME fields exist in the stream but are never
/// read (RECYCLE-SEMANTICS Q1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecycleInfo {
    /// The original file name — the substring after the last backslash of
    /// the original path.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecycleError {
    /// Buffer shorter than the version DWORD.
    TooSmall,
    /// Version DWORD outside {1, 2} (FUN_1800365f0 @ :43398).
    BadVersion(u32),
    /// No drive-absolute `':'`+`'\\'` gate forward of the window start —
    /// not an original path.
    NoDriveGate,
    /// No backslash found by the backward scan — no name to extract.
    NoBackslash,
}

/// Parse one `$I` stream window (the caller supplies at most
/// [`I_READ_LIMIT`] bytes — the reference's read size).
///
/// The window starts at the stream's first byte (the version DWORD); the
/// backward scan starts at the last wchar of the window (the reference scans
/// from wchar 511, the last wchar of its 0x400-byte read, down to 0) looking
/// for the LAST backslash; the forward gate requires a `':'` whose following
/// wchar is `'\\'` (the drive-absolute `X:\` form) — that gate is where the
/// original path starts. The name is everything after the last backslash,
/// decoded as UTF-16LE and terminated by NUL or the window's end.
pub fn parse_i(window: &[u8]) -> Result<RecycleInfo, RecycleError> {
    if window.len() < 4 {
        return Err(RecycleError::TooSmall);
    }
    let version = u32::from_le_bytes([window[0], window[1], window[2], window[3]]);
    if version != 1 && version != 2 {
        return Err(RecycleError::BadVersion(version));
    }
    let wchars: Vec<u16> = window
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_le_bytes(*p))
        .collect();
    // Forward gate: the first ':' followed by '\\' is the original path's
    // drive prefix — the scan starts at the window start (the version header
    // precedes the path; the gate skips it, exactly the reference's dynamic
    // location rule).
    let mut path_start = None;
    for i in 0..wchars.len().saturating_sub(1) {
        if wchars[i] == u16::from(b':') && wchars[i + 1] == u16::from(b'\\') {
            path_start = Some(i);
            break;
        }
    }
    let path_start = path_start.ok_or(RecycleError::NoDriveGate)?;
    // Backward scan from the window's last wchar for the last backslash.
    let mut last_sep = None;
    for i in (path_start..wchars.len()).rev() {
        if wchars[i] == u16::from(b'\\') {
            last_sep = Some(i);
            break;
        }
    }
    let last_sep = last_sep.ok_or(RecycleError::NoBackslash)?;
    // Name: wchars after the last backslash, NUL- or window-terminated.
    let mut name_units: Vec<u16> = Vec::new();
    for &w in &wchars[last_sep + 1..] {
        if w == 0 {
            break;
        }
        name_units.push(w);
    }
    let name = String::from_utf16_lossy(&name_units);
    Ok(RecycleInfo { name })
}

/// Do two names form an `$R`/`$I` twin pair? The reference's rule
/// (`FUN_1800362f0` @ :43170): same length; char[0] equal; char[1] flipped
/// `I`↔`R` (case-insensitive); the full remainder from char[2] — including
/// the extension — equal case-insensitively (NTFS names).
pub fn is_twin_pair(restore_name: &str, info_name: &str) -> bool {
    let (r, i) = (restore_name.as_bytes(), info_name.as_bytes());
    if r.len() != i.len() || r.len() < 2 {
        return false;
    }
    let flip = |c: u8| match c.to_ascii_lowercase() {
        b'i' => b'r',
        b'r' => b'i',
        _ => 0,
    };
    r[0] == i[0]
        && r[1].to_ascii_lowercase() == flip(i[1])
        && i[1].to_ascii_lowercase() == flip(r[1])
        && r[2..].eq_ignore_ascii_case(&i[2..])
}

/// The partitioner's insert gate (FUN_1800369e0 via FUN_1800362f0 @ :43170):
/// names entering the recycle list start with `$` or `#`.
fn passes_insert_gate(name: &str) -> bool {
    matches!(name.as_bytes().first(), Some(b'$') | Some(b'#'))
}

/// True when a resolved path descends from a recycle folder — the
/// partitioner's recycle-descendant test: ANY path component is one of the
/// four folder literals (case-insensitive; the reference walks the parent
/// chain, the port tests the rebuilt path's components — same ancestry).
pub fn is_recycle_descendant(path: &str) -> bool {
    path.split('/').any(|c| {
        RECYCLE_FOLDER_NAMES
            .iter()
            .any(|f| f.eq_ignore_ascii_case(c))
    })
}

/// Read at most `limit` bytes of a node's unnamed $DATA through the volume —
/// the resident and non-resident paths of `recover::read_data`, bounded at
/// the `$I` read size (the reference reads `min(0x400, filesize)`).
fn read_prefix(volume: &NtfsVolume, node: &FileNode, limit: u64) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    if let Some((_offset, _len)) = node.resident {
        // Resident: re-read the record (record bytes are not retained); the
        // resident content offset comes from the re-read attribute — the
        // same rule recover::read_data applies.
        let mut buf = Vec::new();
        volume.read_record(node.record, &mut buf)?;
        record::validate_and_fixup(&mut buf, volume.boot.bytes_per_sector)?;
        let hdr = record::parse_header(&buf)?;
        let attrs = iterate(&buf, hdr.attributes_offset as usize, hdr.used_size as usize)?;
        for a in &attrs {
            if a.attr_type == ATTR_DATA && a.is_unnamed() {
                if let AttrData::Resident(r) = &a.data {
                    let start = r.content_offset.min(buf.len());
                    let end = (start + (r.content_len as usize).min(limit as usize)).min(buf.len());
                    out.extend_from_slice(&buf[start..end]);
                }
            }
        }
        return Ok(out);
    }
    let runs = node
        .runs
        .as_ref()
        .ok_or_else(|| Error::parse("recycle $I has no data runs", 0))?;
    let cs = volume.cluster_size();
    let mut remaining = limit.min(node.size);
    for run in runs {
        if remaining == 0 {
            break;
        }
        let want = (run.clusters * cs).min(remaining) as usize;
        match run.lcn {
            Some(lcn) => {
                let phys = lcn * cs;
                let mut chunk = vec![0u8; want];
                volume.device.read_at(phys, &mut chunk)?;
                out.extend_from_slice(&chunk);
            }
            None => out.extend(std::iter::repeat_n(0u8, want)),
        }
        remaining -= want as u64;
    }
    Ok(out)
}

/// What the recycle flow did to the result set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecycleStats {
    /// Entries the partitioner accepted into the recycle list.
    pub listed: usize,
    /// `$R`/`$I` twin pairs found (first-match-wins, consuming).
    pub paired: usize,
    /// Twins whose `$I` parsed and whose `$R` carries the restored name.
    pub restored: usize,
}

/// Apply the recycle flow to rebuilt paths — the scan post-pass (the port's
/// bridge across D19's gap: the corpus documents both endpoints — the walk's
/// recycle-family exemption and the dedicated recycle surface — but not how
/// the reference carries records between them).
///
/// For every recycle descendant: the partitioner's insert gate (`$`/`#`)
/// collects the twin files; each `$R` twin pairs with the first unconsumed
/// `$I` twin (`is_twin_pair`); the `$I` stream is read (≤0x400) and parsed;
/// on success the `$R` twin's node takes the original name (and the rebuilt
/// path's last component), is flagged `recycled`, and the consumed `$I` is
/// removed from the results. Parse failures leave both twins listed (the
/// reference's failure path for a bad `$I` is UNRESOLVED — recorded, not
/// invented). Returns the result set, the stats, and the consumed records
/// (the caller's parallel index drops them).
pub fn apply_recycle_flow(
    volume: &NtfsVolume,
    entries: Vec<PathEntry>,
) -> (Vec<PathEntry>, RecycleStats, HashSet<u64>) {
    let mut stats = RecycleStats::default();
    let mut rest: Vec<PathEntry> = Vec::new();
    let mut recycle: Vec<PathEntry> = Vec::new();
    for e in entries {
        if is_recycle_descendant(&e.path) {
            recycle.push(e);
        } else {
            rest.push(e);
        }
    }
    stats.listed = recycle.len();
    // The $R pool and the $I pool (insert gate `$`/`#`, twin role at
    // char[1], files only — the partitioner's twin candidates).
    let is_role = |e: &PathEntry, role: u8| {
        !e.node.is_directory
            && passes_insert_gate(&e.node.name)
            && e.node.name.len() >= 2
            && e.node.name.as_bytes()[1].to_ascii_lowercase() == role
    };
    let infos: Vec<usize> = recycle
        .iter()
        .enumerate()
        .filter(|(_, e)| is_role(e, b'i'))
        .map(|(i, _)| i)
        .collect();
    let mut taken: HashSet<usize> = HashSet::new();
    let mut renamed_records: HashSet<u64> = HashSet::new();
    let mut consumed: HashSet<u64> = HashSet::new();
    for e in recycle.iter() {
        if !is_role(e, b'r') {
            continue;
        }
        // First-match-wins over the unconsumed $I pool (the reference's
        // linear list walk), consuming the match.
        let Some(match_idx) = infos
            .iter()
            .copied()
            .find(|&i| !taken.contains(&i) && is_twin_pair(&e.node.name, &recycle[i].node.name))
        else {
            continue;
        };
        taken.insert(match_idx);
        stats.paired += 1;
        let i_entry = &recycle[match_idx];
        let window = read_prefix(volume, &i_entry.node, I_READ_LIMIT);
        let info = window.ok().as_deref().and_then(|w| parse_i(w).ok());
        if let Some(info) = info {
            // The restored name lands on the $R twin (slot 1 +
            // node+0x74 |= 4 — the recycled flag) and the $I leaves the
            // result set (the consuming dedup).
            let mut renamed = e.clone();
            renamed.node.name = info.name.clone();
            let new_dir = match renamed.path.rfind('/') {
                Some(p) => renamed.path[..p].to_string(),
                None => String::new(),
            };
            renamed.path = if new_dir.is_empty() {
                info.name.clone()
            } else {
                format!("{}/{}", new_dir, info.name)
            };
            renamed.node.recycled = true;
            renamed_records.insert(e.node.record);
            consumed.insert(i_entry.node.record);
            rest.push(renamed);
            stats.restored += 1;
        }
    }
    // Everything not consumed or renamed flows through unchanged.
    for (idx, e) in recycle.into_iter().enumerate() {
        if consumed.contains(&e.node.record) || renamed_records.contains(&e.node.record) {
            let _ = idx;
            continue;
        }
        rest.push(e);
    }
    rest.sort_by(|a, b| a.path.cmp(&b.path));
    (rest, stats, consumed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The $I fixture grammar: version DWORD, then the drive-absolute
    /// UTF-16LE original path (the reference never reads +8/+0x10).
    fn i_stream(version: u32, path: &str) -> Vec<u8> {
        let mut v = version.to_le_bytes().to_vec();
        v.extend_from_slice(&[0u8; 20]); // the unread size/FILETIME region
        for unit in path.encode_utf16() {
            v.extend_from_slice(&unit.to_le_bytes());
        }
        v
    }

    #[test]
    fn parse_i_accepts_versions_1_and_2_and_extracts_the_name() {
        // FUN_1800365f0 @ :43398: version {1, 2}; the name is the substring
        // after the last backslash of the drive-absolute UTF-16 path.
        for v in [1u32, 2] {
            let s = i_stream(v, "C:\\Users\\me\\vacation.jpg");
            let info = parse_i(&s).expect("version accepted");
            assert_eq!(info.name, "vacation.jpg");
        }
    }

    #[test]
    fn parse_i_rejects_other_versions_and_short_windows() {
        assert_eq!(
            parse_i(&i_stream(0, "C:\\a\\b.txt")),
            Err(RecycleError::BadVersion(0))
        );
        assert_eq!(
            parse_i(&i_stream(3, "C:\\a\\b.txt")),
            Err(RecycleError::BadVersion(3))
        );
        assert_eq!(parse_i(&[1, 2]), Err(RecycleError::TooSmall));
    }

    #[test]
    fn parse_i_requires_the_drive_gate() {
        // The forward gate ':'+'\\' (drive-absolute) is the path locator; a
        // relative path has no gate and no name.
        let s = i_stream(2, "Users\\me\\file.txt");
        assert_eq!(parse_i(&s), Err(RecycleError::NoDriveGate));
    }

    #[test]
    fn parse_i_takes_the_name_after_the_last_backslash() {
        // The backward scan from the window's last wchar finds the LAST
        // backslash — deep paths yield the file name, not a prefix.
        let s = i_stream(2, "D:\\deep\\nested\\dir\\report.pdf");
        assert_eq!(parse_i(&s).unwrap().name, "report.pdf");
        // No backslash at all: nothing to extract.
        let s = i_stream(2, "C:\\plain");
        assert_eq!(parse_i(&s).unwrap().name, "plain");
        // A root-level file: the drive gate's own backslash IS the last
        // one — the name is everything after it.
        let s = i_stream(2, "C:\\file.txt");
        assert_eq!(parse_i(&s).unwrap().name, "file.txt");
    }

    #[test]
    fn parse_i_stops_at_the_nul_terminator() {
        // The name is NUL- or window-terminated (the 0x418 buffer beyond
        // the read is zero-filled — the reference relies on it).
        let mut s = i_stream(2, "C:\\a\\name.txt");
        s.extend_from_slice(&[0x00, 0x00]); // the NUL terminator
        s.extend_from_slice(&[0x41, 0x00, 0x41, 0x00]); // trailing junk
        assert_eq!(parse_i(&s).unwrap().name, "name.txt");
    }

    #[test]
    fn twin_pairing_follows_the_flip_rule() {
        // FUN_1800362f0 @ :43170: char[1] flipped I↔R, full remainder equal
        // case-insensitively.
        assert!(is_twin_pair("$RKRNLBY1.jpg", "$IKRNLBY1.jpg"));
        assert!(is_twin_pair("$rkrnlby1.jpg", "$IKRNLBY1.jpg"));
        assert!(is_twin_pair("$RKRNLBY1.jpg", "$ikrnlby1.jpg"));
        // Same role, different remainder, or different length: no pair.
        assert!(!is_twin_pair("$RKRNLBY1.jpg", "$RKRNLBY1.jpg"));
        assert!(!is_twin_pair("$RKRNLBY1.jpg", "$IKRNLBY2.jpg"));
        assert!(!is_twin_pair("$RKRNLBY1.jpg", "$IKRNLBY1.jpeg"));
        assert!(!is_twin_pair("$RKRNLBY1.jpg", "$IKRNLBY1"));
        // The '#' family pairs the same way.
        assert!(is_twin_pair("#RABC", "#IABC"));
    }

    #[test]
    fn the_partitioner_gates_on_dollar_and_hash_first_bytes() {
        assert!(passes_insert_gate("$RKRNLBY1.jpg"));
        assert!(passes_insert_gate("#IABC"));
        assert!(!passes_insert_gate("desktop.ini"));
        assert!(!passes_insert_gate("S-1-5-21"));
    }

    #[test]
    fn the_descendant_test_matches_any_recycle_folder_component() {
        // FUN_1800369e0's parent-chain test ≡ any rebuilt-path component
        // passing the four-literal folder test (case-insensitive).
        assert!(is_recycle_descendant("$RECYCLE.BIN/S-1-5-21/$RKRNLBY1.jpg"));
        assert!(is_recycle_descendant("$Recycle.Bin/SID/$RA.jpg"));
        assert!(is_recycle_descendant("Recycler/SID/$RA.jpg"));
        assert!(is_recycle_descendant("RECYCLED/x/$RA"));
        assert!(!is_recycle_descendant("Users/me/photos/img.jpg"));
        assert!(!is_recycle_descendant("File Path Lost/$RA.jpg"));
    }
}

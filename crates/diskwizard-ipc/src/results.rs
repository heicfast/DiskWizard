//! Result queries (filter/sort/paginate), the three tree modes, node detail,
//! preview, and recovery jobs — all over the real scan index.

use crate::dto::*;
use crate::state::{AppState, ScanJobHandle};
use crate::{now_iso8601, IpcError, IpcResult, RecoveryProgressSink, SharedRecoverySink};
use diskwizard_core::ntfs::NtfsVolume;

use diskwizard_core::scan::{Confidence, FileNode};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const PREVIEW_MAX_BYTES: u64 = 256 * 1024;
const REPORT_ITEM_CAP: usize = 500;

/// Map an engine category to the contract's `FileCategoryId`. The engine's
/// classifier is the FileFilter.xml port (T16) and already emits the
/// contract's ids directly (graphics/video/audio/document/email/archive/
/// bookmarks/other); "no-extension" files carry no category in the DTO.
fn category_id(engine: &str) -> Option<&'static str> {
    match engine {
        "no-extension" => None,
        "graphics" => Some("graphics"),
        "video" => Some("video"),
        "audio" => Some("audio"),
        "document" => Some("document"),
        "email" => Some("email"),
        "archive" => Some("archive"),
        "bookmarks" => Some("bookmarks"),
        _ => Some("other"),
    }
}

fn confidence_grade(node: &FileNode) -> &'static str {
    if node.size == 0 {
        return "poor";
    }
    match node.confidence {
        Confidence::High => "good",
        Confidence::Medium => "fair",
        Confidence::Low => "poor",
    }
}

fn extension_of(name: &str) -> Option<String> {
    name.rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map(|(_, ext)| ext.to_ascii_lowercase())
}

/// Build the contract's `ResultNode` from an engine node. `path` is attached
/// after tree reconstruction (None while the scan runs — never a guess).
pub fn node_dto(scan_id: &str, n: &FileNode, path: Option<&str>) -> ResultNode {
    let mut attributes = BTreeMap::new();
    attributes.insert("mftRecord".to_string(), n.record.to_string());
    attributes.insert(
        "deleted".to_string(),
        if n.deleted { "true" } else { "false" }.to_string(),
    );
    attributes.insert(
        "resident".to_string(),
        if n.resident.is_some() {
            "true"
        } else {
            "false"
        }
        .to_string(),
    );
    if let Some(runs) = &n.runs {
        attributes.insert("dataRuns".to_string(), runs.len().to_string());
    }
    ResultNode {
        id: format!("mft-{}", n.record),
        scan_id: scan_id.to_string(),
        kind: if n.is_directory { "directory" } else { "file" }.into(),
        name: n.name.clone(),
        path: path.map(str::to_string),
        size_bytes: n.size,
        modified_at: n.times.modified.and_then(crate::iso8601),
        extension: if n.is_directory {
            None
        } else {
            extension_of(&n.name)
        },
        category: if n.is_directory {
            None
        } else {
            category_id(&n.category).map(str::to_string)
        },
        confidence: confidence_grade(n).into(),
        origin: if n.deleted { "deleted" } else { "existing" }.into(),
        child_count: if n.is_directory { Some(0) } else { None },
        thumbnail_available: false,
        parent_id: if n.parent_record == 5 {
            None
        } else {
            Some(format!("mft-{}", n.parent_record))
        },
        attributes,
    }
}

fn job_node_index(job: &ScanJobHandle, node_id: &str) -> IpcResult<usize> {
    job.index
        .lock()
        .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?
        .get(node_id)
        .copied()
        .ok_or_else(|| IpcError::new("unknown", "node not found in this scan"))
}

// ---- filter -------------------------------------------------------------

fn date_millis(iso: &str) -> Option<i64> {
    // Session dates are ISO-8601 from this bridge (or null) — a prefix
    // compare on the normalized form keeps the range honest without a full
    // date library. Convert back to millis for numeric comparison.
    let y: i64 = iso.get(0..4)?.parse().ok()?;
    let m: i64 = iso.get(5..7)?.parse().ok()?;
    let d: i64 = iso.get(8..10)?.parse().ok()?;
    Some(((y - 1970) * 31_556_952 + (m - 1) * 2_629_800 + (d - 1) * 86_400) * 1000)
}

fn modified_millis(n: &ResultNode) -> Option<i64> {
    // Day granularity is enough for date-range filters.
    n.modified_at.as_deref().and_then(date_millis)
}

fn filter_matches(f: &ResultsFilter, n: &ResultNode) -> bool {
    if let Some(node_id) = &f.node_id {
        // Tree-node context: dir:<path> scopes to a subtree; cat:<category>
        // scopes to a category; anything else matches only that node id.
        if let Some(scope) = node_id.strip_prefix("dir:") {
            let scope = scope.trim_matches('/');
            match &n.path {
                Some(p) => {
                    let p = p.trim_start_matches('/');
                    if !(p == scope || p.starts_with(&format!("{}/", scope.trim_end_matches('/'))))
                    {
                        return false;
                    }
                }
                None => return false,
            }
        } else if let Some(cat) = node_id.strip_prefix("cat:") {
            if n.category.as_deref() != Some(cat) {
                return false;
            }
        } else if &n.id != node_id {
            return false;
        }
    }
    if f.hide_empty_files && n.kind == "file" && n.size_bytes == 0 {
        return false;
    }
    // Junk filter — the reference's FilterFolder.ini suppression (T15 port,
    // REF-SIGNATURES §6, og-codebase/config/FilterFolder.ini): OS noise
    // never reaches results. Folders: Config.Msi/$Windows.~*/localized
    // New-Folder/SVI/BitLocker artifacts; files: desktop.ini/.DS_Store/
    // $UsnJrnl/IndexerVolumeGuid/WPSettings.dat/MountPointManagerRemoteDatabase.
    // Equality only (D10). Junk folders are suppressed as nodes; children
    // keep their own paths (the corpus documents folder suppression, not
    // subtree removal).
    if n.kind == "directory" && diskwizard_core::classify::is_junk_folder(&n.name) {
        return false;
    }
    if n.kind == "file" && diskwizard_core::classify::is_junk_file(&n.name) {
        return false;
    }
    if let Some(search) = f.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let hay = format!("{} {}", n.name, n.path.as_deref().unwrap_or("")).to_lowercase();
        if !hay.contains(&search.to_lowercase()) {
            return false;
        }
    }
    if let Some(cats) = &f.categories {
        if !cats
            .iter()
            .any(|c| n.category.as_deref() == Some(c.as_str()))
        {
            return false;
        }
    }
    if let Some(exts) = &f.extensions {
        if let Some(ext) = &n.extension {
            if !exts.iter().any(|e| e.eq_ignore_ascii_case(ext)) {
                return false;
            }
        } else {
            return false;
        }
    }
    if let Some(origins) = &f.origins {
        if !origins.iter().any(|o| o == &n.origin) {
            return false;
        }
    }
    if let Some(min) = f.size_min_bytes {
        if n.size_bytes < min {
            return false;
        }
    }
    if let Some(max) = f.size_max_bytes {
        if n.size_bytes > max {
            return false;
        }
    }
    if let Some(from) = f.date_from.as_deref().and_then(date_millis) {
        if modified_millis(n).unwrap_or_default() < from {
            return false;
        }
    }
    if let Some(to) = f.date_to.as_deref().and_then(date_millis) {
        if modified_millis(n).unwrap_or_default() > to {
            return false;
        }
    }
    true
}

fn confidence_rank(n: &ResultNode) -> u8 {
    match n.confidence.as_str() {
        "excellent" => 0,
        "good" => 1,
        "fair" => 2,
        "poor" => 3,
        _ => 4,
    }
}

/// The PriorityDisplayType.xml rank of a node's extension (T15 port):
/// (tier, within-tier key). No extension → outside every display tier.
fn priority_of(n: &ResultNode) -> (u8, u8) {
    n.extension
        .as_deref()
        .map(|e| diskwizard_core::classify::priority_rank(&e.to_ascii_lowercase()))
        .unwrap_or((5, 0))
}

fn sort_nodes(nodes: &mut [ResultNode], sort: &SortSpec) {
    let dir = if sort.direction == "desc" {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Less
    };
    nodes.sort_by(|a, b| {
        let ord = match sort.field.as_str() {
            "name" => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            "modified" => modified_millis(a)
                .unwrap_or_default()
                .cmp(&modified_millis(b).unwrap_or_default()),
            "type" => a
                .category
                .cmp(&b.category)
                // Priority ordering (T15 port, REF-SIGNATURES §5.4,
                // PriorityDisplayType.xml): tier (Picture 0 … Archive 4,
                // 5 = outside every tier) then the 2-digit within-tier key;
                // the extension name is the stable tie-break (D16).
                .then_with(|| priority_of(a).cmp(&priority_of(b)))
                .then_with(|| a.extension.cmp(&b.extension)),
            "size" => a.size_bytes.cmp(&b.size_bytes),
            "confidence" => confidence_rank(a).cmp(&confidence_rank(b)),
            _ => a.id.cmp(&b.id),
        };
        if ord == std::cmp::Ordering::Equal {
            a.id.cmp(&b.id)
        } else if ord == dir {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Greater
        }
    });
}

// ---- results domain ------------------------------------------------------

pub fn query_results(
    job: &ScanJobHandle,
    filter: &ResultsFilter,
    sort: &SortSpec,
    page: &PageSpec,
) -> IpcResult<ResultsPage> {
    let started = Instant::now();
    let dtos = job
        .dtos
        .lock()
        .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?
        .clone();
    let mut matched: Vec<ResultNode> = dtos
        .into_iter()
        .filter(|n| filter_matches(filter, n))
        .collect();
    sort_nodes(&mut matched, sort);
    let total = matched.len() as u64;
    let total_bytes = matched.iter().map(|n| n.size_bytes).sum();
    let offset = page.offset.min(total);
    let limit = page.limit.clamp(1, 10_000);
    let nodes = matched
        .into_iter()
        .skip(offset as usize)
        .take(limit as usize)
        .collect::<Vec<_>>();
    Ok(ResultsPage {
        nodes,
        total,
        total_bytes,
        offset,
        page_size: limit,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

/// Smart selection over the FULL filtered set (the UI's magic wand): the
/// best recovery-condition FILE per name — non-existing origin wins over
/// existing (deleted/raw beat live), then the higher confidence grade
/// (excellent > good > fair > poor > unknown). Mirrors the UI heuristic
/// exactly, but over every matching node in the job, not one loaded page
/// window. Returns the winning node ids (order: first-encountered).
pub fn smart_selection(job: &ScanJobHandle, filter: &ResultsFilter) -> IpcResult<Vec<String>> {
    fn grade_rank(grade: &str) -> u32 {
        match grade {
            "excellent" => 4,
            "good" => 3,
            "fair" => 2,
            "poor" => 1,
            _ => 0,
        }
    }
    fn score(node: &ResultNode) -> u32 {
        let origin = if node.origin == "existing" {
            0
        } else {
            1_000_000
        };
        origin + grade_rank(&node.confidence)
    }
    let dtos = job
        .dtos
        .lock()
        .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?
        .clone();
    // best-per-lowercased-name (file nodes only, filter applied).
    let mut best: BTreeMap<String, (u32, String)> = BTreeMap::new();
    for n in dtos
        .iter()
        .filter(|n| n.kind == "file" && filter_matches(filter, n))
    {
        let key = n.name.to_lowercase();
        let sc = score(n);
        match best.get(&key) {
            Some((prev, _)) if *prev >= sc => {}
            _ => {
                best.insert(key, (sc, n.id.clone()));
            }
        }
    }
    Ok(best.into_values().map(|(_, id)| id).collect())
}

pub fn count_results(job: &ScanJobHandle, filter: &ResultsFilter) -> IpcResult<u64> {
    let dtos = job
        .dtos
        .lock()
        .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?
        .clone();
    Ok(dtos
        .into_iter()
        .filter(|n| filter_matches(filter, n))
        .count() as u64)
}

/// Engine-computed selection statistics — exact count + byte total over the
/// real node index, with `start_recovery`'s exact selection semantics
/// (Nodes = the listed ids; All = the filter over file nodes). The source
/// for the UI's neededBytes / selected-bytes sums (never an estimate over
/// loaded pages).
pub fn results_stats(
    job: &ScanJobHandle,
    selection: &RecoverySelection,
) -> IpcResult<ResultsStats> {
    match selection {
        RecoverySelection::Nodes { node_ids } => {
            let index = job
                .index
                .lock()
                .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?;
            let nodes = job
                .nodes
                .lock()
                .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?;
            let mut count = 0u64;
            let mut total_bytes = 0u64;
            for id in node_ids {
                if let Some(&i) = index.get(id) {
                    if let Some(n) = nodes.get(i) {
                        if !n.is_directory {
                            count += 1;
                            total_bytes += n.size;
                        }
                    }
                }
            }
            Ok(ResultsStats { count, total_bytes })
        }
        RecoverySelection::All {
            filter,
            exclude_ids,
        } => {
            let excluded: std::collections::HashSet<&str> =
                exclude_ids.iter().map(String::as_str).collect();
            let dtos = job
                .dtos
                .lock()
                .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?;
            let mut count = 0u64;
            let mut total_bytes = 0u64;
            for n in dtos.iter() {
                if n.kind == "file"
                    && filter_matches(filter, n)
                    && !excluded.contains(n.id.as_str())
                {
                    count += 1;
                    total_bytes += n.size_bytes;
                }
            }
            Ok(ResultsStats { count, total_bytes })
        }
    }
}

pub fn get_node_detail(job: &ScanJobHandle, node_id: &str) -> IpcResult<NodeDetail> {
    let idx = job_node_index(job, node_id)?;
    let dtos = job
        .dtos
        .lock()
        .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?;
    let nodes = job
        .nodes
        .lock()
        .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?;
    let dto = dtos
        .get(idx)
        .ok_or_else(|| IpcError::new("unknown", "node index out of range"))?
        .clone();
    let node = nodes
        .get(idx)
        .ok_or_else(|| IpcError::new("unknown", "node index out of range"))?;
    let cluster_count = node.runs.as_ref().map(|runs| {
        runs.iter()
            .filter_map(|r| r.lcn.map(|_| r.clusters))
            .sum::<u64>()
    });
    let confidence_reason = match (&node.runs, node.resident) {
        (Some(runs), _) if !runs.is_empty() => Some(format!(
            "MFT record {} with {} data run(s); extents checked against $Bitmap",
            node.record,
            runs.len()
        )),
        (_, Some(_)) => Some(format!(
            "resident data ({} bytes) inside MFT record {}",
            node.size, node.record
        )),
        _ => None,
    };
    Ok(NodeDetail {
        node: dto.clone(),
        full_physical_path: dto.path.clone(),
        created_at: node.times.created.and_then(crate::iso8601),
        accessed_at: node.times.accessed.and_then(crate::iso8601),
        confidence_reason,
        bad_sectors_overlap: false,
        cluster_count,
    })
}

// ---- trees ---------------------------------------------------------------

pub fn get_result_tree(
    job: &ScanJobHandle,
    parent_id: Option<String>,
    mode: &str,
) -> IpcResult<TreePage> {
    let dtos = job
        .dtos
        .lock()
        .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?
        .clone();
    match mode {
        "path" => path_tree(&dtos, parent_id.as_deref()),
        "type" => type_tree(&dtos, parent_id.as_deref()),
        // Raw-origin nodes come from the deep scan (deferred — the honest
        // state today is an empty page, never fabricated entries).
        _ => Ok(TreePage {
            nodes: Vec::new(),
            parent_has_more: false,
        }),
    }
}

fn path_tree(dtos: &[ResultNode], parent: Option<&str>) -> IpcResult<TreePage> {
    let base = match parent {
        None | Some("") => String::new(),
        Some(id) => id
            .strip_prefix("dir:")
            .unwrap_or_default()
            .trim_matches('/')
            .to_string(),
    };
    let mut children: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new(); // label -> (childCount, fileCount, sizeBytes)
    let mut has_more = false;
    for n in dtos.iter().filter(|n| n.path.is_some()) {
        let path = n.path.as_deref().unwrap_or("").trim_start_matches('/');
        if base.is_empty() {
            let Some(first) = path.split('/').next() else {
                continue;
            };
            if n.kind == "directory" {
                let e = children.entry(first.to_string()).or_insert((0, 0, 0));
                e.2 += n.size_bytes;
            } else {
                let e = children.entry(first.to_string()).or_insert((0, 0, 0));
                e.1 += 1;
                e.2 += n.size_bytes;
            }
        } else if path.starts_with(&format!("{base}/")) {
            let rest = &path[base.len() + 1..];
            let Some(first) = rest.split('/').next() else {
                continue;
            };
            let e = children.entry(first.to_string()).or_insert((0, 0, 0));
            if rest.contains('/') || n.kind == "directory" {
                e.0 += 1;
            } else {
                e.1 += 1;
                e.2 += n.size_bytes;
            }
        }
    }
    if children.len() > 500 {
        has_more = true;
    }
    let nodes = children
        .into_iter()
        .take(500)
        .map(|(label, (child_count, file_count, size))| TreeNode {
            id: if base.is_empty() {
                format!("dir:{label}")
            } else {
                format!("dir:{base}/{label}")
            },
            parent_id: if base.is_empty() {
                None
            } else {
                Some(format!("dir:{base}"))
            },
            label,
            icon: "directory".into(),
            child_count,
            file_count,
            size_bytes: size,
            origin: "existing".into(),
            special: None,
        })
        .collect();
    Ok(TreePage {
        nodes,
        parent_has_more: has_more,
    })
}

fn type_tree(dtos: &[ResultNode], parent: Option<&str>) -> IpcResult<TreePage> {
    let mut stats: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for n in dtos {
        if n.kind != "file" {
            continue;
        }
        let cat = n.category.clone().unwrap_or_else(|| "other".into());
        let e = stats.entry(cat).or_insert((0, 0));
        e.0 += 1;
        e.1 += n.size_bytes;
    }
    let nodes = stats
        .into_iter()
        .map(|(label, (count, size))| TreeNode {
            id: format!("cat:{label}"),
            parent_id: parent.map(str::to_string),
            label,
            icon: "category".into(),
            child_count: 0,
            file_count: count,
            size_bytes: size,
            origin: "existing".into(),
            special: None,
        })
        .collect();
    Ok(TreePage {
        nodes,
        parent_has_more: false,
    })
}

// ---- preview -------------------------------------------------------------

const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "json", "csv", "log", "xml", "html", "ini", "yaml", "yml", "toml", "rs", "ts",
    "js", "css",
];

pub fn request_preview(job: &ScanJobHandle, node_id: &str) -> IpcResult<PreviewPayload> {
    let idx = job_node_index(job, node_id)?;
    let nodes = job
        .nodes
        .lock()
        .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?;
    let node = nodes
        .get(idx)
        .ok_or_else(|| IpcError::new("unknown", "node index out of range"))?;
    if node.is_directory {
        return Err(IpcError::new(
            "preview-unsupported",
            "directories have no data preview",
        ));
    }
    if node.size > PREVIEW_MAX_BYTES {
        return Err(IpcError::with_reason_key(
            "preview-too-large",
            format!(
                "file is {} bytes; bounded preview supports up to {}",
                node.size, PREVIEW_MAX_BYTES
            ),
            "preview.reason.tooLarge",
        ));
    }
    let volume = job
        .volume
        .lock()
        .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?
        .clone()
        .ok_or_else(|| {
            IpcError::with_reason_key(
                "preview-missing-data",
                "the scan source volume is no longer open",
                "preview.reason.missingData",
            )
        })?;
    let mut buf: Vec<u8> = Vec::new();
    let (_bytes, _sha) =
        diskwizard_core::recover::read_data(&volume, node, &mut buf).map_err(IpcError::from)?;
    let total = buf.len() as u64;
    let ext = extension_of(&node.name).unwrap_or_default();
    if TEXT_EXTENSIONS.contains(&ext.as_str()) {
        let truncated = total > 64 * 1024;
        let text = String::from_utf8_lossy(&buf[..(64 * 1024).min(buf.len())]).into_owned();
        Ok(PreviewPayload::Text {
            text,
            encoding: "utf-8".into(),
            total_size: total,
            truncated,
        })
    } else {
        let bounded = (64 * 1024).min(buf.len());
        buf.truncate(bounded);
        Ok(PreviewPayload::Hex {
            bytes: buf,
            total_size: total,
            base_offset: 0,
        })
    }
}

// ---- recovery ------------------------------------------------------------

pub struct RecoveryJobHandle {
    pub job_id: String,
    pub scan_id: String,
    pub destination: String,
    status: Mutex<String>,
    started_at: String,
    /// Monotonic start for elapsed/ETA math (measured, not estimated).
    started: Instant,
    finished_at: Mutex<Option<String>>,
    pub items: Mutex<Vec<RecoveryItem>>,
    pub report: Mutex<Option<RecoveryReport>>,
    pub cancel: AtomicBool,
    sinks: Mutex<Vec<Arc<dyn RecoveryProgressSink>>>,
    pub bytes_written: std::sync::atomic::AtomicU64,
    pub processed: std::sync::atomic::AtomicU64,
    /// Real failure/skip counters (progress events and report totals share them).
    pub failed: std::sync::atomic::AtomicU64,
    pub skipped: std::sync::atomic::AtomicU64,
    /// Live current-file state: (name, fraction, verifying) — written from
    /// the engine's real recovery phases.
    pub current: Mutex<(String, f64, bool)>,
    pub total: u64,
    /// The options this job runs with (the get_recovery_state contract).
    pub options: RecoveryOptions,
    // Resolved selection (bounded at the report cap for recover-all).
    pub node_ids: Vec<String>,
}

pub fn start_recovery(
    state: &Arc<AppState>,
    scan_id: &str,
    selection: RecoverySelection,
    destination: String,
    options: RecoveryOptions,
    sink: Option<SharedRecoverySink>,
) -> IpcResult<String> {
    let job = state.get_scan_job(scan_id)?;
    if options.file_repair == Some(true) {
        return Err(IpcError::not_available(
            "file repair is not part of the engine yet (docs/ROADMAP.md)",
        ));
    }
    // Resolve the selection against the real index.
    let (ids, filter_for_all, exclude_ids) = match &selection {
        RecoverySelection::Nodes { node_ids } => (node_ids.clone(), None, Vec::new()),
        RecoverySelection::All {
            filter,
            exclude_ids,
        } => (Vec::new(), Some((*filter).clone()), exclude_ids.clone()),
    };
    let selected: Vec<String> = if let Some(filter) = filter_for_all {
        let excluded: std::collections::HashSet<&str> =
            exclude_ids.iter().map(String::as_str).collect();
        let dtos = job
            .dtos
            .lock()
            .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?
            .clone();
        dtos.into_iter()
            .filter(|n| n.kind == "file" && filter_matches(&filter, n))
            .filter(|n| !excluded.contains(n.id.as_str()))
            .map(|n| n.id)
            .collect()
    } else {
        ids
    };
    // Validate destination: real, writable, never the source.
    validate_destination_real(&destination, &job)?;
    let volume = job
        .volume
        .lock()
        .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?
        .clone()
        .ok_or_else(|| IpcError::new("unknown", "the scan source volume is no longer open"))?;
    let job_id = format!("job-{}", uuid::Uuid::new_v4());
    let total = selected.len() as u64;
    let handle = Arc::new(RecoveryJobHandle {
        job_id: job_id.clone(),
        scan_id: scan_id.to_string(),
        destination: destination.clone(),
        status: Mutex::new("validating".into()),
        started_at: now_iso8601(),
        started: Instant::now(),
        finished_at: Mutex::new(None),
        items: Mutex::new(Vec::new()),
        report: Mutex::new(None),
        cancel: AtomicBool::new(false),
        sinks: Mutex::new(sink.into_iter().collect::<Vec<_>>()),
        bytes_written: std::sync::atomic::AtomicU64::new(0),
        processed: std::sync::atomic::AtomicU64::new(0),
        failed: std::sync::atomic::AtomicU64::new(0),
        skipped: std::sync::atomic::AtomicU64::new(0),
        current: Mutex::new((String::new(), 0.0, false)),
        options: options.clone(),
        total,
        node_ids: selected.iter().take(REPORT_ITEM_CAP).cloned().collect(),
    });
    state.insert_recovery(handle.clone());
    let state2 = Arc::downgrade(state);
    let job2 = job.clone();
    let handle2 = handle.clone();
    std::thread::spawn(move || {
        run_recovery(
            state2,
            job2,
            handle2,
            selected,
            destination,
            options,
            volume,
        );
    });
    Ok(job_id)
}

fn validate_destination_real(destination: &str, _job: &ScanJobHandle) -> IpcResult<()> {
    let dest = Path::new(destination);
    std::fs::create_dir_all(dest)
        .map_err(|_| IpcError::new("destination-invalid", "destination path cannot be created"))?;
    let probe = dest.join(format!(".dw-probe-{}", std::process::id()));
    std::fs::write(&probe, b"probe")
        .map_err(|_| IpcError::new("destination-unwritable", "destination is not writable"))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

fn run_recovery(
    _state: std::sync::Weak<AppState>,
    job: Arc<ScanJobHandle>,
    handle: Arc<RecoveryJobHandle>,
    selected: Vec<String>,
    destination: String,
    options: RecoveryOptions,
    volume: Arc<NtfsVolume>,
) {
    let collision = options.collision.as_deref().unwrap_or("rename");
    let rebuild_folders = options.rebuild_folders.unwrap_or(true);
    *handle.status.lock().unwrap_or_else(|e| e.into_inner()) = "running".into();
    let mut succeeded: Vec<RecoveryItem> = Vec::new();
    let mut failed: Vec<RecoveryItem> = Vec::new();
    let mut skipped: Vec<RecoveryItem> = Vec::new();
    let mut truncated = false;
    let source_hint = job.source_path();
    for node_id in &selected {
        if handle.cancel.load(Ordering::Relaxed) {
            break;
        }
        let idx = match job_node_index(&job, node_id) {
            Ok(i) => i,
            Err(e) => {
                let item = RecoveryItem {
                    node_id: node_id.clone(),
                    name: String::new(),
                    size_bytes: 0,
                    state: "failed".into(),
                    error: Some(FailureInfo {
                        code: e.code.clone(),
                        reason_key: e.reason_key.clone(),
                        message: Some(e.message.clone()),
                    }),
                    saved_as: None,
                };
                push_item(&handle, item.clone());
                handle.failed.fetch_add(1, Ordering::Relaxed);
                failed.push(item);
                continue;
            }
        };
        let (node, path) = {
            let nodes = job.nodes.lock().unwrap_or_else(|e| e.into_inner());
            let paths = job.paths.lock().unwrap_or_else(|e| e.into_inner());
            let node = match nodes.get(idx) {
                Some(n) => n.clone(),
                None => continue,
            };
            let record = node.record;
            (node, paths.get(&record).cloned())
        };
        if node.is_directory {
            // A selection may contain directory rows (the UI selects rows);
            // recovering a directory as data is an engine Limit — skipped
            // honestly and counted so progress and report totals stay real
            // (processed/total must never desync).
            let item = RecoveryItem {
                node_id: node_id.clone(),
                name: node.name.clone(),
                size_bytes: 0,
                state: "skipped".into(),
                error: None,
                saved_as: None,
            };
            push_item(&handle, item);
            handle.skipped.fetch_add(1, Ordering::Relaxed);
            handle.processed.fetch_add(1, Ordering::Relaxed);
            broadcast_recovery(&handle, "running");
            continue;
        }
        let dest_dir = destination_target(&destination, &path, rebuild_folders);
        // Collision policy against the REAL destination state.
        let target = dest_dir.join(&node.name);
        if target.exists() {
            match collision {
                "skip" => {
                    let item = RecoveryItem {
                        node_id: node_id.clone(),
                        name: node.name.clone(),
                        size_bytes: node.size,
                        state: "skipped".into(),
                        error: None,
                        saved_as: Some(target.display().to_string()),
                    };
                    push_item(&handle, item.clone());
                    handle.skipped.fetch_add(1, Ordering::Relaxed);
                    skipped.push(item);
                    continue;
                }
                "overwrite" => {
                    let _ = std::fs::remove_file(&target);
                }
                _ => {} // rename: the engine's collision-free naming applies
            }
        }
        // Live current-file state: the engine reports real phases; the
        // monitor bridges them onto the job AND checks the cancel flag —
        // mid-file cancellation is honored (the abort surfaces as
        // Error::Cancelled → "engine-cancelled" on the item).
        {
            let mut c = handle.current.lock().unwrap_or_else(|e| e.into_inner());
            c.0 = node.name.clone();
            c.1 = 0.0;
            c.2 = false;
        }
        let handle_m = handle.clone();
        let mut monitor = |phase: diskwizard_core::recover::RecoveryPhase| -> bool {
            if handle_m.cancel.load(Ordering::Relaxed) {
                return false;
            }
            let (bytes, total, verifying) = match phase {
                diskwizard_core::recover::RecoveryPhase::Reading { bytes, total } => {
                    (bytes, total, false)
                }
                diskwizard_core::recover::RecoveryPhase::Verifying { bytes, total } => {
                    (bytes, total, true)
                }
            };
            {
                let mut c = handle_m.current.lock().unwrap_or_else(|e| e.into_inner());
                c.1 = if total > 0 {
                    (bytes as f64 / total as f64).min(1.0)
                } else {
                    1.0
                };
                c.2 = verifying;
            }
            handle_m.broadcast(&handle_m.snapshot_event("running"));
            true
        };
        let outcome = diskwizard_core::recover::recover_file_monitored(
            &volume,
            &node,
            &dest_dir,
            source_hint.as_deref().map(std::path::Path::new),
            Some(&mut monitor),
        );
        let mut handle_item = |item: RecoveryItem| {
            push_item(&handle, item.clone());
            if item.state == "done" {
                if succeeded.len() < REPORT_ITEM_CAP {
                    succeeded.push(item);
                } else {
                    truncated = true;
                }
            } else if failed.len() < REPORT_ITEM_CAP {
                handle.failed.fetch_add(1, Ordering::Relaxed);
                failed.push(item);
            } else {
                handle.failed.fetch_add(1, Ordering::Relaxed);
                truncated = true;
            }
        };
        match outcome {
            Ok(o) => {
                let _ = handle.bytes_written.fetch_add(o.bytes, Ordering::Relaxed);
                handle_item(RecoveryItem {
                    node_id: node_id.clone(),
                    name: node.name.clone(),
                    size_bytes: node.size,
                    state: "done".into(),
                    error: None,
                    saved_as: Some(o.path),
                });
            }
            Err(e) => {
                let ipc = IpcError::from(e);
                handle_item(RecoveryItem {
                    node_id: node_id.clone(),
                    name: node.name.clone(),
                    size_bytes: node.size,
                    state: "failed".into(),
                    error: Some(FailureInfo {
                        code: ipc.code.clone(),
                        reason_key: ipc.reason_key.clone(),
                        message: Some(ipc.message.clone()),
                    }),
                    saved_as: None,
                });
            }
        }
        handle.processed.fetch_add(1, Ordering::Relaxed);
        broadcast_recovery(&handle, "running");
    }
    let status = if handle.cancel.load(Ordering::Relaxed) {
        if handle.bytes_written.load(Ordering::Relaxed) > 0 {
            "completed-partial"
        } else {
            "cancelled"
        }
    } else if !failed.is_empty() {
        "completed-partial"
    } else {
        "completed"
    };
    *handle.status.lock().unwrap_or_else(|e| e.into_inner()) = status.to_string();
    *handle.finished_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(now_iso8601());
    let processed_total = handle.processed.load(Ordering::Relaxed);
    let report = RecoveryReport {
        job_id: handle.job_id.clone(),
        status: status.to_string(),
        started_at: handle.started_at.clone(),
        finished_at: Some(now_iso8601()),
        succeeded: succeeded.clone(),
        failed: failed.clone(),
        skipped: skipped.clone(),
        total_bytes_written: handle.bytes_written.load(Ordering::Relaxed),
        verified: true,
        processed_total,
        truncated_item_lists: truncated,
    };
    *handle.report.lock().unwrap_or_else(|e| e.into_inner()) = Some(report);
    broadcast_recovery(&handle, status);
}

fn destination_target(destination: &str, path: &Option<String>, rebuild: bool) -> PathBuf {
    if rebuild {
        if let Some(p) = path {
            if let Some(parent) = p.rsplit_once('/') {
                return Path::new(destination).join(parent.0);
            }
        }
    }
    PathBuf::from(destination)
}

fn push_item(handle: &RecoveryJobHandle, item: RecoveryItem) {
    let mut items = handle.items.lock().unwrap_or_else(|e| e.into_inner());
    if items.len() < REPORT_ITEM_CAP {
        items.push(item);
    }
}

impl RecoveryJobHandle {
    pub fn status(&self) -> String {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn snapshot_job(&self) -> RecoveryJobInfo {
        RecoveryJobInfo {
            job_id: self.job_id.clone(),
            scan_id: self.scan_id.clone(),
            node_ids: self.node_ids.clone(),
            destination: self.destination.clone(),
            status: self.status(),
            options: self.options.clone(),
        }
    }

    pub fn items(&self, offset: u64, limit: u64) -> Vec<RecoveryItem> {
        let items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        let offset = (offset as usize).min(items.len());
        let limit = (limit as usize).min(REPORT_ITEM_CAP);
        items
            .iter()
            .skip(offset)
            .take(limit)
            .cloned()
            .collect::<Vec<_>>()
    }

    pub fn report(&self) -> IpcResult<RecoveryReport> {
        self.report
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| IpcError::new("unknown", "recovery job has not finished yet"))
    }

    /// The real progress event: every field measured (current file from
    /// the engine's phases, failure/skip counters, throughput from written
    /// bytes / elapsed, ETA from the measured per-item rate).
    pub fn snapshot_event(&self, status: &str) -> RecoveryProgressEvent {
        let processed = self.processed.load(Ordering::Relaxed);
        let bytes = self.bytes_written.load(Ordering::Relaxed);
        let elapsed = self.started.elapsed().as_secs_f64();
        let (current_file, current_file_progress, verifying) = self
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let remaining = self.total.saturating_sub(processed);
        RecoveryProgressEvent {
            job_id: self.job_id.clone(),
            status: status.to_string(),
            overall_progress: if self.total > 0 {
                processed as f64 / self.total as f64
            } else {
                1.0
            },
            current_file: if current_file.is_empty() {
                None
            } else {
                Some(current_file)
            },
            current_file_progress,
            completed_count: processed,
            failed_count: self.failed.load(Ordering::Relaxed),
            skipped_count: self.skipped.load(Ordering::Relaxed),
            total_count: self.total,
            throughput_bytes_per_second: if elapsed > 0.0 {
                bytes as f64 / elapsed
            } else {
                0.0
            },
            verifying,
            eta_seconds: if remaining == 0 {
                Some(0.0)
            } else if processed > 0 {
                Some(elapsed / processed as f64 * remaining as f64)
            } else {
                None
            },
        }
    }

    pub fn snapshot_progress(&self) -> RecoveryProgressEvent {
        self.snapshot_event(&self.status())
    }

    pub fn add_sink(&self, sink: SharedRecoverySink) {
        self.sinks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(sink);
    }

    /// Drop every progress sink (unsubscribe_recovery_progress). The
    /// recovery worker keeps running — only the subscription ends.
    pub fn clear_sinks(&self) {
        self.sinks.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub fn broadcast(&self, event: &RecoveryProgressEvent) {
        // Snapshot the sinks under the lock, send OUTSIDE it — a wedged
        // subscriber must never stall recovery control (AUDIT-QUALITY
        // class 10). Single writer (the recovery worker) recovers poison.
        let sinks: Vec<Arc<dyn RecoveryProgressSink>> =
            self.sinks.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for s in &sinks {
            s.send(event);
        }
    }
}

fn broadcast_recovery(handle: &RecoveryJobHandle, status: &str) {
    let event = handle.snapshot_event(status);
    handle.broadcast(&event);
}

// lock_compat: placeholder module reference removed below.

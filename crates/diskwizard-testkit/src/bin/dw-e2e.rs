//! dw-e2e — device-level end-to-end runner (test-only; never shipped).
//!
//! Locally it runs against a partitioned synthetic image (`--device
//! image.raw`, produced by `diskwizard_testkit::seed::write_seed`). On
//! Windows it runs against REAL raw devices (`--device \\.\PhysicalDrive2`)
//! that the workflow has created, partitioned, formatted, seeded and deleted
//! on through PowerShell (crates/diskwizard-testkit/windows-e2e/*.ps1).
//! Identical validation logic in both places — the only difference is which
//! `Device` sits underneath; every number it prints is a measurement.
//!
//! Commands:
//!   dw-e2e plan    --device <path>
//!   dw-e2e scan    --device <path> [--partition <index>] --out <scan.json>
//!   dw-e2e recover --device <path> [--partition <index>]
//!                   --manifest <manifest.json> --out-dir <dir>
//!                   --results <results.json>
//!
//! Exit code: 0 on success; 1 on any failed expectation; 2 on usage/IO error.

use diskwizard_core::device::{Device, DeviceDescriptor, ImageDevice, OffsetDevice};
use diskwizard_core::ntfs::bitmap::ClusterBitmap;
use diskwizard_core::ntfs::NtfsVolume;
use diskwizard_core::partitions::{self, PartitionEntry};
use diskwizard_core::recover::recover_file;
use diskwizard_core::scan::{build_paths, quick_scan, FileNode, ScanCallbacks, ScanControl};
use diskwizard_core::{Error, Result};
use serde::Serialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

#[cfg(windows)]
use diskwizard_core::device::raw::RawDevice;

fn open_device(path: &str) -> Result<Arc<dyn Device>> {
    // Raw device paths (\\.\PhysicalDriveN, \\.\Volume{GUID}) exist only on
    // Windows; everything else is an image file (the local dev vehicle).
    #[cfg(windows)]
    if path.starts_with(r"\\.") || path.starts_with(r"\\?") {
        return Ok(Arc::new(RawDevice::open(path)?));
    }
    Ok(Arc::new(ImageDevice::open(Path::new(path))?))
}

/// Resolve the NTFS volume on a device: either the whole device is the
/// volume (unpartitioned NTFS image) or a partition table entry addresses it.
fn resolve_volume(
    dev: Arc<dyn Device>,
    prefer: Option<usize>,
) -> Result<(Arc<dyn Device>, Option<PartitionEntry>)> {
    if partitions::probe_ntfs(&*dev, 0) {
        return Ok((dev, None));
    }
    let parts = partitions::parse_partitions(&*dev)?;
    let parts = partitions::with_ntfs_probes(&*dev, parts)?;
    let chosen = match prefer {
        Some(i) => parts
            .iter()
            .find(|p| p.index == i)
            .ok_or_else(|| Error::parse("partition index not found", 0))?,
        None => parts
            .iter()
            .find(|p| p.ntfs)
            .ok_or_else(|| Error::parse("no NTFS partition found on device", 0))?,
    };
    let volume = Arc::new(OffsetDevice::new(
        dev,
        chosen.offset_bytes,
        chosen.size_bytes,
    ));
    Ok((volume, Some(chosen.clone())))
}

#[derive(Serialize)]
struct VolumeInfo {
    device_id: String,
    partition_index: Option<usize>,
    partition_style: Option<String>,
    partition_offset_bytes: u64,
    cluster_size: u64,
    record_size: u64,
    total_sectors: u64,
    mft_byte_offset: u64,
    total_records: u64,
    /// Volume-absolute (offset, byte-length) of the loaded $Bitmap data
    /// segments — where the cluster-claim bits live. The surgical-delete
    /// scenario uses this to simulate a REAL deletion through the VHD (clear
    /// the in-use bit AND free the victim's clusters in $Bitmap).
    bitmap_data: Vec<BitmapDataOut>,
}

#[derive(Serialize)]
struct BitmapDataOut {
    offset_bytes: u64,
    bytes: u64,
}

#[derive(Serialize)]
struct NodeOut {
    record: u64,
    name: String,
    path: Option<String>,
    is_directory: bool,
    deleted: bool,
    size: u64,
    confidence: String,
    category: String,
    parent_record: u64,
    /// The record's non-resident $DATA extents (sparse runs carry no LCN) —
    /// the surgical-delete scenario frees exactly these clusters.
    runs: Vec<RunOut>,
}

#[derive(Serialize)]
struct RunOut {
    lcn: Option<u64>,
    clusters: u64,
}

#[derive(Serialize)]
struct ScanOut {
    volume: VolumeInfo,
    summary: diskwizard_core::scan::ScanSummary,
    scan_ms: u128,
    records_per_sec: f64,
    nodes: Vec<NodeOut>,
}

struct ScanState {
    volume: NtfsVolume,
    partition: Option<PartitionEntry>,
    summary: diskwizard_core::scan::ScanSummary,
    scan_ms: u128,
    nodes: Vec<FileNode>,
    paths: Vec<(u64, String)>, // record -> volume-root-relative path
}

fn volume_info(vol: &NtfsVolume, part: &Option<PartitionEntry>) -> VolumeInfo {
    let bitmap_data = ClusterBitmap::load(vol)
        .map(|b| {
            b.data_locations()
                .iter()
                .map(|&(offset_bytes, bytes)| BitmapDataOut {
                    offset_bytes,
                    bytes,
                })
                .collect()
        })
        .unwrap_or_default();
    VolumeInfo {
        device_id: vol.device.descriptor().id,
        partition_index: part.as_ref().map(|p| p.index),
        partition_style: part
            .as_ref()
            .map(|p| format!("{:?}", p.style).to_lowercase()),
        partition_offset_bytes: part.as_ref().map(|p| p.offset_bytes).unwrap_or(0),
        cluster_size: vol.boot.cluster_size,
        record_size: vol.boot.record_size,
        total_sectors: vol.boot.total_sectors,
        mft_byte_offset: vol.boot.mft_lcn * vol.boot.cluster_size,
        total_records: vol.mft.total_records,
        bitmap_data,
    }
}

fn run_scan(dev: Arc<dyn Device>, prefer: Option<usize>) -> Result<ScanState> {
    let (volume_dev, partition) = resolve_volume(dev, prefer)?;
    let volume = NtfsVolume::open(volume_dev)?;
    let started = Instant::now();
    let control = ScanControl::new();
    let mut nodes: Vec<FileNode> = Vec::new();
    let mut cbs = ScanCallbacks {
        on_node: &mut |n: FileNode| nodes.push(n),
        on_progress: &mut |_| {},
    };
    let summary = quick_scan(&volume, &control, &mut cbs)?;
    let scan_ms = started.elapsed().as_millis();
    let (entries, _stats) = build_paths(nodes);
    let paths: Vec<(u64, String)> = entries
        .iter()
        .map(|e| (e.node.record, e.path.clone()))
        .collect();
    Ok(ScanState {
        volume,
        partition,
        summary,
        scan_ms,
        nodes: entries.into_iter().map(|e| e.node).collect(),
        paths,
    })
}

fn node_out(record: u64, path: Option<&str>, node: &FileNode) -> NodeOut {
    NodeOut {
        record,
        name: node.name.clone(),
        path: path.map(str::to_string),
        is_directory: node.is_directory,
        deleted: node.deleted,
        size: node.size,
        confidence: format!("{:?}", node.confidence).to_lowercase(),
        category: node.category.clone(),
        parent_record: node.parent_record,
        runs: node
            .runs
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|r| RunOut {
                lcn: r.lcn,
                clusters: r.clusters,
            })
            .collect(),
    }
}

fn write_json(path: &Path, value: &impl Serialize) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        path,
        serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?,
    )
}

fn usage() -> String {
    "usage: dw-e2e <plan|scan|recover> --device <path> [options] (see module docs)".to_string()
}

fn opt_arg(args: &[String], name: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == name {
            return it.next().cloned();
        }
    }
    None
}

fn req_arg(args: &[String], name: &str) -> std::result::Result<String, String> {
    opt_arg(args, name).ok_or_else(|| format!("missing required argument {name}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().cloned() else {
        eprintln!("{}", usage());
        return ExitCode::from(2);
    };
    let rest: Vec<String> = args[1..].to_vec();
    match cmd.as_str() {
        "plan" => match run_plan(&rest) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("plan failed: {e}");
                ExitCode::from(2)
            }
        },
        "scan" => match run_scan_cmd(&rest) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("scan failed: {e}");
                ExitCode::from(2)
            }
        },
        "recover" => match run_recover_cmd(&rest) {
            Ok(0) => ExitCode::SUCCESS,
            Ok(failed) => {
                eprintln!("recover: {failed} expectation(s) FAILED — see results json");
                ExitCode::from(1)
            }
            Err(e) => {
                eprintln!("recover failed: {e}");
                ExitCode::from(2)
            }
        },
        "seed" => match run_seed(&rest) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("seed failed: {e}");
                ExitCode::from(2)
            }
        },
        other => {
            eprintln!("unknown command: {other}\n{}", usage());
            ExitCode::from(2)
        }
    }
}

fn run_seed(args: &[String]) -> std::result::Result<(), String> {
    let dir = req_arg(args, "--dir")?;
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (img, manifest) = diskwizard_testkit::seed::write_seed(dir).map_err(|e| e.to_string())?;
    println!("seed: wrote {} + {}", img.display(), manifest.display());
    Ok(())
}

fn run_plan(args: &[String]) -> std::result::Result<(), String> {
    let device = req_arg(args, "--device")?;
    let dev = open_device(&device).map_err(|e| e.to_string())?;
    // Diagnostic for real-device debugging: geometry + the actual bytes at
    // LBA0 (this is how the raw-read pointer bug was first spotted).
    {
        let d = dev.descriptor();
        let mut first = vec![0u8; 512];
        if dev.read_at(0, &mut first).is_ok() {
            let hex: Vec<String> = first[..64].iter().map(|b| format!("{b:02x}")).collect();
            println!(
                "plan: sector_size={} physical={} size={} lba0[0..64]={}",
                d.sector_size,
                d.physical_sector_size,
                d.size,
                hex.join(" ")
            );
        }
    }
    let mut parts = Vec::new();
    let whole_ntfs = partitions::probe_ntfs(&*dev, 0);
    if !whole_ntfs {
        parts = partitions::parse_partitions(&*dev)
            .and_then(|p| partitions::with_ntfs_probes(&*dev, p))
            .map_err(|e| e.to_string())?;
    }
    let descriptor: DeviceDescriptor = dev.descriptor();
    let out = json!({
        "device": {
            "id": descriptor.id,
            "path": descriptor.path,
            "sizeBytes": descriptor.size,
            "sectorSize": descriptor.sector_size,
            "physicalSectorSize": descriptor.physical_sector_size,
            "kind": descriptor.kind,
        },
        "wholeDeviceNtfs": whole_ntfs,
        "partitions": parts,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?
    );
    Ok(())
}

fn run_scan_cmd(args: &[String]) -> std::result::Result<(), String> {
    let device = req_arg(args, "--device")?;
    let out_path = req_arg(args, "--out")?;
    let partition = opt_arg(args, "--partition")
        .map(|v| v.parse::<usize>())
        .transpose()
        .map_err(|e| format!("--partition: {e}"))?;
    let dev = open_device(&device).map_err(|e| e.to_string())?;
    let state = run_scan(dev, partition).map_err(|e| e.to_string())?;
    let vi = volume_info(&state.volume, &state.partition);
    let nodes: Vec<NodeOut> = state
        .paths
        .iter()
        .filter_map(|(record, path)| {
            state
                .nodes
                .iter()
                .find(|n| n.record == *record)
                .map(|n| node_out(*record, Some(path), n))
        })
        .collect();
    let records_per_sec = if state.scan_ms > 0 {
        state.summary.total_records as f64 / (state.scan_ms as f64 / 1000.0)
    } else {
        0.0
    };
    let out = ScanOut {
        volume: vi,
        summary: state.summary,
        scan_ms: state.scan_ms,
        records_per_sec,
        nodes,
    };
    write_json(Path::new(&out_path), &out).map_err(|e| e.to_string())?;
    // Volume-geometry diagnostic: real-volume debugging starts here (an
    // implausible total_records is how a misparsed boot/attribute field
    // shows up — e.g. the runlist-endianness bug surfaced as a tiny MFT).
    println!(
        "volume: {} B clusters, {} B records, {} records total, $MFT @ byte {}, {} sectors, partition offset {}",
        out.volume.cluster_size,
        out.volume.record_size,
        out.volume.total_records,
        out.volume.mft_byte_offset,
        out.volume.total_sectors,
        out.volume.partition_offset_bytes,
    );
    dump_record0(&state.volume);
    println!(
        "scan: {} records, live {}, deleted {}, unused {}, skipped {}, corrupt {}, torn {}, {} ms ({:.0} rec/s) -> {}",
        out.summary.total_records,
        out.summary.live,
        out.summary.deleted,
        out.summary.unused,
        out.summary.skipped,
        out.summary.corrupt,
        out.summary.torn,
        out.scan_ms,
        out.records_per_sec,
        out_path
    );
    Ok(())
}

/// Diagnostic dump of the NTFS boot sector + $MFT record 0 (real-volume
/// debugging evidence: hand-decodable hexdump in the CI log; the
/// runlist-endianness bug was root-caused from exactly this class of dump).
fn dump_record0(volume: &NtfsVolume) {
    let hex = |buf: &[u8]| -> String {
        buf.iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join("")
    };
    let mut boot = vec![0u8; 512];
    if volume.device.read_at(0, &mut boot).is_ok() {
        println!("boot[0..0x50]={}", hex(&boot[..0x50]));
    }
    let at = volume.boot.mft_lcn * volume.boot.cluster_size;
    let mut rec = vec![0u8; volume.boot.record_size as usize];
    if volume.device.read_at(at, &mut rec).is_ok() {
        for (i, chunk) in rec.chunks(64).enumerate() {
            println!("mft0[{:#06x}]={}", i * 64, hex(chunk));
        }
    }
}

#[derive(Serialize)]
struct EntryResult {
    path: String,
    expect: String,
    outcome: String,
    node_path: Option<String>,
    sha256_match: bool,
    size_match: Option<bool>,
    recovered_bytes: u64,
    ms: u128,
    note: Option<String>,
}

#[derive(Serialize)]
struct RecoverResults {
    volume: VolumeInfo,
    scan: diskwizard_core::scan::ScanSummary,
    scan_ms: u128,
    entries: Vec<EntryResult>,
    ok: usize,
    failed: usize,
    recovered_bytes: u64,
    recovery_ms: u128,
    throughput_bytes_per_sec: f64,
}

fn normalize_path(p: &str) -> String {
    let p = p.trim_start_matches(['/', '\\']);
    p.replace('\\', "/")
}

fn run_recover_cmd(args: &[String]) -> std::result::Result<usize, String> {
    let device = req_arg(args, "--device")?;
    let manifest_path = req_arg(args, "--manifest")?;
    let out_dir = req_arg(args, "--out-dir")?;
    let results_path = req_arg(args, "--results")?;
    let partition = opt_arg(args, "--partition")
        .map(|v| v.parse::<usize>())
        .transpose()
        .map_err(|e| format!("--partition: {e}"))?;
    let dev = open_device(&device).map_err(|e| e.to_string())?;
    let is_image = !device.starts_with(r"\\.") && !device.starts_with(r"\\?");
    let state = run_scan(dev.clone(), partition).map_err(|e| e.to_string())?;

    let manifest: serde_json::Value = std::fs::read_to_string(&manifest_path)
        .map_err(|e| e.to_string())?
        .parse()
        .map_err(|e| format!("manifest json: {e}"))?;
    let entries = manifest
        .get("entries")
        .and_then(|v| v.as_array())
        .ok_or("manifest missing entries array")?
        .clone();

    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let dest = PathBuf::from(&out_dir);
    let mut results: Vec<EntryResult> = Vec::new();
    let recovery_started = Instant::now();
    let mut recovered_bytes = 0u64;

    for e in &entries {
        let started = Instant::now();
        let path = normalize_path(e.get("path").and_then(|v| v.as_str()).unwrap_or_default());
        let expect = e.get("expect").and_then(|v| v.as_str()).unwrap_or("live");
        let sha = e
            .get("sha256")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_lowercase();
        let size = e.get("size").and_then(|v| v.as_u64()).unwrap_or(0);

        let find_by_path = |p: &str| -> Option<(usize, u64)> {
            state
                .paths
                .iter()
                .position(|(_, path)| path == p)
                .map(|idx| (idx, state.paths[idx].0))
        };
        let node_by_record =
            |record: u64| -> Option<&FileNode> { state.nodes.iter().find(|n| n.record == record) };

        let mut result = EntryResult {
            path: path.clone(),
            expect: expect.to_string(),
            outcome: String::new(),
            node_path: None,
            sha256_match: false,
            size_match: None,
            recovered_bytes: 0,
            ms: 0,
            note: None,
        };

        match expect {
            "gone" => {
                if find_by_path(&path).is_some() {
                    result.outcome = "still-present".into();
                    result.note = Some("expected gone but the path was found".into());
                } else {
                    result.outcome = "ok".into();
                }
            }
            "live" | "deleted" => match find_by_path(&path).and_then(|(_, r)| node_by_record(r)) {
                None => {
                    result.outcome = "not-found".into();
                    result.note = Some("no node with the expected path".into());
                }
                Some(node) => {
                    result.node_path = Some(path.clone());
                    result.size_match = Some(node.size == size);
                    let state_ok = if expect == "live" {
                        !node.deleted
                    } else {
                        node.deleted
                    };
                    if !state_ok {
                        result.outcome = "wrong-state".into();
                        result.note = Some(format!(
                            "expected {expect}, node.deleted = {}",
                            node.deleted
                        ));
                    } else if node.is_directory {
                        result.outcome = "is-directory".into();
                    } else {
                        match recover_file(
                            &state.volume,
                            node,
                            &dest,
                            if is_image {
                                Some(Path::new(&device))
                            } else {
                                None
                            },
                        ) {
                            Ok(outcome) => {
                                result.recovered_bytes = outcome.bytes;
                                recovered_bytes += outcome.bytes;
                                result.sha256_match = outcome.sha256.to_lowercase() == sha;
                                result.outcome = if result.sha256_match
                                    && result.size_match == Some(true)
                                    && outcome.verified
                                {
                                    "ok".into()
                                } else {
                                    "sha-mismatch".into()
                                };
                            }
                            Err(e) => {
                                result.outcome = "error".to_string();
                                result.note = Some(e.to_string());
                            }
                        }
                    }
                }
            },
            "deleted-or-trimmed" => {
                // Storage physics, not an engine defect: OS-deleted
                // non-resident files may read back as exactly-sized
                // all-zero buffers when the stack trims freed extents
                // (observed on the device-e2e runners even with NTFS
                // DisableDeleteNotify=1 set before mount — the setting is
                // boot-time there; runs 46529066159/46531558524).
                // Identical bytes or a fully trimmed buffer pass; anything
                // else (wrong size, partial garbage) is an engine defect.
                // Byte-identity for deleted records is separately proven
                // by the surgical-delete expectation (in-use bit cleared
                // without an OS delete — no trim possible).
                match find_by_path(&path).and_then(|(_, r)| node_by_record(r)) {
                    None => {
                        result.outcome = "not-found".into();
                        result.note = Some("no node with the expected path".into());
                    }
                    Some(node) => {
                        result.node_path = Some(path.clone());
                        result.size_match = Some(node.size == size);
                        if !node.deleted {
                            result.outcome = "wrong-state".into();
                            result.note = Some(
                                "expected deleted (possibly storage-trimmed), node.deleted = false"
                                    .into(),
                            );
                        } else if node.is_directory {
                            result.outcome = "is-directory".into();
                        } else {
                            match recover_file(
                                &state.volume,
                                node,
                                &dest,
                                if is_image {
                                    Some(Path::new(&device))
                                } else {
                                    None
                                },
                            ) {
                                Ok(outcome) => {
                                    result.recovered_bytes = outcome.bytes;
                                    recovered_bytes += outcome.bytes;
                                    result.sha256_match = outcome.sha256.to_lowercase() == sha;
                                    let class = std::fs::read(&outcome.path).ok().map(|buf| {
                                        diskwizard_testkit::classify_recovered(
                                            &sha,
                                            &outcome.sha256,
                                            &buf,
                                            size,
                                        )
                                    });
                                    match class {
                                        Some(diskwizard_testkit::RecoveredClass::Identical)
                                            if outcome.verified =>
                                        {
                                            result.outcome = "ok".into();
                                        }
                                        Some(diskwizard_testkit::RecoveredClass::TrimmedZero) => {
                                            result.outcome = "ok".into();
                                            result.note = Some(
                                                "exactly-sized all-zero buffer: storage trimmed                                                  the freed extents (honest physics on this                                                  runner; byte-identity for deleted records is                                                  proven by the surgical-delete expectation)"
                                                    .into(),
                                            );
                                        }
                                        _ => {
                                            result.outcome = "sha-mismatch".into();
                                        }
                                    }
                                }
                                Err(e) => {
                                    result.outcome = "error".to_string();
                                    result.note = Some(e.to_string());
                                }
                            }
                        }
                    }
                }
            }
            "recycle" => {
                // Recycle-bin deletion renames the file into
                // $Recycle.Bin\<SID>\$RXXXXXX.ext (data intact). The original
                // path must be gone; some $R record must carry the bytes.
                if find_by_path(&path).is_some() {
                    result.outcome = "still-present".into();
                    result.note =
                        Some("expected recycle-moved but the original path was found".into());
                } else {
                    let mut matched = false;
                    let mut last_err = None;
                    for (record, path_here) in state.paths.iter() {
                        // NTFS names are case-insensitive: the runner created
                        // the folder as "$RECYCLE.BIN" while the reference
                        // spelled it "$Recycle.Bin" — match case-insensitively
                        // (found in the phase-1 artifact of run 46529066159:
                        // the $R twin existed and matched by size, but the
                        // case-sensitive contains() never found it).
                        if !path_here.to_lowercase().contains("$recycle.bin") {
                            continue;
                        }
                        let Some(node) = node_by_record(*record) else {
                            continue;
                        };
                        if node.is_directory || !node.name.starts_with("$R") {
                            continue;
                        }
                        match recover_file(
                            &state.volume,
                            node,
                            &dest,
                            if is_image {
                                Some(Path::new(&device))
                            } else {
                                None
                            },
                        ) {
                            Ok(outcome) => {
                                if outcome.sha256.to_lowercase() == sha {
                                    matched = true;
                                    result.recovered_bytes = outcome.bytes;
                                    recovered_bytes += outcome.bytes;
                                    result.sha256_match = true;
                                    result.node_path = Some(path_here.clone());
                                    break;
                                }
                            }
                            Err(e) => last_err = Some(e.to_string()),
                        }
                    }
                    if matched {
                        result.outcome = "ok".into();
                    } else {
                        result.outcome = "not-found-in-recycle".into();
                        if let Some(e) = last_err {
                            result.note = Some(e);
                        }
                    }
                }
            }
            other => {
                result.outcome = "unknown-expect".into();
                result.note = Some(format!("unknown expect: {other}"));
            }
        }
        result.ms = started.elapsed().as_millis();
        results.push(result);
    }
    let recovery_ms = recovery_started.elapsed().as_millis();
    let ok = results.iter().filter(|r| r.outcome == "ok").count();
    let failed = results.len() - ok;
    let throughput = if recovery_ms > 0 {
        recovered_bytes as f64 / (recovery_ms as f64 / 1000.0)
    } else {
        0.0
    };
    let out = RecoverResults {
        volume: volume_info(&state.volume, &state.partition),
        scan: state.summary,
        scan_ms: state.scan_ms,
        entries: results,
        ok,
        failed,
        recovered_bytes,
        recovery_ms,
        throughput_bytes_per_sec: throughput,
    };
    write_json(Path::new(&results_path), &out).map_err(|e| e.to_string())?;
    println!(
        "recover: {ok} ok, {failed} failed, {recovered_bytes} bytes in {recovery_ms} ms ({throughput:.0} B/s) -> {results_path}"
    );
    Ok(failed)
}

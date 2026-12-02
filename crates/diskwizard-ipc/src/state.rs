//! Job machinery behind the connector contract: device registry, scan jobs
//! (threaded, pausable, cancellable, progress-broadcasting), sessions, and
//! the system/repair surfaces. Tauri-free; every number derives from the
//! real engine.

use crate::dto::*;
use crate::results::RecoveryJobHandle;
use crate::{now_iso8601, IpcError, IpcResult, ScanProgressSink, SharedScanSink};
use diskwizard_core::device::{ImageDevice, OffsetDevice};
use diskwizard_core::ntfs::NtfsVolume;
use diskwizard_core::partitions;
use diskwizard_core::scan::{
    build_paths, quick_scan, FileNode, ScanCallbacks, ScanControl, ScanSummary,
};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Instant;

fn lock<T>(m: &Mutex<T>) -> IpcResult<MutexGuard<'_, T>> {
    m.lock()
        .map_err(|_| IpcError::new("unknown", "internal state lock poisoned"))
}

/// Poison-recovering lock for SINGLE-WRITER job state (the scan/recovery
/// worker threads). Soundness: these fields have exactly one writer — the
/// worker — so a poisoned lock can only mean this same worker panicked
/// mid-update during unwinding; recovering the data keeps the job's state
/// machine alive instead of stranding it "running" forever
/// (AUDIT-QUALITY class 10: 19× .expect("job lock") had exactly that
/// failure mode). Readers use fallible `lock()` — they never panic holding
/// a guard of these fields.
fn lock_writer<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    }
}

// ---- device registry ----------------------------------------------------

#[derive(Clone)]
struct RegisteredVolume {
    id: String,
    partition_index: Option<usize>,
    offset: u64,
    size: u64,
    label: String,
    fs: String,
    used: Option<u64>,
}

struct RegisteredDevice {
    id: String,
    open: Arc<dyn diskwizard_core::device::Device>,
    path: String,
    sector: u32,
    label: String,
    model: String,
    volumes: Vec<RegisteredVolume>,
}

/// Enumerates real devices. On Windows: `\\.\PhysicalDriveN` plus the
/// partition table + NTFS boot probes. Elsewhere: an empty list — the honest
/// platform state, never a simulated one.
fn enumerate_physical() -> IpcResult<Vec<RegisteredDevice>> {
    // One open per drive: RawDevice::open both probes and yields the handle
    // we keep — the old flow opened every drive twice (once for descriptors
    // in core::list_devices, again here; AUDIT-DEAD-CODE C2) and classified
    // nothing, so an unelevated process produced a silent empty list (the
    // central finding of AUDIT-PRIVILEGE §1).
    // Mutated only on Windows (physical enumeration) — the cfg(windows)
    // block is the only writer on both platforms; the allow keeps the
    // non-Windows build warning-clean.
    #[allow(unused_mut)]
    let mut out = Vec::new();
    #[allow(unused_mut)]
    let mut denied: Vec<String> = Vec::new();
    #[cfg(windows)]
    for n in 0..diskwizard_core::device::raw::PHYSICAL_DRIVE_PROBE_COUNT {
        let path = format!(r"\\.\PhysicalDrive{n}");
        let dev = match diskwizard_core::device::raw::RawDevice::open(&path) {
            Ok(d) => Arc::new(d) as Arc<dyn diskwizard_core::device::Device>,
            Err(diskwizard_core::Error::Windows { code, .. })
                if diskwizard_core::device::is_access_denied(code) =>
            {
                denied.push(path);
                continue;
            }
            Err(e) => {
                // Other failures are reported, never swallowed.
                tracing::warn!(path, error = %e, "physical drive probe failed");
                continue;
            }
        };
        let d = dev.descriptor();
        let volumes = discover_volumes(&dev, &friendly(&d.path));
        out.push(RegisteredDevice {
            id: d.id.clone(),
            open: dev,
            path: d.path.clone(),
            sector: d.sector_size,
            label: friendly(&d.path),
            model: format!("{} ({})", kind_of(d.kind), friendly(&d.path)),
            volumes,
        });
    }
    if out.is_empty() && !denied.is_empty() {
        // The elevation signature (docs/ADR/0002-privilege-model.md): every
        // probe was access-denied. A typed, actionable state — the UI's
        // device-permission surface — never a silent empty list.
        return Err(IpcError::with_reason_key(
            "device-permission",
            "raw device access was denied for every physical drive — the app requires \
             elevation to enumerate disks (relaunch DiskWizard as administrator)",
            "errors.devicePermission",
        ));
    }
    Ok(out)
}

#[cfg(windows)] // used by the Windows enumeration below
fn friendly(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

#[cfg(windows)] // used by the Windows enumeration below
fn kind_of(kind: &str) -> &'static str {
    match kind {
        "image" => "Disk Image",
        _ => "Physical Disk",
    }
}

/// Used bytes (from $Bitmap) and the real volume label (record 3's
/// $VOLUME_NAME) of one candidate volume — one open, two facts, both real;
/// each independently None on failure (never a guessed label).
fn volume_stats(
    dev: &Arc<dyn diskwizard_core::device::Device>,
    offset: u64,
    size: u64,
) -> Option<(u64, Option<String>)> {
    let vol = NtfsVolume::open(Arc::new(OffsetDevice::new(dev.clone(), offset, size))).ok()?;
    let bitmap = diskwizard_core::ntfs::bitmap::ClusterBitmap::load(&vol).ok()?;
    Some((
        bitmap.allocated_count() * vol.boot.cluster_size,
        vol.volume_label(),
    ))
}

/// Discover the NTFS volumes of an already-open whole-disk device: a
/// whole-disk NTFS volume when the boot sector sits at offset 0, else every
/// partition-table entry whose boot probe says NTFS. One implementation for
/// physical drives and registered images alike (the Windows enumeration and
/// `register_image` previously carried two ~90% identical copies —
/// AUDIT-DEAD-CODE C1).
fn discover_volumes(
    dev: &Arc<dyn diskwizard_core::device::Device>,
    label_prefix: &str,
) -> Vec<RegisteredVolume> {
    let prefix = dev.descriptor().id;
    if partitions::probe_ntfs(&**dev, 0) {
        let size = dev.size();
        let (used, label) = volume_stats(dev, 0, size)
            .map(|(u, l)| (Some(u), l))
            .unwrap_or((None, None));
        return vec![RegisteredVolume {
            id: format!("{prefix}:volume-0"),
            partition_index: None,
            offset: 0,
            size,
            // Real volume label when the volume carries one (record 3's
            // $VOLUME_NAME); the device-identity fallback otherwise.
            label: label.unwrap_or_else(|| format!("{label_prefix} (whole disk)")),
            fs: "ntfs".into(),
            used,
        }];
    }
    let Ok(parts) =
        partitions::parse_partitions(&**dev).and_then(|p| partitions::with_ntfs_probes(&**dev, p))
    else {
        return Vec::new();
    };
    parts
        .iter()
        .filter(|p| p.ntfs)
        .map(|p| {
            let (used, label) = volume_stats(dev, p.offset_bytes, p.size_bytes)
                .map(|(u, l)| (Some(u), l))
                .unwrap_or((None, None));
            RegisteredVolume {
                id: format!("{prefix}:volume-{}", p.index),
                partition_index: Some(p.index),
                offset: p.offset_bytes,
                size: p.size_bytes,
                label: label.unwrap_or_else(|| format!("{label_prefix} partition {}", p.index + 1)),
                fs: "ntfs".into(),
                used,
            }
        })
        .collect()
}

// ---- app state ----------------------------------------------------------

pub struct AppState {
    inner: Mutex<Inner>,
    pub sessions_dir: PathBuf,
}

struct Inner {
    devices: Vec<RegisteredDevice>,
    scans: BTreeMap<String, Arc<ScanJobHandle>>,
    recoveries: BTreeMap<String, Arc<RecoveryJobHandle>>,
}

impl AppState {
    pub fn new(sessions_dir: PathBuf) -> Self {
        Self {
            inner: Mutex::new(Inner {
                devices: Vec::new(),
                scans: BTreeMap::new(),
                recoveries: BTreeMap::new(),
            }),
            sessions_dir,
        }
    }

    /// Register a REAL disk image as a device (dev vehicle + tests; the
    /// image is a genuine NTFS source, never a simulated one).
    pub fn register_image(&self, path: &Path) -> IpcResult<String> {
        let dev: Arc<dyn diskwizard_core::device::Device> =
            Arc::new(ImageDevice::open(path).map_err(IpcError::from)?);
        let id = format!("image:{}", path.display());
        let volumes = discover_volumes(&dev, "Disk image");
        let mut inner = lock(&self.inner)?;
        inner.devices.push(RegisteredDevice {
            id: id.clone(),
            path: path.display().to_string(),
            open: dev,
            sector: 512,
            label: path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "disk image".into()),
            model: "Disk Image".into(),
            volumes,
        });
        Ok(id)
    }

    pub fn refresh_devices(&self) -> IpcResult<()> {
        let devices = enumerate_physical()?;
        let mut inner = lock(&self.inner)?;
        // Keep registered image devices; replace the physical set.
        inner.devices.retain(|d| d.id.starts_with("image:"));
        inner.devices.extend(devices);
        Ok(())
    }

    fn find_volume(
        &self,
        target_id: &str,
    ) -> IpcResult<(
        Arc<dyn diskwizard_core::device::Device>,
        RegisteredVolume,
        String,
        String,
    )> {
        let inner = lock(&self.inner)?;
        for d in &inner.devices {
            for v in &d.volumes {
                if v.id == target_id || d.id == target_id && v.partition_index.is_some() {
                    let vol = RegisteredVolume {
                        id: v.id.clone(),
                        partition_index: v.partition_index,
                        offset: v.offset,
                        size: v.size,
                        label: v.label.clone(),
                        fs: v.fs.clone(),
                        used: v.used,
                    };
                    return Ok((
                        d.open.clone(),
                        vol,
                        format!("{} — {}", d.label, v.label),
                        d.path.clone(),
                    ));
                }
            }
        }
        Err(IpcError::new(
            "device-gone",
            "target device/volume not found",
        ))
    }

    /// Re-open a loaded session's source volume **by identity**: enumerate
    /// the current devices, probe each volume's boot serial, attach the one
    /// that matches the session's persisted `VolumeContext`. Reference
    /// semantics (corpus rsf-format--scan-session.md §5.5, workflow §7 step
    /// 5): a restored session's recovery reads through the re-opened volume,
    /// and the persisted volume identity is what makes that safe — a serial
    /// mismatch means NO attach (preview/recovery then fail with their
    /// existing typed errors), never a silent wrong-volume read. Enumeration
    /// ids drift across reboots; the serial does not.
    fn attach_session_volume(&self, job: &Arc<ScanJobHandle>, ctx: &VolumeContext) {
        // Physical enumeration is a boot-sector probe per drive — refresh so
        // a load right after app start still sees the disks (the registry is
        // otherwise populated lazily by list_devices). Images keep their
        // registrations through refresh.
        let _ = self.refresh_devices();
        // Snapshot candidates, then probe WITHOUT the registry lock (device
        // IO under the state lock would serialize every UI call behind it).
        let candidates: Vec<(Arc<dyn diskwizard_core::device::Device>, u64, u64)> = {
            let Ok(inner) = lock(&self.inner) else {
                return;
            };
            inner
                .devices
                .iter()
                .flat_map(|d| d.volumes.iter().map(|v| (d.open.clone(), v.offset, v.size)))
                .collect()
        };
        for (dev, offset, size) in candidates {
            let volume_dev: Arc<dyn diskwizard_core::device::Device> =
                Arc::new(OffsetDevice::new(dev, offset, size));
            let Ok(opened) = NtfsVolume::open(volume_dev) else {
                continue;
            };
            if opened.boot.volume_serial != ctx.volume_serial {
                continue;
            }
            {
                let mut v = lock_writer(&job.volume);
                *v = Some(Arc::new(opened));
            }
            {
                let mut sp = lock_writer(&job.source_path);
                *sp = ctx.source_path.clone();
            }
            tracing::info!(
                scan_id = %job.scan_id,
                serial = ctx.volume_serial,
                "session source volume re-attached by identity"
            );
            return;
        }
        tracing::warn!(
            scan_id = %job.scan_id,
            serial = ctx.volume_serial,
            "session source volume not found — preview/recovery from this session will report the volume as unavailable"
        );
    }

    // ---- devices domain -------------------------------------------------

    pub fn list_devices(&self) -> IpcResult<Vec<Device>> {
        self.refresh_devices_if_needed()?;
        // The REAL hardware serial per device: the SMART identify
        // descriptor's serial (WMI MSStorageDriver_FDAP ::serial — query.rs
        // marks its provenance). No SMART row on this platform (or the
        // drive vanished between queries): the truthful empty string, not
        // a fabricated one. (T15 defect #10: serial was ALWAYS empty.)
        let smart_serials: std::collections::HashMap<String, String> =
            crate::health::device_serials();
        let inner = lock(&self.inner)?;
        Ok(inner
            .devices
            .iter()
            .map(|d| Device {
                id: d.id.clone(),
                kind: if d.id.starts_with("image:") {
                    "virtual"
                } else {
                    "internal"
                }
                .into(),
                model: d.model.clone(),
                label: d.label.clone(),
                serial: smart_serials.get(&d.id).cloned().unwrap_or_default(),
                capacity: {
                    let used: u64 = d.volumes.iter().filter_map(|v| v.used).sum();
                    let total = d.open.size();
                    Capacity {
                        total_bytes: total,
                        used_bytes: used,
                        free_bytes: total.saturating_sub(used),
                    }
                },
                status: "ok".into(),
                volumes: d
                    .volumes
                    .iter()
                    .map(|v| Volume {
                        id: v.id.clone(),
                        device_id: d.id.clone(),
                        label: v.label.clone(),
                        letter: None,
                        fs: v.fs.clone(),
                        capacity: {
                            let used = v.used.unwrap_or(0).min(v.size);
                            Capacity {
                                total_bytes: v.size,
                                used_bytes: used,
                                free_bytes: v.size - used,
                            }
                        },
                        status: "ok".into(),
                        quick_scan_available: v.fs == "ntfs",
                        sector_size: Some(d.sector),
                    })
                    .collect(),
                can_scan_whole_disk: true,
            })
            .collect())
    }

    pub fn get_device_info(&self, device_id: &str) -> IpcResult<Device> {
        self.list_devices()?
            .into_iter()
            .find(|d| d.id == device_id || d.volumes.iter().any(|v| v.id == device_id))
            .ok_or_else(|| IpcError::new("device-gone", "device not found"))
    }

    fn refresh_devices_if_needed(&self) -> IpcResult<()> {
        // Physical enumeration is cheap enough to redo per call on Windows;
        // on other platforms it is a no-op (empty set).
        self.refresh_devices()
    }

    // ---- scan domain ----------------------------------------------------

    /// Real directory listing for the folder picker: every directory
    /// directly under `parent_rel` (volume-relative, `/`-separated; "" = the
    /// volume root). Read live from the MFT directory tree — junk folders
    /// ($RECYCLE.BIN's internals, System Volume Information) stay listed:
    /// this is a path BROWSER, not the result stream's filtered view.
    /// Unknown/invalid parent → scan-scope-invalid (the same contract the
    /// scoped scan rejects with).
    pub fn list_volume_directories(
        &self,
        target_id: &str,
        parent_rel: &str,
    ) -> IpcResult<Vec<String>> {
        let (dev, volume, _, _) = self.find_volume(target_id)?;
        let parent = scope_rel(parent_rel);
        let tree = mft_directory_tree(&dev, volume.offset).ok_or_else(|| {
            IpcError::with_reason_key(
                "scan-scope-invalid",
                format!(
                    "cannot read the volume's directory tree on {}",
                    volume.label
                ),
                "errors.scanScopeInvalid",
            )
        })?;
        // Resolve the parent's record: root (5) for "".
        let parent_rec = if parent.is_empty() {
            5
        } else {
            tree.iter()
                .find(|(_rec, (p, name))| {
                    // cheap name filter first; full chain check on survivors
                    name.eq_ignore_ascii_case(parent.rsplit('/').next().unwrap_or(""))
                        && chain_matches(&tree, &parent, *p, name)
                })
                .map(|(rec, _)| *rec)
                .ok_or_else(|| {
                    IpcError::with_reason_key(
                        "scan-scope-invalid",
                        format!("folder {parent_rel} not found on {}", volume.label),
                        "errors.scanScopeInvalid",
                    )
                })?
        };
        // Children: parent_reference == parent_rec, name not junk-hidden
        // for browsing ($Recycle.Bin IS a browseable folder).
        let mut names: Vec<String> = tree
            .iter()
            .filter(|(_rec, (p, _name))| *p == parent_rec)
            .map(|(_rec, (_p, name))| name.clone())
            .collect();
        names.sort_by_cached_key(|a| a.to_lowercase());
        Ok(names)
    }

    pub fn start_scan(
        self: &Arc<Self>,
        params: ScanParams,
        extra_sink: Option<SharedScanSink>,
    ) -> IpcResult<String> {
        let (dev, volume, target_label, source_path) = self.find_volume(&params.target_id)?;
        // Folder-scoped scans: validate the scope against the volume's real
        // directory tree BEFORE spawning the walk — an unknown folder is the
        // contract's scan-scope-invalid error, not a silent full-volume scan
        // or an empty result that hides the mistake. Windows drive-letter
        // prefixes (C:\Users\...) are stripped to the volume-relative path
        // the tree keys on.
        if let Some(scope) = params.path_scope.as_deref().filter(|s| !s.is_empty()) {
            let rel = scope_rel(scope);
            if !directory_exists(&dev, volume.offset, &rel) {
                return Err(IpcError::with_reason_key(
                    "scan-scope-invalid",
                    format!("folder {scope} not found on {}", volume.label),
                    "errors.scanScopeInvalid",
                ));
            }
        }
        let scan_id = format!("scan-{}", uuid::Uuid::new_v4());
        let job = Arc::new(ScanJobHandle::new(&scan_id, params.clone(), target_label));
        {
            let mut sp = lock(&job.source_path)
                .map_err(|_| IpcError::new("unknown", "job lock poisoned"))?;
            *sp = source_path;
        }
        if let Some(sink) = extra_sink {
            job.add_sink(sink);
        }
        {
            let mut inner = lock(&self.inner)?;
            inner.scans.insert(scan_id.clone(), job.clone());
        }
        let state = Arc::downgrade(self);
        let job2 = job.clone();
        std::thread::spawn(move || {
            run_scan(state, job2, dev, volume);
        });
        Ok(scan_id)
    }

    pub fn get_scan_job(&self, scan_id: &str) -> IpcResult<Arc<ScanJobHandle>> {
        lock(&self.inner)?
            .scans
            .get(scan_id)
            .cloned()
            .ok_or_else(|| IpcError::new("scan-not-found", "scan not found"))
    }

    pub fn pause_scan(&self, scan_id: &str) -> IpcResult<()> {
        let job = self.get_scan_job(scan_id)?;
        let status = job.status();
        if status != "running" && status != "resuming" {
            return Err(IpcError::new("scan-not-running", "scan is not running"));
        }
        job.control.pause.store(true, Ordering::Relaxed);
        job.set_status("paused");
        job.broadcast_progress();
        Ok(())
    }

    pub fn resume_scan(&self, scan_id: &str) -> IpcResult<()> {
        let job = self.get_scan_job(scan_id)?;
        if job.status() != "paused" {
            return Err(IpcError::new("scan-not-paused", "scan is not paused"));
        }
        job.control.pause.store(false, Ordering::Relaxed);
        job.set_status("running");
        job.broadcast_progress();
        Ok(())
    }

    pub fn cancel_scan(&self, scan_id: &str) -> IpcResult<()> {
        let job = self.get_scan_job(scan_id)?;
        let status = job.status();
        if !matches!(
            status.as_str(),
            "running" | "paused" | "starting" | "resuming" | "pausing"
        ) {
            return Err(IpcError::new("scan-not-running", "scan is not running"));
        }
        job.control.cancel.store(true, Ordering::Relaxed);
        // Pause must not hold the loop against a cancel.
        job.control.pause.store(false, Ordering::Relaxed);
        Ok(())
    }

    pub fn get_scan_state(&self, scan_id: &str) -> IpcResult<ScanState> {
        let job = self.get_scan_job(scan_id)?;
        Ok(job.snapshot_state())
    }

    pub fn subscribe_scan(&self, scan_id: &str, sink: SharedScanSink) -> IpcResult<()> {
        let job = self.get_scan_job(scan_id)?;
        job.add_sink(sink);
        // Prime the fresh subscriber with the current snapshot.
        job.broadcast_progress();
        Ok(())
    }

    pub fn unsubscribe_scan(&self, scan_id: &str) -> IpcResult<()> {
        let job = self.get_scan_job(scan_id)?;
        job.clear_sinks();
        Ok(())
    }

    /// End a recovery progress subscription (the unsubscribe half of the
    /// subscribe/unsubscribe pair the contract documents — previously
    /// missing, so channel sinks were retained for the job's lifetime).
    pub fn unsubscribe_recovery(&self, job_id: &str) -> IpcResult<()> {
        let job = self.get_recovery_job(job_id)?;
        job.clear_sinks();
        Ok(())
    }

    /// Engine-computed selection statistics (exact count + bytes over the
    /// real node index) — see results::results_stats.
    pub fn get_results_stats(
        &self,
        scan_id: &str,
        selection: RecoverySelection,
    ) -> IpcResult<ResultsStats> {
        let job = self.get_scan_job(scan_id)?;
        crate::results::results_stats(&job, &selection)
    }

    // ---- sessions -------------------------------------------------------

    pub fn save_session(&self, scan_id: &str, path: Option<String>) -> IpcResult<SessionMeta> {
        let job = self.get_scan_job(scan_id)?;
        let label = job
            .volume
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|v| v.volume_label()))
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| job.target_label.clone());
        let file = path.map(PathBuf::from).unwrap_or_else(|| {
            self.sessions_dir
                .join(session_auto_name(&label, &now_iso8601()))
        });
        std::fs::create_dir_all(&self.sessions_dir)
            .map_err(|_| IpcError::new("unknown", "cannot create sessions directory"))?;
        let session = crate::state::SessionFile {
            version: 2,
            meta: SessionMeta {
                id: job.scan_id.clone(),
                file_name: file
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "session.rsf".into()),
                saved_at: now_iso8601(),
                target_label: job.target_label.clone(),
                files_found: job.dto_count() as u64,
                data_found_bytes: job.data_found_bytes(),
                completed: job.status() == "completed",
            },
            params: job.params.clone(),
            volume_context: job
                .volume_context
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .unwrap_or_default(),
            nodes: lock(&job.nodes)?.clone(),
            paths: lock(&job.paths)?.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&session)
            .map_err(|_| IpcError::new("session-corrupt", "session serialization failed"))?;
        std::fs::write(&file, bytes)
            .map_err(|_| IpcError::new("unknown", "cannot write session file"))?;
        Ok(session.meta)
    }

    pub fn load_session(self: &Arc<Self>, path: &str) -> IpcResult<String> {
        // Bare names resolve against the sessions directory (listSessions
        // exposes file names; the UI never holds absolute paths).
        let file = if path.contains('/') || path.contains('\\') {
            PathBuf::from(path)
        } else {
            self.sessions_dir.join(path)
        };
        let text = std::fs::read_to_string(&file)
            .map_err(|_| IpcError::new("session-not-found", "session file not found"))?;
        let session: SessionFile = serde_json::from_str(&text).map_err(|_| {
            IpcError::new(
                "session-corrupt",
                "session file is not a valid .rsf document",
            )
        })?;
        // v2 adds the volume-context record; v1 files still load (results
        // browsable) but carry no volume identity, so their volume is never
        // auto-attached — a documented incompatibility, not a silent
        // wrong-volume attach (the session rules forbid guessing).
        if session.version > 2 {
            return Err(IpcError::new(
                "session-corrupt",
                "unsupported session version",
            ));
        }
        let scan_id = format!("scan-{}", uuid::Uuid::new_v4());
        let job = Arc::new(ScanJobHandle::new(
            &scan_id,
            session.params.clone(),
            session.meta.target_label.clone(),
        ));
        {
            let mut nodes = lock(&job.nodes)?;
            *nodes = session.nodes;
            let mut dtos = lock(&job.dtos)?;
            *dtos = nodes
                .iter()
                .map(|n| {
                    crate::results::node_dto(
                        &scan_id,
                        n,
                        session.paths.get(&n.record).map(String::as_str),
                    )
                })
                .collect();
            let mut index = lock(&job.index)?;
            *index = dtos
                .iter()
                .enumerate()
                .map(|(i, d)| (d.id.clone(), i))
                .collect();
            let mut paths = lock(&job.paths)?;
            *paths = session.paths;
        }
        // Reference semantics (corpus rsf-format §5.5 / workflow §8): a
        // restored session re-materializes the tree AND recovery reads
        // through the re-opened volume — re-attach it by identity (v2 only).
        if session.version >= 2 && session.volume_context.volume_serial != 0 {
            self.attach_session_volume(&job, &session.volume_context);
        }
        {
            let mut ctx = lock(&job.volume_context)?;
            *ctx = Some(session.volume_context);
        }
        job.set_status("completed");
        job.set_stage("done");
        // Snapshot BEFORE taking the lock: snapshot_progress locks it too
        // (non-reentrant — this exact ordering deadlocked first).
        let snap = job
            .snapshot_progress()
            .overwrite_status_stage("completed", "done");
        {
            let mut p = lock(&job.progress)?;
            *p = snap;
        }
        let mut inner = lock(&self.inner)?;
        inner.scans.insert(scan_id.clone(), job);
        Ok(scan_id)
    }

    pub fn list_sessions(&self) -> IpcResult<Vec<SessionMeta>> {
        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&self.sessions_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) != Some("rsf") {
                    continue;
                }
                if let Ok(text) = std::fs::read_to_string(&p) {
                    if let Ok(session) = serde_json::from_str::<SessionFile>(&text) {
                        out.push(SessionMeta {
                            id: session.meta.id,
                            file_name: e.file_name().to_string_lossy().to_string(),
                            ..session.meta
                        });
                    }
                }
            }
        }
        out.sort_by(|a, b| b.saved_at.cmp(&a.saved_at));
        Ok(out)
    }

    pub fn get_session_meta(&self, path: &str) -> IpcResult<SessionMeta> {
        // Bare names resolve against the sessions directory — the same rule
        // load_session applies (listSessions exposes file names; the UI never
        // holds absolute paths). The two used to disagree; one rule now.
        let file = if path.contains('/') || path.contains('\\') {
            PathBuf::from(path)
        } else {
            self.sessions_dir.join(path)
        };
        let text = std::fs::read_to_string(&file)
            .map_err(|_| IpcError::new("session-not-found", "session file not found"))?;
        let session: SessionFile = serde_json::from_str(&text).map_err(|_| {
            IpcError::new(
                "session-corrupt",
                "session file is not a valid .rsf document",
            )
        })?;
        Ok(session.meta)
    }

    // ---- recovery domain (delegated to results.rs state) ----------------

    pub fn get_recovery_job(&self, job_id: &str) -> IpcResult<Arc<RecoveryJobHandle>> {
        lock(&self.inner)?
            .recoveries
            .get(job_id)
            .cloned()
            .ok_or_else(|| IpcError::new("unknown", "recovery job not found"))
    }

    pub fn insert_recovery(&self, handle: Arc<RecoveryJobHandle>) {
        lock(&self.inner)
            .expect("state lock")
            .recoveries
            .insert(handle.job_id.clone(), handle);
    }
}

// ---- session file format -------------------------------------------------

/// Volume identity + partition context persisted in a v2 `.rsf` — the
/// semantic alignment to the reference's records 2 + 3 (corpus
/// rsf-format--scan-session.md §2.2: record 2 = volume identity + stats,
/// record 3 = partition context incl. the 512-byte boot-sector snapshot).
/// It is what lets `load_session` re-open the source volume by identity
/// instead of an unstable enumeration index, and what the volume-match
/// check verifies against (the serial; the boot snapshot preserves the
/// disk-identity bytes the way the reference's record 3 does).
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
pub struct VolumeContext {
    /// Source device path (e.g. `\\.\PhysicalDrive0` or the image path).
    #[serde(default)]
    pub source_path: String,
    /// Partition offset/size the volume device windows (0/whole for
    /// whole-disk volumes).
    #[serde(default)]
    pub offset_bytes: u64,
    #[serde(default)]
    pub size_bytes: u64,
    /// Geometry: logical sector size + cluster size.
    #[serde(default)]
    pub sector_size: u32,
    #[serde(default)]
    pub cluster_size: u32,
    /// The NTFS volume serial (boot sector +0x48) — the identity a loaded
    /// session must match before its volume is re-attached.
    #[serde(default)]
    pub volume_serial: u64,
    /// The 512-byte boot-sector snapshot (reference record 3). `None` when
    /// the snapshot read failed — an honest absence, never a fabricated one.
    #[serde(default)]
    pub boot_sector: Option<Vec<u8>>,
}

/// The `.rsf` session document (versioned; written by `save_session`).
///
/// Casing note (intentional, audit N-13): `meta` and `params` are bridge DTOs
/// and serialize camelCase; `nodes` are the engine's `FileNode`s and keep
/// their snake_case field names. The document mixes the two serde domains on
/// purpose — version 1 shipped that way, it round-trips through the same
/// types, and the format is frozen (`SessionFile` is a persisted format:
/// casing changes are format changes, and the session rules forbid those).
/// New fields follow their owning type's domain.
///
/// Version 2 (wiring session, 2026-12-02) adds `volume_context` — reference
/// records 2+3 semantics. v1 files deserialize with the default context and
/// load exactly as before (results browsable; volume NOT auto-attached
/// because v1 carries no identity to verify against — documented, never a
/// silent wrong-volume attach).
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SessionFile {
    pub version: u32,
    pub meta: SessionMeta,
    pub params: ScanParams,
    #[serde(default)]
    pub volume_context: VolumeContext,
    pub nodes: Vec<FileNode>,
    pub paths: BTreeMap<u64, String>,
}

/// Reference-aligned auto-save name: `auto_<volume>_<MM>_<DD>_<HH>_<MM>_<SS>.rsf`
/// (corpus rsf-format--scan-session.md §5.5, FUN_140273940 enumerates exactly
/// this shape). The volume part is the real volume label when the volume
/// carries one, else the scan's target label; sanitized per FUN_140286930
/// (`/ * : ? " < > |` → `_`). Divergence (documented): the clock is UTC —
/// the reference uses local SYSTEMTIME; `list_sessions` sorts by the
/// embedded `savedAt` timestamp, so the filename clock is presentation only.
fn session_auto_name(label: &str, now: &str) -> String {
    const SANITIZED: &[char] = &['/', '*', ':', '?', '"', '<', '>', '|'];
    let volume: String = label
        .chars()
        .map(|c| if SANITIZED.contains(&c) { '_' } else { c })
        .collect();
    // now is this crate's own ISO-8601 UTC output: YYYY-MM-DDTHH:MM:SS.mmmZ
    let (date, time) = now.split_once('T').unwrap_or((now, ""));
    let month_day = date.get(5..10).map(|s| s.replace('-', "_"));
    let hhmmss = time.get(0..8).map(|s| s.replace(':', "_"));
    format!(
        "auto_{}_{}.rsf",
        volume,
        match (month_day, hhmmss) {
            (Some(md), Some(h)) => format!("{md}_{h}"),
            _ => now.replace([':', '-', 'T', '.'], "").replace('Z', ""),
        }
    )
}

// ---- scan job -------------------------------------------------------------

pub struct ScanJobHandle {
    pub scan_id: String,
    pub params: ScanParams,
    pub target_label: String,
    pub control: Arc<ScanControl>,
    status: Mutex<String>,
    stage: Mutex<String>,
    started_at: String,
    completed_at: Mutex<Option<String>>,
    pub progress: Mutex<ScanProgressEvent>,
    failure: Mutex<Option<FailureInfo>>,
    pub nodes: Mutex<Vec<FileNode>>,
    pub dtos: Mutex<Vec<ResultNode>>,
    pub paths: Mutex<BTreeMap<u64, String>>,
    pub index: Mutex<BTreeMap<String, usize>>,
    /// The open source volume, kept for preview + recovery after the scan.
    pub volume: Mutex<Option<Arc<NtfsVolume>>>,
    /// Persisted volume identity + boot snapshot (the .rsf v2 record;
    /// captured at scan time, restored at load time).
    pub volume_context: Mutex<Option<VolumeContext>>,
    /// Source device path (overlap guard for recovery destinations).
    source_path: Mutex<String>,
    sinks: Mutex<Vec<Weak<dyn ScanProgressSink>>>,
    pub summary: Mutex<ScanSummary>,
}

impl ScanJobHandle {
    fn new(scan_id: &str, params: ScanParams, target_label: String) -> Self {
        Self {
            scan_id: scan_id.to_string(),
            progress: Mutex::new(ScanProgressEvent {
                scan_id: scan_id.to_string(),
                status: "starting".into(),
                stage: "volume-analysis".into(),
                stage_progress: 0.0,
                overall_progress: 0.0,
                bytes_scanned: 0,
                bytes_total: 0,
                files_found: 0,
                data_found_bytes: 0,
                errors: 0,
                bad_sector_map: Vec::new(),
                eta_seconds: None,
                throughput_bytes_per_second: 0.0,
                recoverable_during_scan: true,
                device_connected: true,
                current_path: None,
            }),
            params,
            target_label,
            control: Arc::new(ScanControl::new()),
            status: Mutex::new("starting".into()),
            stage: Mutex::new("volume-analysis".into()),
            started_at: now_iso8601(),
            completed_at: Mutex::new(None),
            failure: Mutex::new(None),
            nodes: Mutex::new(Vec::new()),
            dtos: Mutex::new(Vec::new()),
            paths: Mutex::new(BTreeMap::new()),
            index: Mutex::new(BTreeMap::new()),
            volume: Mutex::new(None),
            volume_context: Mutex::new(None),
            source_path: Mutex::new(String::new()),
            sinks: Mutex::new(Vec::new()),
            summary: Mutex::new(ScanSummary::default()),
        }
    }

    pub fn source_path(&self) -> Option<String> {
        let p = lock(&self.source_path).ok()?.clone();
        if p.is_empty() {
            None
        } else {
            Some(p)
        }
    }

    pub fn status(&self) -> String {
        lock(&self.status)
            .map(|s| s.clone())
            .unwrap_or_else(|_| "unknown".into())
    }

    fn set_status(&self, status: &str) {
        if let Ok(mut s) = self.status.lock() {
            *s = status.to_string();
        }
        if let Ok(mut p) = self.progress.lock() {
            p.status = status.to_string();
        }
    }

    fn set_stage(&self, stage: &str) {
        if let Ok(mut s) = self.stage.lock() {
            *s = stage.to_string();
        }
        if let Ok(mut p) = self.progress.lock() {
            p.stage = stage.to_string();
            p.stage_progress = 0.0;
        }
    }

    fn add_sink(&self, sink: SharedScanSink) {
        lock_writer(&self.sinks).push(Arc::downgrade(&sink));
    }

    fn clear_sinks(&self) {
        lock_writer(&self.sinks).clear();
    }

    fn broadcast_progress(&self) {
        let event = self.snapshot_progress();
        // Snapshot the live sinks under the lock, send OUTSIDE it: a slow
        // or wedged subscriber must never stall scan control
        // (pause/resume/subscribe) — AUDIT-QUALITY class 10.
        let live: Vec<Arc<dyn ScanProgressSink>> = {
            let mut sinks = lock_writer(&self.sinks);
            sinks.retain(|w| w.upgrade().is_some());
            sinks.iter().filter_map(Weak::upgrade).collect()
        };
        for sink in &live {
            sink.send(&event);
        }
    }

    fn snapshot_progress(&self) -> ScanProgressEvent {
        lock(&self.progress)
            .map(|p| p.clone())
            .unwrap_or_else(|_| ScanProgressEvent {
                scan_id: self.scan_id.clone(),
                status: "failed".into(),
                stage: "done".into(),
                stage_progress: 0.0,
                overall_progress: 0.0,
                bytes_scanned: 0,
                bytes_total: 0,
                files_found: 0,
                data_found_bytes: 0,
                errors: 0,
                bad_sector_map: Vec::new(),
                eta_seconds: None,
                throughput_bytes_per_second: 0.0,
                recoverable_during_scan: true,
                device_connected: true,
                current_path: None,
            })
    }

    fn dto_count(&self) -> usize {
        lock(&self.dtos).map(|d| d.len()).unwrap_or(0)
    }

    fn data_found_bytes(&self) -> u64 {
        lock(&self.dtos)
            .map(|d| {
                d.iter()
                    .filter(|n| n.kind == "file")
                    .map(|n| n.size_bytes)
                    .sum()
            })
            .unwrap_or(0)
    }

    fn snapshot_state(&self) -> ScanState {
        ScanState {
            scan_id: self.scan_id.clone(),
            params: self.params.clone(),
            target_label: self.target_label.clone(),
            status: self.status(),
            started_at: self.started_at.clone(),
            completed_at: lock(&self.completed_at).ok().and_then(|c| c.clone()),
            progress: self.snapshot_progress(),
            failure: lock(&self.failure).ok().and_then(|f| f.clone()),
        }
    }
}

impl ScanProgressEvent {
    fn overwrite_status_stage(mut self, status: &str, stage: &str) -> Self {
        self.status = status.to_string();
        self.stage = stage.to_string();
        self
    }
}

// ---- scan thread ----------------------------------------------------------

/// Normalize a user-supplied path scope to the volume-relative, `/`-separated
/// form the tree keys on: strip a Windows drive-letter prefix (`C:`), leading
/// separators, and trailing separators; unify slashes. Shared by the
/// start_scan validator and the run_scan tree filter so both compare the
/// same string.
fn scope_rel(scope: &str) -> String {
    let s = scope.trim_start_matches(['/', '\\']);
    let s = s
        .split_once(':')
        .map(|(_, rest)| rest.trim_start_matches(['/', '\\']))
        .unwrap_or(s);
    s.replace('\\', "/").trim_end_matches('/').to_string()
}

/// Does `rel` (a `/`-separated, volume-relative directory path like
/// `Users/Documents`) name a real directory on the NTFS volume at
/// `offset`? Resolves through the real MFT: walk every record, keep
/// directory nodes, index record → (parent, name), then resolve the chain
/// from the root and compare. Deleted directories count — a scoped scan
/// of a deleted tree is a legitimate recovery target. Errors reading the
/// volume structure mean "cannot verify" → not found (the caller surfaces
/// scan-scope-invalid; never a silent full-volume fallback).
fn directory_exists(
    dev: &Arc<dyn diskwizard_core::device::Device>,
    offset: u64,
    rel: &str,
) -> bool {
    mft_directory_tree(dev, offset)
        .map(|tree| tree_contains(&tree, rel))
        .unwrap_or(false)
}

/// The volume's directory index from the real MFT: record → (parent
/// record, display name) for every parseable directory node (live and
/// deleted). One walk serves both the scope validator and the folder
/// picker's directory listing.
fn mft_directory_tree(
    dev: &Arc<dyn diskwizard_core::device::Device>,
    offset: u64,
) -> Option<BTreeMap<u64, (u64, String)>> {
    use diskwizard_core::ntfs::attribute;
    use diskwizard_core::ntfs::filename;
    use diskwizard_core::ntfs::record;
    use diskwizard_core::ntfs::NtfsVolume;

    let volume_dev: Arc<dyn diskwizard_core::device::Device> =
        Arc::new(OffsetDevice::new(dev.clone(), offset, u64::MAX));
    let ntfs = NtfsVolume::open(volume_dev).ok()?;
    let mut dirs: BTreeMap<u64, (u64, String)> = BTreeMap::new();
    let mut buf: Vec<u8> = Vec::new();
    for n in 0..ntfs.mft.total_records {
        if ntfs
            .mft
            .read_record_with_mirr(&*ntfs.device, n, &mut buf)
            .is_err()
        {
            continue;
        }
        if buf.len() >= 16 && buf[..16].iter().all(|&b| b == 0) {
            continue; // unused slot
        }
        if record::validate_and_fixup(&mut buf, ntfs.boot.bytes_per_sector).is_err() {
            continue; // torn/corrupt — not a usable directory
        }
        let hdr = match record::parse_header(&buf) {
            Ok(h) => h,
            Err(_) => continue,
        };
        if !hdr.is_directory {
            continue;
        }
        let attrs = match attribute::iterate(
            &buf,
            hdr.attributes_offset as usize,
            hdr.used_size as usize,
        ) {
            Ok(a) => a,
            Err(_) => continue,
        };
        let mut names: Vec<filename::FileName> = Vec::new();
        for a in &attrs {
            if a.attr_type == attribute::ATTR_FILE_NAME {
                if let attribute::AttrData::Resident(r) = &a.data {
                    if let Ok(f) = filename::parse(
                        &buf[r.content_offset..r.content_offset + r.content_len as usize],
                    ) {
                        names.push(f);
                    }
                }
            }
        }
        let best = match filename::choose(&names) {
            Some(b) => b,
            None => continue,
        };
        let parent = diskwizard_core::ntfs::record_number(best.parent_reference);
        dirs.insert(n, (parent, best.name.clone()));
    }
    Some(dirs)
}

/// Does the directory `tree` (record → (parent, name)) contain a node whose
/// volume-relative path equals `rel` (case-insensitive, `/`-separated)?
fn tree_contains(tree: &BTreeMap<u64, (u64, String)>, rel: &str) -> bool {
    let wanted: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    let [.., last] = wanted.as_slice() else {
        return false;
    };
    let last = *last;
    for (parent, name) in tree.values() {
        if !name.eq_ignore_ascii_case(last) {
            continue;
        }
        if chain_matches(tree, &rel_join(&wanted), *parent, name) {
            return true;
        }
    }
    false
}

/// The full chain check: does the node (parent record + name) sit at
/// `path` (case-insensitive, `/`-separated, volume-relative)? The node's
/// own name matches `wanted[last]`; each remaining segment is matched
/// walking parent records upward; the topmost parent must be ROOT (5).
fn chain_matches(tree: &BTreeMap<u64, (u64, String)>, path: &str, parent: u64, name: &str) -> bool {
    let wanted: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if wanted.is_empty() {
        return false;
    }
    if !name.eq_ignore_ascii_case(wanted[wanted.len() - 1]) {
        return false;
    }
    let mut cursor_parent = parent;
    // Walk the segments ABOVE the node's own, from nearest ancestor up.
    for seg in wanted[..wanted.len() - 1].iter().rev() {
        let Some((gp, pname)) = tree.get(&cursor_parent) else {
            return false;
        };
        if !pname.eq_ignore_ascii_case(seg) {
            return false;
        }
        cursor_parent = *gp;
    }
    cursor_parent == 5
}

fn rel_join(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("/")
}

fn run_scan(
    state: Weak<AppState>,
    job: Arc<ScanJobHandle>,
    dev: Arc<dyn diskwizard_core::device::Device>,
    volume: RegisteredVolume,
) {
    let scan_id = job.scan_id.clone();
    let record_size_hint = 1024u64;
    let bytes_total_hint = volume.size;
    {
        let mut p = lock_writer(&job.progress);
        p.bytes_total = bytes_total_hint;
    }
    job.set_status("running");
    job.set_stage("volume-analysis");
    job.broadcast_progress();

    let volume_dev: Arc<dyn diskwizard_core::device::Device> =
        Arc::new(OffsetDevice::new(dev.clone(), volume.offset, volume.size));
    let snapshot_dev = volume_dev.clone();
    let ntfs = match NtfsVolume::open(volume_dev) {
        Ok(v) => Arc::new(v),
        Err(e) => {
            scan_failed(&job, "cannot open NTFS volume", e);
            return;
        }
    };
    // Keep the volume open for preview + recovery once the scan completes.
    {
        let mut v = lock_writer(&job.volume);
        *v = Some(ntfs.clone());
    }
    // Capture the volume identity + partition context + boot-sector snapshot
    // for the .rsf (reference records 2+3 semantics). The snapshot is the
    // actual boot sector just parsed — re-read from the volume device; a
    // failed snapshot read stays None (honest absence). 512 bytes: the
    // reference's record-3 snapshot size (a 4Kn sector truncates to the BPB
    // region the parser consumes).
    {
        let mut sector = vec![0u8; ntfs.boot.bytes_per_sector as usize];
        let snapshot = match snapshot_dev.read_at(0, &mut sector) {
            Ok(()) => Some(sector[..512.min(sector.len())].to_vec()),
            Err(e) => {
                tracing::warn!(error = %e, "boot-sector snapshot read failed");
                None
            }
        };
        let ctx = VolumeContext {
            source_path: job.source_path().unwrap_or_default(),
            offset_bytes: volume.offset,
            size_bytes: volume.size,
            sector_size: ntfs.boot.bytes_per_sector as u32,
            cluster_size: ntfs.boot.cluster_size as u32,
            volume_serial: ntfs.boot.volume_serial,
            boot_sector: snapshot,
        };
        let mut c = lock_writer(&job.volume_context);
        *c = Some(ctx);
    }
    {
        let mut p = lock_writer(&job.progress);
        p.stage_progress = 1.0;
        p.overall_progress = 0.04;
        p.bytes_total = ntfs.boot.total_sectors * ntfs.boot.bytes_per_sector as u64;
    }
    job.set_stage("quick-index");
    job.broadcast_progress();

    // The real MFT walk. Stage weights: volume-analysis 0.04, quick-index
    // 0.80 (the MFT walk is the bulk of real work; the reference's
    // deep-walk/carve stages are deferred — docs/ROADMAP.md), tree-build 0.16.
    let control = job.control.clone();
    let scan_started = Instant::now();
    // Parent-directory path cache: resolved incrementally as directories
    // stream past (root record's path is ""). A file's current path is its
    // parent's path + name when the parent is already seen, else honestly
    // None (was: always the bare node name).
    let mut dir_paths: BTreeMap<u64, String> = BTreeMap::new();
    let mut on_node = |node: FileNode| {
        let mut dtos = lock_writer(&job.dtos);
        let mut nodes = lock_writer(&job.nodes);
        let mut index = lock_writer(&job.index);
        let mut p = lock_writer(&job.progress);
        nodes.push(node.clone());
        let dto = crate::results::node_dto(&scan_id, &node, None);
        index.insert(dto.id.clone(), dtos.len());
        p.files_found += 1;
        if !node.is_directory {
            p.data_found_bytes += node.size;
        }
        // Real current-path: resolved from the parent cache when the
        // parent is known; honest None otherwise (was: always the bare
        // name — the T10 finding).
        let base = if node.record == diskwizard_core::ntfs::ROOT_RECORD {
            Some(String::new())
        } else {
            dir_paths.get(&node.parent_record).cloned()
        };
        let resolved = base.map(|p| {
            if p.is_empty() {
                node.name.clone()
            } else {
                format!("{p}/{}", node.name)
            }
        });
        if node.is_directory {
            if let Some(p) = &resolved {
                dir_paths.insert(node.record, p.clone());
            }
        }
        p.current_path = resolved;
        p.throughput_bytes_per_second =
            p.bytes_scanned as f64 / scan_started.elapsed().as_secs_f64().max(0.001);
        dtos.push(dto);
    };
    let mut on_progress = |ev: diskwizard_core::scan::ScanProgress| {
        let mut p = lock_writer(&job.progress);
        p.stage_progress = ev.fraction.clamp(0.0, 1.0);
        p.overall_progress = (0.04 + 0.80 * ev.fraction).clamp(0.0, 0.84);
        p.bytes_scanned = ev.records_done * record_size_hint;
        let elapsed = scan_started.elapsed().as_secs_f64();
        if elapsed > 0.05 && ev.fraction > 0.02 {
            let remaining = 1.0 - ev.fraction;
            p.eta_seconds = Some((elapsed / ev.fraction) * remaining);
        }
        drop(p);
        job.broadcast_progress();
    };
    let mut cbs = ScanCallbacks {
        on_node: &mut on_node,
        on_progress: &mut on_progress,
    };
    let summary = match quick_scan(&ntfs, &control, &mut cbs) {
        Ok(s) => s,
        Err(e) => {
            scan_failed(&job, "MFT walk failed", e);
            return;
        }
    };
    {
        let mut s = lock_writer(&job.summary);
        *s = summary;
        let mut p = lock_writer(&job.progress);
        p.errors = s.corrupt + s.torn;
        p.bytes_scanned = p.bytes_total;
    }
    if job.control.cancel.load(Ordering::Relaxed) {
        finish_scan(state, job, "cancelled", ntfs);
        return;
    }

    // Tree build: reconstruct paths, attach them to the node index.
    job.set_stage("tree-build");
    job.broadcast_progress();
    let (entries, _stats) = {
        let nodes = lock_writer(&job.nodes).clone();
        build_paths(nodes)
    };
    // Path scope (the UI's folder-scoped scans — choose-folder, Desktop,
    // Documents shortcuts): keep only entries at/under the scope prefix so
    // results + totals reflect the scanned folder, not the whole volume.
    // The scope is validated against the real tree BEFORE the scan starts
    // (start_scan → validate_path_scope) — a scope that survives here but
    // matches nothing yields the honest empty result, not an error.
    // scope_rel: same normalization as the validator (drive-letter prefix
    // stripped, backslashes → /, no trailing /) so both compare on the
    // volume-relative path form the tree keys on.
    let scoped = matches!(&job.params.path_scope, Some(s) if !s.is_empty());
    let entries = match &job.params.path_scope {
        Some(scope) if !scope.is_empty() => {
            let scope = scope_rel(scope);
            entries
                .into_iter()
                .filter(|e| {
                    let p = e.path.trim_start_matches('/');
                    p == scope || p.starts_with(&format!("{scope}/"))
                })
                .collect::<Vec<_>>()
        }
        _ => entries,
    };
    // The dedicated recycle flow (scan/recycle.rs — the D19 follow-up):
    // restore the original name onto each `$R` twin from its paired `$I`
    // stream, then drop the consumed `$I` records (the reference's
    // consuming dedup, FUN_1800362f0 @ decompile :43170).
    let (entries, _rstats, consumed) =
        diskwizard_core::scan::recycle::apply_recycle_flow(&ntfs, entries);
    {
        let mut paths = lock_writer(&job.paths);
        for e in &entries {
            paths.insert(e.node.record, e.path.clone());
        }
        let map = paths.clone();
        let renamed: HashMap<u64, &diskwizard_core::scan::PathEntry> = entries
            .iter()
            .filter(|e| e.node.recycled)
            .map(|e| (e.node.record, e))
            .collect();
        // dtos and nodes are parallel vectors (same push order in the walk).
        let mut nodes = lock_writer(&job.nodes);
        let mut dtos = lock_writer(&job.dtos);
        for (d, n) in dtos.iter_mut().zip(nodes.iter_mut()) {
            if let Some(path) = map.get(&n.record) {
                d.path = Some(path.clone());
            }
            // The restored name lands on the $R twin's node + dto, with
            // the recycle origin flagged (the reference's node+0x74 |= 4).
            if let Some(e) = renamed.get(&n.record) {
                n.name = e.node.name.clone();
                d.name = e.node.name.clone();
                d.attributes
                    .insert("recycled".to_string(), "true".to_string());
            }
        }
        if !consumed.is_empty() {
            // Drop the consumed $I records (dtos + node store) and rebuild
            // the id→position index over the surviving dtos.
            let mut i = 0;
            while i < dtos.len() {
                if nodes.get(i).is_some_and(|n| consumed.contains(&n.record)) {
                    dtos.remove(i);
                    nodes.remove(i);
                    continue;
                }
                i += 1;
            }
        }
        if scoped {
            // Folder-scoped scan: drop dtos outside the scope (they kept no
            // path — the scope filter ran over tree entries only). Totals
            // and counts must reflect the scanned folder, not the volume.
            let mut i = 0;
            while i < dtos.len() {
                if nodes.get(i).is_none_or(|n| !map.contains_key(&n.record)) {
                    dtos.remove(i);
                    nodes.remove(i);
                    continue;
                }
                i += 1;
            }
        }
        if !consumed.is_empty() || scoped {
            let mut index = lock_writer(&job.index);
            index.clear();
            for (i, d) in dtos.iter().enumerate() {
                index.insert(d.id.clone(), i);
            }
        }
    }
    finish_scan(state, job, "completed", ntfs);
}

fn scan_failed(job: &Arc<ScanJobHandle>, context: &str, error: diskwizard_core::Error) {
    // The failure reason must reach the UI: machine code mapped per engine
    // variant + the full human message. (AUDIT-QUALITY B-1: this used to
    // hardcode code "unknown" and discard the message entirely.)
    let ipc = IpcError::from(error);
    job.set_stage("done");
    {
        let mut f = lock_writer(&job.failure);
        *f = Some(FailureInfo {
            code: ipc.code.clone(),
            reason_key: ipc.reason_key.clone(),
            message: Some(format!("{context}: {ipc}")),
        });
    }
    job.set_status("failed");
    let mut p = lock_writer(&job.progress);
    p.current_path = None;
    job.broadcast_progress();
}

fn finish_scan(
    state: Weak<AppState>,
    job: Arc<ScanJobHandle>,
    status: &str,
    _volume: Arc<NtfsVolume>,
) {
    job.set_stage("done");
    {
        let mut p = lock_writer(&job.progress);
        p.stage_progress = 1.0;
        p.overall_progress = 1.0;
        p.eta_seconds = None;
        p.current_path = None;
    }
    {
        *lock_writer(&job.completed_at) = Some(now_iso8601());
    }
    job.set_status(status);
    job.broadcast_progress();
    // Auto-save the completed (or cancelled, partial) session.
    if let Some(app) = state.upgrade() {
        let _ = app.save_session(&job.scan_id, None);
    }
}

// ---- system / repair ------------------------------------------------------

/// Real free-space query for a path (Windows); None elsewhere (honest).
pub fn system_free_bytes(path: &str) -> Option<u64> {
    #[cfg(windows)]
    {
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut free: u64 = 0;
        let mut total: u64 = 0;
        let mut avail: u64 = 0;
        // SAFETY: `wide` is a valid NUL-terminated UTF-16 string and outlives
        // the call (owned by this scope); the three out-params are valid
        // u64 slots the call may write. All arguments are documented as
        // optional pointers — Some(...) passes our slots, None means "not
        // retrieved". On failure none of the slots are trusted.
        unsafe {
            if windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                windows::core::PCWSTR(wide.as_ptr()),
                Some(&mut avail),
                Some(&mut total),
                Some(&mut free),
            )
            .is_ok()
            {
                // `free` (lpFreeBytesAvailableToCaller) is the CALLER's
                // quota-limited free space; `avail` is the volume's. Use the
                // volume's — recovery does not run under a quota.
                return Some(free);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// Folder-picker backend: real directory listing over a registered device's
/// volume (state.list_volume_directories wrapped for the free-function style
/// the shell commands use).
pub fn list_volume_directories(
    state: &AppState,
    target_id: &str,
    parent_rel: &str,
) -> IpcResult<Vec<String>> {
    state.list_volume_directories(target_id, parent_rel)
}

/// Real mount points (Windows drive letters + real free/total bytes);
/// empty elsewhere — never a simulated list.
pub fn list_mount_points() -> Vec<MountPoint> {
    #[cfg(windows)]
    {
        let mut out = Vec::new();
        // SAFETY: no arguments; returns a DWORD bitmask of drive letters
        // (bit 0 = A:, ...). Zero means the call FAILED (GetLogicalDrives
        // docs: "If the function fails, the return value is zero") — a
        // system with no drives does not exist on Windows (it always has at
        // least the system drive), so zero is failure, never a valid empty
        // list. AUDIT-WINDOWS-API D4: this was previously unchecked and a
        // failure rendered as "no mount points" without a trace.
        let mask = unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() };
        if mask == 0 {
            tracing::warn!("GetLogicalDrives failed — reporting no mount points (unknown cause)");
            return out;
        }
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = char::from(b'A' + i as u8);
            let root = format!("{letter}:\\");
            let free = system_free_bytes(&root).unwrap_or(0);
            let total = {
                let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
                let mut free = 0u64;
                let mut total = 0u64;
                let mut avail = 0u64;
                unsafe {
                    if windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                        windows::core::PCWSTR(wide.as_ptr()),
                        Some(&mut avail),
                        Some(&mut total),
                        Some(&mut free),
                    )
                    .is_ok()
                    {
                        total
                    } else {
                        0
                    }
                }
            };
            out.push(MountPoint {
                id: format!("mount:{letter}"),
                label: root.clone(),
                path: root,
                free_bytes: free,
                total_bytes: total,
            });
        }
        out
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Open a path with the OS shell (Windows explorer); honest not-available
/// elsewhere.
pub fn open_path(path: &str) -> IpcResult<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| IpcError::new("unknown", format!("cannot open path: {e}")))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err(IpcError::not_available(
            "openPath is a Windows-shell capability",
        ))
    }
}

/// Real repair dry-run, reference-derived: RawFixer's strict DBR validator,
/// CCheckNTFSVolume's 6-step check, the CheckMFT re-derivation, and the
/// backup-DBR probe at the $Bitmap-re-derived last sector
/// (worklog/REF-VOLUME-CHECK.md; the port notes the contract-kind mapping).
/// The WRITE path (apply/undo = FixFromDBR/UpdateDBR/Undo) is deliberately
/// deferred — the engine never writes to a scanned source
/// (docs/ROADMAP.md: precise scope).
pub fn dry_run_repair(state: &AppState, device_id: &str) -> IpcResult<RepairDryRun> {
    use diskwizard_core::ntfs::volume_check as vc;

    let (dev, volume, _, _) = state.find_volume(device_id)?;
    let offset = volume.offset;
    let partition_sectors = volume.size / 512;
    let mut findings = Vec::new();
    let mut boot = vec![0u8; 512];
    dev.read_at(offset, &mut boot).map_err(IpcError::from)?;
    // RawFixer's strict DBR validator (FUN_1800637c0 @ R :68170-68246).
    let strict = vc::strict_dbr_validate(&boot).err();
    if let Some(e) = strict {
        findings.push(RepairFinding {
            id: "boot".into(),
            kind: "boot-sector-mismatch".into(),
            where_: format!("LBA 0 ({e})"),
            description_key: "repair.bootSectorMismatch".into(),
            fixable: false,
            severity: "critical".into(),
        });
        // The BPB is structurally broken: the volume cannot be opened for
        // the deep checks — the finding list is the honest report (the
        // reference's CheckDBR damaged verdict short-circuits the same
        // way, FUN_180062330 @ R :67391-67504).
        return Ok(RepairDryRun {
            device_id: device_id.to_string(),
            findings,
            can_apply: false,
        });
    }
    // The loose recognizer gate (CNtfsVolume::IsNtfsPartition): if even the
    // loose triple fails, the deeper checks cannot run — report and stop.
    if !vc::loose_ntfs_recognize(&boot) && strict.is_none() {
        // Recognized at scan time (the volume is registered) but the triple
        // no longer holds — treat as the boot finding rather than silence.
        findings.push(RepairFinding {
            id: "boot-loose".into(),
            kind: "boot-sector-mismatch".into(),
            where_: "LBA 0 (OEM/geometry triple)".into(),
            description_key: "repair.bootSectorMismatch".into(),
            fixable: false,
            severity: "critical".into(),
        });
        return Ok(RepairDryRun {
            device_id: device_id.to_string(),
            findings,
            can_apply: false,
        });
    }
    // Open the volume at the partition offset for the deep checks. A
    // boot-level-passed volume that still fails to bootstrap reports the
    // $MFT-record finding (the 0x1008 class) instead of an error — a
    // repair report must carry the verdict, not fail on it.
    let vol = match NtfsVolume::open(Arc::new(OffsetDevice::new(
        dev.clone(),
        offset,
        volume.size,
    ))) {
        Ok(v) => v,
        Err(_) => {
            findings.push(RepairFinding {
                id: "mft0".into(),
                kind: "mft-record-error".into(),
                where_: "MFT record 0 (bootstrap)".into(),
                description_key: "repair.mftRecordError".into(),
                fixable: false,
                severity: "critical".into(),
            });
            return Ok(RepairDryRun {
                device_id: device_id.to_string(),
                findings,
                can_apply: false,
            });
        }
    };
    // The 6-step check (FUN_1800045a0 @ F :2758-3049) — the reference's
    // error codes mapped onto the contract's finding kinds.
    for code in vc::check_volume(&vol, partition_sectors) {
        let (id, kind, where_, description_key, severity) = match code {
            vc::VolumeCheckCode::SizeMismatch => (
                "size",
                "boot-sector-mismatch",
                "total sectors @0x28",
                "repair.bootSectorMismatch",
                "warning",
            ),
            vc::VolumeCheckCode::MftRecord => (
                "mft0",
                "mft-record-error",
                "MFT record 0",
                "repair.mftRecordError",
                "critical",
            ),
            vc::VolumeCheckCode::MftMirror => (
                "mirr",
                "mft-record-error",
                "$MFTMirr first record",
                "repair.mftRecordError",
                "warning",
            ),
            vc::VolumeCheckCode::Bitmap => (
                "bitmap",
                "mft-record-error",
                "$Bitmap",
                "repair.mftRecordError",
                "warning",
            ),
        };
        findings.push(RepairFinding {
            id: id.into(),
            kind: kind.into(),
            where_: where_.into(),
            description_key: description_key.into(),
            fixable: false,
            severity: severity.into(),
        });
    }
    // The CheckMFT re-derivation (FUN_180062bd0 @ R :67742-67966): the
    // root-dir verdict is part of the assessment.
    let assessment = vc::check_mft_assessment(&vol);
    if !assessment.root_dir_ok {
        findings.push(RepairFinding {
            id: "root".into(),
            kind: "mft-record-error".into(),
            where_: "MFT record 5".into(),
            description_key: "repair.mftRecordError".into(),
            fixable: false,
            severity: "critical".into(),
        });
    }
    // The backup DBR at the $Bitmap-re-derived last sector
    // (GetTotalSectors, FUN_180063410 @ R :68011-68030 — never the
    // possibly-damaged DBR's own total).
    let total = vc::total_sectors_from_bitmap(&vol, partition_sectors);
    let mut backup = vec![0u8; 512];
    let backup_ok = total
        .checked_sub(1)
        .and_then(|last| {
            dev.read_at(offset + last * 512, &mut backup)
                .ok()
                .map(|_| vc::loose_ntfs_recognize(&backup))
        })
        .unwrap_or(false);
    if strict.is_none() && !backup_ok {
        findings.push(RepairFinding {
            id: "backup-dbr".into(),
            kind: "backup-dbr-stale".into(),
            where_: "last sector of the volume ($Bitmap-derived)".into(),
            description_key: "repair.backupDbrStale".into(),
            fixable: false,
            severity: "warning".into(),
        });
    }
    Ok(RepairDryRun {
        device_id: device_id.to_string(),
        findings,
        can_apply: false,
    })
}

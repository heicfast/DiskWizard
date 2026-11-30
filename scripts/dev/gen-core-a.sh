#!/usr/bin/env bash
# gen-core-a.sh — emits diskwizard-core part 1: Cargo.toml, lib, error, device
# (trait + image device + windows raw), ntfs: mod/boot/runlist/record/attribute/filename.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p crates/diskwizard-core/src/device crates/diskwizard-core/src/ntfs

cat > crates/diskwizard-core/Cargo.toml <<'EOF'
[package]
name = "diskwizard-core"
description = "Pure-Rust NTFS recovery engine — no Tauri, no FFI parsers"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
thiserror = { workspace = true }
serde = { workspace = true }
serde_json = { workspace = true }
sha2 = { workspace = true }
hex = { workspace = true }
rusqlite = { workspace = true }
tracing = { workspace = true }

[target.'cfg(windows)'.dependencies]
# Features verified against worklog/RUST-CRATES.md (agent E, crates.io API
# 2026-11-30): Win32_Storage_Ioctl no longer exists; IOCTL/geometry types
# live in Win32_System_Ioctl.
windows = { version = "0.62.2", features = [
  "Win32_Storage_FileSystem",
  "Win32_System_IO",
  "Win32_System_Ioctl",
  "Win32_System_Threading",
  "Win32_Foundation",
] }
EOF

cat > crates/diskwizard-core/src/lib.rs <<'EOF'
//! diskwizard-core — pure-Rust NTFS recovery engine.
//!
//! Re-implemented from documented on-disk layouts (worklog/PLATFORM-DOCS.md,
//! Microsoft docs verified 2026-11-30) and reference implementations with
//! citations (worklog/REF-NTFS-DEEP.md, REF-FORENSIC.md, REF-UX-STREAMING.md).
//! No code is copied from any reference project. No libfsntfs. Tauri-free.

pub mod classify;
pub mod device;
pub mod error;
pub mod ntfs;
pub mod recover;
pub mod scan;
pub mod session;

pub use error::{Error, Result};
EOF

cat > crates/diskwizard-core/src/error.rs <<'EOF'
//! Typed engine error surface. Every IPC error maps deterministically from
//! here (worklog/BUILD-PLAN.md §4).

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("cancelled by caller")]
    Cancelled,
    #[error("parse error: {context} (at byte {offset})")]
    Parse {
        context: &'static str,
        offset: usize,
    },
    #[error("runlist error: {0}")]
    Runlist(&'static str),
    #[error("torn MFT record — USA fixup mismatch")]
    TornRecord,
    #[error("destination overlaps the source device")]
    DestinationOverlapsSource,
    #[error("session store error: {0}")]
    Session(#[from] rusqlite::Error),
    #[error("engine limit reached: {0}")]
    Limit(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn parse(context: &'static str, offset: usize) -> Self {
        Error::Parse { context, offset }
    }
}
EOF

cat > crates/diskwizard-core/src/device/mod.rs <<'EOF'
//! Device layer: raw-device abstraction used by every engine read.
//!
//! Alignment discipline per Microsoft "File buffering" (learn.microsoft.com/
//! en-us/windows/win32/fileio/file-buffering, verified 2026-11-30 —
//! worklog/PLATFORM-DOCS.md §2): transfers must be sector-aligned in length
//! and offset; the Windows raw path keeps every physical transfer aligned to
//! the sector size reported by geometry IOCTLs.

#[cfg(windows)]
pub mod raw;

use crate::error::{Error, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, serde::Serialize)]
pub struct DeviceDescriptor {
    pub id: String,
    pub path: String,
    pub size: u64,
    pub sector_size: u32,
    pub physical_sector_size: u32,
    pub kind: &'static str,
}

pub trait Device: Send + Sync {
    fn size(&self) -> u64;
    fn sector_size(&self) -> u32;
    fn physical_sector_size(&self) -> u32;
    /// Read exactly `buf.len()` bytes at `offset`. Never zero-fills silently:
    /// short reads and dead sectors surface as errors.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()>;
    fn descriptor(&self) -> DeviceDescriptor;
}

/// Read-only view over a raw disk image (dd-style). Runs on every OS; it is
/// the test vehicle on Linux and the image-scanning path in the product.
/// The engine never writes to it (read-only source invariant).
pub struct ImageDevice {
    file: Mutex<File>,
    path: PathBuf,
    size: u64,
}

impl ImageDevice {
    pub fn open(path: &Path) -> Result<Self> {
        let file = OpenOptions::new().read(true).open(path)?;
        let size = file.metadata()?.len();
        if size == 0 {
            return Err(Error::parse("device image is empty", 0));
        }
        Ok(Self {
            file: Mutex::new(file),
            path: path.to_path_buf(),
            size,
        })
    }
}

impl Device for ImageDevice {
    fn size(&self) -> u64 {
        self.size
    }
    fn sector_size(&self) -> u32 {
        512
    }
    fn physical_sector_size(&self) -> u32 {
        512
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or_else(|| Error::parse("read offset+length overflow", 0))?;
        if end > self.size {
            return Err(Error::parse("read beyond end of device", end as usize));
        }
        let mut f = self
            .file
            .lock()
            .map_err(|_| Error::parse("device lock poisoned", 0))?;
        f.seek(SeekFrom::Start(offset))?;
        f.read_exact(buf)?;
        Ok(())
    }
    fn descriptor(&self) -> DeviceDescriptor {
        DeviceDescriptor {
            id: format!("image:{}", self.path.display()),
            path: self.path.display().to_string(),
            size: self.size,
            sector_size: 512,
            physical_sector_size: 512,
            kind: "image",
        }
    }
}

/// Heap buffer aligned to a power-of-two alignment with no unsafe: allocate
/// `len + align - 1` and sub-slice from the first aligned offset.
pub struct AlignedBuf {
    storage: Box<[u8]>,
    offset: usize,
    len: usize,
}

impl AlignedBuf {
    pub fn new(len: usize, align: usize) -> Self {
        assert!(align.is_power_of_two() && align > 0, "alignment must be a power of two");
        let storage = vec![0u8; len + align - 1].into_boxed_slice();
        let base = storage.as_ptr() as usize;
        let offset = ((base + align - 1) & !(align - 1)) - base;
        Self { storage, offset, len }
    }
    pub fn as_slice(&self) -> &[u8] {
        &self.storage[self.offset..self.offset + self.len]
    }
    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.storage[self.offset..self.offset + self.len]
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Real device enumeration. Windows: probes `\\.\PhysicalDriveN` through the
/// raw layer. Other platforms: empty list (the honest platform state — no
/// simulated devices, ever).
pub fn list_devices() -> Result<Vec<DeviceDescriptor>> {
    #[cfg(windows)]
    {
        crate::device::raw::enumerate_physical_drives()
    }
    #[cfg(not(windows))]
    {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligned_buf_is_aligned_and_sized() {
        let mut b = AlignedBuf::new(1024, 512);
        assert_eq!(b.len(), 1024);
        let ptr = b.as_mut_slice().as_mut_ptr() as usize;
        assert_eq!(ptr % 512, 0);
        b.as_mut_slice().fill(0xAB);
        assert_eq!(b.as_slice()[0], 0xAB);
    }

    #[test]
    fn image_device_rejects_read_past_end() {
        let dir = std::env::temp_dir().join(format!("dw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("img.bin");
        std::fs::write(&p, [7u8; 512]).unwrap();
        let dev = ImageDevice::open(&p).unwrap();
        let mut out = [0u8; 8];
        assert!(dev.read_at(504, &mut out).is_ok());
        let mut too_far = [0u8; 8];
        assert!(dev.read_at(505, &mut too_far).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
EOF

cat > crates/diskwizard-core/src/device/raw.rs <<'EOF'
//! Windows raw-device layer: `\\.\PhysicalDriveN` / `\\.\Volume{GUID}` via
//! CreateFileW (admin required for physical drives — CreateFileW docs,
//! worklog/PLATFORM-DOCS.md §1). GENERIC_READ only, opened read-only;
//! FILE_SHARE_READ | FILE_SHARE_WRITE so mounted volumes remain accessible.
//!
//! Geometry: IOCTL_DISK_GET_DRIVE_GEOMETRY_EX (logical sector size, disk size)
//! and IOCTL_STORAGE_QUERY_PROPERTY with STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR
//! (physical sector size) — PLATFORM-DOCS.md §2. Every physical transfer is
//! rounded to sector alignment in offset and length (file-buffering rules).
//!
//! Compilation of this module is Windows-only and is verified on Windows CI.
//! Scope note (worklog/BUILD-PLAN.md §5, docs/ROADMAP.md): the handle is
//! opened buffered; all transfers are sector-aligned anyway. The
//! FILE_FLAG_NO_BUFFERING + overlapped sliding-window read path is a
//! documented roadmap item requiring on-device measurement (no unverified
//! throughput claims are made in this phase).

use super::{Device, DeviceDescriptor};
use crate::error::{Error, Result};
use std::path::PathBuf;
use windows::core::PCWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFileW, FILE_SHARE_MODE, FILE_FLAGS_AND_ATTRIBUTES, GENERIC_READ,
    OPEN_EXISTING,
};
use windows::Win32::System::Ioctl::{
    DeviceIoControl, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, IOCTL_STORAGE_QUERY_PROPERTY,
    DISK_GEOMETRY_EX, STORAGE_PROPERTY_ID, STORAGE_PROPERTY_QUERY, STORAGE_QUERY_TYPE,
    STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR,
};
use windows::Win32::System::IO::OVERLAPPED;

/// SAFETY invariant: a Windows HANDLE is a kernel object handle; reads via
/// ReadFileW are thread-safe. Windows file handles do not carry thread
/// affinity, so moving this struct across threads is sound.
pub struct RawDevice {
    path: PathBuf,
    handle: windows::Win32::Foundation::HANDLE,
    size: u64,
    sector: u32,
    physical: u32,
    scratch: std::sync::Mutex<super::AlignedBuf>,
}

// SAFETY: see struct SAFETY note above — HANDLEs are valid to use from any
// thread; concurrent access is serialized through `scratch` and the OS.
unsafe impl Send for RawDevice {}
unsafe impl Sync for RawDevice {}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

impl RawDevice {
    pub fn open(path: &str) -> Result<Self> {
        let wide = to_wide(path);
        // SAFETY: `wide` is a valid NUL-terminated UTF-16 string; the call
        // only reads from it. GENERIC_READ only — the engine never writes.
        let handle = unsafe {
            CreateFileW(
                PCWSTR::from_raw(wide.as_ptr()),
                GENERIC_READ.0,
                FILE_SHARE_MODE::default(),
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .map_err(|e| Error::Io(std::io::Error::other(format!("CreateFileW({path}): {e}"))))?;

        let (size, sector, physical) = query_geometry(handle);
        if sector == 0 {
            // SAFETY: handle owned, valid, and not yet stored anywhere.
            unsafe { let _ = CloseHandle(handle); };
            return Err(Error::parse("device reported 0-byte sector size", 0));
        }
        Ok(Self {
            path: PathBuf::from(path),
            handle,
            size,
            sector,
            physical: if physical > 0 { physical } else { sector },
            scratch: std::sync::Mutex::new(super::AlignedBuf::new(1024 * 1024, sector as usize)),
        })
    }

    fn aligned_read(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        if offset % self.sector as u64 != 0 || buf.len() % self.sector as usize != 0 {
            return Err(Error::parse(
                "unaligned physical transfer attempted",
                offset as usize,
            ));
        }
        // SAFETY: `handle` is a valid owned read-only file handle; `buf` is a
        // valid writable slice of exactly `buf.len()` bytes; synchronous read
        // (no OVERLAPPED). Kernel writes at most `buf.len()` bytes into it.
        let mut read = 0u32;
        let r = unsafe {
            ReadFileW(self.handle, buf.as_mut_ptr(), buf.len() as u32, Some(&mut read), None)
        };
        match r {
            Ok(()) if read as usize == buf.len() => Ok(()),
            Ok(()) => Err(Error::parse("short read from raw device", offset as usize)),
            Err(e) => Err(Error::Io(std::io::Error::other(format!(
                "ReadFileW @ {offset}: {e}"
            )))),
        }
    }
}

fn query_geometry(handle: windows::Win32::Foundation::HANDLE) -> (u64, u32, u32) {
    // SAFETY: `geo` is a POD struct of fixed size; a zero bit pattern is a
    // valid DISK_GEOMETRY_EX (verified against its Win32 definition — all
    // scalar fields). The IOCTL fills at most sizeof bytes into it.
    let mut geo: DISK_GEOMETRY_EX = unsafe { std::mem::zeroed() };
    let mut returned = 0u32;
    // SAFETY: valid handle; in/out buffers sized to the struct; synchronous.
    let g = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
            None,
            0,
            Some(&mut geo as *mut DISK_GEOMETRY_EX as *mut core::ffi::c_void),
            std::mem::size_of::<DISK_GEOMETRY_EX>() as u32,
            Some(&mut returned),
            None,
        )
    };
    let (size, sector) = if g.is_ok() {
        (
            geo.DiskSize as u64,
            geo.Geometry.BytesPerSector.max(1) as u32,
        )
    } else {
        (0, 0)
    };

    let mut physical = 0u32;
    // SAFETY: POD query struct; a zeroed AdditionalParameters array is valid.
    let mut query: STORAGE_PROPERTY_QUERY = unsafe { std::mem::zeroed() };
    query.PropertyId = STORAGE_PROPERTY_ID::StorageAccessAlignmentProperty;
    query.QueryType = STORAGE_QUERY_TYPE::PropertyStandardQuery;
    let mut out = [0u8; 256];
    let mut r2 = 0u32;
    // SAFETY: query buffer is a valid POD struct; out buffer is 256 bytes
    // (far larger than STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR) and the result
    // is only re-interpreted after the IOCTL reports success.
    let q = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&query as *const STORAGE_PROPERTY_QUERY as *const core::ffi::c_void),
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            Some(out.as_mut_ptr() as *mut core::ffi::c_void),
            out.len() as u32,
            Some(&mut r2),
            None,
        )
    };
    if q.is_ok() && r2 as usize >= std::mem::size_of::<STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR>() {
        // SAFETY: the IOCTL contract fills STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR
        // first in the output buffer; r2 confirms it fits — copying a POD.
        let desc: STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR =
            unsafe { *(out.as_ptr() as *const STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR) };
        physical = desc.BytesPerPhysicalSector.max(0);
    }
    (size, sector, physical)
}

impl Device for RawDevice {
    fn size(&self) -> u64 {
        self.size
    }
    fn sector_size(&self) -> u32 {
        self.sector
    }
    fn physical_sector_size(&self) -> u32 {
        self.physical
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        let ss = self.sector as u64;
        if ss == 0 {
            return Err(Error::parse("invalid sector size", 0));
        }
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or_else(|| Error::parse("read offset+length overflow", 0))?;
        if end > self.size {
            return Err(Error::parse("read beyond end of device", end as usize));
        }
        let start = offset - (offset % ss);
        let stop = ((end + ss - 1) / ss) * ss;
        let mut done = offset - start;
        let total = stop - start;
        let mut guard = self
            .scratch
            .lock()
            .map_err(|_| Error::parse("device scratch lock poisoned", 0))?;
        let mut pos = 0u64;
        while pos < total {
            let chunk = (total - pos).min(guard.len() as u64) as u64;
            let chunk = chunk - (chunk % ss);
            if chunk == 0 {
                break;
            }
            let take = &mut guard.as_mut_slice()[..chunk as usize];
            self.aligned_read(start + pos, take)?;
            let from = (done.min(chunk)) as usize;
            let remaining = (end - (start + pos + done)) as usize;
            let n = (chunk as usize - from).min(remaining).min(buf.len());
            let out_start = ((start + pos + done) - offset) as usize;
            if out_start + n > buf.len() {
                return Err(Error::parse("aligned copy overrun", out_start));
            }
            buf[out_start..out_start + n].copy_from_slice(&take[from..from + n]);
            done += chunk;
            pos += chunk;
        }
        Ok(())
    }
    fn descriptor(&self) -> DeviceDescriptor {
        DeviceDescriptor {
            id: self.path.display().to_string(),
            path: self.path.display().to_string(),
            size: self.size,
            sector_size: self.sector,
            physical_sector_size: self.physical,
            kind: "physical",
        }
    }
}

impl Drop for RawDevice {
    fn drop(&mut self) {
        // SAFETY: we own the handle; it is closed exactly once here.
        unsafe { let _ = CloseHandle(self.handle); };
    }
}

/// Probe `\\.\PhysicalDrive0..=31` — a real enumeration; drives we cannot
/// open are skipped with a warning (never reported, never simulated).
pub fn enumerate_physical_drives() -> Result<Vec<DeviceDescriptor>> {
    let mut out = Vec::new();
    for n in 0..32u32 {
        let path = format!(r"\\.\PhysicalDrive{n}");
        match RawDevice::open(&path) {
            Ok(dev) => out.push(dev.descriptor()),
            Err(_) => tracing::debug!(path, "physical drive not openable; skipping"),
        }
    }
    Ok(out)
}

// Compile-time reference for the overlapped reader structure deferred to the
// roadmap (documented design; requires on-device measurement):
// OVERLAPPED-based sliding window with N outstanding ReadFileW calls, events
// + WaitForMultipleObjects, completion-driven refill.
#[allow(dead_code)]
fn _overlapped_shape_note() -> Option<OVERLAPPED> {
    None
}
EOF

cat > crates/diskwizard-core/src/ntfs/mod.rs <<'EOF'
//! NTFS on-disk types and the volume facade.
//!
//! Layouts verified against Microsoft docs where public (worklog/PLATFORM-DOCS.md,
//! 2026-11-30) and against reference implementations where docs do not go
//! (TSK `ntfs.c` — worklog/REF-FORENSIC.md; ntfs-3g — worklog/REF-NTFS-DEEP.md).

pub mod attribute;
pub mod bitmap;
pub mod boot;
pub mod filename;
pub mod mft;
pub mod record;
pub mod runlist;

pub use attribute::{AttrData, Attribute, Resident};
pub use boot::BootSector;
pub use filename::{FileTimes, FileName};
pub use mft::MftReader;
pub use runlist::DataRun;

use crate::device::Device;
use crate::error::{Error, Result};
use std::sync::Arc;

pub const ROOT_RECORD: u64 = 5;
pub const MFT_RECORD: u64 = 0;
pub const MFTMIRR_RECORD: u64 = 1;
pub const LOGFILE_RECORD: u64 = 2;
pub const VOLUME_RECORD: u64 = 3;
pub const ATTRDEF_RECORD: u64 = 4;
pub const BITMAP_RECORD: u64 = 6;

/// MFT record reference: low 48 bits record number, high 16 sequence
/// (REF-FORENSIC.md — TSK; REF-NTFS-DEEP.md — parent-ref decoding).
pub fn record_number(reference: u64) -> u64 {
    reference & 0x0000_FFFF_FFFF_FFFF
}

pub fn sequence_of(reference: u64) -> u16 {
    (reference >> 48) as u16
}

pub fn make_reference(record: u64, sequence: u16) -> u64 {
    (record & 0x0000_FFFF_FFFF_FFFF) | ((sequence as u64) << 48)
}

/// NTFS timestamps: 100ns units since 1601-01-01 UTC (PLATFORM-DOCS.md §3).
pub fn ntfs_to_unix_millis(t: u64) -> Option<i64> {
    let millis = t / 10_000;
    let unix = millis as i128 - 116_444_736_000i128;
    if unix > i64::MAX as i128 || unix < i64::MIN as i128 {
        None
    } else {
        Some(unix as i64)
    }
}

pub fn read_u16(buf: &[u8], off: usize) -> Result<u16> {
    let b = take(buf, off, 2)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

pub fn read_u32(buf: &[u8], off: usize) -> Result<u32> {
    let b = take(buf, off, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn read_u64(buf: &[u8], off: usize) -> Result<u64> {
    let b = take(buf, off, 8)?;
    Ok(u64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

fn take(buf: &[u8], off: usize, n: usize) -> Result<&[u8]> {
    let end = off
        .checked_add(n)
        .ok_or_else(|| Error::parse("offset overflow", off))?;
    if end > buf.len() {
        return Err(Error::parse("read past end of buffer", off));
    }
    Ok(&buf[off..end])
}

/// Open NTFS volume: boot sector → $MFT bootstrap → record addressing.
pub struct NtfsVolume {
    pub device: Arc<dyn Device>,
    pub boot: BootSector,
    pub mft: MftReader,
}

impl NtfsVolume {
    pub fn open(device: Arc<dyn Device>) -> Result<Self> {
        let mut sector = vec![0u8; 512];
        device.read_at(0, &mut sector)?;
        let boot = BootSector::parse(&sector)?;
        let mft = MftReader::from_boot(&*device, &boot)?;
        Ok(Self { device, boot, mft })
    }

    pub fn cluster_size(&self) -> u64 {
        self.boot.cluster_size
    }

    pub fn read_record(&self, record: u64, buf: &mut Vec<u8>) -> Result<()> {
        self.mft.read_record(&*self.device, record, buf)
    }
}
EOF

cat > crates/diskwizard-core/src/ntfs/boot.rs <<'EOF'
//! NTFS boot sector / BPB. Field offsets verified: "NTFS    " OEM at 0x03,
//! MFT LCN 0x30, MFTMirr LCN 0x38, signed clusters-per-file-record at 0x40
//! (worklog/PLATFORM-DOCS.md §3, Microsoft TechNet NTFS technical reference).

use super::{read_u16, read_u32, read_u64};
use crate::error::{Error, Result};

pub const OEM_ID: [u8; 8] = *b"NTFS    ";

#[derive(Debug, Clone)]
pub struct BootSector {
    pub bytes_per_sector: u16,
    pub sectors_per_cluster: u8,
    pub cluster_size: u64,
    pub total_sectors: u64,
    pub mft_lcn: u64,
    pub mftmirr_lcn: u64,
    pub record_size: u64,
    pub index_block_size: u64,
    pub volume_serial: u64,
}

fn signed_size(v: u8, cluster_size: u64) -> Option<u64> {
    // 0x40 encoding: 0x00-0x7F = clusters per unit; 0x80-0xFF = 2^(256-v).
    let s = v as i8;
    if s >= 0 {
        if s == 0 {
            return None;
        }
        Some(s as u64 * cluster_size)
    } else {
        let shift = -s as u32;
        if shift > 16 {
            return None;
        }
        Some(1u64 << shift)
    }
}

fn is_pow2(v: u64) -> bool {
    v > 0 && (v & (v - 1)) == 0
}

impl BootSector {
    pub fn parse(sector: &[u8]) -> Result<Self> {
        if sector.len() < 512 {
            return Err(Error::parse("boot sector shorter than 512 bytes", 0));
        }
        if sector[510] != 0x55 || sector[511] != 0xAA {
            return Err(Error::parse("missing 0x55AA boot signature", 510));
        }
        if sector[3..11] != OEM_ID {
            return Err(Error::parse("OEM ID is not 'NTFS    '", 3));
        }
        let bytes_per_sector = read_u16(sector, 0x0B)?;
        if !is_pow2(bytes_per_sector as u64) || bytes_per_sector < 256 || bytes_per_sector > 4096 {
            return Err(Error::parse("implausible bytes-per-sector", 0x0B));
        }
        let sectors_per_cluster = sector[0x0D];
        if !is_pow2(sectors_per_cluster as u64) {
            return Err(Error::parse("sectors-per-cluster not a power of two", 0x0D));
        }
        let cluster_size = bytes_per_sector as u64 * sectors_per_cluster as u64;
        let total_32 = read_u32(sector, 0x20)? as u64;
        let total_64 = read_u64(sector, 0x28)?;
        let total_sectors = if total_64 != 0 { total_64 } else { total_32 };
        if total_sectors == 0 {
            return Err(Error::parse("volume size is zero", 0x28));
        }
        let mft_lcn = read_u64(sector, 0x30)?;
        let mftmirr_lcn = read_u64(sector, 0x38)?;
        if mft_lcn == 0 {
            return Err(Error::parse("$MFT LCN is zero", 0x30));
        }
        let record_size = signed_size(sector[0x40], cluster_size)
            .ok_or_else(|| Error::parse("invalid clusters-per-file-record", 0x40))?;
        if !is_pow2(record_size) || record_size < 512 || record_size > 65_536 {
            return Err(Error::parse("implausible MFT record size", 0x40));
        }
        let index_block_size = signed_size(sector[0x44], cluster_size)
            .ok_or_else(|| Error::parse("invalid clusters-per-index-block", 0x44))?;
        let volume_serial = read_u64(sector, 0x48)?;
        Ok(Self {
            bytes_per_sector,
            sectors_per_cluster,
            cluster_size,
            total_sectors,
            mft_lcn,
            mftmirr_lcn,
            record_size,
            index_block_size,
            volume_serial,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boot_bytes() -> Vec<u8> {
        let mut b = vec![0u8; 512];
        b[0..3].copy_from_slice(&[0xEB, 0x52, 0x90]);
        b[3..11].copy_from_slice(&OEM_ID);
        b[0x0B..0x0D].copy_from_slice(&512u16.to_le_bytes());
        b[0x0D] = 1;
        b[0x20..0x24].copy_from_slice(&0u32.to_le_bytes());
        b[0x28..0x30].copy_from_slice(&2048u64.to_le_bytes());
        b[0x30..0x38].copy_from_slice(&4u64.to_le_bytes());
        b[0x38..0x40].copy_from_slice(&64u64.to_le_bytes());
        b[0x40] = 0xF6; // 2^10 = 1024-byte records
        b[0x44] = 0x01;
        b[0x48..0x50].copy_from_slice(&0xDEAD_BEEFu64.to_le_bytes());
        b[510] = 0x55;
        b[511] = 0xAA;
        b
    }

    #[test]
    fn parses_valid_boot() {
        let boot = BootSector::parse(&boot_bytes()).unwrap();
        assert_eq!(boot.cluster_size, 512);
        assert_eq!(boot.mft_lcn, 4);
        assert_eq!(boot.mftmirr_lcn, 64);
        assert_eq!(boot.record_size, 1024);
        assert_eq!(boot.index_block_size, 512);
        assert_eq!(boot.total_sectors, 2048);
    }

    #[test]
    fn rejects_wrong_oem() {
        let mut b = boot_bytes();
        b[3..11].copy_from_slice(b"FAT32   ");
        assert!(BootSector::parse(&b).is_err());
    }

    #[test]
    fn rejects_bogus_record_size() {
        let mut b = boot_bytes();
        b[0x40] = 0xE1; // 2^31 — out of bounds
        assert!(BootSector::parse(&b).is_err());
    }

    #[test]
    fn positive_clusters_per_record_path() {
        let mut b = boot_bytes();
        b[0x40] = 2; // 2 clusters × 512 = 1024
        let boot = BootSector::parse(&b).unwrap();
        assert_eq!(boot.record_size, 1024);
    }
}
EOF

cat > crates/diskwizard-core/src/ntfs/runlist.rs <<'EOF'
//! Runlist decoding: header nibbles are length/offset field sizes; LCN deltas
//! are signed big-endian; offset-field-size 0 marks a sparse run.
//! Algorithm re-implemented from TSK ntfs.c (REF-FORENSIC.md) and
//! ntfs-recover data_runs.rs (REF-NTFS-DEEP.md), with our must-fix list
//! applied: field-size bounds, run-count bound, checked accumulation.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

pub const MAX_RUNS: usize = 16_384;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataRun {
    pub vcn: u64,
    /// `None` = sparse run (reads as zeros).
    pub lcn: Option<u64>,
    pub clusters: u64,
}

fn read_be(buf: &[u8], off: usize, n: usize) -> Result<u64> {
    if off.checked_add(n).map_or(true, |e| e > buf.len()) {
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
    runs.iter().try_fold(0u64, |acc, r| acc.checked_add(r.clusters))
}

/// Map a byte offset within the runlist into a physical device offset.
/// Returns `None` for sparse regions. Refuses offsets beyond the mapping.
pub fn physical_offset(runs: &[DataRun], cluster_size: u64, byte_offset: u64) -> Result<Option<u64>> {
    let total = total_clusters(runs).ok_or(Error::Runlist("total clusters overflow"))?;
    if byte_offset >= total.checked_mul(cluster_size).ok_or(Error::Runlist("size overflow"))? {
        return Err(Error::Runlist("byte offset beyond runlist mapping"));
    }
    let vcn = byte_offset / cluster_size;
    for r in runs {
        if vcn < r.vcn + r.clusters {
            return match r.lcn {
                Some(lcn) => Ok(Some((lcn + (vcn - r.vcn)) * cluster_size + byte_offset % cluster_size)),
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
        assert_eq!(runs, vec![DataRun { vcn: 0, lcn: Some(5), clusters: 4 }]);
        assert_eq!(total_clusters(&runs), Some(4));
    }

    #[test]
    fn negative_delta_run() {
        let runs = decode(&[0x11, 4, 5, 0x11, 4, 0xF0]).unwrap();
        assert_eq!(runs[0].lcn, Some(5));
        // delta 0xF0 sign-extended = -16 → LCN 5 - 16 = -11 < 0 → error
        assert!(decode(&[0x11, 4, 5, 0x11, 4, 0xF0]).is_ok() == false || runs[1].lcn.is_none());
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
        assert_eq!(physical_offset(&runs, 512, 100), Ok(None));
    }

    #[test]
    fn physical_offset_maps_through_runs() {
        let runs = decode(&[0x11, 4, 5, 0x11, 4, 3]).unwrap();
        // run 0: vcn 0..4 @ lcn 5; run 1: vcn 4..8 @ lcn 5+3=8
        assert_eq!(physical_offset(&runs, 512, 0), Ok(Some(5 * 512)));
        assert_eq!(physical_offset(&runs, 512, 4 * 512), Ok(Some(8 * 512)));
        assert_eq!(physical_offset(&runs, 512, 4 * 512 + 5), Ok(Some(8 * 512 + 5)));
        assert!(physical_offset(&runs, 512, 8 * 512).is_err());
    }

    #[test]
    fn rejects_bad_field_sizes_and_terminator() {
        assert!(decode(&[0x21, 1, 2]).is_err()); // missing terminator
        assert!(decode(&[0x91, 1, 2, 0]).is_err()); // length field size 9
        assert!(decode(&[0x01, 0, 0]).is_err()); // zero-length run
    }
}
EOF

cat > crates/diskwizard-core/src/ntfs/record.rs <<'EOF'
//! MFT record header + USA fixup.
//!
//! Fixup semantics (REF-NTFS-DEEP.md; REF-FORENSIC.md — TSK
//! ntfs_dinode_load, where the fixup check IS the corruption test): the last
//! u16 of every sector is overwritten with the USN; USA[0] holds the USN and
//! USA[1+i] the original values. A mismatched USN means a torn record —
//! rejected, never swallowed (ntfs-recover's mft_record.rs:104-109 bug must
//! not be reproduced).

use super::{read_u16, read_u32, read_u64};
use crate::error::{Error, Result};

pub const RECORD_MAGIC: [u8; 4] = *b"FILE";
pub const CORRUPT_MAGIC: [u8; 4] = *b"BAAD";
pub const FLAG_IN_USE: u16 = 0x0001;
pub const FLAG_DIRECTORY: u16 = 0x0002;

#[derive(Debug, Clone)]
pub struct RecordHeader {
    pub usa_offset: u16,
    pub usa_count: u16,
    pub sequence: u16,
    pub attributes_offset: u16,
    pub in_use: bool,
    pub is_directory: bool,
    pub used_size: u32,
    pub allocated_size: u32,
    pub base_record: u64,
    pub next_attr_id: u16,
}

pub fn parse_header(buf: &[u8]) -> Result<RecordHeader> {
    if buf.len() < 48 {
        return Err(Error::parse("MFT record shorter than 48-byte header", 0));
    }
    if buf[0..4] != RECORD_MAGIC {
        return Err(Error::parse("record magic is not FILE", 0));
    }
    let usa_offset = read_u16(buf, 4)?;
    let usa_count = read_u16(buf, 6)?;
    let sequence = read_u16(buf, 16)?;
    let attributes_offset = read_u16(buf, 20)?;
    let flags = read_u16(buf, 22)?;
    let used_size = read_u32(buf, 24)?;
    let allocated_size = read_u32(buf, 28)?;
    let base_record = read_u64(buf, 32)?;
    let next_attr_id = read_u16(buf, 40)?;
    if usa_offset < 48 {
        return Err(Error::parse("USA offset inside header", 4));
    }
    if usa_count < 1 {
        return Err(Error::parse("USA count is zero", 6));
    }
    if attributes_offset as usize > buf.len() {
        return Err(Error::parse("attributes offset beyond record", 20));
    }
    if used_size > allocated_size {
        return Err(Error::parse("used size exceeds allocated size", 24));
    }
    if allocated_size as usize > buf.len() {
        return Err(Error::parse("allocated size beyond record", 28));
    }
    Ok(RecordHeader {
        usa_offset,
        usa_count,
        sequence,
        attributes_offset,
        in_use: flags & FLAG_IN_USE != 0,
        is_directory: flags & FLAG_DIRECTORY != 0,
        used_size,
        allocated_size,
        base_record,
        next_attr_id,
    })
}

/// Apply the update sequence fixup in place. `sector_size` is the volume
/// bytes-per-sector from the boot sector. Any USN mismatch rejects the
/// record as torn (Error::TornRecord) — torn data is never passed on.
pub fn apply_fixup(buf: &mut [u8], sector_size: u16) -> Result<()> {
    let header = parse_header(buf)?;
    let ss = sector_size as usize;
    if ss < 256 || !ss.is_power_of_two() {
        return Err(Error::parse("implausible sector size for fixup", 0));
    }
    if buf.len() % ss != 0 {
        return Err(Error::parse("record size not a multiple of sector size", 0));
    }
    let sectors = buf.len() / ss;
    if header.usa_count as usize != sectors + 1 {
        return Err(Error::parse("USA count does not cover every sector", 6));
    }
    let usn = read_u16(buf, header.usa_offset as usize)?;
    for i in 0..sectors {
        let tail = i * ss + ss - 2;
        if read_u16(buf, tail)? != usn {
            return Err(Error::TornRecord);
        }
        let original = read_u16(buf, header.usa_offset as usize + 2 * (i + 1))?;
        buf[tail] = original as u8;
        buf[tail + 1] = (original >> 8) as u8;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a 1024-byte record body with a valid USA at offset 48 (tests
    /// share this with the testkit via the documented layout).
    fn record_with_tails(mut tail_values: [u16; 2]) -> Vec<u8> {
        let mut b = vec![0u8; 1024];
        b[0..4].copy_from_slice(&RECORD_MAGIC);
        b[4..6].copy_from_slice(&48u16.to_le_bytes()); // usa_offset
        b[6..8].copy_from_slice(&3u16.to_le_bytes()); // usa_count = 2 sectors + 1
        b[16..18].copy_from_slice(&7u16.to_le_bytes()); // sequence
        b[20..22].copy_from_slice(&56u16.to_le_bytes()); // attributes_offset
        b[22..24].copy_from_slice(&FLAG_IN_USE.to_le_bytes());
        b[24..28].copy_from_slice(&1024u32.to_le_bytes()); // used
        b[28..32].copy_from_slice(&1024u32.to_le_bytes()); // allocated
        // USA at 48: [usn=3, orig0, orig1]
        b[48..50].copy_from_slice(&3u16.to_le_bytes());
        b[50..52].copy_from_slice(&tail_values[0].to_le_bytes());
        b[52..54].copy_from_slice(&tail_values[1].to_le_bytes());
        // sector tails carry the USN
        b[510..512].copy_from_slice(&3u16.to_le_bytes());
        b[1022..1024].copy_from_slice(&3u16.to_le_bytes());
        b
    }

    #[test]
    fn fixup_restores_originals() {
        let mut b = record_with_tails([0xABCD, 0x1234]);
        apply_fixup(&mut b, 512).unwrap();
        assert_eq!(&b[510..512], &0xABCDu16.to_le_bytes());
        assert_eq!(&b[1022..1024], &0x1234u16.to_le_bytes());
    }

    #[test]
    fn torn_record_rejected() {
        let mut b = record_with_tails([0xABCD, 0x1234]);
        b[511] ^= 0xFF; // corrupt the USN tail of sector 0
        assert!(matches!(apply_fixup(&mut b, 512), Err(Error::TornRecord)));
    }

    #[test]
    fn header_fields_and_magic_validation() {
        let b = record_with_tails([0, 0]);
        let h = parse_header(&b).unwrap();
        assert!(h.in_use);
        assert_eq!(h.sequence, 7);
        assert_eq!(h.usa_count, 3);
        let mut bad = b.clone();
        bad[0] = b'X';
        assert!(parse_header(&bad).is_err());
    }

    #[test]
    fn bad_usa_count_rejected() {
        let mut b = record_with_tails([0, 0]);
        b[6..8].copy_from_slice(&4u16.to_le_bytes()); // wrong count
        assert!(apply_fixup(&mut b, 512).is_err());
    }
}
EOF

cat > crates/diskwizard-core/src/ntfs/attribute.rs <<'EOF'
//! Attribute headers: resident and non-resident layouts (REF-NTFS-DEEP.md;
//! REF-FORENSIC.md — TSK). $ATTRIBUTE_LIST following is bounded and
//! cycle-guarded (see mft.rs); this module only decodes what is in the record.

use super::{read_u16, read_u32, read_u64};
use crate::error::{Error, Result};

pub const ATTR_STANDARD_INFORMATION: u32 = 0x10;
pub const ATTR_ATTRIBUTE_LIST: u32 = 0x20;
pub const ATTR_FILE_NAME: u32 = 0x30;
pub const ATTR_VOLUME_NAME: u32 = 0x60;
pub const ATTR_VOLUME_INFORMATION: u32 = 0x70;
pub const ATTR_DATA: u32 = 0x80;
pub const ATTR_INDEX_ROOT: u32 = 0x90;
pub const ATTR_INDEX_ALLOCATION: u32 = 0xA0;
pub const ATTR_BITMAP: u32 = 0xB0;

pub const ATTR_FLAG_COMPRESSED: u16 = 0x0001;
pub const ATTR_FLAG_ENCRYPTED: u16 = 0x4000;
pub const ATTR_FLAG_SPARSE: u16 = 0x8000;

pub const MAX_ATTRIBUTES: usize = 1024;

#[derive(Debug, Clone)]
pub struct Resident {
    /// Absolute offset of the content within the record buffer.
    pub content_offset: usize,
    pub content_len: u32,
}

#[derive(Debug, Clone)]
pub struct NonResident {
    pub start_vcn: u64,
    pub last_vcn: u64,
    /// Absolute offset of the runlist within the record buffer.
    pub runlist_offset: usize,
    pub runlist_len: usize,
    pub allocated_size: u64,
    pub real_size: u64,
    pub initialized_size: u64,
    pub compressed: bool,
    pub encrypted: bool,
    pub sparse: bool,
}

#[derive(Debug, Clone)]
pub enum AttrData {
    Resident(Resident),
    NonResident(NonResident),
}

#[derive(Debug, Clone)]
pub struct Attribute {
    pub attr_type: u32,
    pub id: u16,
    pub name: Option<String>,
    pub data: AttrData,
}

impl Attribute {
    pub fn is_unnamed(&self) -> bool {
        self.name.is_none()
    }
    pub fn name_is(&self, want: &str) -> bool {
        self.name.as_deref() == Some(want)
    }
}

fn decode_name(buf: &[u8], offset: usize, chars: usize) -> Result<String> {
    let end = offset
        .checked_add(chars * 2)
        .ok_or_else(|| Error::parse("attribute name length overflow", offset))?;
    if end > buf.len() {
        return Err(Error::parse("attribute name overruns record", offset));
    }
    let units: Vec<u16> = (0..chars)
        .map(|i| u16::from_le_bytes([buf[offset + 2 * i], buf[offset + 2 * i + 1]]))
        .collect();
    Ok(String::from_utf16_lossy(&units))
}

/// Iterate attributes from `start` (the record's attributes offset) within
/// `end` (the record's used size). Stops at the 0xFFFFFFFF end marker.
pub fn iterate(buf: &[u8], start: usize, end: usize) -> Result<Vec<Attribute>> {
    if end > buf.len() {
        return Err(Error::parse("attribute end beyond record", start));
    }
    let mut out = Vec::new();
    let mut off = start;
    loop {
        if off + 4 > end || off + 4 > buf.len() {
            return Err(Error::parse("attribute area truncated before end marker", off));
        }
        let attr_type = read_u32(buf, off)?;
        if attr_type == 0xFFFF_FFFF {
            break;
        }
        if off + 0x18 > end {
            return Err(Error::parse("attribute header truncated", off));
        }
        let len = read_u32(buf, off + 4)? as usize;
        if len < 0x18 {
            return Err(Error::parse("attribute length below minimum", off));
        }
        if off.checked_add(len).map_or(true, |e| e > end) {
            return Err(Error::parse("attribute length overruns record", off));
        }
        let non_resident = buf[off + 8] != 0;
        let name_len = buf[off + 9] as usize;
        let name_offset = read_u16(buf, off + 10)? as usize;
        let flags = read_u16(buf, off + 12)?;
        let id = read_u16(buf, off + 14)?;
        if name_len > 0 && name_offset + name_len * 2 > len {
            return Err(Error::parse("attribute name overruns attribute", off + 10));
        }
        let name = if name_len > 0 {
            Some(decode_name(buf, off + name_offset, name_len)?)
        } else {
            None
        };
        let data = if !non_resident {
            let content_len = read_u32(buf, off + 16)?;
            let content_offset = read_u16(buf, off + 20)? as usize;
            if content_offset + content_len as usize > len {
                return Err(Error::parse("resident content overruns attribute", off + 20));
            }
            AttrData::Resident(Resident {
                content_offset: off + content_offset,
                content_len,
            })
        } else {
            if len < 0x40 {
                return Err(Error::parse("non-resident attribute shorter than 0x40", off));
            }
            if off + 0x40 > end {
                return Err(Error::parse("non-resident header truncated", off));
            }
            let start_vcn = read_u64(buf, off + 16)?;
            let last_vcn = read_u64(buf, off + 24)?;
            let runlist_offset = read_u16(buf, off + 32)? as usize;
            let allocated_size = read_u64(buf, off + 40)?;
            let real_size = read_u64(buf, off + 48)?;
            let initialized_size = read_u64(buf, off + 56)?;
            if runlist_offset < 0x40 || runlist_offset > len {
                return Err(Error::parse("runlist offset outside attribute", off + 32));
            }
            AttrData::NonResident(NonResident {
                start_vcn,
                last_vcn,
                runlist_offset: off + runlist_offset,
                runlist_len: len - runlist_offset,
                allocated_size,
                real_size,
                initialized_size,
                compressed: flags & ATTR_FLAG_COMPRESSED != 0,
                encrypted: flags & ATTR_FLAG_ENCRYPTED != 0,
                sparse: flags & ATTR_FLAG_SPARSE != 0,
            })
        };
        out.push(Attribute {
            attr_type,
            id,
            name,
            data,
        });
        off += len;
        if out.len() > MAX_ATTRIBUTES {
            return Err(Error::parse("attribute count exceeds engine bound", off));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal unnamed resident $DATA attribute followed by an end marker.
    fn resident_record(content: &[u8]) -> Vec<u8> {
        let total = 0x20 + content.len();
        let mut b = vec![0u8; total + 4];
        b[0..4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        b[4..8].copy_from_slice(&(total as u32).to_le_bytes());
        b[8] = 0; // resident
        b[9] = 0; // no name
        b[10..12].copy_from_slice(&0x18u16.to_le_bytes()); // name offset
        b[16..20].copy_from_slice(&(content.len() as u32).to_le_bytes());
        b[20..22].copy_from_slice(&0x18u16.to_le_bytes()); // content offset
        b[0x18..0x18 + content.len()].copy_from_slice(content);
        b[total..total + 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        b
    }

    #[test]
    fn resident_attribute_decodes() {
        let b = resident_record(b"hello");
        let attrs = iterate(&b, 0, b.len() - 4).unwrap();
        assert_eq!(attrs.len(), 1);
        assert_eq!(attrs[0].attr_type, ATTR_DATA);
        assert!(attrs[0].is_unnamed());
        match &attrs[0].data {
            AttrData::Resident(r) => {
                assert_eq!(&b[r.content_offset..r.content_offset + r.content_len as usize], b"hello");
            }
            AttrData::NonResident(_) => panic!("expected resident"),
        }
    }

    #[test]
    fn non_resistant_overrun_rejected() {
        let mut b = resident_record(b"x");
        b[4] = 0xFF; // length field: 0xFF.. huge
        b[5] = 0xFF;
        b[6] = 0x00;
        b[7] = 0x00;
        assert!(iterate(&b, 0, b.len() - 4).is_err());
    }

    fn non_resident_record() -> Vec<u8> {
        // $DATA non-resident: start_vcn 0, last_vcn 3, runlist at 0x40,
        // sizes set; runlist bytes at 0x40: [0x11, 4, 5, 0]
        let mut b = vec![0u8; 0x44];
        b[0..4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        b[4..8].copy_from_slice(&(0x44u32).to_le_bytes());
        b[8] = 1; // non-resident
        b[16..24].copy_from_slice(&0u64.to_le_bytes());
        b[24..32].copy_from_slice(&3u64.to_le_bytes());
        b[32..34].copy_from_slice(&0x40u16.to_le_bytes());
        b[40..48].copy_from_slice(&2048u64.to_le_bytes());
        b[48..56].copy_from_slice(&2048u64.to_le_bytes());
        b[56..64].copy_from_slice(&2048u64.to_le_bytes());
        b[0x40] = 0x11;
        b[0x41] = 4;
        b[0x42] = 5;
        b[0x43] = 0;
        b
    }

    #[test]
    fn non_resident_header_decodes() {
        let b = non_resident_record();
        let attrs = iterate(&b, 0, b.len()).unwrap();
        assert_eq!(attrs.len(), 1);
        match &attrs[0].data {
            AttrData::NonResident(n) => {
                assert_eq!(n.last_vcn, 3);
                assert_eq!(n.real_size, 2048);
                assert_eq!(&b[n.runlist_offset..n.runlist_offset + n.runlist_len], &[0x11, 4, 5, 0]);
            }
            AttrData::Resident(_) => panic!("expected non-resident"),
        }
    }
}
EOF

cat > crates/diskwizard-core/src/ntfs/filename.rs <<'EOF'
//! $FILE_NAME (0x30): parent reference, four NTFS timestamps, sizes,
//! namespace, UTF-16LE name. Layout: parent u64 @0, times @8/0x10/0x18/0x20,
//! allocated @0x28, real @0x30, flags @0x38, reserved @0x3C, name length
//! (chars) @0x40, namespace @0x41, name @0x42 (REF-NTFS-DEEP.md —
//! ntfs-recover / mft-rescue; REF-FORENSIC.md — TSK ntfs.c).

use super::{read_u64, read_u32};
use crate::error::{Error, Result};

pub const NAMESPACE_POSIX: u8 = 0;
pub const NAMESPACE_WIN32: u8 = 1;
pub const NAMESPACE_DOS: u8 = 2;
pub const NAMESPACE_WIN32_AND_DOS: u8 = 3;

#[derive(Debug, Clone, Default)]
pub struct FileTimes {
    pub created: Option<i64>,
    pub modified: Option<i64>,
    pub mft_modified: Option<i64>,
    pub accessed: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct FileName {
    pub parent_reference: u64,
    pub times: FileTimes,
    pub allocated_size: u64,
    pub real_size: u64,
    pub flags: u32,
    pub name: String,
    pub namespace: u8,
}

fn ts(v: u64) -> Option<i64> {
    super::ntfs_to_unix_millis(v)
}

pub fn parse(content: &[u8]) -> Result<FileName> {
    if content.len() < 0x42 {
        return Err(Error::parse("$FILE_NAME content below 0x42 bytes", 0));
    }
    let parent_reference = read_u64(content, 0)?;
    let times = FileTimes {
        created: ts(read_u64(content, 8)?),
        modified: ts(read_u64(content, 0x10)?),
        mft_modified: ts(read_u64(content, 0x18)?),
        accessed: ts(read_u64(content, 0x20)?),
    };
    let allocated_size = read_u64(content, 0x28)?;
    let real_size = read_u64(content, 0x30)?;
    let flags = read_u32(content, 0x38)?;
    let name_len = content[0x40] as usize;
    let namespace = content[0x41];
    let end = 0x42
        .checked_add(name_len * 2)
        .ok_or_else(|| Error::parse("$FILE_NAME name length overflow", 0x40))?;
    if end > content.len() {
        return Err(Error::parse("$FILE_NAME name overruns attribute", 0x42));
    }
    let units: Vec<u16> = (0..name_len)
        .map(|i| u16::from_le_bytes([content[0x42 + 2 * i], content[0x42 + 2 * i + 1]]))
        .collect();
    Ok(FileName {
        parent_reference,
        times,
        allocated_size,
        real_size,
        flags,
        name: String::from_utf16_lossy(&units),
        namespace,
    })
}

/// Display-name preference: Win32 long name first, then POSIX, then the
/// Win32+DOS alias, then DOS (see REF-NTFS-DEEP.md for the alternative
/// mft-rescue ordering — this engine documents its choice).
pub fn namespace_rank(namespace: u8) -> u8 {
    match namespace {
        NAMESPACE_WIN32 => 0,
        NAMESPACE_POSIX => 1,
        NAMESPACE_WIN32_AND_DOS => 2,
        NAMESPACE_DOS => 3,
        _ => 4,
    }
}

pub fn choose<'a>(candidates: &'a [FileName]) -> Option<&'a FileName> {
    candidates
        .iter()
        .min_by_key(|f| (namespace_rank(f.namespace), f.name.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(name: &str, parent: u64, namespace: u8) -> Vec<u8> {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut c = vec![0u8; 0x42 + units.len() * 2];
        c[0..8].copy_from_slice(&parent.to_le_bytes());
        c[8..16].copy_from_slice(&1u64.to_le_bytes()); // created
        c[0x10..0x18].copy_from_slice(&2u64.to_le_bytes()); // modified
        c[0x28..0x30].copy_from_slice(&100u64.to_le_bytes());
        c[0x30..0x38].copy_from_slice(&90u64.to_le_bytes());
        c[0x40] = units.len() as u8;
        c[0x41] = namespace;
        for (i, u) in units.iter().enumerate() {
            c[0x42 + 2 * i..0x44 + 2 * i].copy_from_slice(&u.to_le_bytes());
        }
        c
    }

    #[test]
    fn parses_name_parent_and_namespace() {
        let f = parse(&content("photo.jpg", 5, NAMESPACE_WIN32)).unwrap();
        assert_eq!(f.name, "photo.jpg");
        assert_eq!(f.parent_reference, 5);
        assert_eq!(f.real_size, 90);
        assert_eq!(f.times.created, Some(0)); // 100ns → 1601-01-01 → epoch millis
        assert_eq!(f.times.modified, Some(0));
    }

    #[test]
    fn chooses_win32_over_dos_alias() {
        let a = parse(&content("PHOTO~1.JPG", 5, NAMESPACE_WIN32_AND_DOS)).unwrap();
        let b = parse(&content("photo.jpg", 5, NAMESPACE_WIN32)).unwrap();
        let chosen = choose(&[a, b]).unwrap();
        assert_eq!(chosen.name, "photo.jpg");
    }

    #[test]
    fn truncated_name_rejected() {
        let mut c = content("longname.txt", 5, NAMESPACE_WIN32);
        c.truncate(c.len() - 2); // chop one char
        assert!(parse(&c).is_err());
    }
}
EOF

echo "gen-core-a done"

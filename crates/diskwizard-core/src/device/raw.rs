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
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetFileSizeEx, ReadFile, SetFilePointerEx, FILE_BEGIN, FILE_FLAGS_AND_ATTRIBUTES,
    FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Ioctl::{
    PropertyStandardQuery, StorageAccessAlignmentProperty, DISK_GEOMETRY_EX,
    IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, IOCTL_STORAGE_QUERY_PROPERTY,
    STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR, STORAGE_PROPERTY_QUERY,
};
use windows::Win32::System::IO::{DeviceIoControl, OVERLAPPED};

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
                FILE_SHARE_MODE(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0),
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .map_err(|e| Error::Io(std::io::Error::other(format!("CreateFileW({path}): {e}"))))?;

        let (size, sector, physical) = query_geometry(handle);
        let (size, sector, physical) = if sector > 0 {
            (size, sector, physical)
        } else {
            // Geometry IOCTLs apply to disk/volume devices. Plain files
            // opened through the \\?\ namespace (the device-level self-check
            // path) do not answer them: fall back to the file size with
            // 512-byte sectors — the read path (seek + aligned read) is
            // identical for a seekable file handle.
            query_file_fallback(handle)?
        };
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
        if !offset.is_multiple_of(self.sector as u64)
            || !buf.len().is_multiple_of(self.sector as usize)
        {
            return Err(Error::parse(
                "unaligned physical transfer attempted",
                offset as usize,
            ));
        }
        // Every read seeks absolutely: ReadFile consumes the handle's file
        // pointer, and engine access is NOT sequential (boot probe at 0,
        // partition tables, then MFT extents). Found on real-device
        // validation (run 46498702569): the boot probe advanced the pointer
        // and the partition read returned sector 1 instead of sector 0.
        let signed_offset = i64::try_from(offset)
            .map_err(|_| Error::parse("read offset beyond i64", offset as usize))?;
        // SAFETY: valid owned handle; seeking to a sector-aligned offset is
        // safe on any handle.
        unsafe {
            SetFilePointerEx(self.handle, signed_offset, None, FILE_BEGIN).map_err(|e| {
                Error::Io(std::io::Error::other(format!(
                    "SetFilePointerEx @ {offset}: {e}"
                )))
            })?;
        }
        // SAFETY: `buf` is a valid writable slice; synchronous read (no
        // OVERLAPPED). windows 0.62 ReadFile takes the buffer as a slice.
        let mut read = 0u32;
        let r = unsafe { ReadFile(self.handle, Some(buf), Some(&mut read), None) };
        match r {
            Ok(()) if read as usize == buf.len() => Ok(()),
            Ok(()) => Err(Error::parse("short read from raw device", offset as usize)),
            Err(e) => Err(Error::Io(std::io::Error::other(format!(
                "ReadFile @ {offset}: {e}"
            )))),
        }
    }
}

fn query_file_fallback(handle: windows::Win32::Foundation::HANDLE) -> Result<(u64, u32, u32)> {
    // File-backed fallback: GetFileSizeEx on the same handle.
    let mut size = 0i64;
    // SAFETY: valid handle; the call only writes to `size`.
    if unsafe { GetFileSizeEx(handle, &mut size) }.is_err() || size <= 0 {
        return Err(Error::parse(
            "device reports no geometry and no file size",
            0,
        ));
    }
    Ok((size as u64, 512, 512))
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
    // windows 0.62 exposes these as free constants — STORAGE_PROPERTY_ID(6)
    // and STORAGE_QUERY_TYPE(0) — not as enum members.
    query.PropertyId = StorageAccessAlignmentProperty;
    query.QueryType = PropertyStandardQuery;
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
        physical = desc.BytesPerPhysicalSector;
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
        let stop = end.div_ceil(ss) * ss;
        let mut done = offset - start;
        let total = stop - start;
        let mut guard = self
            .scratch
            .lock()
            .map_err(|_| Error::parse("device scratch lock poisoned", 0))?;
        let mut pos = 0u64;
        while pos < total {
            let chunk = (total - pos).min(guard.len() as u64);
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
        unsafe {
            let _ = CloseHandle(self.handle);
        };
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

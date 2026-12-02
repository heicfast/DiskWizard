//! Windows raw-device layer: `\\.\PhysicalDriveN` via CreateFileW.
//!
//! Privilege contract (docs/ADR/0002-privilege-model.md): physical drive
//! access requires administrative privileges (Microsoft CreateFileW docs —
//! "The caller must have administrative privileges" for the physical drive
//! namespace). The product requests elevation once at launch via its
//! application manifest; when the process is NOT elevated, every probe
//! fails with ERROR_ACCESS_DENIED and the enumeration classifies it
//! (`DeviceEnumeration::denied`) so the UI can state the requirement
//! honestly — never a silent empty device list.
//!
//! Open flags (verified against the CreateFileW documentation,
//! learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-createfilew):
//! GENERIC_READ only — the engine never writes to source media;
//! FILE_SHARE_READ | FILE_SHARE_WRITE — a read-only scanner must not
//! displace the OS's mounted-volume access; FILE_FLAGS_AND_ATTRIBUTES(0) —
//! buffered handle (see the alignment note).
//!
//! Geometry: IOCTL_DISK_GET_DRIVE_GEOMETRY_EX (logical sector size, disk
//! size) and IOCTL_STORAGE_QUERY_PROPERTY with
//! StorageAccessAlignmentProperty (physical sector size). Plain files
//! opened through the `\\?\` namespace (the Windows self-check path) do not
//! answer the geometry IOCTLs; GetFileSizeEx is the documented fallback.
//! Every Win32 failure is captured as `Error::Windows` with its HRESULT
//! immediately (AUDIT-WINDOWS-API D2: IOCTL failures were previously
//! swallowed into a misleading "0-byte sector size" parse error).
//!
//! Alignment (Microsoft "File buffering" rules): this handle is BUFFERED,
//! so the OS accepts unaligned transfers — but every transfer is kept
//! sector-aligned in offset and length anyway (via `clamped_read`) so the
//! switch to FILE_FLAG_NO_BUFFERING in the performance phase is a flag
//! change, not a semantics change. The buffering doc requires offset,
//! length AND buffer-address alignment to the volume sector size for
//! unbuffered I/O.
//!
//! Compilation is Windows-only; the cfg(windows) surface is linted for
//! x86_64-pc-windows-msvc before every push (scripts/dev/check-windows.sh)
//! and compiled by the Windows CI runners.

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
use windows::Win32::System::IO::DeviceIoControl;

/// `\\.\PhysicalDriveN` probe range: 0..=31 (the physical drive namespace per
/// the CreateFileW documentation; 32 covers every realistic Windows system).
pub const PHYSICAL_DRIVE_PROBE_COUNT: u32 = 32;

use super::{is_access_denied, DeviceEnumeration};

/// Scratch transfer buffer for clamped reads through this device: 1 MiB —
/// large enough that a scan-path record read is one transfer, bounded so a
/// pathological reader cannot pin unbounded memory.
const SCRATCH_TRANSFER_BYTES: usize = 1024 * 1024;

/// SAFETY invariant: a Windows HANDLE is a kernel object handle; ReadFile
/// on a synchronous handle is safe from any thread, and this struct's
/// mutable shared state (`scratch`) is serialized by its Mutex — the
/// SetFilePointerEx-before-ReadFile pair always happens under that lock,
/// which is what makes the shared file pointer sound. Windows file handles
/// do not carry thread affinity, so moving this struct across threads is
/// sound.
pub struct RawDevice {
    path: PathBuf,
    handle: windows::Win32::Foundation::HANDLE,
    size: u64,
    sector: u32,
    physical: u32,
    scratch: std::sync::Mutex<super::AlignedBuf>,
}

// SAFETY: see the struct SAFETY note — HANDLEs are valid to use from any
// thread; concurrent access is serialized through `scratch` (the lock
// covers the seek+read pair, maintaining the file-pointer invariant).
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
        .map_err(|e| Error::Windows {
            code: e.code().0,
            message: format!("CreateFileW({path}): {e}"),
        })?;

        // Geometry before any allocation: a bogus sector size must fail
        // here with the real code, not panic later inside AlignedBuf
        // (AUDIT-WINDOWS-API R8).
        let (size, sector, physical) = match query_geometry(handle) {
            Ok(g) => g,
            Err(geometry_err) => {
                // Geometry IOCTLs apply to disk/volume devices; plain files
                // opened through \\?\ (the self-check path) do not answer
                // them. GetFileSizeEx is the fallback (its own HRESULT
                // surfaces when even that fails — never a swallowed cause).
                match query_file_fallback(handle) {
                    Ok(g) => {
                        tracing::warn!(
                            error = %geometry_err,
                            r"geometry IOCTLs failed; using the file-size fallback (\? file path?)"
                        );
                        g
                    }
                    Err(_) => {
                        // SAFETY: handle owned, valid, and not yet stored.
                        unsafe {
                            let _ = CloseHandle(handle);
                        };
                        return Err(geometry_err);
                    }
                }
            }
        };
        if !sector.is_power_of_two() || !(512..=65_536).contains(&sector) {
            // SAFETY: handle owned, valid, and not yet stored.
            unsafe {
                let _ = CloseHandle(handle);
            };
            return Err(Error::Windows {
                code: 0,
                message: format!(
                    "device reported an implausible sector size {sector} \
                     (expected a power of two in 512..=65536)"
                ),
            });
        }
        Ok(Self {
            path: PathBuf::from(path),
            handle,
            size,
            sector,
            physical: physical.max(sector),
            scratch: std::sync::Mutex::new(super::AlignedBuf::new(
                SCRATCH_TRANSFER_BYTES,
                sector as usize,
            )),
        })
    }

    fn aligned_read(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        if !offset.is_multiple_of(self.sector as u64)
            || !buf.len().is_multiple_of(self.sector as usize)
        {
            return Err(Error::device(
                "unaligned physical transfer attempted",
                offset,
            ));
        }
        // Every read seeks absolutely: ReadFile consumes the handle's file
        // pointer, and engine access is NOT sequential (boot probe at 0,
        // partition tables, then MFT extents). Found on real-device
        // validation (run 46498702569): the boot probe advanced the pointer
        // and the partition read returned sector 1 instead of sector 0.
        let signed_offset =
            i64::try_from(offset).map_err(|_| Error::device("read offset beyond i64", offset))?;
        // SAFETY: valid owned handle; seeking to a sector-aligned offset is
        // safe on any handle. The HRESULT is captured here, immediately,
        // before any subsequent call.
        unsafe {
            SetFilePointerEx(self.handle, signed_offset, None, FILE_BEGIN).map_err(|e| {
                Error::Windows {
                    code: e.code().0,
                    message: format!("SetFilePointerEx @ {offset}: {e}"),
                }
            })?;
        }
        // SAFETY: `buf` is a valid writable slice; synchronous read (no
        // OVERLAPPED). windows 0.62 ReadFile takes the buffer as a slice.
        let mut read = 0u32;
        let r = unsafe { ReadFile(self.handle, Some(buf), Some(&mut read), None) };
        match r {
            Ok(()) if read as usize == buf.len() => Ok(()),
            Ok(()) => Err(Error::device("short read from raw device", offset)),
            Err(e) => Err(Error::Windows {
                code: e.code().0,
                message: format!("ReadFile @ {offset}: {e}"),
            }),
        }
    }
}

/// Query the device geometry. `Err` carries the first IOCTL failure with its
/// HRESULT (AUDIT-WINDOWS-API D2: these were previously degraded to (0, 0)
/// and surfaced as a misleading parse error two steps later).
fn query_geometry(
    handle: windows::Win32::Foundation::HANDLE,
) -> std::result::Result<(u64, u32, u32), Error> {
    // SAFETY: `geo` is a POD struct of fixed size; a zero bit pattern is a
    // valid DISK_GEOMETRY_EX (all scalar fields — verified against its
    // Win32 definition). The IOCTL fills at most sizeof bytes into it.
    // The output buffer is 1 KiB larger than sizeof(DISK_GEOMETRY_EX):
    // the struct embeds a variable-length partition-info tail, and
    // DeviceIoControl's doc obliges the caller to size the buffer for the
    // returned data (AUDIT-WINDOWS-API R6).
    let mut geo_buf = [0u8; std::mem::size_of::<DISK_GEOMETRY_EX>() + 1024];
    let mut returned = 0u32;
    // SAFETY: valid handle; in/out buffers sized as documented;
    // synchronous (no OVERLAPPED).
    let g = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
            None,
            0,
            Some(geo_buf.as_mut_ptr() as *mut core::ffi::c_void),
            geo_buf.len() as u32,
            Some(&mut returned),
            None,
        )
    };
    if g.is_err() {
        let code = g.err().map(|e| e.code().0).unwrap_or_default();
        return Err(Error::Windows {
            code,
            message: "IOCTL_DISK_GET_DRIVE_GEOMETRY_EX failed".into(),
        });
    }
    if (returned as usize) < std::mem::size_of::<DISK_GEOMETRY_EX>() {
        return Err(Error::Windows {
            code: 0,
            message: format!(
                "IOCTL_DISK_GET_DRIVE_GEOMETRY_EX returned {returned} bytes, \
                 fewer than sizeof(DISK_GEOMETRY_EX)"
            ),
        });
    }
    // SAFETY: the IOCTL contract fills DISK_GEOMETRY_EX first in the output
    // buffer and `returned` covers it — reading a POD prefix.
    // read_unaligned: geo_buf is a byte array (u8-aligned); DISK_GEOMETRY_EX
    // needs 8-byte alignment on MSVC — a plain deref trips the debug
    // misaligned-deref abort (CI 46831592534).
    let geo: DISK_GEOMETRY_EX =
        unsafe { geo_buf.as_ptr().cast::<DISK_GEOMETRY_EX>().read_unaligned() };
    let sector = geo.Geometry.BytesPerSector;
    // STORAGE_PROPERTY_QUERY: PropertyId u32 + QueryType u32 +
    // AdditionalParameters [u8; 1] — 9 bytes, padded to 12 as the C
    // sizeof; DeviceIoControl expects the full sizeof as nInBufferSize
    // (verified against windows 0.62.2 field layout).
    let mut query: STORAGE_PROPERTY_QUERY = unsafe { std::mem::zeroed() };
    query.PropertyId = StorageAccessAlignmentProperty;
    query.QueryType = PropertyStandardQuery;
    let mut out = [0u8; 256];
    let mut r2 = 0u32;
    // SAFETY: valid POD query struct; 256-byte output buffer (well above
    // sizeof(STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR)); the result is only
    // re-interpreted after the IOCTL reports success and enough bytes.
    let q = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            // ptr::addr_of!: never materialize a reference to the struct
            // (its trailing [u8;1] tail makes &-taking trip the misaligned-
            // deref lint on MSVC debug builds — CI run 46830505716).
            Some(std::ptr::addr_of!(query) as *const core::ffi::c_void),
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            Some(out.as_mut_ptr() as *mut core::ffi::c_void),
            out.len() as u32,
            Some(&mut r2),
            None,
        )
    };
    let mut physical = 0u32;
    if q.is_ok() && r2 as usize >= std::mem::size_of::<STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR>() {
        // SAFETY: the IOCTL contract fills the descriptor first in the
        // output buffer; r2 confirms it fits — copying a POD.
        let desc: STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR = unsafe {
            out.as_ptr()
                .cast::<STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR>()
                .read_unaligned()
        };
        physical = desc.BytesPerPhysicalSector;
    } else if let Err(e) = q {
        // The physical-sector query failing is survivable (physical
        // defaults to the logical sector in the constructor) but is never
        // silent: the HRESULT is logged with the operation.
        tracing::warn!(code = e.code().0, "IOCTL_STORAGE_QUERY_PROPERTY failed");
    }
    // windows 0.62 types DISK_GEOMETRY_EX.DiskSize as i64; sizes are positive.
    Ok((geo.DiskSize as u64, sector, physical))
}

/// File-backed fallback for handles that are plain files (`\\?\` paths):
/// GetFileSizeEx on the same handle.
fn query_file_fallback(
    handle: windows::Win32::Foundation::HANDLE,
) -> std::result::Result<(u64, u32, u32), Error> {
    let mut size = 0i64;
    // SAFETY: valid handle; the call only writes to `size`.
    if unsafe { GetFileSizeEx(handle, &mut size) }.is_err() || size <= 0 {
        return Err(Error::device(
            "device reports no geometry and no file size",
            0,
        ));
    }
    Ok((size as u64, 512, 512))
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
            return Err(Error::device("invalid sector size", 0));
        }
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or_else(|| Error::device("read offset+length overflow", 0))?;
        if end > self.size {
            return Err(Error::device("read beyond end of device", end));
        }
        let mut guard = self
            .scratch
            .lock()
            .map_err(|_| Error::device("device scratch lock poisoned", 0))?;
        // Sector-clamped tiling through the scratch buffer — the algorithm
        // lives in device::clamped_read (platform-independent, unit-tested on
        // every platform); this closure is the Win32 read of one
        // sector-aligned chunk.
        super::clamped_read(offset, buf, ss, guard.as_mut_slice(), |at, out| {
            self.aligned_read(at, out)
        })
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
        // SAFETY: we own the handle; it is closed exactly once here — the
        // only other close sites are the early-return error paths in
        // `open`, which run before the handle is stored.
        unsafe {
            let _ = CloseHandle(self.handle);
        };
    }
}

/// Probe `\\.\PhysicalDrive0..=31` — a real enumeration; never simulated.
/// Every failure is classified and reported: access-denied separately (the
/// elevation signature the bridge surfaces as a typed state), everything
/// else with its message. Never a silent empty list
/// (AUDIT-PRIVILEGE §1: that silent list was the audit's central finding).
pub fn enumerate_physical_drives() -> DeviceEnumeration {
    let mut out = DeviceEnumeration::default();
    for n in 0..PHYSICAL_DRIVE_PROBE_COUNT {
        let path = format!(r"\\.\PhysicalDrive{n}");
        match RawDevice::open(&path) {
            Ok(dev) => out.descriptors.push(dev.descriptor()),
            Err(Error::Windows { code, message: _ }) if is_access_denied(code) => {
                out.denied.push(path);
            }
            Err(e) => {
                tracing::warn!(path, error = %e, "physical drive probe failed");
                out.failed.push((path, e.to_string()));
            }
        }
    }
    out
}

// The classification + enumeration tests live in device/mod.rs and run on
// every platform (the privilege boundary must not be Windows-only testable).

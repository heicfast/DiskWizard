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

/// `HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED)` — what CreateFileW returns for
/// physical drive access without administrative privileges
/// (ERROR_ACCESS_DENIED = winerror.h line 5; HRESULT encoding per
/// learn.microsoft.com/windows/win32/seccrypto/common-hresult-values).
/// Platform-independent so the classification the privilege boundary
/// depends on (docs/ADR/0002-privilege-model.md) is unit-tested everywhere.
pub const ACCESS_DENIED_HRESULT: i32 = 0x8007_0005u32 as i32;

/// True when an HRESULT is ERROR_ACCESS_DENIED.
pub fn is_access_denied(hresult: i32) -> bool {
    hresult == ACCESS_DENIED_HRESULT
}

/// Result of probing the physical drives: what opened, what was denied for
/// lack of elevation, and what failed for other reasons (with messages).
#[derive(Debug, Default)]
pub struct DeviceEnumeration {
    pub descriptors: Vec<DeviceDescriptor>,
    /// Paths that failed with ERROR_ACCESS_DENIED (the elevation signature).
    pub denied: Vec<String>,
    /// (path, message) for every other failure — reported, never swallowed.
    pub failed: Vec<(String, String)>,
}

impl DeviceEnumeration {
    /// True when nothing opened and at least one probe was access-denied:
    /// the "this process is not elevated" signature.
    pub fn fully_denied(&self) -> bool {
        self.descriptors.is_empty() && !self.denied.is_empty()
    }
}

/// Enumeration outcome on platforms without the raw layer: always empty
/// (see `list_devices`).
#[cfg(not(windows))]
pub mod raw {
    pub use super::DeviceEnumeration;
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
            return Err(Error::device("device image is empty", 0));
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
            .ok_or_else(|| Error::device("read offset+length overflow", 0))?;
        if end > self.size {
            return Err(Error::device("read beyond end of device", end));
        }
        let mut f = self
            .file
            .lock()
            .map_err(|_| Error::device("device lock poisoned", 0))?;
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
        assert!(
            align.is_power_of_two() && align > 0,
            "alignment must be a power of two"
        );
        let storage = vec![0u8; len + align - 1].into_boxed_slice();
        let base = storage.as_ptr() as usize;
        let offset = ((base + align - 1) & !(align - 1)) - base;
        Self {
            storage,
            offset,
            len,
        }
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

/// A partition view over another device: reads clamp to `[base, base + len)`,
/// bounds-enforced, read-only. This is the device the NTFS engine consumes
/// when a whole-disk device is partitioned (see `partitions.rs`).
pub struct OffsetDevice {
    inner: std::sync::Arc<dyn Device>,
    base: u64,
    len: u64,
    sector: u32,
    physical: u32,
    descriptor: DeviceDescriptor,
}

impl OffsetDevice {
    pub fn new(inner: std::sync::Arc<dyn Device>, base: u64, len: u64) -> Self {
        let sector = inner.sector_size();
        let physical = inner.physical_sector_size();
        let mut descriptor = inner.descriptor();
        descriptor.id = format!("{}+{}", descriptor.id, base);
        descriptor.kind = "partition";
        descriptor.size = len;
        Self {
            inner,
            base,
            len,
            sector,
            physical,
            descriptor,
        }
    }
}

impl Device for OffsetDevice {
    fn size(&self) -> u64 {
        self.len
    }
    fn sector_size(&self) -> u32 {
        self.sector
    }
    fn physical_sector_size(&self) -> u32 {
        self.physical
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or_else(|| Error::device("partition read offset+length overflow", 0))?;
        if end > self.len {
            return Err(Error::device("read beyond end of partition", end));
        }
        self.inner.read_at(self.base + offset, buf)
    }
    fn descriptor(&self) -> DeviceDescriptor {
        self.descriptor.clone()
    }
}

/// Real device enumeration. Windows: probes `\\.\PhysicalDriveN` through
/// the raw layer, classifying every failure (access-denied separately — the
/// elevation signature; docs/ADR/0002-privilege-model.md). Other platforms:
/// an empty enumeration (the honest platform state — no simulated devices,
/// ever).
pub fn list_devices() -> DeviceEnumeration {
    #[cfg(windows)]
    {
        crate::device::raw::enumerate_physical_drives()
    }
    #[cfg(not(windows))]
    {
        DeviceEnumeration::default()
    }
}

/// Sector-clamped read for raw-device backends whose physical transfers must
/// be sector-aligned in offset and length (Microsoft "File buffering" rules —
/// worklog/PLATFORM-DOCS.md §2). Platform-independent on purpose: the tiling
/// algorithm is where the >1 MiB transfer bug class lives, so it is compiled
/// and unit-tested on every platform, not just where the Win32 calls are.
///
/// The requested range `[offset, offset + buf.len())` is covered by
/// sector-aligned scratch reads over `[floor/ceil-clamped] [first, last)`:
/// each scratch chunk of at most `scratch.len()` bytes is read via
/// `read_aligned(absolute_offset, slice)`, and exactly its intersection with
/// the requested range is copied into `buf`. Every byte of `buf` is therefore
/// written exactly once — including spans larger than the scratch buffer (the
/// original Windows-only implementation zero-filled the tail of exact
/// scratch-multiple spans and panicked or errored on others — found by audit
/// D and by device-e2e selfcheck "recover: 9 ok, 2 failed", run 46513579975).
///
/// # Errors
/// Propagates the first `read_aligned` error unchanged; returns an error if
/// `sector` is zero or `scratch` is smaller than one sector.
#[cfg(any(windows, test))]
pub(crate) fn clamped_read(
    offset: u64,
    buf: &mut [u8],
    sector: u64,
    scratch: &mut [u8],
    mut read_aligned: impl FnMut(u64, &mut [u8]) -> Result<()>,
) -> Result<()> {
    if sector == 0 {
        return Err(Error::device("invalid sector size", 0));
    }
    if (scratch.len() as u64) < sector {
        return Err(Error::device("scratch buffer below one sector", 0));
    }
    let len = buf.len() as u64;
    if len == 0 {
        return Ok(());
    }
    let end = offset
        .checked_add(len)
        .ok_or_else(|| Error::device("read offset+length overflow", 0))?;
    let first = offset - (offset % sector);
    let last = end.div_ceil(sector) * sector;
    let mut pos = first;
    while pos < last {
        // `last - pos` is a sector multiple; rounding down after the
        // scratch clamp keeps every read sector-aligned and ≥ one sector.
        let mut want = (last - pos).min(scratch.len() as u64);
        want -= want % sector;
        read_aligned(pos, &mut scratch[..want as usize])?;
        // Copy exactly this chunk's intersection with [offset, end).
        let from = offset.max(pos);
        let to = end.min(pos + want);
        if to > from {
            let src = (from - pos) as usize;
            let dst = (from - offset) as usize;
            let n = (to - from) as usize;
            buf[dst..dst + n].copy_from_slice(&scratch[src..src + n]);
        }
        pos += want;
    }
    Ok(())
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
    fn access_denied_classification() {
        // ERROR_ACCESS_DENIED, HRESULT-encoded (0x80070005).
        assert!(is_access_denied(ACCESS_DENIED_HRESULT));
        // Every other code is not access-denied — including the raw win32
        // line number 5, the DEVICE_NOT_READY-style range, and 0.
        assert!(!is_access_denied(0));
        assert!(!is_access_denied(5));
        assert!(!is_access_denied(0x8007_000Eu32 as i32));
    }

    #[test]
    fn fully_denied_signature() {
        let mut e = DeviceEnumeration::default();
        assert!(!e.fully_denied(), "empty enumeration is not 'denied'");
        e.denied.push(r"\\.\PhysicalDrive0".into());
        assert!(
            e.fully_denied(),
            "no devices + denials = the elevation signature"
        );
        e.descriptors.push(DeviceDescriptor {
            id: "d".into(),
            path: "d".into(),
            size: 1,
            sector_size: 512,
            physical_sector_size: 512,
            kind: "physical",
        });
        assert!(
            !e.fully_denied(),
            "at least one open device means the process IS elevated for it"
        );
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

    /// Fake sector-aligned backend: a byte image plus the alignment contract
    /// enforced on every physical transfer.
    struct FakeAligned {
        image: Vec<u8>,
        sector: u64,
    }

    impl FakeAligned {
        fn new(image: Vec<u8>, sector: u64) -> Self {
            Self { image, sector }
        }
        fn read(&self, at: u64, out: &mut [u8]) -> Result<()> {
            // Physical-transfer contract: sector-aligned offset AND length.
            assert!(
                at.is_multiple_of(self.sector) && (out.len() as u64).is_multiple_of(self.sector),
                "misaligned physical transfer: at {at} len {}",
                out.len()
            );
            let end = at + out.len() as u64;
            if end > self.image.len() as u64 {
                return Err(Error::device("read beyond end of fake device", at));
            }
            out.copy_from_slice(&self.image[at as usize..end as usize]);
            Ok(())
        }
    }

    /// One clamped_read case: expected bytes must round-trip byte-identically
    /// and every physical transfer must be sector-aligned.
    fn clamped_case(device: &FakeAligned, offset: u64, len: u64, scratch_len: u64) {
        let (len, scratch_len) = (len as usize, scratch_len as usize);
        let mut scratch = vec![0xA5u8; scratch_len];
        let mut out = vec![0u8; len];
        clamped_read(offset, &mut out, device.sector, &mut scratch, |at, o| {
            device.read(at, o)
        })
        .unwrap_or_else(|e| panic!("clamped_read({offset}, {len}) failed: {e}"));
        let expect = &device.image[offset as usize..offset as usize + len];
        assert_eq!(
            out, expect,
            "clamped_read({offset}, {len}) content mismatch"
        );
    }

    #[test]
    fn clamped_read_regression_over_scratch_spans() {
        // >1 MiB transfers through a 1 MiB scratch: the original Windows-only
        // implementation panicked (debug), returned a bogus error (release,
        // non-multiple), or silently zero-filled the tail (exact multiple).
        for sector in [512u64, 4096] {
            let image: Vec<u8> = (0..4 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
            let dev = FakeAligned::new(image, sector);
            // exact scratch multiple (was: silent zero-fill of the tail)
            clamped_case(&dev, 0, 2 * 1024 * 1024, 1024 * 1024);
            // non-multiple over scratch (was: panic / bogus error)
            clamped_case(&dev, 0, (2 * 1024 * 1024) + 123, 1024 * 1024);
            clamped_case(&dev, 0, 3 * 1024 * 1024 + 5, 1024 * 1024);
            // unaligned head and tail, many chunks
            clamped_case(&dev, sector + 37, 1024 * 1024 + sector + 91, 1024 * 1024);
            clamped_case(&dev, 2 * sector + 1, 5 * 512, 1024 * 1024);
            // small reads, sector-boundary crossing
            clamped_case(&dev, sector - 3, 7, 1024 * 1024);
            clamped_case(&dev, 0, 1, 1024 * 1024);
            // odd-sized scratch (not a sector multiple)
            clamped_case(&dev, sector, 3 * sector + 100, 3 * sector + 50);
            // large-ish device with 4 KiB sectors must also tile
            if sector == 4096 {
                clamped_case(&dev, 0, 4 * 1024 * 1024, 1024 * 1024);
            }
        }
    }

    #[test]
    fn clamped_read_rejects_bad_geometry_and_propagates_errors() {
        let mut scratch = vec![0u8; 1024];
        let mut out = [0u8; 4];
        // zero sector size rejected
        assert!(clamped_read(0, &mut out, 0, &mut scratch, |_, _| Ok(())).is_err());
        // scratch below one sector rejected
        let mut tiny_scratch = [0u8; 8];
        assert!(clamped_read(0, &mut out, 512, &mut tiny_scratch, |_, _| Ok(())).is_err());
        // underlying read error propagates unchanged
        let err = clamped_read(0, &mut out, 512, &mut scratch, |_, _| {
            Err(Error::parse("injected read failure", 42))
        })
        .unwrap_err();
        assert!(err.to_string().contains("injected read failure"));
        // zero-length read is a no-op without touching the device
        let mut none = [0u8; 0];
        assert!(clamped_read(12345, &mut none, 512, &mut scratch, |_, _| {
            Err(Error::parse("must not be called", 0))
        })
        .is_ok());
    }
}

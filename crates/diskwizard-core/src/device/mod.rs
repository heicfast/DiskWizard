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
            .ok_or_else(|| Error::parse("partition read offset+length overflow", 0))?;
        if end > self.len {
            return Err(Error::parse("read beyond end of partition", end as usize));
        }
        self.inner.read_at(self.base + offset, buf)
    }
    fn descriptor(&self) -> DeviceDescriptor {
        self.descriptor.clone()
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

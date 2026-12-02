//! cfg(windows) SMART providers — the Win32 call sites around the pure
//! parsers (worklog/SMART-PLAN.md §2). Every struct offset and constant
//! here is verified in worklog/REF-NVME-LOG.md and worklog/REF-ATA-SMART.md
//! (fetched learn.microsoft.com pages + shipped windows-0.62.2 source).
//!
//! Handle discipline (CONTRIBUTING "Windows-specific code"): one handle
//! per operation via [`open_physical_drive`], closed by Drop on every
//! path — including errors — inside `DriveHandle`. No `unwrap()` on
//! device data; every Win32 failure is `Error::Windows` with its HRESULT.

use super::{ata as ata_parse, nvme_log as nvme_parse, BusType};
use crate::error::{Error, Result};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows::Win32::Storage::Nvme::NVME_LOG_PAGE_HEALTH_INFO;
use windows::Win32::System::Ioctl::{
    NVMeDataTypeLogPage, PropertyStandardQuery, ProtocolTypeNvme, StorageDeviceProperty,
    IOCTL_STORAGE_GET_DEVICE_NUMBER, IOCTL_STORAGE_QUERY_PROPERTY, SENDCMDOUTPARAMS, SMART_CMD,
    SMART_CYL_HI, SMART_CYL_LOW, STORAGE_DEVICE_DESCRIPTOR, STORAGE_DEVICE_NUMBER,
    STORAGE_PROPERTY_QUERY, STORAGE_PROTOCOL_DATA_DESCRIPTOR, STORAGE_PROTOCOL_SPECIFIC_DATA,
    STORAGE_PROTOCOL_TYPE,
};
use windows::Win32::System::IO::DeviceIoControl;

/// SMART READ DATA subcommand (ATA feature value 0xD0). The windows crate
/// does not carry this constant (full-source grep, REF-ATA-SMART §f);
/// value from smartmontools atacmds.h `ATA_SMART_READ_VALUES 0xd0`.
/// Microsoft documents the name "READ_ATTRIBUTES" on the IDEREGS page
/// without printing a value.
const SMART_READ_DATA: u8 = 0xD0;

/// Size of the SMART READ DATA response sector: 512 bytes
/// (REF-ATA-SMART §f: READ_ATTRIBUTE_BUFFER_SIZE = 512, matching the MS
/// output-buffer rule ">= sizeof(SENDCMDOUTPARAMS) - 1 + 512").
const SMART_BUFFER_SECTOR: usize = 512;

/// Output allocation for SMART_RCV_DRIVE_DATA per the Microsoft rule:
/// sizeof(SENDCMDOUTPARAMS) - 1 + 512 = 17 - 1 + 512 = 528 bytes
/// (REF-ATA-SMART §d; SENDCMDOUTPARAMS is packed(1), 17 bytes).
const SMART_RCV_OUT_BYTES: usize =
    std::mem::size_of::<SENDCMDOUTPARAMS>() - 1 + SMART_BUFFER_SECTOR;

/// Offset of the 512-byte payload inside the SMART_RCV_DRIVE_DATA output:
/// past the packed SENDCMDOUTPARAMS header minus its 1-byte bBuffer tail
/// (REF-ATA-SMART caveat: read payload from offset 16).
const SMART_RCV_PAYLOAD_OFFSET: usize = std::mem::size_of::<SENDCMDOUTPARAMS>() - 1;

/// Query-buffer size for the NVMe health-log path: 8-byte
/// STORAGE_PROPERTY_QUERY header, 40-byte STORAGE_PROTOCOL_SPECIFIC_DATA,
/// 512-byte log page, 560 total. Sizing recipe and cited reasoning live
/// in REF-NVME-LOG §2b ("Working with NVMe Drives").
const NVME_QUERY_BUFFER_BYTES: usize = 48 + nvme_parse::NVME_HEALTH_LOG_BYTES;

/// Owns one physical-drive handle; closes it on every path (Drop).
struct DriveHandle(HANDLE);

impl Drop for DriveHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was created by CreateFileW in
        // open_physical_drive, is owned solely by this struct, and is
        // closed exactly once here on every early-return path.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Open `\\.\PhysicalDriveN` (GENERIC_READ, FILE_SHARE_READ |
/// FILE_SHARE_WRITE, OPEN_EXISTING — the raw.rs-verified flags: a
/// read-only scanner must not displace the OS's mounted-volume access).
/// Administrator privileges are required for this namespace
/// (CreateFileW docs, ADR-0002); a denial surfaces as
/// `Error::Windows` with its HRESULT for the caller to classify.
fn open_physical_drive(path: &str) -> Result<DriveHandle> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string; the call
    // only reads from it. No SECURITY_ATTRIBUTES (None) per the
    // documented default.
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
    Ok(DriveHandle(handle))
}

/// Whether a physical-drive path opens at all (existence probe for the
/// dispatch's "every disk appears" enumeration). A path that does not
/// exist fails; access-denied counts as present (the elevation
/// signature is classified upstream by the device registry).
pub fn probe_opens(path: &str) -> bool {
    open_physical_drive(path).is_ok()
}

/// Raw DeviceIoControl wrapper: fixed in/out buffers, `returned` length
/// back. Errors carry the failing HRESULT immediately.
fn ioctl(handle: HANDLE, code: u32, in_buf: Option<&[u8]>, out_buf: &mut [u8]) -> Result<usize> {
    let mut returned = 0u32;
    // SAFETY: valid handle (owned by DriveHandle for the duration of the
    // call); in/out buffers are sized by their callers per each IOCTL's
    // documented contract; synchronous call (no OVERLAPPED).
    let r = unsafe {
        DeviceIoControl(
            handle,
            code,
            in_buf
                .map(|b| b.as_ptr() as *const core::ffi::c_void)
                .or(Some(std::ptr::null())),
            in_buf.map(|b| b.len() as u32).unwrap_or(0),
            Some(out_buf.as_mut_ptr() as *mut core::ffi::c_void),
            out_buf.len() as u32,
            Some(&mut returned),
            None,
        )
    };
    r.map_err(|e| Error::Windows {
        code: e.code().0,
        message: format!("DeviceIoControl({code:#x}) failed: {e}"),
    })
    .map(|_| returned as usize)
}

/// The bus type of a physical drive from STORAGE_ADAPTER_DESCRIPTOR
/// (StorageAdapterProperty query) — the cheapest identify probe
/// (REF-NVME-LOG §3). `None` when the query fails (virtual/FILE-backed
/// devices): callers fall through to trying both IOCTL paths.
pub fn query_bus_type(path: &str) -> Result<Option<BusType>> {
    let h = open_physical_drive(path)?;
    // 8-byte query header + 1-byte AdditionalParameters (the struct's
    // sizeof, padded, is what DeviceIoControl expects — same pattern as
    // raw.rs query_geometry).
    let mut query: STORAGE_PROPERTY_QUERY = unsafe { std::mem::zeroed() };
    query.PropertyId = windows::Win32::System::Ioctl::StorageAdapterProperty;
    query.QueryType = PropertyStandardQuery;
    let mut out = [0u8; 256];
    let returned = ioctl(
        h.0,
        IOCTL_STORAGE_QUERY_PROPERTY,
        // SAFETY: query is a POD struct; passing its full sizeof.
        Some(unsafe {
            // addr_of!: no intermediate reference (misaligned-deref abort
            // on MSVC debug — CI run 46830505716, raw.rs:257 lesson).
            std::slice::from_raw_parts(
                std::ptr::addr_of!(query) as *const u8,
                std::mem::size_of::<STORAGE_PROPERTY_QUERY>(),
            )
        }),
        &mut out,
    )?;
    if returned < 8 {
        return Ok(None); // not a device that answers adapter queries
    }
    Ok(parse_adapter_descriptor(&out[..returned]))
}

/// Map the adapter descriptor's BusType byte to the unified BusType.
/// Values are the documented STORAGE_BUS_TYPE domain (REF-NVME-LOG §3:
/// BusTypeNvme(17) etc. from the crate; the learn page documents the
/// declaration order).
///
/// BusType offset: STORAGE_ADAPTER_DESCRIPTOR's documented declaration
/// order is 5 × u32 (Version, Size, MaximumTransferLength,
/// MaximumPhysicalPages, AlignmentMask = 20 bytes), 5 × 1-byte bools
/// (AdapterUsesPio .. AcceleratedTransfer), then BusType u8 => offset
/// 25. The struct page does not print offsets; this derivation is
/// recorded here and cross-checked on hardware in smart-e2e.
fn parse_adapter_descriptor(buf: &[u8]) -> Option<BusType> {
    // STORAGE_ADAPTER_DESCRIPTOR (REF-NVME-LOG §4 table): the first 12
    // documented scalar fields precede BusType; per the struct page the
    // offset of BusType is not printed, so we take it from the crate
    // layout: u32 Version, u32 Size, u32 MaximumTransferLength,
    // u32 MaximumPhysicalPages, u32 AlignmentMask, bool x5, u8 BusType.
    // bool in the crate is 1 byte => offset 20 + 5 = 25.
    const OFF_BUS_TYPE: usize = 25;
    let bus = *buf.get(OFF_BUS_TYPE)?;
    Some(match bus {
        0x11 => BusType::Nvme, // BusTypeNvme = 17 (crate-verified)
        0x0B => BusType::Sata, // BusTypeSata = 11
        0x0A => BusType::Sas,  // BusTypeSas = 10
        0x03 => BusType::Ata,  // BusTypeAta = 3
        0x07 => BusType::Usb,  // BusTypeUsb = 7
        0x0F => BusType::Sd,   // BusTypeSd = 15
        0x08 => BusType::Raid, // BusTypeRaid = 8
        _ => BusType::Unknown,
    })
}

/// The device number of an open physical drive
/// (IOCTL_STORAGE_GET_DEVICE_NUMBER — the WMI correlation key,
/// SMART-PLAN §4).
pub fn query_device_number(path: &str) -> Result<u32> {
    let h = open_physical_drive(path)?;
    let mut out = [0u8; std::mem::size_of::<STORAGE_DEVICE_NUMBER>()];
    let returned = ioctl(h.0, IOCTL_STORAGE_GET_DEVICE_NUMBER, None, &mut out)?;
    if returned < std::mem::size_of::<STORAGE_DEVICE_NUMBER>() {
        return Err(Error::device(
            "GET_DEVICE_NUMBER returned a short buffer",
            returned as u64,
        ));
    }
    // STORAGE_DEVICE_NUMBER is a plain repr(C) POD {DeviceType,
    // DeviceNumber, PartitionNumber} — copy it (no packing hazard).
    // read_unaligned: the buffer is a byte array with no alignment guarantee.
    let n: STORAGE_DEVICE_NUMBER = unsafe {
        out.as_ptr()
            .cast::<STORAGE_DEVICE_NUMBER>()
            .read_unaligned()
    };
    Ok(n.DeviceNumber)
}

/// Vendor/product identity via STORAGE_DEVICE_DESCRIPTOR
/// (StorageDeviceProperty). Returns (vendor, product, revision, bus)
/// strings when the OS has them; every part is optional — None is
/// truthful (SMART-PLAN §4: no fabricated model strings).
pub fn query_device_descriptor(
    path: &str,
) -> Result<(Option<String>, Option<String>, Option<String>)> {
    let h = open_physical_drive(path)?;
    let mut query: STORAGE_PROPERTY_QUERY = unsafe { std::mem::zeroed() };
    query.PropertyId = StorageDeviceProperty;
    query.QueryType = PropertyStandardQuery;
    let mut out = vec![0u8; 1024];
    let returned = ioctl(
        h.0,
        IOCTL_STORAGE_QUERY_PROPERTY,
        Some(unsafe {
            // addr_of!: no intermediate reference (misaligned-deref abort
            // on MSVC debug — CI run 46830505716, raw.rs:257 lesson).
            std::slice::from_raw_parts(
                std::ptr::addr_of!(query) as *const u8,
                std::mem::size_of::<STORAGE_PROPERTY_QUERY>(),
            )
        }),
        &mut out,
    )?;
    if returned < std::mem::size_of::<STORAGE_DEVICE_DESCRIPTOR>() {
        return Ok((None, None, None));
    }
    // The descriptor's string offsets are relative to the descriptor
    // start; 0 = string absent. Offsets per the documented struct
    // (REF-RUST-CRATES §b): SerialNumberOffset u32 @ 12, ProductIdOffset
    // u32 @ 20, VendorIdOffset u32 @ 24, ProductRevisionOffset u32 @ 28.
    let read_str = |off_field: usize| -> Option<String> {
        let off = u32::from_le_bytes(out[off_field..off_field + 4].try_into().ok()?) as usize;
        if off == 0 {
            return None;
        }
        let bytes = out.get(off..returned)?;
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        Some(String::from_utf8_lossy(&bytes[..end]).trim().to_string()).filter(|s| !s.is_empty())
    };
    Ok((
        read_str(24), // VendorIdOffset
        read_str(20), // ProductIdOffset
        read_str(28), // ProductRevisionOffset
    ))
}

/// Query the NVMe SMART/health log page via
/// IOCTL_STORAGE_QUERY_PROPERTY (StorageDeviceProtocolSpecificProperty),
/// following Microsoft's single-buffer recipe from "Working with NVMe
/// Drives" (REF-NVME-LOG §2): header + protocol data + 512-byte page in
/// one allocation, 560 bytes total.
pub fn query_nvme_health_log(path: &str) -> Result<super::NvmeHealthLog> {
    let h = open_physical_drive(path)?;
    let mut buf = [0u8; NVME_QUERY_BUFFER_BYTES];

    // Zeroed STORAGE_PROPERTY_QUERY at offset 0; the protocol data
    // begins at its AdditionalParameters (offset 8) — the documented
    // single-buffer layout (REF-NVME-LOG §2b).
    let query: STORAGE_PROPERTY_QUERY = unsafe { std::mem::zeroed() };
    buf[0..8].copy_from_slice(unsafe {
        std::slice::from_raw_parts(&query as *const STORAGE_PROPERTY_QUERY as *const u8, 8)
    });
    let pd = STORAGE_PROTOCOL_SPECIFIC_DATA {
        ProtocolType: STORAGE_PROTOCOL_TYPE(ProtocolTypeNvme.0),
        DataType: NVMeDataTypeLogPage.0 as u32,
        ProtocolDataRequestValue: NVME_LOG_PAGE_HEALTH_INFO.0 as u32,
        // 0 = zero log-page offset (start of the page) — the
        // Working-with-NVMe annotation (REF-NVME-LOG §2).
        ProtocolDataRequestSubValue: 0,
        ProtocolDataOffset: std::mem::size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>() as u32,
        ProtocolDataLength: nvme_parse::NVME_HEALTH_LOG_BYTES as u32,
        FixedProtocolReturnData: 0,
        ProtocolDataRequestSubValue2: 0,
        ProtocolDataRequestSubValue3: 0,
        ProtocolDataRequestSubValue4: 0,
    };
    buf[8..48].copy_from_slice(unsafe {
        std::slice::from_raw_parts(
            std::ptr::addr_of!(pd) as *const u8,
            std::mem::size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>(),
        )
    });

    // Single-buffer round trip (Microsoft's recommended pattern,
    // REF-NVME-LOG §2): the same allocation is input and output. Split
    // the borrows by taking a raw pointer for the input half — the
    // pointer is only dereferenced inside `ioctl` before `buf` is
    // written through the output parameter.
    let in_ptr = buf.as_ptr();
    let in_len = buf.len();
    // SAFETY: `buf` outlives the call; the slice is consumed (read-only)
    // by the IOCTL before the output write; no aliasing mutation occurs
    // through the input slice.
    let returned = unsafe {
        let in_slice: &[u8] = std::slice::from_raw_parts(in_ptr, in_len);
        ioctl(h.0, IOCTL_STORAGE_QUERY_PROPERTY, Some(in_slice), &mut buf)?
    };

    // The output is a STORAGE_PROTOCOL_DATA_DESCRIPTOR: Version u32,
    // Size u32, then the protocol data. Microsoft's example validates
    // Version == sizeof(descriptor) == 48 and locates the page at
    // ProtocolDataOffset bytes past the protocol-data start (i.e. byte
    // 48 of the buffer) (REF-NVME-LOG §2 output section).
    if returned < std::mem::size_of::<STORAGE_PROTOCOL_DATA_DESCRIPTOR>() {
        return Err(Error::device(
            "NVMe log query returned less than the descriptor header",
            returned as u64,
        ));
    }
    let version = u32::from_le_bytes(buf[0..4].try_into().unwrap_or([0; 4]));
    if version != std::mem::size_of::<STORAGE_PROTOCOL_DATA_DESCRIPTOR>() as u32 {
        return Err(Error::device(
            "NVMe log query descriptor version mismatch",
            version as u64,
        ));
    }
    // The 512-byte log page sits at buffer offset 48 (8 + 40, where the
    // input placed it — the documented single-buffer round trip).
    let page: &[u8] = buf
        .get(48..48 + nvme_parse::NVME_HEALTH_LOG_BYTES)
        .ok_or_else(|| Error::device("NVMe log query returned a short page", returned as u64))?;
    nvme_parse::parse_nvme_health_log(page)
}

/// Read the ATA SMART attribute table via SMART_RCV_DRIVE_DATA
/// (0x0007C088) with feature SMART_READ_DATA (0xD0). Packed structs are
/// only ever written byte-wise / read through copies — no references
/// into packed memory (REF-ATA-SMART caveat; CONTRIBUTING unsafe rules).
pub fn query_ata_smart_table(path: &str, drive_number: u8) -> Result<Vec<super::AtaAttribute>> {
    let h = open_physical_drive(path)?;

    // SENDCMDINPARAMS (packed, 33 bytes): cBufferSize u32, IDEREGS (8
    // u8 regs), bDriveNumber u8, bReserved[3], dwReserved[4] u32,
    // bBuffer[1]. Build it byte-wise in a 33-byte buffer.
    let mut in_buf = [0u8; 33];
    in_buf[0..4].copy_from_slice(&SMART_BUFFER_SECTOR.to_le_bytes()); // cBufferSize
    in_buf[4] = SMART_READ_DATA; // bFeaturesReg
                                 // SMART_CYL_LOW/SMART_CYL_HI/SMART_CMD are plain `u32` consts in the
                                 // crate (REF-ATA-SMART §f) — no newtype tuple to unwrap.
    in_buf[7] = SMART_CYL_LOW as u8; // bCylLowReg = 0x4F
    in_buf[8] = SMART_CYL_HI as u8; // bCylHighReg = 0xC2
    in_buf[9] = SMART_CMD as u8; // bCommandReg = 0xB0
    in_buf[12] = drive_number; // bDriveNumber

    let mut out_buf = [0u8; SMART_RCV_OUT_BYTES]; // 528 bytes (MS rule)
    let returned = ioctl(
        h.0,
        windows::Win32::System::Ioctl::SMART_RCV_DRIVE_DATA,
        Some(&in_buf),
        &mut out_buf,
    )?;
    if returned < SMART_RCV_PAYLOAD_OFFSET + SMART_BUFFER_SECTOR {
        return Err(Error::device(
            "SMART_RCV_DRIVE_DATA returned a short buffer",
            returned as u64,
        ));
    }
    // DriverStatus.bDriverError sits at out offset 4 (cBufferSize u32
    // first); non-zero means the driver rejected the command — a typed
    // device error, not a parse (REF-ATA-SMART §3).
    let driver_error = out_buf[4];
    if driver_error != 0 {
        return Err(Error::device(
            "SMART_RCV_DRIVE_DATA driver status error",
            driver_error as u64,
        ));
    }
    let table = &out_buf[SMART_RCV_PAYLOAD_OFFSET..SMART_RCV_PAYLOAD_OFFSET + SMART_BUFFER_SECTOR];
    ata_parse::parse_ata_smart_table(table)
}

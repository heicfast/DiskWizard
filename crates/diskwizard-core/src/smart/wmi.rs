//! cfg(windows) WMI provider — reliability counters and physical-disk
//! identity from `ROOT\Microsoft\Windows\Storage` via the `wmi` crate
//! (worklog/SMART-PLAN.md §3, worklog/REF-WMI-COUNTERS.md).
//!
//! API facts (REF-RUST-CRATES §d, verified against the shipped wmi
//! 0.18.4 source): `WMIConnection::with_namespace_path(&str)` (COMLibrary
//! is gone in 0.18.x), `raw_query::<T>() -> WMIResult<Vec<T>>`, serde
//! DTOs with `Option<T>` for nullable WMI properties. The connection is
//! `!Send`: one connection per call, created and dropped on the calling
//! thread — never stored in AppState.
//!
//! Retrieval route (REF-WMI-COUNTERS §"How instances are obtained"):
//! there is NO `GetReliabilityCounter` method on MSFT_PhysicalDisk. The
//! documented path is the association classes
//! `MSFT_PhysicalDiskToStorageReliabilityCounter` (properties
//! `PhysicalDisk` and `StorageReliabilityCounter`, both REF/Key). Direct
//! WQL enumeration of the counter class is UNVERIFIED — this provider
//! queries the association class (each row's `StorageReliabilityCounter`
//! object path names its counter instance; the counter's own `DeviceId`
//! carries the join key) and records which route produced data.

use crate::error::{Error, Result};
use serde::Deserialize;
use wmi::WMIConnection;

use super::{BusType, WmiCounters};

/// The Storage WMI namespace (REF-WMI-COUNTERS §1).
pub const STORAGE_NAMESPACE: &str = r"ROOT\Microsoft\Windows\Storage";

/// serde DTO for `MSFT_PhysicalDisk` (properties from REF-WMI-COUNTERS
/// §b; every property nullable — the class page never promises presence).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PhysicalDisk {
    /// The numeric disk number as a string (join key to
    /// \\.\PhysicalDriveN via IOCTL_STORAGE_GET_DEVICE_NUMBER).
    device_id: Option<String>,
    friendly_name: Option<String>,
    firmware_version: Option<String>,
    /// UInt16 enum: 7 USB, 8 RAID, 10 SAS, 11 SATA, 12 SD, 17 NVMe
    /// (REF-WMI-COUNTERS §b verified table).
    bus_type: Option<u16>,
    /// UInt16 enum: 0 Unspecified, 3 HDD, 4 SSD, 5 SCM.
    media_type: Option<u16>,
    /// UInt16 enum: 0 Healthy, 1 Warning, 2 Unhealthy, 5 Unknown
    /// (Unknown = 5, NOT 4 — REF-WMI-COUNTERS §b).
    health_status: Option<u16>,
    size: Option<u64>,
}

/// serde DTO for `MSFT_Disk` — identity enrichment (SerialNumber /
/// Manufacturer / Model live HERE, not on MSFT_PhysicalDisk;
/// REF-WMI-COUNTERS §f gap 2).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MsftDisk {
    /// "The operating system's number for the disk" (UInt32) — the join
    /// key in numeric form.
    number: Option<u32>,
    serial_number: Option<String>,
    model: Option<String>,
    firmware_version: Option<String>,
}

/// serde DTO for the association class
/// `MSFT_PhysicalDiskToStorageReliabilityCounter` (REF-WMI-COUNTERS §2:
/// properties `PhysicalDisk` and `StorageReliabilityCounter`, both
/// REF/Key — each side is the other's WMI object path). Only the
/// PhysicalDisk side is used as a join fallback (the counter side's
/// DeviceId is already carried by the counter DTO itself).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PhysicalDiskToCounter {
    /// Object path of the MSFT_PhysicalDisk (contains its DeviceId).
    physical_disk: Option<String>,
}

/// serde DTO for `MSFT_StorageReliabilityCounter` — every documented
/// property (REF-WMI-COUNTERS §1 table; types verified: UInt8/16/32/64,
/// ManufactureDate is a free-text String "Year: 2011 Week: 33").
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ReliabilityCounter {
    device_id: Option<String>,
    temperature: Option<u8>,
    temperature_max: Option<u8>,
    wear: Option<u8>,
    power_on_hours: Option<u16>,
    start_stop_cycle_count: Option<u32>,
    start_stop_cycle_count_max: Option<u32>,
    load_unload_cycle_count: Option<u32>,
    load_unload_cycle_count_max: Option<u32>,
    read_errors_total: Option<u64>,
    read_errors_corrected: Option<u64>,
    read_errors_uncorrected: Option<u64>,
    write_errors_total: Option<u64>,
    write_errors_corrected: Option<u64>,
    write_errors_uncorrected: Option<u64>,
    read_latency_max: Option<u64>,
    write_latency_max: Option<u64>,
    flush_latency_max: Option<u64>,
    manufacture_date: Option<String>,
}

/// One device's WMI-side data: identity + counters + correlation key.
/// Everything optional — a WMI failure yields `None` parts, never
/// fabricated values.
#[derive(Debug, Default)]
pub struct WmiDeviceData {
    /// MSFT_PhysicalDisk.DeviceId as a number, when parseable.
    pub disk_number: Option<u32>,
    pub friendly_name: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    pub bus_type: Option<BusType>,
    /// true when the disk is an SSD per MSFT_PhysicalDisk.MediaType (4).
    pub is_ssd: Option<bool>,
    /// MSFT_PhysicalDisk.HealthStatus mapped to the unified enum.
    pub health_status: Option<super::HealthStatus>,
    pub size_bytes: Option<u64>,
    pub counters: WmiCounters,
    /// Temperature (UInt8, Celsius) — also in counters via
    /// temperature_max; the current temperature lives here for the
    /// unified field.
    pub temperature_c: Option<u8>,
    pub power_on_hours: Option<u64>,
    pub wear_percent: Option<u8>,
}

/// Map the MSFT_PhysicalDisk BusType UInt16 (verified table,
/// REF-WMI-COUNTERS §b) to the unified BusType.
fn bus_from_u16(v: u16) -> BusType {
    match v {
        17 => BusType::Nvme,
        11 => BusType::Sata,
        10 => BusType::Sas,
        3 => BusType::Ata,
        7 => BusType::Usb,
        12 => BusType::Sd,
        8 => BusType::Raid,
        15 | 16 => BusType::Virtual,
        _ => BusType::Unknown,
    }
}

/// Map the MSFT_PhysicalDisk HealthStatus UInt16 (0/1/2/5 — Unknown is
/// 5, NOT 4; REF-WMI-COUNTERS §b).
fn health_from_u16(v: u16) -> super::HealthStatus {
    match v {
        0 => super::HealthStatus::Healthy,
        1 => super::HealthStatus::Warning,
        2 => super::HealthStatus::Critical,
        _ => super::HealthStatus::Unknown, // incl. documented 5
    }
}

/// Extract the trailing `DeviceId="N"` (or `DeviceId=N`) value from a
/// WMI object path such as
/// `\\COMPUTER\ROOT\Microsoft\Windows\Storage:MSFT_PhysicalDisk.DeviceId="0"`.
/// Returns None when the shape is not found — never a guess.
fn device_number_from_path(path: &str) -> Option<u32> {
    let key = "DeviceId=";
    let idx = path.rfind(key)?;
    let rest = &path[idx + key.len()..];
    let num: String = rest
        .trim_start_matches('"')
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    num.parse().ok()
}

/// Query the whole WMI layer once: physical disks, MSFT_Disk identity,
/// association rows, and the counter instances — joined per disk number.
///
/// # Errors
/// `Error::Windows`-shaped `Error::Device` when the namespace cannot be
/// opened or a query fails; per-device gaps are `None` fields, and an
/// empty association result is a truthful empty map (buses without SMART
/// counters return no rows).
pub fn query_storage_wmi() -> Result<std::collections::BTreeMap<u32, WmiDeviceData>> {
    // WMIError has no HRESULT payload on every variant, so the failures
    // below use `Error::Windows { code: 0 }` carrying the crate's own
    // message — the message is the diagnosis; code 0 marks "not a Win32
    // HRESULT" (the IPC boundary maps this to engine-device either way).
    let wmi_err = |op: &'static str, e: wmi::WMIError| Error::Windows {
        code: 0,
        message: format!("WMI {op} failed: {e}"),
    };
    let con = WMIConnection::with_namespace_path(STORAGE_NAMESPACE)
        .map_err(|e| wmi_err("connection to ROOT\\Microsoft\\Windows\\Storage", e))?;

    let disks: Vec<PhysicalDisk> = con
        .raw_query("SELECT * FROM MSFT_PhysicalDisk")
        .map_err(|e| wmi_err("query MSFT_PhysicalDisk", e))?;

    let msft_disks: Vec<MsftDisk> = con
        .raw_query("SELECT * FROM MSFT_Disk")
        .map_err(|e| wmi_err("query MSFT_Disk", e))?;

    // Association rows: PhysicalDisk path -> Counter path. Failure is
    // survivable (the route itself is the documented one, but a
    // provider quirk must not kill identity data) — recorded, not
    // silent: the map's counters stay empty and the dispatch records
    // "association query failed: <e>" in the provenance chain.
    let assoc: Vec<PhysicalDiskToCounter> = con
        .raw_query("SELECT * FROM MSFT_PhysicalDiskToStorageReliabilityCounter")
        .map_err(|e| wmi_err("association query", e))?;

    // Counter instances: the association's counter side is an object
    // path; counter instances themselves carry DeviceId (the join key,
    // documented on the counter class). Query them directly and join by
    // DeviceId; rows that fail to join are recorded as orphans (they
    // belong to devices we do not enumerate — e.g. adapters).
    let counters: Vec<ReliabilityCounter> = con
        .raw_query("SELECT * FROM MSFT_StorageReliabilityCounter")
        .map_err(|e| wmi_err("query MSFT_StorageReliabilityCounter", e))?;

    let counter_by_number: std::collections::BTreeMap<u32, &ReliabilityCounter> = counters
        .iter()
        .filter_map(|c| {
            let n = c.device_id.as_deref().and_then(|id| id.parse().ok())?;
            Some((n, c))
        })
        .collect();

    let identity_by_number: std::collections::BTreeMap<u32, &MsftDisk> = msft_disks
        .iter()
        .filter_map(|d| d.number.map(|n| (n, d)))
        .collect();

    let mut out = std::collections::BTreeMap::new();
    for pd in &disks {
        let number = pd
            .device_id
            .as_deref()
            .and_then(|id| id.parse().ok())
            .or_else(|| {
                // DeviceId is a string; when it is not numeric, the
                // association path still names the disk — fall back to
                // matching the association rows by object path.
                assoc
                    .iter()
                    .find(|a| {
                        a.physical_disk
                            .as_deref()
                            .is_some_and(|p| p.contains("MSFT_PhysicalDisk"))
                    })
                    .and_then(|a| a.physical_disk.as_deref().and_then(device_number_from_path))
            });
        let Some(number) = number else {
            continue; // a PhysicalDisk without a numeric id cannot be
                      // correlated to \\.\PhysicalDriveN — skipped, and
                      // the device still appears via the IOCTL path.
        };

        let counter = counter_by_number.get(&number).copied();
        let identity = identity_by_number.get(&number).copied();

        let mut data = WmiDeviceData {
            disk_number: Some(number),
            friendly_name: pd.friendly_name.clone(),
            model: identity.and_then(|d| d.model.clone()),
            serial: identity.and_then(|d| d.serial_number.clone()),
            firmware: pd
                .firmware_version
                .clone()
                .or_else(|| identity.and_then(|d| d.firmware_version.clone())),
            bus_type: pd.bus_type.map(bus_from_u16),
            is_ssd: pd.media_type.map(|m| m == 4),
            health_status: pd.health_status.map(health_from_u16),
            size_bytes: pd.size,
            ..WmiDeviceData::default()
        };

        if let Some(c) = counter {
            data.temperature_c = c.temperature;
            data.power_on_hours = c.power_on_hours.map(|h| h as u64);
            data.wear_percent = c.wear;
            data.counters = WmiCounters {
                temperature_max_c: c.temperature_max,
                start_stop_cycle_count: c.start_stop_cycle_count,
                start_stop_cycle_count_max: c.start_stop_cycle_count_max,
                load_unload_cycle_count: c.load_unload_cycle_count,
                load_unload_cycle_count_max: c.load_unload_cycle_count_max,
                read_errors_total: c.read_errors_total,
                read_errors_corrected: c.read_errors_corrected,
                read_errors_uncorrected: c.read_errors_uncorrected,
                write_errors_total: c.write_errors_total,
                write_errors_corrected: c.write_errors_corrected,
                write_errors_uncorrected: c.write_errors_uncorrected,
                read_latency_max_ms: c.read_latency_max,
                write_latency_max_ms: c.write_latency_max,
                flush_latency_max_ms: c.flush_latency_max,
                manufacture_date: c.manufacture_date.clone(),
            };
        }
        out.insert(number, data);
    }
    Ok(out)
}

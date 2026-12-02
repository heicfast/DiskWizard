//! The SMART IPC surface: `list_health_devices` / `get_smart_data`
//! (worklog/SMART-PLAN.md §5). On Windows this drives the real hybrid
//! dispatch (smart::win + smart::wmi behind the SmartProviders seam);
//! on every other platform it returns the typed honest state — the
//! engine is Windows-storage-only by design, and a Linux process
//! truthfully has no SMART surface (the same honesty rule as
//! enumerate_physical's empty list, state.rs).

use crate::dto::{Device, SmartDataDto};
use crate::state::AppState;
use crate::IpcResult;
use std::sync::Arc;
#[cfg(windows)]
mod imp {
    use super::*;
    use diskwizard_core::smart::query::{dispatch_all, DirectProbe, SmartProviders, WmiProbe};
    use diskwizard_core::smart::win;
    use diskwizard_core::smart::wmi;
    use std::collections::BTreeMap;

    /// The production provider seam: real IOCTL + WMI probes.
    struct WindowsSmartProviders;

    impl SmartProviders for WindowsSmartProviders {
        fn physical_drive_paths(&self) -> Vec<String> {
            // Same probe range as enumerate_physical (raw.rs
            // PHYSICAL_DRIVE_PROBE_COUNT = 32): every drive that opens
            // appears, regardless of SMART availability.
            let probe = diskwizard_core::device::raw::PHYSICAL_DRIVE_PROBE_COUNT;
            (0..probe)
                .map(|n| format!(r"\\.\PhysicalDrive{n}"))
                .filter(|p| win::probe_opens(p))
                .collect()
        }

        fn probe_direct(&self, path: &str) -> DirectProbe {
            let mut probe = DirectProbe::default();
            // Cheapest identify probe first: the adapter bus type.
            match win::query_bus_type(path) {
                Ok(bus) => probe.bus_type = bus,
                Err(e) => probe.failures.push(format!("bus type: {e}")),
            }
            match win::query_device_number(path) {
                Ok(n) => probe.device_number = Some(n),
                Err(e) => probe.failures.push(format!("device number: {e}")),
            }
            match win::query_device_descriptor(path) {
                Ok(id) => probe.identity = id,
                Err(e) => probe.failures.push(format!("descriptor: {e}")),
            }
            // NVMe path: attempted when the bus says NVMe OR the bus is
            // unknown (the adapter query can fail on some stacks while
            // the device still answers protocol queries).
            let try_nvme = probe.bus_type != Some(diskwizard_core::smart::BusType::Sd);
            if try_nvme {
                match win::query_nvme_health_log(path) {
                    Ok(log) => probe.nvme_log = Some(log),
                    Err(e) => probe.failures.push(format!("NVMe log: {e}")),
                }
            }
            // ATA path: attempted unless the bus is definitively NVMe.
            if probe.nvme_log.is_none()
                && probe.bus_type != Some(diskwizard_core::smart::BusType::Nvme)
            {
                // Drive number for SENDCMDINPARAMS.bDriveNumber: the
                // low byte of the device number (physical drives are
                // 0..31; the byte is what the driver expects).
                let drive = probe.device_number.map(|n| (n & 0xFF) as u8).unwrap_or(0);
                match win::query_ata_smart_table(path, drive) {
                    Ok(attrs) => probe.ata_attributes = Some(attrs),
                    Err(e) => probe.failures.push(format!("ATA SMART: {e}")),
                }
            }
            probe
        }

        fn probe_wmi(&self) -> diskwizard_core::Result<BTreeMap<u32, WmiProbe>> {
            let all = wmi::query_storage_wmi()?;
            Ok(all
                .into_iter()
                .map(|(n, d)| {
                    (
                        n,
                        WmiProbe {
                            model: d.model,
                            serial: d.serial,
                            firmware: d.firmware,
                            bus_type: d.bus_type,
                            is_ssd: d.is_ssd,
                            health_status: d.health_status,
                            temperature_c: d.temperature_c,
                            power_on_hours: d.power_on_hours,
                            wear_percent: d.wear_percent,
                            counters: d.counters,
                        },
                    )
                })
                .collect())
        }
    }

    pub fn run() -> IpcResult<Vec<diskwizard_core::smart::SmartData>> {
        dispatch_all(&WindowsSmartProviders).map_err(Into::into)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    /// The honest non-Windows state: no physical-drive SMART surface
    /// exists to query. Device-e2e and the engine tests run on Linux
    /// against images — an image file has no SMART data, and this
    /// surface says so typed, never simulated.
    pub fn run() -> IpcResult<Vec<diskwizard_core::smart::SmartData>> {
        Ok(Vec::new())
    }
}

/// The REAL hardware serial per device id: the SMART identify descriptor's
/// serial (WMI MSStorageDriver_FDAP ::serial — query.rs marks its
/// provenance per field). Empty map when the platform has no SMART surface
/// (non-Windows) — the caller then keeps the truthful empty serial.
pub fn device_serials() -> std::collections::HashMap<String, String> {
    match imp::run() {
        Ok(rows) => rows
            .into_iter()
            .filter_map(|r| r.serial.map(|s| (r.device_id, s)))
            .collect(),
        Err(_) => std::collections::HashMap::new(),
    }
}

/// Every physical disk with its current SMART data: the one call the
/// Health page needs (list + detail in a single round trip).
pub fn list_health_devices(state: &Arc<AppState>) -> IpcResult<Vec<HealthDeviceDto>> {
    let smart = imp::run()?;
    // The registry's device list supplies capacity/kind/label/volumes
    // (the same list_devices view); SMART supplies the health columns.
    let devices = state.list_devices()?;
    let mut out = Vec::with_capacity(devices.len());
    for d in devices {
        let smart = smart
            .iter()
            .find(|s| s.device_id == d.id)
            .cloned()
            .unwrap_or_else(|| {
                // A registry device without a SMART row (non-Windows, or
                // the drive disappeared between the two queries): the
                // truthful unsupported state, never an omission.
                SmartDataDto::unsupported(
                    d.id.clone(),
                    "no SMART data collected for this device on this platform",
                )
            });
        out.push(HealthDeviceDto { device: d, smart });
    }
    Ok(out)
}

/// One device's SMART data by id. Typed `device-gone` when the id is not
/// in the registry (the connector contract's not-found semantics).
pub fn get_smart_data(state: &Arc<AppState>, device_id: &str) -> IpcResult<SmartDataDto> {
    let all = list_health_devices(state)?;
    all.into_iter()
        .find(|h| h.device.id == device_id)
        .map(|h| h.smart)
        .ok_or_else(|| {
            crate::IpcError::with_reason_key(
                "device-gone",
                format!("device not found: {device_id}"),
                "errors.deviceGone",
            )
        })
}

/// The HealthDevice wire DTO (contract.ts HealthDevice): the device
/// summary plus its SmartData. camelCase per CONTRIBUTING rule 9.
/// Serialize-only: the wire test pins keys via `serde_json::to_value`
/// (Device is a one-way DTO today; Deserialize is not needed on this
/// side of the boundary).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthDeviceDto {
    pub device: Device,
    pub smart: SmartDataDto,
}

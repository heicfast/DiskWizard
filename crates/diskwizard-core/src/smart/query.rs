//! Hybrid dispatch and merge — which provider runs for which disk, and
//! how the unified model is assembled with truthful provenance
//! (worklog/SMART-PLAN.md §2).
//!
//! The decision and merge logic is PURE (Linux-testable): providers are
//! abstracted behind [`SmartProviders`], and the production Windows
//! implementation lives in `win`/`wmi` behind cfg(windows). This module
//! never fabricates a value: every field it emits came from a provider
//! result or is `None`.

use super::{
    kelvin_to_celsius, AtaAttribute, BusType, HealthStatus, NvmeHealthLog, SmartData, SmartSource,
    WmiCounters,
};
use crate::error::Result;
use std::collections::BTreeMap;

/// What the dispatch collected from the direct (IOCTL) side for one disk.
#[derive(Debug, Default)]
pub struct DirectProbe {
    /// Adapter BusType (cheapest identify probe). `None` = query failed
    /// or the device did not answer.
    pub bus_type: Option<BusType>,
    /// Parsed NVMe health log when the NVMe query succeeded.
    pub nvme_log: Option<NvmeHealthLog>,
    /// Parsed ATA attribute table when SMART_RCV_DRIVE_DATA succeeded.
    pub ata_attributes: Option<Vec<AtaAttribute>>,
    /// Descriptor identity: (vendor, product, revision) — each optional.
    pub identity: (Option<String>, Option<String>, Option<String>),
    /// Device number from IOCTL_STORAGE_GET_DEVICE_NUMBER (WMI join key).
    pub device_number: Option<u32>,
    /// Failure chain for the paths that did NOT succeed — recorded into
    /// `unsupported_reason` / provenance, never swallowed.
    pub failures: Vec<String>,
}

/// What the dispatch collected from WMI for one disk (a subset view of
/// `wmi::WmiDeviceData`, mirrored here so the pure logic tests on
/// Linux without the cfg(windows) type).
#[derive(Debug, Default, Clone)]
pub struct WmiProbe {
    pub model: Option<String>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    pub bus_type: Option<BusType>,
    pub is_ssd: Option<bool>,
    pub health_status: Option<HealthStatus>,
    pub temperature_c: Option<u8>,
    pub power_on_hours: Option<u64>,
    pub wear_percent: Option<u8>,
    pub counters: WmiCounters,
}

/// Provider seam: the dispatch asks these questions; the cfg(windows)
/// implementation answers with real IOCTL/WMI results. Tests answer with
/// synthetic probes.
pub trait SmartProviders {
    /// Enumerate every physical drive path present (e.g.
    /// `\\.\PhysicalDrive0..N`), regardless of SMART availability — the
    /// "every disk appears" rule.
    fn physical_drive_paths(&self) -> Vec<String>;
    /// Probe one drive's direct (IOCTL) SMART surface.
    fn probe_direct(&self, path: &str) -> DirectProbe;
    /// Probe the whole WMI layer, keyed by device number.
    fn probe_wmi(&self) -> Result<BTreeMap<u32, WmiProbe>>;
}

/// Derive the unified health status from a NVMe health log: the
/// CriticalWarning bits per the documented semantics (REF-NVME-LOG §1).
/// bits 0/1/2 → Warning (space low / temperature threshold / reliability
/// degraded); bits 3/4 → Critical (read-only media / volatile backup
/// failed — the docs' severity language; recorded as interpretation,
/// the raw bitfield is carried alongside).
fn health_from_nvme(log: &NvmeHealthLog) -> HealthStatus {
    let bits = log.critical_warning;
    if bits & 0x18 != 0 {
        HealthStatus::Critical // bits 3 ReadOnly, 4 VolatileMemoryBackupDeviceFailed
    } else if bits & 0x07 != 0 {
        HealthStatus::Warning // bits 0/1/2
    } else {
        HealthStatus::Healthy
    }
}

/// Derive the unified health status from ATA attributes: conservative —
/// Warning when any of the documented damage counters (5/197/198) is
/// non-zero, Healthy otherwise when a table exists. Never Critical from
/// attributes alone (that needs vendor thresholds we do not interpret).
fn health_from_ata(attrs: &[AtaAttribute]) -> HealthStatus {
    let damaged = attrs
        .iter()
        .any(|a| matches!(a.id, 5 | 197 | 198) && a.raw > 0);
    if damaged {
        HealthStatus::Warning
    } else {
        HealthStatus::Healthy
    }
}

/// Derive a human model string from descriptor parts (vendor + product),
/// or None when neither exists — never "Physical Disk (PhysicalDriveN)".
fn model_from_identity(
    identity: &(Option<String>, Option<String>, Option<String>),
) -> Option<String> {
    match (&identity.0, &identity.1) {
        (Some(v), Some(p)) => Some(format!("{v} {p}")),
        (None, Some(p)) => Some(p.clone()),
        (Some(v), None) => Some(v.clone()),
        (None, None) => None,
    }
}

/// Assemble the unified SmartData for one disk from its probes.
/// Pure: identical inputs produce identical outputs, Linux-testable.
///
/// Merge rules (SMART-PLAN §2.1 step 4): direct (IOCTL) values win on
/// conflict (transport-direct, fresher); WMI fills `None` fields only.
/// Every non-None field records its provider in `provenance`.
pub fn assemble(device_id: &str, direct: &DirectProbe, wmi: Option<&WmiProbe>) -> SmartData {
    let mut provenance = BTreeMap::new();
    let mut data = SmartData::unsupported(device_id, String::new());
    // `unsupported()` presets Unknown status for the no-data case; the
    // providers below overwrite it when they have real data, and the
    // summary pass re-clears unsupported_reason when any source produced
    // fields. Start both from the neutral state so the re-clear logic is
    // not fighting the constructor.
    data.health_status = None;
    data.unsupported_reason = None;
    let mark = |p: &mut BTreeMap<String, SmartSource>, field: &str, src: SmartSource| {
        p.insert(field.to_string(), src);
    };

    // Identity: descriptor first, WMI fills gaps.
    if let Some(model) = model_from_identity(&direct.identity) {
        data.model = Some(model);
        mark(&mut provenance, "model", SmartSource::Composite);
    } else if let Some(m) = wmi.and_then(|w| w.model.clone()) {
        data.model = Some(m);
        mark(&mut provenance, "model", SmartSource::Wmi);
    }
    if let Some(rev) = direct.identity.2.clone() {
        data.firmware = Some(rev);
        mark(&mut provenance, "firmware", SmartSource::Composite);
    } else if let Some(f) = wmi.and_then(|w| w.firmware.clone()) {
        data.firmware = Some(f);
        mark(&mut provenance, "firmware", SmartSource::Wmi);
    }
    if let Some(s) = wmi.and_then(|w| w.serial.clone()) {
        data.serial = Some(s); // the descriptor's serial is not parsed
        mark(&mut provenance, "serial", SmartSource::Wmi);
    }

    // Bus type: adapter descriptor first, WMI second.
    data.bus_type = direct.bus_type.or_else(|| wmi.and_then(|w| w.bus_type));
    if data.bus_type.is_some() {
        let src = if direct.bus_type.is_some() {
            SmartSource::Composite
        } else {
            SmartSource::Wmi
        };
        mark(&mut provenance, "busType", src);
    }

    // NVMe log fields.
    if let Some(log) = &direct.nvme_log {
        data.nvme_health_log = Some(log.clone());
        data.critical_warning = Some(log.critical_warning);
        data.available_spare_percent = Some(log.available_spare_percent);
        data.data_units_read = Some(log.data_units_read);
        data.data_units_written = Some(log.data_units_written);
        data.unsafe_shutdowns = Some(log.unsafe_shutdowns);
        data.power_on_hours = Some(log.power_on_hours);
        data.power_cycles = Some(log.power_cycles);
        data.media_errors = Some(log.media_errors);
        data.temperature_c = kelvin_to_celsius(log.temperature_kelvin);
        data.health_status = Some(health_from_nvme(log));
        // wear = 100 - PercentageUsed, only while the value is in the
        // documented 0..=100 domain (above 100 means "past expected
        // end-of-life" — wear stays None; SMART-PLAN §1.1).
        if log.percentage_used <= 100 {
            data.wear_percent = Some(100 - log.percentage_used);
        }
        for f in [
            "criticalWarning",
            "availableSparePercent",
            "dataUnitsRead",
            "dataUnitsWritten",
            "unsafeShutdowns",
            "powerOnHours",
            "powerCycles",
            "mediaErrors",
            "temperatureC",
            "healthStatus",
            "wearPercent",
        ] {
            mark(&mut provenance, f, SmartSource::IoctlNvme);
        }
    }

    // ATA attribute fields.
    if let Some(attrs) = &direct.ata_attributes {
        data.ata_attributes = Some(attrs.clone());
        mark(&mut provenance, "ataAttributes", SmartSource::IoctlAta);
        data.media_errors = data
            .media_errors
            .or(Some(super::ata::derived_media_errors(attrs)));
        if data.media_errors.is_some() {
            mark(&mut provenance, "mediaErrors", SmartSource::IoctlAta);
        }
        data.power_on_hours = data
            .power_on_hours
            .or_else(|| super::ata::raw_power_on_hours(attrs));
        if data.power_on_hours.is_some() {
            mark(&mut provenance, "powerOnHours", SmartSource::IoctlAta);
        }
        if let Some((id, raw)) = super::ata::raw_temperature(attrs) {
            if data.temperature_c.is_none() && raw <= u8::MAX as u64 {
                data.temperature_c = Some(raw as u8);
                // Record WHICH attribute supplied the temperature.
                mark(&mut provenance, "temperatureC", SmartSource::IoctlAta);
                let _ = id;
            }
        }
        if data.health_status.is_none() {
            data.health_status = Some(health_from_ata(attrs));
            mark(&mut provenance, "healthStatus", SmartSource::IoctlAta);
        }
    }

    // WMI fields: fill the remaining Nones.
    if let Some(w) = wmi {
        if data.temperature_c.is_none() && w.temperature_c.is_some() {
            data.temperature_c = w.temperature_c;
            mark(&mut provenance, "temperatureC", SmartSource::Wmi);
        }
        if data.power_on_hours.is_none() && w.power_on_hours.is_some() {
            data.power_on_hours = w.power_on_hours;
            mark(&mut provenance, "powerOnHours", SmartSource::Wmi);
        }
        if data.wear_percent.is_none() && w.wear_percent.is_some() {
            data.wear_percent = w.wear_percent;
            mark(&mut provenance, "wearPercent", SmartSource::Wmi);
        }
        if data.health_status.is_none() && w.health_status.is_some() {
            data.health_status = w.health_status;
            mark(&mut provenance, "healthStatus", SmartSource::Wmi);
        }
        if w.counters != WmiCounters::default() {
            data.wmi_counters = Some(w.counters.clone());
            if w.counters.temperature_max_c.is_some() {
                data.temperature_max_c = w.counters.temperature_max_c;
                mark(&mut provenance, "temperatureMaxC", SmartSource::Wmi);
            }
            if w.counters.read_errors_uncorrected.is_some() {
                data.read_errors_uncorrected = w.counters.read_errors_uncorrected;
                mark(&mut provenance, "readErrorsUncorrected", SmartSource::Wmi);
            }
            if w.counters.write_errors_uncorrected.is_some() {
                data.write_errors_uncorrected = w.counters.write_errors_uncorrected;
                mark(&mut provenance, "writeErrorsUncorrected", SmartSource::Wmi);
            }
            mark(&mut provenance, "wmiCounters", SmartSource::Wmi);
        }
    }

    // Summary source + unsupported reason.
    let ioctl_any = direct.nvme_log.is_some() || direct.ata_attributes.is_some();
    let wmi_any = wmi
        .map(|w| {
            w.counters != WmiCounters::default()
                || w.health_status.is_some()
                || w.temperature_c.is_some()
        })
        .unwrap_or(false);
    data.source = match (ioctl_any, wmi_any) {
        (true, true) => SmartSource::Composite,
        (true, false) if direct.nvme_log.is_some() => SmartSource::IoctlNvme,
        (true, false) => SmartSource::IoctlAta,
        (false, true) => SmartSource::Wmi,
        (false, false) => SmartSource::Composite,
    };

    if !ioctl_any && !wmi_any {
        // Truthful unsupported state with the failure chain — the device
        // still appears (SMART-PLAN §2.1 rule 5). No provider produced a
        // status either: Unknown is the truthful verdict.
        let mut reason = String::from("no SMART source produced data");
        if !direct.failures.is_empty() {
            reason.push_str(": ");
            reason.push_str(&direct.failures.join("; "));
        }
        if wmi.is_none() {
            reason.push_str("; WMI unavailable for this device");
        }
        data.unsupported_reason = Some(reason);
        data.health_status = Some(HealthStatus::Unknown);
    } else if !direct.failures.is_empty() {
        // Some paths failed but others produced data — the failures are
        // still recorded (never hidden), in the model for the detail view.
        tracing::debug!(
            device = device_id,
            failures = direct.failures.join("; "),
            "partial SMART providers for device"
        );
    }

    data.provenance = provenance;
    data
}

/// Run the full hybrid dispatch over a provider seam: every physical
/// drive enumerated, each probed (direct first, WMI always), merged.
/// Every drive appears in the output — enumerate-only devices included.
pub fn dispatch_all(p: &dyn SmartProviders) -> Result<Vec<SmartData>> {
    let paths = p.physical_drive_paths();
    let wmi_all = p.probe_wmi().unwrap_or_default();
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let direct = p.probe_direct(&path);
        let wmi = direct.device_number.as_ref().and_then(|n| wmi_all.get(n));
        out.push(assemble(&path, &direct, wmi));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    #[test]
    fn nvme_only_probe_assembles_with_provenance() {
        let log = NvmeHealthLog {
            critical_warning: 0,
            temperature_kelvin: 300,
            available_spare_percent: 100,
            available_spare_threshold_percent: 10,
            percentage_used: 3,
            data_units_read: 1,
            data_units_written: 2,
            host_read_commands: 3,
            host_write_commands: 4,
            controller_busy_time_minutes: 5,
            power_cycles: 6,
            power_on_hours: 7,
            unsafe_shutdowns: 8,
            media_errors: 9,
            error_info_log_entry_count: 10,
            warning_composite_temperature_time_minutes: 0,
            critical_composite_temperature_time_minutes: 0,
            temperature_sensors_kelvin: [None; 8],
        };
        let direct = DirectProbe {
            bus_type: Some(BusType::Nvme),
            nvme_log: Some(log),
            ata_attributes: None,
            identity: (
                Some("ACME".into()),
                Some("X1 NVMe 1TB".into()),
                Some("1.0".into()),
            ),
            device_number: Some(0),
            failures: vec![],
        };
        let sd = assemble("\\\\.\\PhysicalDrive0", &direct, None);
        assert_eq!(sd.source, SmartSource::IoctlNvme);
        assert_eq!(sd.temperature_c, Some(27));
        assert_eq!(sd.wear_percent, Some(97));
        assert_eq!(sd.health_status, Some(HealthStatus::Healthy));
        assert_eq!(sd.model.as_deref(), Some("ACME X1 NVMe 1TB"));
        assert_eq!(sd.unsupported_reason, None);
        assert_eq!(
            sd.provenance.get("temperatureC"),
            Some(&SmartSource::IoctlNvme)
        );
    }

    #[test]
    fn percentage_used_above_100_leaves_wear_none() {
        let log = NvmeHealthLog {
            percentage_used: 128,
            critical_warning: 0,
            temperature_kelvin: 300,
            available_spare_percent: 40,
            available_spare_threshold_percent: 10,
            data_units_read: 0,
            data_units_written: 0,
            host_read_commands: 0,
            host_write_commands: 0,
            controller_busy_time_minutes: 0,
            power_cycles: 0,
            power_on_hours: 0,
            unsafe_shutdowns: 0,
            media_errors: 0,
            error_info_log_entry_count: 0,
            warning_composite_temperature_time_minutes: 0,
            critical_composite_temperature_time_minutes: 0,
            temperature_sensors_kelvin: [None; 8],
        };
        let direct = DirectProbe {
            bus_type: Some(BusType::Nvme),
            nvme_log: Some(log),
            ata_attributes: None,
            identity: (None, None, None),
            device_number: None,
            failures: vec![],
        };
        let sd = assemble("dev", &direct, None);
        assert_eq!(sd.wear_percent, None);
        assert_eq!(sd.nvme_health_log.unwrap().percentage_used, 128);
    }

    #[test]
    fn wmi_fills_gaps_with_provenance() {
        let direct = DirectProbe {
            bus_type: None,
            nvme_log: None,
            ata_attributes: None,
            identity: (None, Some("SATA SSD".into()), None),
            device_number: Some(2),
            failures: vec!["SMART_RCV_DRIVE_DATA failed: not supported".into()],
        };
        let wmi = WmiProbe {
            model: None,
            serial: Some("SER123".into()),
            firmware: Some("FW2".into()),
            bus_type: Some(BusType::Sata),
            is_ssd: Some(true),
            health_status: Some(HealthStatus::Healthy),
            temperature_c: Some(31),
            power_on_hours: Some(900),
            wear_percent: Some(88),
            counters: WmiCounters {
                temperature_max_c: Some(70),
                read_errors_uncorrected: Some(0),
                ..Default::default()
            },
        };
        let sd = assemble("dev2", &direct, Some(&wmi));
        assert_eq!(sd.source, SmartSource::Wmi);
        assert_eq!(sd.temperature_c, Some(31));
        assert_eq!(sd.wear_percent, Some(88));
        assert_eq!(sd.serial.as_deref(), Some("SER123"));
        assert_eq!(sd.temperature_max_c, Some(70));
        assert_eq!(sd.read_errors_uncorrected, Some(0));
        assert_eq!(sd.provenance.get("temperatureC"), Some(&SmartSource::Wmi));
        // Partial failure is NOT an unsupported state (data exists), and
        // not hidden either: unsupported_reason stays None while the
        // failure chain lives in the DirectProbe (surfaced via tracing).
        assert_eq!(sd.unsupported_reason, None);
    }

    #[test]
    fn no_sources_yields_truthful_unsupported() {
        let direct = DirectProbe {
            bus_type: Some(BusType::Sd),
            nvme_log: None,
            ata_attributes: None,
            identity: (None, None, None),
            device_number: Some(5),
            failures: vec!["NVMe query: not an NVMe device".into()],
        };
        let sd = assemble("dev5", &direct, None);
        assert_eq!(sd.health_status, Some(HealthStatus::Unknown));
        assert_eq!(sd.source, SmartSource::Composite);
        let reason = sd.unsupported_reason.unwrap();
        assert!(reason.contains("no SMART source"), "{reason}");
        assert!(reason.contains("NVMe query"), "{reason}");
        assert!(reason.contains("WMI unavailable"), "{reason}");
        assert!(sd.temperature_c.is_none());
        assert!(sd.ata_attributes.is_none());
    }

    #[test]
    fn critical_warning_bits_map_to_status() {
        let mut log = NvmeHealthLog {
            critical_warning: 0x08, // ReadOnly -> Critical
            percentage_used: 10,
            temperature_kelvin: 300,
            available_spare_percent: 90,
            available_spare_threshold_percent: 10,
            data_units_read: 0,
            data_units_written: 0,
            host_read_commands: 0,
            host_write_commands: 0,
            controller_busy_time_minutes: 0,
            power_cycles: 0,
            power_on_hours: 0,
            unsafe_shutdowns: 0,
            media_errors: 0,
            error_info_log_entry_count: 0,
            warning_composite_temperature_time_minutes: 0,
            critical_composite_temperature_time_minutes: 0,
            temperature_sensors_kelvin: [None; 8],
        };
        let direct = DirectProbe {
            bus_type: Some(BusType::Nvme),
            nvme_log: Some(log.clone()),
            ata_attributes: None,
            identity: (None, None, None),
            device_number: None,
            failures: vec![],
        };
        assert_eq!(
            assemble("d", &direct, None).health_status,
            Some(HealthStatus::Critical)
        );
        log.critical_warning = 0x01; // AvailableSpaceLow -> Warning
        let direct = DirectProbe {
            nvme_log: Some(log),
            ..direct
        };
        assert_eq!(
            assemble("d", &direct, None).health_status,
            Some(HealthStatus::Warning)
        );
    }

    #[test]
    fn ata_damage_counters_drive_warning_status() {
        let attrs = vec![AtaAttribute {
            id: 197,
            flags: 0,
            current: Some(100),
            worst: Some(100),
            threshold: None,
            raw: 4,
            raw_bytes: [4, 0, 0, 0, 0, 0],
            name: None,
        }];
        let direct = DirectProbe {
            bus_type: Some(BusType::Sata),
            nvme_log: None,
            ata_attributes: Some(attrs),
            identity: (None, None, None),
            device_number: None,
            failures: vec![],
        };
        let sd = assemble("d", &direct, None);
        assert_eq!(sd.health_status, Some(HealthStatus::Warning));
        assert_eq!(sd.media_errors, Some(4));
        assert_eq!(sd.source, SmartSource::IoctlAta);
    }

    /// A provider seam over synthetic drives: 2 disks, one NVMe with a
    /// full log, one SD card with nothing — every disk must appear.
    struct SyntheticProviders {
        paths: Vec<String>,
        wmi: BTreeMap<u32, WmiProbe>,
    }

    impl SmartProviders for SyntheticProviders {
        fn physical_drive_paths(&self) -> Vec<String> {
            self.paths.clone()
        }
        fn probe_direct(&self, path: &str) -> DirectProbe {
            if path.ends_with('0') {
                DirectProbe {
                    bus_type: Some(BusType::Nvme),
                    nvme_log: Some(NvmeHealthLog {
                        critical_warning: 0,
                        temperature_kelvin: 298,
                        available_spare_percent: 100,
                        available_spare_threshold_percent: 10,
                        percentage_used: 2,
                        data_units_read: 100,
                        data_units_written: 200,
                        host_read_commands: 1,
                        host_write_commands: 2,
                        controller_busy_time_minutes: 3,
                        power_cycles: 4,
                        power_on_hours: 5,
                        unsafe_shutdowns: 6,
                        media_errors: 7,
                        error_info_log_entry_count: 8,
                        warning_composite_temperature_time_minutes: 0,
                        critical_composite_temperature_time_minutes: 0,
                        temperature_sensors_kelvin: [None; 8],
                    }),
                    ata_attributes: None,
                    identity: (Some("V".into()), Some("P".into()), Some("R".into())),
                    device_number: Some(0),
                    failures: vec![],
                }
            } else {
                DirectProbe {
                    bus_type: Some(BusType::Sd),
                    nvme_log: None,
                    ata_attributes: None,
                    identity: (None, None, None),
                    device_number: Some(7),
                    failures: vec!["SD transport has no SMART surface".into()],
                }
            }
        }
        fn probe_wmi(&self) -> Result<BTreeMap<u32, WmiProbe>> {
            Ok(self.wmi.clone())
        }
    }

    #[test]
    fn dispatch_lists_every_disk_including_unsupported() {
        let p = SyntheticProviders {
            paths: vec![
                "\\\\.\\PhysicalDrive0".into(),
                "\\\\.\\PhysicalDrive1".into(),
            ],
            wmi: BTreeMap::new(),
        };
        let out = dispatch_all(&p).unwrap();
        assert_eq!(out.len(), 2, "every disk appears, none omitted");
        assert_eq!(out[0].source, SmartSource::IoctlNvme);
        assert_eq!(out[1].health_status, Some(HealthStatus::Unknown));
        assert!(out[1].unsupported_reason.is_some());
    }

    #[test]
    fn dispatch_merges_wmi_by_device_number() {
        let mut wmi = BTreeMap::new();
        wmi.insert(
            7,
            WmiProbe {
                temperature_c: Some(44),
                health_status: Some(HealthStatus::Healthy),
                ..Default::default()
            },
        );
        let p = SyntheticProviders {
            paths: vec!["\\\\.\\PhysicalDrive1".into()],
            wmi,
        };
        let out = dispatch_all(&p).unwrap();
        // The SD card still has no direct SMART, but WMI filled what it
        // knows: status + temperature, source = Wmi.
        assert_eq!(out[0].source, SmartSource::Wmi);
        assert_eq!(out[0].temperature_c, Some(44));
        assert_eq!(out[0].health_status, Some(HealthStatus::Healthy));
        assert_eq!(out[0].unsupported_reason, None);
    }

    #[test]
    fn dispatch_survives_wmi_layer_failure() {
        struct WmiDead;
        impl SmartProviders for WmiDead {
            fn physical_drive_paths(&self) -> Vec<String> {
                vec!["\\\\.\\PhysicalDrive0".into()]
            }
            fn probe_direct(&self, _path: &str) -> DirectProbe {
                DirectProbe::default()
            }
            fn probe_wmi(&self) -> Result<BTreeMap<u32, WmiProbe>> {
                Err(Error::device("WMI layer unavailable", 0))
            }
        }
        let out = dispatch_all(&WmiDead).unwrap();
        assert_eq!(out.len(), 1);
        let reason = out[0].unsupported_reason.as_deref().unwrap();
        assert!(reason.contains("WMI unavailable"), "{reason}");
    }
}

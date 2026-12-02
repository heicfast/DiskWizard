//! Unified SMART data model — the single shape every SMART provider
//! populates (worklog/SMART-PLAN.md §1, gate 2).
//!
//! Honesty contract: every field is `Option<T>`. A `None` is a truthful
//! "not available from any provider", never a zero, never a fabricated
//! value. Field-granular provenance (`provenance`) records which provider
//! produced each non-None field so the UI can label its sources
//! truthfully ("from NVMe health log" vs "from WMI reliability counter").
//!
//! The model is pure Rust (no Win32, no WMI): the providers live under
//! `smart::win` behind `cfg(windows)`, and the byte parsers in
//! `nvme_log.rs` / `ata.rs` run on Linux in `cargo test` against
//! synthetic buffers built from the documented layouts
//! (worklog/REF-NVME-LOG.md §1a, worklog/REF-ATA-SMART.md §4).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Pure parser for the 512-byte ATA SMART attribute table.
pub mod ata;
/// Pure parser for the 512-byte NVMe SMART/health log page.
pub mod nvme_log;
/// Hybrid dispatch, merge, and provenance assembly (pure logic).
pub mod query;
/// cfg(windows) Win32 providers (IOCTL call sites around the parsers).
#[cfg(windows)]
pub mod win;
/// cfg(windows) WMI provider (reliability counters + disk identity).
#[cfg(windows)]
pub mod wmi;

/// Storage transport of the device, as far as the providers could
/// determine. Values map to the documented STORAGE_BUS_TYPE /
/// MSFT_PhysicalDisk.BusType domains (worklog/REF-WMI-COUNTERS.md §2:
/// 17=NVMe, 11=SATA, 10=SAS, 7=USB; worklog/REF-RUST-CRATES.md §b:
/// BusTypeAta(3), BusTypeSd(15)). `Unknown` is the truthful fallback —
/// never guessed from model strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BusType {
    Nvme,
    Sata,
    Sas,
    Ata,
    Usb,
    Sd,
    Raid,
    Virtual,
    Unknown,
}

/// Real measured health verdict from a provider. Never synthesized: there
/// is deliberately no numeric "health score" in this model (the old UI's
/// `max(88, 100-wear)` fabrication is removed, worklog/SMART-PLAN.md §1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HealthStatus {
    Healthy,
    Warning,
    Critical,
    Unknown,
}

/// Which provider produced a value. `Composite` is only ever a summary
/// level (struct-level `source`); per-field provenance always names the
/// concrete provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SmartSource {
    IoctlNvme,
    IoctlAta,
    Wmi,
    Composite,
}

/// One ATA SMART attribute entry, preserved verbatim: the 12-byte raw
/// entry plus the decoded fields (worklog/REF-ATA-SMART.md §4). Unknown
/// attribute IDs keep their numeric id and raw bytes — the UI displays
/// them as-is, never interpreted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtaAttribute {
    pub id: u8,
    /// Decoded flags word (bit 0 = pre-failure/advisory per the ATA spec
    /// — carried verbatim, interpretation is the UI's choice with its own
    /// provenance note; community-documented semantics, REF-ATA-SMART §4).
    pub flags: u16,
    pub current: Option<u8>,
    pub worst: Option<u8>,
    pub threshold: Option<u8>,
    /// 6-byte raw value, little-endian, decoded to u64 (the universal
    /// display form) — plus the raw bytes kept verbatim below.
    pub raw: u64,
    pub raw_bytes: [u8; 6],
    /// Known-attribute name when the id is in the documented table
    /// (REF-ATA-SMART §5); `None` for vendor-specific ids. Owned string:
    /// the name table is `&'static` but the DTO crosses serde boundaries
    /// both ways (bridge round-trips), so the field must be owned.
    pub name: Option<String>,
}

/// NVMe SMART/health log page, parsed field-by-field from the 512-byte
/// page (worklog/REF-NVME-LOG.md §1). Counters decode from 16-byte
/// little-endian (128-bit) device values with a bounds check into u64.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NvmeHealthLog {
    pub critical_warning: u8,
    /// Composite temperature, Kelvin, as reported (before any conversion).
    pub temperature_kelvin: u16,
    pub available_spare_percent: u8,
    pub available_spare_threshold_percent: u8,
    /// 0-100 per the spec; values above 100 mean "exceeded expected
    /// end-of-life" and are carried verbatim (wear stays None there —
    /// SMART-PLAN §1.1).
    pub percentage_used: u8,
    pub data_units_read: u64,
    pub data_units_written: u64,
    pub host_read_commands: u64,
    pub host_write_commands: u64,
    pub controller_busy_time_minutes: u64,
    pub power_cycles: u64,
    pub power_on_hours: u64,
    pub unsafe_shutdowns: u64,
    pub media_errors: u64,
    pub error_info_log_entry_count: u64,
    pub warning_composite_temperature_time_minutes: u32,
    pub critical_composite_temperature_time_minutes: u32,
    /// Per-sensor temperatures in Kelvin; `None` entries mean the sensor
    /// is not implemented (the device reports 0 — REF-NVME-LOG §1).
    pub temperature_sensors_kelvin: [Option<u16>; 8],
}

/// WMI reliability counters with no equivalent in the unified fields —
/// kept whole so nothing the documented class offers is silently dropped
/// (SMART-PLAN §3.4). Every field nullable, types per
/// worklog/REF-WMI-COUNTERS.md §1.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WmiCounters {
    pub temperature_max_c: Option<u8>,
    pub start_stop_cycle_count: Option<u32>,
    pub start_stop_cycle_count_max: Option<u32>,
    pub load_unload_cycle_count: Option<u32>,
    pub load_unload_cycle_count_max: Option<u32>,
    pub read_errors_total: Option<u64>,
    pub read_errors_corrected: Option<u64>,
    pub read_errors_uncorrected: Option<u64>,
    pub write_errors_total: Option<u64>,
    pub write_errors_corrected: Option<u64>,
    pub write_errors_uncorrected: Option<u64>,
    pub read_latency_max_ms: Option<u64>,
    pub write_latency_max_ms: Option<u64>,
    pub flush_latency_max_ms: Option<u64>,
    /// The documented class carries a plain String ("Year: 2011 Week: 33")
    /// — kept verbatim (REF-WMI-COUNTERS §1; NOT a DMTF datetime).
    pub manufacture_date: Option<String>,
}

/// The unified model. Populated by the providers under `smart::win`;
/// serialized across the Tauri IPC boundary camelCase
/// (CONTRIBUTING.md rule 9) and round-trip tested in bridge.rs (rule 10).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartData {
    pub device_id: String,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    pub bus_type: Option<BusType>,
    pub temperature_c: Option<u8>,
    pub temperature_max_c: Option<u8>,
    /// Wear as 0-100 remaining life: WMI `Wear` (UInt8 %), or NVMe
    /// `100 - PercentageUsed` when `PercentageUsed <= 100`. ATA has no
    /// standard wear field — attributes stay raw, this stays None.
    pub wear_percent: Option<u8>,
    pub power_on_hours: Option<u64>,
    pub power_cycles: Option<u64>,
    pub health_status: Option<HealthStatus>,
    /// NVMe `MediaErrors`; ATA: reallocated(5)+pending(197)+
    /// offline-uncorrectable(198) raw sum (derivation recorded in
    /// provenance); WMI: no media-error field.
    pub media_errors: Option<u64>,
    pub read_errors_uncorrected: Option<u64>,
    pub write_errors_uncorrected: Option<u64>,
    /// NVMe CriticalWarning bitfield, verbatim. Bits (documented):
    /// 0 AvailableSpaceLow, 1 TemperatureThreshold, 2
    /// ReliabilityDegraded, 3 ReadOnly, 4 VolatileMemoryBackupDeviceFailed.
    pub critical_warning: Option<u8>,
    pub available_spare_percent: Option<u8>,
    /// NVMe data units (1 unit = 512,000 bytes per the NVMe spec).
    pub data_units_read: Option<u64>,
    pub data_units_written: Option<u64>,
    pub unsafe_shutdowns: Option<u64>,
    /// Present when the ATA path parsed a real attribute table.
    pub ata_attributes: Option<Vec<AtaAttribute>>,
    /// Present when the NVMe path parsed a real health log page.
    pub nvme_health_log: Option<NvmeHealthLog>,
    /// Present when the WMI path returned counter fields.
    pub wmi_counters: Option<WmiCounters>,
    /// Summary provenance: the dominant provider, `Composite` when more
    /// than one contributed fields.
    pub source: SmartSource,
    /// Field-granular provenance: field name (the camelCase wire name) →
    /// the provider that produced it. Populated by the providers and the
    /// merge layer; the UI renders it truthfully.
    pub provenance: BTreeMap<String, SmartSource>,
    /// Why no provider produced data (both paths failed / transport has
    /// no SMART surface). A device with this set still appears in every
    /// listing — it never disappears (SMART-PLAN §2.1 rule 5).
    pub unsupported_reason: Option<String>,
}

impl SmartData {
    /// The empty-but-present state for a device whose transport exposes
    /// no SMART data: all fields None, status Unknown, the reason
    /// recorded. This — not an error, not a fabricated green — is what
    /// "unsupported on this transport" looks like in the model.
    pub fn unsupported(device_id: impl Into<String>, reason: impl Into<String>) -> Self {
        SmartData {
            device_id: device_id.into(),
            model: None,
            serial: None,
            firmware: None,
            bus_type: None,
            temperature_c: None,
            temperature_max_c: None,
            wear_percent: None,
            power_on_hours: None,
            power_cycles: None,
            health_status: Some(HealthStatus::Unknown),
            media_errors: None,
            read_errors_uncorrected: None,
            write_errors_uncorrected: None,
            critical_warning: None,
            available_spare_percent: None,
            data_units_read: None,
            data_units_written: None,
            unsafe_shutdowns: None,
            ata_attributes: None,
            nvme_health_log: None,
            wmi_counters: None,
            source: SmartSource::Composite,
            provenance: BTreeMap::new(),
            unsupported_reason: Some(reason.into()),
        }
    }
}

/// Kelvin → Celsius for the composite/sensor temperatures. The docs'
/// worked example subtracts 273 (worklog/REF-NVME-LOG.md §5, "Working
/// with NVMe Drives"); a Kelvin value below 273 is not physically
/// meaningful for a disk and yields `None` rather than a bogus negative.
pub fn kelvin_to_celsius(kelvin: u16) -> Option<u8> {
    kelvin.checked_sub(273).and_then(|c| u8::try_from(c).ok())
}

/// Decode a 16-byte little-endian counter (the NVMe log's 128-bit
/// counters — REF-NVME-LOG §1a) into u64 with a bounds check: values
/// above u64::MAX saturate to u64::MAX (the fact is visible in the raw
/// log page the model also carries; never a silent truncation).
pub fn counter_u128_to_u64(bytes: &[u8; 16]) -> u64 {
    let mut lo = [0u8; 8];
    let mut hi = [0u8; 8];
    lo.copy_from_slice(&bytes[0..8]);
    hi.copy_from_slice(&bytes[8..16]);
    let hi_u64 = u64::from_le_bytes(hi);
    if hi_u64 == 0 {
        u64::from_le_bytes(lo)
    } else {
        u64::MAX
    }
}

/// Named-attribute table for the well-documented ATA ids
/// (worklog/REF-ATA-SMART.md §5). Ids outside this table are passed
/// through unnamed — never guessed.
pub const KNOWN_ATA_ATTRIBUTES: &[(u8, &str)] = &[
    (1, "Read Error Rate"),
    (5, "Reallocated Sectors Count"),
    (9, "Power-On Hours"),
    (10, "Spin Retry Count"),
    (12, "Power Cycle Count"),
    (187, "Reported Uncorrectable Errors"),
    (190, "Airflow Temperature"),
    (194, "Temperature"),
    (196, "Reallocation Event Count"),
    (197, "Current Pending Sector Count"),
    (198, "Offline Uncorrectable"),
    (199, "UltraDMA CRC Error Count"),
];

/// Look up the documented name for an ATA attribute id.
pub fn known_ata_name(id: u8) -> Option<&'static str> {
    KNOWN_ATA_ATTRIBUTES
        .iter()
        .find(|(k, _)| *k == id)
        .map(|(_, name)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kelvin_conversion_follows_the_documented_example() {
        // 300 K = 27 °C (the "subtract 273" worked example,
        // REF-NVME-LOG §5).
        assert_eq!(kelvin_to_celsius(300), Some(27));
        assert_eq!(kelvin_to_celsius(273), Some(0));
        // Below absolute-zero-for-disks: None, never a negative wrapped
        // into u8.
        assert_eq!(kelvin_to_celsius(100), None);
        // 656 K = 383 °C overflows u8: None rather than a wrapped value.
        assert_eq!(kelvin_to_celsius(656), None);
    }

    #[test]
    fn counter_decode_bounds_checks() {
        let mut bytes = [0u8; 16];
        bytes[0..8].copy_from_slice(&1_000u64.to_le_bytes());
        assert_eq!(counter_u128_to_u64(&bytes), 1_000);
        // u128 value beyond u64::MAX saturates — visible, not truncated.
        bytes[8] = 1;
        assert_eq!(counter_u128_to_u64(&bytes), u64::MAX);
    }

    #[test]
    fn unsupported_state_is_all_none_with_a_reason() {
        let sd = SmartData::unsupported(" PhysicalDrive7 ", "no SMART on this transport");
        // device id is kept verbatim (the caller passes the registry id).
        assert_eq!(sd.device_id, " PhysicalDrive7 ");
        assert_eq!(sd.health_status, Some(HealthStatus::Unknown));
        assert_eq!(
            sd.unsupported_reason.as_deref(),
            Some("no SMART on this transport")
        );
        assert!(sd.temperature_c.is_none());
        assert!(sd.ata_attributes.is_none());
        assert!(sd.nvme_health_log.is_none());
        assert!(sd.wmi_counters.is_none());
        assert!(sd.provenance.is_empty());
    }

    #[test]
    fn wire_shape_serializes_camel_case() {
        // CONTRIBUTING rule 10: the exact wire spelling the TS adapter
        // reads. The full round-trip lives in bridge.rs; this pins the
        // model's own serialization.
        let sd = SmartData::unsupported("dev", "r");
        let json = serde_json::to_string(&sd).unwrap();
        assert!(json.contains(r#""deviceId":"dev""#), "{json}");
        assert!(json.contains(r#""healthStatus":"unknown""#), "{json}");
        assert!(json.contains(r#""unsupportedReason":"r""#), "{json}");
        assert!(!json.contains("device_id"), "{json}");
    }

    #[test]
    fn known_attribute_names_cover_the_documented_ids() {
        assert_eq!(known_ata_name(5), Some("Reallocated Sectors Count"));
        assert_eq!(known_ata_name(9), Some("Power-On Hours"));
        assert_eq!(known_ata_name(194), Some("Temperature"));
        assert_eq!(known_ata_name(197), Some("Current Pending Sector Count"));
        assert_eq!(known_ata_name(198), Some("Offline Uncorrectable"));
        assert_eq!(known_ata_name(199), Some("UltraDMA CRC Error Count"));
        // Vendor-specific ids stay unnamed — never guessed.
        assert_eq!(known_ata_name(231), None);
        assert_eq!(known_ata_name(177), None);
    }

    #[test]
    fn source_enum_wire_names() {
        assert_eq!(
            serde_json::to_string(&SmartSource::IoctlNvme).unwrap(),
            r#""ioctlNvme""#
        );
        assert_eq!(
            serde_json::to_string(&SmartSource::Composite).unwrap(),
            r#""composite""#
        );
    }
}

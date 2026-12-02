//! Pure parser for the 512-byte NVMe SMART/Health Information log page
//! (worklog/REF-NVME-LOG.md §1a — every offset below is that table's).
//!
//! Runs on every platform: the Windows provider (smart::win::nvme) obtains
//! the bytes via IOCTL_STORAGE_QUERY_PROPERTY and hands them to
//! [`parse_nvme_health_log`]; the parse itself is layout-verified and
//! unit-tested on Linux against a synthetic buffer built field-by-field
//! from the documented layout. No `unwrap()` on device data — every read
//! goes through a checked slice accessor.

use super::{counter_u128_to_u64, NvmeHealthLog};
use crate::error::{Error, Result};

/// Total size of the SMART/health log page: 216 bytes of fields + 296
/// reserved (REF-NVME-LOG §1a, running total verified by script).
pub const NVME_HEALTH_LOG_BYTES: usize = 512;

/// Offset of the first 128-bit counter (`DataUnitRead`) in the page
/// (REF-NVME-LOG §1a row 7).
const OFF_DATA_UNIT_READ: usize = 32;
/// Offset of `HostReadCommands` (REF-NVME-LOG §1a row 9).
const OFF_HOST_READ_COMMANDS: usize = 64;
/// Offset of `HostWrittenCommands` (REF-NVME-LOG §1a row 10).
const OFF_HOST_WRITE_COMMANDS: usize = 80;
/// Offset of `ControllerBusyTime` (REF-NVME-LOG §1a row 11).
const OFF_CONTROLLER_BUSY_TIME: usize = 96;
/// Offset of `PowerCycle` (REF-NVME-LOG §1a row 12).
const OFF_POWER_CYCLE: usize = 112;
/// Offset of `PowerOnHours` (REF-NVME-LOG §1a row 13).
const OFF_POWER_ON_HOURS: usize = 128;
/// Offset of `UnsafeShutdowns` (REF-NVME-LOG §1a row 14).
const OFF_UNSAFE_SHUTDOWNS: usize = 144;
/// Offset of `MediaErrors` (REF-NVME-LOG §1a row 15).
const OFF_MEDIA_ERRORS: usize = 160;
/// Offset of `ErrorInfoLogEntryCount` (REF-NVME-LOG §1a row 16).
const OFF_ERROR_INFO_LOG_ENTRY_COUNT: usize = 176;
/// Offset of `WarningCompositeTemperatureTime` (REF-NVME-LOG §1a row 17).
const OFF_WARNING_TEMP_TIME: usize = 192;
/// Offset of `CriticalCompositeTemperatureTime` (REF-NVME-LOG §1a row 18).
const OFF_CRITICAL_TEMP_TIME: usize = 196;
/// Offset of `TemperatureSensor1` (REF-NVME-LOG §1a rows 19-26).
const OFF_TEMPERATURE_SENSORS: usize = 200;

/// Read one byte; every field access funnels through these checked
/// accessors so a short buffer is a typed parse error, never a panic.
fn u8_at(page: &[u8], off: usize) -> Result<u8> {
    page.get(off)
        .copied()
        .ok_or_else(|| Error::parse("nvme health log: byte read past end", off))
}

/// Read a little-endian u16 at `off` (documented USHORT fields).
fn u16_le_at(page: &[u8], off: usize) -> Result<u16> {
    let b = page
        .get(off..off + 2)
        .ok_or_else(|| Error::parse("nvme health log: u16 read past end", off))?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

/// Read a little-endian u32 at `off` (documented ULONG fields).
fn u32_le_at(page: &[u8], off: usize) -> Result<u32> {
    let b = page
        .get(off..off + 4)
        .ok_or_else(|| Error::parse("nvme health log: u32 read past end", off))?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Read a 16-byte little-endian 128-bit counter and bound it to u64
/// (saturating at u64::MAX — the saturation is visible, never silent).
fn counter_at(page: &[u8], off: usize) -> Result<u64> {
    let b = page
        .get(off..off + 16)
        .ok_or_else(|| Error::parse("nvme health log: counter read past end", off))?;
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(b);
    Ok(counter_u128_to_u64(&bytes))
}

/// Parse the 512-byte SMART/health log page. `page` must be exactly the
/// log-page bytes (the provider locates them in the IOCTL output buffer;
/// this function does not know about the query header).
///
/// # Errors
/// `Error::Parse` when the buffer is shorter than the documented layout.
pub fn parse_nvme_health_log(page: &[u8]) -> Result<NvmeHealthLog> {
    if page.len() < NVME_HEALTH_LOG_BYTES {
        return Err(Error::parse(
            "nvme health log: buffer shorter than 512",
            page.len(),
        ));
    }

    let critical_warning = u8_at(page, 0)?;
    // Temperature is UCHAR[2]: a little-endian 16-bit Kelvin value
    // (REF-NVME-LOG §1a row 2).
    let temperature_kelvin = u16_le_at(page, 1)?;
    let available_spare_percent = u8_at(page, 3)?;
    let available_spare_threshold_percent = u8_at(page, 4)?;
    // 100 = endurance consumed; may exceed 100 (>254 shown as 255) —
    // carried verbatim, wear derivation guards on <= 100 (§1a row 5).
    let percentage_used = u8_at(page, 5)?;

    let data_units_read = counter_at(page, OFF_DATA_UNIT_READ)?;
    let data_units_written = counter_at(page, OFF_DATA_UNIT_READ + 16)?;
    let host_read_commands = counter_at(page, OFF_HOST_READ_COMMANDS)?;
    let host_write_commands = counter_at(page, OFF_HOST_WRITE_COMMANDS)?;
    let controller_busy_time_minutes = counter_at(page, OFF_CONTROLLER_BUSY_TIME)?;
    let power_cycles = counter_at(page, OFF_POWER_CYCLE)?;
    let power_on_hours = counter_at(page, OFF_POWER_ON_HOURS)?;
    let unsafe_shutdowns = counter_at(page, OFF_UNSAFE_SHUTDOWNS)?;
    let media_errors = counter_at(page, OFF_MEDIA_ERRORS)?;
    let error_info_log_entry_count = counter_at(page, OFF_ERROR_INFO_LOG_ENTRY_COUNT)?;

    let warning_composite_temperature_time_minutes = u32_le_at(page, OFF_WARNING_TEMP_TIME)?;
    let critical_composite_temperature_time_minutes = u32_le_at(page, OFF_CRITICAL_TEMP_TIME)?;

    let mut temperature_sensors_kelvin = [None; 8];
    for (i, slot) in temperature_sensors_kelvin.iter_mut().enumerate() {
        let kelvin = u16_le_at(page, OFF_TEMPERATURE_SENSORS + i * 2)?;
        // 0 means the sensor is not implemented (REF-NVME-LOG §1a rows
        // 19-26 note; inferred from the temperature-threshold page's
        // "non-zero value" wording — see REF-NVME-LOG gaps §5).
        if kelvin != 0 {
            *slot = Some(kelvin);
        }
    }

    Ok(NvmeHealthLog {
        critical_warning,
        temperature_kelvin,
        available_spare_percent,
        available_spare_threshold_percent,
        percentage_used,
        data_units_read,
        data_units_written,
        host_read_commands,
        host_write_commands,
        controller_busy_time_minutes,
        power_cycles,
        power_on_hours,
        unsafe_shutdowns,
        media_errors,
        error_info_log_entry_count,
        warning_composite_temperature_time_minutes,
        critical_composite_temperature_time_minutes,
        temperature_sensors_kelvin,
    })
}

/// Decode the documented CriticalWarning bits (REF-NVME-LOG §1 "bits"
/// section, quoted from the struct page) into named flags. Reserved bits
/// 5-7 are carried in the raw value by the model; this decode reports
/// only the five documented bits.
pub fn decode_critical_warning(bits: u8) -> [bool; 5] {
    [
        bits & 0x01 != 0, // bit 0 AvailableSpaceLow
        bits & 0x02 != 0, // bit 1 TemperatureThreshold
        bits & 0x04 != 0, // bit 2 ReliabilityDegraded
        bits & 0x08 != 0, // bit 3 ReadOnly
        bits & 0x10 != 0, // bit 4 VolatileMemoryBackupDeviceFailed
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic 512-byte page with known values at every
    /// documented offset — the same construction the Windows provider
    /// will see from a real device, laid out per REF-NVME-LOG §1a.
    fn synthetic_page() -> [u8; NVME_HEALTH_LOG_BYTES] {
        let mut p = [0u8; NVME_HEALTH_LOG_BYTES];
        p[0] = 0x05; // CriticalWarning: AvailableSpaceLow | ReadOnly
        p[1..3].copy_from_slice(&315u16.to_le_bytes()); // 315 K = 42 °C
        p[3] = 100; // AvailableSpare
        p[4] = 10; // AvailableSpareThreshold
        p[5] = 3; // PercentageUsed
        p[OFF_DATA_UNIT_READ..OFF_DATA_UNIT_READ + 16].copy_from_slice(&12_345u128.to_le_bytes());
        p[OFF_DATA_UNIT_READ + 16..OFF_DATA_UNIT_READ + 32]
            .copy_from_slice(&998_877u128.to_le_bytes());
        p[OFF_HOST_READ_COMMANDS..OFF_HOST_READ_COMMANDS + 16]
            .copy_from_slice(&1_000_001u128.to_le_bytes());
        p[OFF_HOST_WRITE_COMMANDS..OFF_HOST_WRITE_COMMANDS + 16]
            .copy_from_slice(&2_000_002u128.to_le_bytes());
        p[OFF_CONTROLLER_BUSY_TIME..OFF_CONTROLLER_BUSY_TIME + 16]
            .copy_from_slice(&777u128.to_le_bytes());
        p[OFF_POWER_CYCLE..OFF_POWER_CYCLE + 16].copy_from_slice(&543u128.to_le_bytes());
        p[OFF_POWER_ON_HOURS..OFF_POWER_ON_HOURS + 16].copy_from_slice(&8_760u128.to_le_bytes());
        p[OFF_UNSAFE_SHUTDOWNS..OFF_UNSAFE_SHUTDOWNS + 16].copy_from_slice(&12u128.to_le_bytes());
        p[OFF_MEDIA_ERRORS..OFF_MEDIA_ERRORS + 16].copy_from_slice(&0u128.to_le_bytes());
        p[OFF_ERROR_INFO_LOG_ENTRY_COUNT..OFF_ERROR_INFO_LOG_ENTRY_COUNT + 16]
            .copy_from_slice(&3u128.to_le_bytes());
        p[OFF_WARNING_TEMP_TIME..OFF_WARNING_TEMP_TIME + 4].copy_from_slice(&90u32.to_le_bytes());
        p[OFF_CRITICAL_TEMP_TIME..OFF_CRITICAL_TEMP_TIME + 4].copy_from_slice(&9u32.to_le_bytes());
        // Sensors: 1 = 314 K, 2 = not implemented (0), 3 = 320 K, rest 0.
        p[OFF_TEMPERATURE_SENSORS..OFF_TEMPERATURE_SENSORS + 2]
            .copy_from_slice(&314u16.to_le_bytes());
        p[OFF_TEMPERATURE_SENSORS + 4..OFF_TEMPERATURE_SENSORS + 6]
            .copy_from_slice(&320u16.to_le_bytes());
        p
    }

    #[test]
    fn parses_every_field_from_the_documented_layout() {
        let log = parse_nvme_health_log(&synthetic_page()).unwrap();
        assert_eq!(log.critical_warning, 0x05);
        assert_eq!(log.temperature_kelvin, 315);
        assert_eq!(log.available_spare_percent, 100);
        assert_eq!(log.available_spare_threshold_percent, 10);
        assert_eq!(log.percentage_used, 3);
        assert_eq!(log.data_units_read, 12_345);
        assert_eq!(log.data_units_written, 998_877);
        assert_eq!(log.host_read_commands, 1_000_001);
        assert_eq!(log.host_write_commands, 2_000_002);
        assert_eq!(log.controller_busy_time_minutes, 777);
        assert_eq!(log.power_cycles, 543);
        assert_eq!(log.power_on_hours, 8_760);
        assert_eq!(log.unsafe_shutdowns, 12);
        assert_eq!(log.media_errors, 0);
        assert_eq!(log.error_info_log_entry_count, 3);
        assert_eq!(log.warning_composite_temperature_time_minutes, 90);
        assert_eq!(log.critical_composite_temperature_time_minutes, 9);
        assert_eq!(log.temperature_sensors_kelvin[0], Some(314));
        assert_eq!(log.temperature_sensors_kelvin[1], None);
        assert_eq!(log.temperature_sensors_kelvin[2], Some(320));
        assert_eq!(log.temperature_sensors_kelvin[7], None);
    }

    #[test]
    fn short_buffer_is_a_typed_parse_error() {
        let err = parse_nvme_health_log(&[0u8; 511]).unwrap_err();
        assert!(matches!(err, Error::Parse { .. }), "{err:?}");
        // Even a buffer cut inside the last sensor is caught, not panicking.
        let page = synthetic_page();
        let err = parse_nvme_health_log(&page[..NVME_HEALTH_LOG_BYTES - 1]).unwrap_err();
        assert!(matches!(err, Error::Parse { .. }), "{err:?}");
    }

    #[test]
    fn oversize_counters_saturate_visibly() {
        let mut p = synthetic_page();
        // A u128 media-error count beyond u64::MAX saturates at u64::MAX —
        // recorded, not silently truncated.
        let mut huge = [0xffu8; 16];
        huge[0] = 0x00;
        p[OFF_MEDIA_ERRORS..OFF_MEDIA_ERRORS + 16].copy_from_slice(&huge);
        let log = parse_nvme_health_log(&p).unwrap();
        assert_eq!(log.media_errors, u64::MAX);
    }

    #[test]
    fn critical_warning_bits_decode_per_the_docs() {
        // 0x05 = 0b101 -> bits 0 (AvailableSpaceLow) + 2 (ReliabilityDegraded).
        let [space, temp, reliability, read_only, backup] = decode_critical_warning(0x05);
        assert!(space, "bit 0 AvailableSpaceLow");
        assert!(!temp);
        assert!(reliability, "bit 2 ReliabilityDegraded");
        assert!(!read_only);
        assert!(!backup);
        let [space, temp, reliability, read_only, backup] = decode_critical_warning(0x16);
        assert!(!space);
        assert!(temp, "bit 1 TemperatureThreshold");
        assert!(reliability, "bit 2 ReliabilityDegraded");
        assert!(!read_only);
        assert!(backup, "bit 4 VolatileMemoryBackupDeviceFailed");
    }
}

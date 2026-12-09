use bitfield::bitfield;

use super::{DEVICE_ID_MAX_LEN, DeviceId};
use crate::DeciKelvin;

pub(crate) const AUTO_RPM: u16 = 8191;
pub(crate) const MAX_TEMPERATURE: DeciKelvin = DeciKelvin(4095);

pub(crate) fn fan_speed(data: &[u8]) -> Option<u16> {
    let bytes: [u8; 2] = data.try_into().ok()?;
    // The upper three bits are constant padding.
    Some(u16::from_le_bytes(bytes) & AUTO_RPM)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReadConfig {
    pub min: DeciKelvin,
    pub max: DeciKelvin,
    pub timeout_ms: Option<u32>,
}

bitfield! {
    /// Complete sensor feature report, including device ID and read configuration.
    struct SensorFeatureReport([u8]);
    impl Debug;
    /// Eight zero-padded ASCII characters.
    u8, device_id, set_device_id: 7, 0, 8;
    /// Inclusive minimum temperature in decikelvin.
    u16, min_temperature, set_min_temperature: 75, 64;
    /// Inclusive maximum temperature in decikelvin.
    u16, max_temperature, set_max_temperature: 87, 76;
    /// Timeout in milliseconds; zero is null and the final bit is constant padding.
    u32, timeout_ms, set_timeout_ms: 118, 88;
}

impl Default for ReadConfig {
    fn default() -> Self {
        Self {
            min: DeciKelvin(0),
            max: MAX_TEMPERATURE,
            timeout_ms: None,
        }
    }
}

/// Packs a read configuration and device ID into a complete sensor feature report.
pub(crate) fn serialize_sensor_feature_report((config, id): (ReadConfig, DeviceId)) -> [u8; 15] {
    let mut report = SensorFeatureReport([0; 15]);
    for (index, &character) in id.as_bytes().iter().enumerate() {
        report.set_device_id(index, character);
    }
    report.set_min_temperature(config.min.0 as u16);
    report.set_max_temperature(config.max.0 as u16);
    report.set_timeout_ms(config.timeout_ms.unwrap_or(0));
    report.0
}

/// Unpacks a complete sensor feature report, rejecting invalid lengths or non-ASCII IDs.
pub(crate) fn deserialize_sensor_feature_report(data: &[u8]) -> Option<(ReadConfig, DeviceId)> {
    let bytes: &[u8; 15] = data.try_into().ok()?;
    let report = SensorFeatureReport(bytes);
    let mut id = [0; DEVICE_ID_MAX_LEN];
    for (index, character) in id.iter_mut().enumerate() {
        *character = report.device_id(index);
    }
    let min = DeciKelvin(u32::from(report.min_temperature()));
    let max = DeciKelvin(u32::from(report.max_temperature()));
    let timeout = report.timeout_ms();
    let timeout_ms = (timeout != 0).then_some(timeout);
    Some((ReadConfig { min, max, timeout_ms }, DeviceId::try_from_bytes(id)?))
}

pub(crate) fn temperature(temperature: DeciKelvin) -> [u8; 2] {
    (temperature.min(MAX_TEMPERATURE).0 as u16).to_le_bytes()
}

pub(crate) const FAN_HID_DESCRIPTOR: &[u8] = include!("descriptor/FanReportDescriptor.rs");
pub(crate) const TEMP_SENSOR_HID_DESCRIPTOR: &[u8] = include!("descriptor/TempSensorReportDescriptor.rs");

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn device_ids_are_ascii_and_zero_padded() {
        assert_eq!(DeviceId::new("CPU").unwrap().as_bytes(), b"CPU\0\0\0\0\0");
        assert_eq!(DeviceId::new("12345678").unwrap().as_bytes(), b"12345678");

        assert_eq!(DeviceId::new(""), None);
        assert_eq!(DeviceId::new("123456789"), None);
        assert_eq!(DeviceId::new("\u{e9}"), None);
    }

    #[test]
    fn device_id_bytes_must_be_ascii() {
        for bytes in [*b"12345678", *b"CPU\0\0\0\0\0", [0x7F; DEVICE_ID_MAX_LEN]] {
            assert_eq!(DeviceId::try_from_bytes(bytes).unwrap().as_bytes(), &bytes);
        }
        for index in 0..DEVICE_ID_MAX_LEN {
            let mut bytes = *b"12345678";
            *bytes.get_mut(index).unwrap() = 0x80;
            assert_eq!(DeviceId::try_from_bytes(bytes), None);
        }
    }

    #[test]
    fn reports_use_two_bytes_and_mask_padding() {
        assert_eq!(fan_speed(&42_u16.to_le_bytes()), Some(42));
        assert_eq!(fan_speed(&8191_u16.to_le_bytes()), Some(AUTO_RPM));
        assert_eq!(fan_speed(&u16::MAX.to_le_bytes()), Some(AUTO_RPM));
        assert_eq!(fan_speed(&[0; 4]), None);
        for (value, expected) in [(0, 0_u16), (3231, 3231), (4095, 4095), (5000, 4095), (u32::MAX, 4095)] {
            assert_eq!(temperature(DeciKelvin(value)), expected.to_le_bytes());
        }
    }

    #[test]
    fn read_feature_packs_thresholds_and_millisecond_timeout() {
        let request = ReadConfig {
            min: DeciKelvin(0xABC),
            max: DeciKelvin(0xDEF),
            timeout_ms: Some(0x76543210),
        };
        let id = DeviceId::new("CPU").unwrap();
        let report = serialize_sensor_feature_report((request, id));
        assert_eq!(
            report,
            [67, 80, 85, 0, 0, 0, 0, 0, 0xBC, 0xFA, 0xDE, 0x10, 0x32, 0x54, 0x76]
        );
        for id in [id, DeviceId::new("SKIN").unwrap(), DeviceId::new("12345678").unwrap()] {
            let report = serialize_sensor_feature_report((request, id));
            assert_eq!(deserialize_sensor_feature_report(&report), Some((request, id)));
        }
        for length in [0, 13, 14, 16] {
            assert_eq!(deserialize_sensor_feature_report([0; 16].get(..length).unwrap()), None);
        }
        for index in 0..DEVICE_ID_MAX_LEN {
            let mut invalid = report;
            *invalid.get_mut(index).unwrap() = 0xFF;
            assert_eq!(deserialize_sensor_feature_report(&invalid), None);
        }
        for timeout_ms in [None, Some(1), Some(0x7FFFFFFF)] {
            let request = ReadConfig {
                min: DeciKelvin(4095),
                timeout_ms,
                ..request
            };
            let report = serialize_sensor_feature_report((request, id));
            assert_eq!(deserialize_sensor_feature_report(&report), Some((request, id)));
        }
        let indefinite = serialize_sensor_feature_report((ReadConfig::default(), id));
        assert_eq!(indefinite.get(11..).unwrap(), [0; 4]);
        let mut padded = indefinite;
        *padded.last_mut().unwrap() = 0x80;
        assert_eq!(
            deserialize_sensor_feature_report(&padded),
            Some((ReadConfig::default(), id))
        );
    }
}

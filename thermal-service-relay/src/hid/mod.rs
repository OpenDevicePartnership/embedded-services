//! Per-fan and per-sensor HID devices and thermal device aggregation.
//!
//! Use [`crate::impl_thermal_hid_relay!`] to define a HID relay type for a collection
//! of thermal control devices (fans and temperature sensors).

use embedded_services::relay::hid::{HidDescriptorError, ReportId};

mod fan;
mod sensor;
mod serialization;

pub use fan::FanHidRelay;
pub use sensor::SensorHidRelay;

const REPORT_ID: ReportId = ReportId(1);

/// Maximum number of ASCII characters in a device ID, not including null terminator.
pub const DEVICE_ID_MAX_LEN: usize = 8;

/// Eight-byte device identifier used in thermal HID feature reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct DeviceId([u8; DEVICE_ID_MAX_LEN]);

impl DeviceId {
    /// Validates an ASCII name of at most eight bytes and pads it with zeros.
    pub const fn new(id: &str) -> Option<Self> {
        if id.len() > DEVICE_ID_MAX_LEN || id.is_empty() {
            return None;
        }
        let mut bytes = [0; DEVICE_ID_MAX_LEN];
        let (prefix, _) = bytes.split_at_mut(id.len());
        prefix.copy_from_slice(id.as_bytes());
        Self::try_from_bytes(bytes)
    }

    /// Validates an eight-byte ASCII ID, preserving its padding.
    pub const fn try_from_bytes(bytes: [u8; DEVICE_ID_MAX_LEN]) -> Option<Self> {
        if bytes.is_ascii() { Some(Self(bytes)) } else { None }
    }

    pub const fn as_bytes(&self) -> &[u8; DEVICE_ID_MAX_LEN] {
        &self.0
    }
}

/// Failure to construct a thermal HID device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum InitError {
    /// A requested thermal-service instance does not exist.
    MissingDevice,
    /// The HID descriptor could not be constructed.
    Descriptor(HidDescriptorError),
}

impl From<HidDescriptorError> for InitError {
    fn from(error: HidDescriptorError) -> Self {
        Self::Descriptor(error)
    }
}

/// Defines a thermal HID aggregate and caller-allocated `NameResources`.
///
/// ```ignore
/// use thermal_service_relay::hid::DeviceId;
///
/// thermal_service_relay::impl_thermal_hid_relay!(
///     pub BoardThermal: ThermalServiceType;
///     sensors: [(DeviceId::new("CPU").expect("Invalid CPU device ID"), 0),
///               (DeviceId::new("SKIN").expect("Invalid skin device ID"), 1)];
///     fans: [(DeviceId::new("FAN").expect("Invalid fan device ID"), 0)];
/// );
/// let mut resources = BoardThermalResources::new();
/// let relay = BoardThermal::from_service(&mut resources, service)?;
/// ```
///
/// Each tuple specifies a const-evaluable [`DeviceId`] expression and a thermal-service instance ID.
/// Device IDs must be unique across all sensors and fans; duplicates are rejected at compile time.
/// Between 1 and 16 devices are supported (the aggregate macro's limit). Sensor reports
/// precede fan reports; each child has one host-facing report ID shared by its report types.
#[macro_export]
macro_rules! impl_thermal_hid_relay {
    ($vis:vis $name:ident : $service:ty;
     sensors: [$(($sensor_name:expr, $sensor_id:expr)),* $(,)?];
     fans: [$(($fan_name:expr, $fan_id:expr)),* $(,)?] $(;)?) => {
        $crate::impl_thermal_hid_relay!(
            @limit [$(($sensor_name, $sensor_id))* $(($fan_name, $fan_id))*]
                [0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15];
            $vis $name : $service;
            [$(($sensor_name, $sensor_id)),*];
            [$(($fan_name, $fan_id)),*]
        );
    };
    (@limit [$head:tt $($rest:tt)*] [$slot:tt $($remaining:tt)*]; $($next:tt)*) => {
        $crate::impl_thermal_hid_relay!(@limit [$($rest)*] [$($remaining)*]; $($next)*);
    };
    (@limit [$($extra:tt)+] []; $($next:tt)*) => {
        compile_error!("thermal HID aggregates support at most 16 sensors and fans combined");
    };
    (@limit [] [$($remaining:tt)*]; $($next:tt)*) => {
        $crate::impl_thermal_hid_relay!(@emit $($next)*);
    };
    (@emit $vis:vis $name:ident : $service:ty; []; []) => {
        compile_error!("thermal HID aggregates require at least one sensor or fan");
    };
    (@emit $vis:vis $name:ident : $service:ty;
     [$(($sensor_name:expr, $sensor_id:expr)),*];
     [$(($fan_name:expr, $fan_id:expr)),*]) => {
        const _: () = $crate::hid::__private::assert_unique_device_ids(&[
            $($sensor_name,)*
            $($fan_name,)*
        ]);

        $crate::hid::__private::embedded_services::impl_hid_aggregate_device!(
            $vis $name:
            $($crate::impl_thermal_hid_relay!(@sensor $service, $sensor_id),)*
            $($crate::impl_thermal_hid_relay!(@fan $service, $fan_id),)*
        );

        $crate::hid::__private::paste::paste! {
            impl<'a> $name<'a> {
                /// Constructs the devices configured by the macro from the thermal service.
                $vis fn from_service(
                    resources: &'a mut [<$name Resources>],
                    service: $service,
                ) -> ::core::result::Result<Self, $crate::hid::InitError> {
                    Self::new(
                        resources,
                        $($crate::hid::SensorHidRelay::new(
                            $crate::hid::__private::ThermalService::sensor(&service, $sensor_id)
                                .ok_or($crate::hid::InitError::MissingDevice)?,
                            const { $sensor_name },
                        )?,)*
                        $($crate::hid::FanHidRelay::new(
                            $crate::hid::__private::ThermalService::fan(&service, $fan_id)
                                .ok_or($crate::hid::InitError::MissingDevice)?,
                            const { $fan_name },
                        )?,)*
                    ).map_err($crate::hid::InitError::from)
                }
            }
        }
    };
    (@sensor $service:ty, $id:expr) => {
        $crate::hid::SensorHidRelay<<$service as $crate::hid::__private::ThermalService>::Sensor>
    };
    (@fan $service:ty, $id:expr) => {
        $crate::hid::FanHidRelay<<$service as $crate::hid::__private::ThermalService>::Fan>
    };
}

#[doc(hidden)]
pub mod __private {
    pub use embedded_services;
    pub use paste;
    pub use thermal_service_interface::ThermalService;

    /// Rejects IDs whose padded bytes match during constant evaluation.
    ///
    /// ```compile_fail,E0080
    /// use thermal_service_relay::hid::{DeviceId, __private::assert_unique_device_ids};
    ///
    /// const _: () = assert_unique_device_ids(&[
    ///     DeviceId::new("CPU").unwrap(),
    ///     DeviceId::new("CPU\0").unwrap(),
    /// ]);
    /// ```
    pub const fn assert_unique_device_ids(mut ids: &[super::DeviceId]) {
        while let Some((id, rest)) = ids.split_first() {
            let mut others = rest;
            while let Some((other, remaining)) = others.split_first() {
                assert!(
                    u64::from_le_bytes(*id.as_bytes()) != u64::from_le_bytes(*other.as_bytes()),
                    "thermal HID device IDs must be unique across sensors and fans",
                );
                others = remaining;
            }
            ids = rest;
        }
    }
}

#[cfg(test)]
mod tests;

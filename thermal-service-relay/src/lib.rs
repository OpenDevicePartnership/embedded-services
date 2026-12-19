#![no_std]

pub mod hid;
pub mod mctp;

/// DeciKelvin temperature representation.
///
/// This exists because the host to EC interface expects DeciKelvin,
/// though internally we still use Celsius for ease of use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct DeciKelvin(pub u32);

impl DeciKelvin {
    /// Convert from degrees Celsius to DeciKelvin.
    pub const fn from_celsius(c: f32) -> Self {
        Self(((c + 273.15) * 10.0) as u32)
    }

    /// Convert from DeciKelvin to degrees Celsius.
    pub const fn to_celsius(self) -> f32 {
        (self.0 as f32 / 10.0) - 273.15
    }
}

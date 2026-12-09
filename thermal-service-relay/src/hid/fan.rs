use embedded_services::relay::hid::{
    GetHidReport, GetHidReportType, HidDevice, HidDevicePowerState, HidError, HidReport, HidReportDescriptor, ReportId,
    SetHidReport,
};
use embedded_services::{error, info};
use thermal_service_interface::fan::FanService;

use super::{DeviceId, InitError, REPORT_ID, serialization};

/// HID device exposing one fan's identification, measured RPM, and RPM control.
pub struct FanHidRelay<F: FanService> {
    fan: F,
    id: DeviceId,
    descriptor: HidReportDescriptor<'static>,
}

impl<F: FanService> FanHidRelay<F> {
    /// Creates a fan device with the supplied device ID.
    pub fn new(fan: F, id: DeviceId) -> Result<Self, InitError> {
        Ok(Self {
            fan,
            id,
            descriptor: HidReportDescriptor::new(serialization::FAN_HID_DESCRIPTOR)?,
        })
    }
}

impl<F: FanService> HidDevice for FanHidRelay<F> {
    type InputReportMaxSize = typenum::U2;
    type OutputReportMaxSize = typenum::U2;
    type FeatureReportMaxSize = typenum::U8;
    const MAX_REPORT_COUNT: u8 = 1;
    const MAX_DESCRIPTOR_LEN: usize = serialization::FAN_HID_DESCRIPTOR.len();

    fn report_descriptor(&self) -> &HidReportDescriptor<'_> {
        &self.descriptor
    }

    async fn process_get_report<R>(
        &mut self,
        report_type: GetHidReportType,
        report_id: ReportId,
        process_report: impl AsyncFnOnce(GetHidReport<'_>) -> R,
    ) -> Result<R, HidError> {
        if report_id != REPORT_ID {
            return Err(HidError::TriggerReset);
        }
        match report_type {
            GetHidReportType::Input => {
                let report = self.fan.rpm().await.min(serialization::AUTO_RPM).to_le_bytes();
                Ok(process_report(GetHidReport::Input(HidReport::new(report_id, &report))).await)
            }
            GetHidReportType::Feature => {
                Ok(process_report(GetHidReport::Feature(HidReport::new(report_id, self.id.as_bytes()))).await)
            }
        }
    }

    async fn set_report(&mut self, report: &SetHidReport<'_>) -> Result<(), HidError> {
        match report {
            SetHidReport::Output(report) => {
                if report.id() != REPORT_ID {
                    error!("Received unsupported HID report ID {:?} - ignoring", report.id());
                    return Ok(());
                }
                let rpm = serialization::fan_speed(report.data()).ok_or(HidError::TriggerReset)?;
                let result = match rpm {
                    serialization::AUTO_RPM => self.fan.enable_auto_control().await,
                    0 => self.fan.stop().await,
                    rpm => self.fan.set_rpm(rpm).await,
                };
                // A hardware failure is logged rather than resetting every peer in the aggregate.
                if let Err(e) = result {
                    error!("Failed to apply fan speed report: {:?}", e);
                }
                Ok(())
            }
            _ => {
                error!("Received unsupported HID report type - ignoring");
                Ok(())
            }
        }
    }

    async fn wait_for_input_report(&mut self) {
        core::future::pending::<()>().await;
    }

    async fn process_next_input_report<R>(
        &mut self,
        _process_report: impl AsyncFnOnce(HidReport<'_>) -> R,
    ) -> Result<R, HidError> {
        core::future::pending().await
    }

    fn has_pending_input_report(&mut self) -> bool {
        false
    }

    async fn set_power_state(&mut self, state: HidDevicePowerState) -> Result<(), HidError> {
        info!("Received command to set fan power state to {:?}", state);
        Ok(())
    }

    async fn reset(&mut self) {}
}

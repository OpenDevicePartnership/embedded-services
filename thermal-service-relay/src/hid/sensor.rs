use embassy_time::{Duration, Instant, Timer};
use embedded_services::relay::hid::{
    GetHidReport, GetHidReportType, HidDevice, HidDevicePowerState, HidError, HidReport, HidReportDescriptor, ReportId,
    SetHidReport,
};
use thermal_service_interface::sensor::SensorService;

use super::serialization::ReadConfig;
use super::{DeviceId, InitError, REPORT_ID, serialization};
use crate::DeciKelvin;

#[derive(Clone, Copy)]
struct ReadState {
    next_sample: Instant,
    deadline: Option<Instant>,
}

/// HID device exposing one temperature sensor with one-shot, out-of-range reads.
pub struct SensorHidRelay<S: SensorService> {
    sensor: S,
    id: DeviceId,
    descriptor: HidReportDescriptor<'static>,
    read_config: ReadConfig,
    active_read: Option<ReadState>,
    pending_sample: Option<DeciKelvin>,
    power: HidDevicePowerState,
}

impl<S: SensorService> SensorHidRelay<S> {
    /// Creates an idle sensor device. Only a feature write arms an unsolicited read.
    pub fn new(sensor: S, id: DeviceId) -> Result<Self, InitError> {
        Ok(Self {
            sensor,
            id,
            descriptor: HidReportDescriptor::new(serialization::TEMP_SENSOR_HID_DESCRIPTOR)?,
            read_config: ReadConfig::default(),
            active_read: None,
            pending_sample: None,
            power: HidDevicePowerState::On,
        })
    }

    async fn temperature(&self) -> DeciKelvin {
        DeciKelvin::from_celsius(self.sensor.temperature().await).min(serialization::MAX_TEMPERATURE)
    }
}

impl<S: SensorService> HidDevice for SensorHidRelay<S> {
    type InputReportMaxSize = typenum::U2;
    type OutputReportMaxSize = typenum::U0;
    type FeatureReportMaxSize = typenum::U15;
    const MAX_REPORT_COUNT: u8 = 1;
    const MAX_DESCRIPTOR_LEN: usize = serialization::TEMP_SENSOR_HID_DESCRIPTOR.len();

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
                let report = serialization::temperature(self.temperature().await);
                Ok(process_report(GetHidReport::Input(HidReport::new(report_id, &report))).await)
            }
            GetHidReportType::Feature => {
                let report = serialization::serialize_sensor_feature_report((self.read_config, self.id));
                Ok(process_report(GetHidReport::Feature(HidReport::new(report_id, &report))).await)
            }
        }
    }

    async fn set_report(&mut self, report: &SetHidReport<'_>) -> Result<(), HidError> {
        let SetHidReport::Feature(report) = report else {
            return Err(HidError::TriggerReset);
        };
        if report.id() != REPORT_ID {
            return Err(HidError::TriggerReset);
        }
        let (read_config, _) =
            serialization::deserialize_sensor_feature_report(report.data()).ok_or(HidError::TriggerReset)?;
        let now = Instant::now();
        self.read_config = read_config;
        self.active_read = Some(ReadState {
            next_sample: now,
            deadline: read_config
                .timeout_ms
                .map(|timeout| now + Duration::from_millis(u64::from(timeout))),
        });
        self.pending_sample = None;
        Ok(())
    }

    async fn wait_for_input_report(&mut self) {
        if matches!(self.power, HidDevicePowerState::Off) {
            core::future::pending::<()>().await;
        }

        while self.pending_sample.is_none() {
            let Some(wait) = self.active_read else {
                core::future::pending::<()>().await;
                continue;
            };
            Timer::at(wait.next_sample.min(wait.deadline.unwrap_or(wait.next_sample))).await;

            // TODO - we should consider extending the contract on the thermal service to allow this kind of wait to be done in hardware if possible so we don't have to poll
            let temperature = self.temperature().await;
            let now = Instant::now();
            if temperature < self.read_config.min
                || temperature > self.read_config.max
                || wait.deadline.is_some_and(|deadline| now >= deadline)
            {
                self.pending_sample = Some(temperature);
                self.active_read = None;
                self.read_config = ReadConfig::default();
            } else {
                self.active_read = Some(ReadState {
                    next_sample: now + Duration::from_millis(500),
                    ..wait
                });
            }
        }
    }

    async fn process_next_input_report<R>(
        &mut self,
        process_report: impl AsyncFnOnce(HidReport<'_>) -> R,
    ) -> Result<R, HidError> {
        self.wait_for_input_report().await;
        let report = serialization::temperature(self.pending_sample.ok_or(HidError::TriggerReset)?);
        let result = process_report(HidReport::new(REPORT_ID, &report)).await;
        self.pending_sample = None;
        Ok(result)
    }

    fn has_pending_input_report(&mut self) -> bool {
        !matches!(self.power, HidDevicePowerState::Off) && self.pending_sample.is_some()
    }

    async fn set_power_state(&mut self, state: HidDevicePowerState) -> Result<(), HidError> {
        self.power = state;
        Ok(())
    }

    async fn reset(&mut self) {
        self.power = HidDevicePowerState::On;
        self.read_config = ReadConfig::default();
        self.active_read = None;
        self.pending_sample = None;
    }
}

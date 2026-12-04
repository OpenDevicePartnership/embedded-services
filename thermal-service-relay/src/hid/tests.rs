#![allow(clippy::unwrap_used)]

extern crate std;

use core::cell::Cell;
use std::rc::Rc;
use std::vec::Vec;

use embassy_time::Duration;
use embedded_services::relay::hid::{
    GetHidReportType, HidDevice, HidDevicePowerState, HidError, HidReport, MaxReportSizes, ReportId, SetHidReport,
};
use thermal_service_interface::ThermalService;
use thermal_service_interface::fan::{self, FanService};
use thermal_service_interface::sensor::{self, SensorService};

use super::serialization::{AUTO_RPM, ReadConfig, serialize_sensor_feature_report};
use super::{DeviceId, FanHidRelay, InitError, SensorHidRelay};
use crate::DeciKelvin;

const CPU_SENSOR_INSTANCE_ID: u8 = 2;
const SKIN_SENSOR_INSTANCE_ID: u8 = 7;
const LEFT_FAN_INSTANCE_ID: u8 = 4;
const RIGHT_FAN_INSTANCE_ID: u8 = 9;

#[derive(Clone)]
struct Sensor(Rc<Cell<f32>>);

impl SensorService for Sensor {
    async fn temperature(&self) -> f32 {
        self.0.get()
    }
    async fn temperature_average(&self) -> f32 {
        self.0.get()
    }
    async fn temperature_immediate(&self) -> Result<f32, sensor::Error> {
        Ok(self.0.get())
    }
    async fn set_threshold(&self, _: sensor::Threshold, _: f32) {}
    async fn threshold(&self, _: sensor::Threshold) -> f32 {
        0.0
    }
    async fn set_sample_period(&self, _: Duration) {}
    async fn enable_sampling(&self) {}
    async fn disable_sampling(&self) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FanCommand {
    Auto,
    SetRpm(u16),
    Stop,
}

#[derive(Clone)]
struct Fan(Rc<Cell<u16>>, Rc<Cell<Option<FanCommand>>>);

impl FanService for Fan {
    async fn enable_auto_control(&self) -> Result<(), fan::Error> {
        self.1.set(Some(FanCommand::Auto));
        self.0.set(AUTO_RPM);
        Ok(())
    }
    async fn rpm(&self) -> u16 {
        self.0.get()
    }
    async fn min_rpm(&self) -> u16 {
        0
    }
    async fn max_rpm(&self) -> u16 {
        8190
    }
    async fn rpm_average(&self) -> u16 {
        self.0.get()
    }
    async fn rpm_immediate(&self) -> Result<u16, fan::Error> {
        Ok(self.0.get())
    }
    async fn set_rpm(&self, rpm: u16) -> Result<(), fan::Error> {
        self.1.set(Some(FanCommand::SetRpm(rpm)));
        self.0.set(rpm);
        Ok(())
    }
    async fn set_duty_percent(&self, _: u8) -> Result<(), fan::Error> {
        Ok(())
    }
    async fn stop(&self) -> Result<(), fan::Error> {
        self.1.set(Some(FanCommand::Stop));
        self.0.set(0);
        Ok(())
    }
    async fn set_rpm_sampling_period(&self, _: Duration) {}
    async fn set_rpm_update_period(&self, _: Duration) {}
    async fn state_temp(&self, _: fan::OnState) -> f32 {
        0.0
    }
    async fn set_state_temp(&self, _: fan::OnState, _: f32) {}
}

#[derive(Clone)]
struct Service {
    cpu: Sensor,
    skin: Sensor,
    left: Fan,
    right: Fan,
}

impl Default for Service {
    fn default() -> Self {
        Self {
            cpu: Sensor(Rc::new(Cell::new(50.0))),
            skin: Sensor(Rc::new(Cell::new(20.0))),
            left: Fan(Rc::new(Cell::new(600)), Rc::new(Cell::new(None))),
            right: Fan(Rc::new(Cell::new(1200)), Rc::new(Cell::new(None))),
        }
    }
}

impl ThermalService for Service {
    type Sensor = Sensor;
    type Fan = Fan;

    fn sensor(&self, id: u8) -> Option<Sensor> {
        match id {
            CPU_SENSOR_INSTANCE_ID => Some(self.cpu.clone()),
            SKIN_SENSOR_INSTANCE_ID => Some(self.skin.clone()),
            _ => None,
        }
    }

    fn fan(&self, id: u8) -> Option<Fan> {
        match id {
            LEFT_FAN_INSTANCE_ID => Some(self.left.clone()),
            RIGHT_FAN_INSTANCE_ID => Some(self.right.clone()),
            _ => None,
        }
    }
}

const CPU_ID: DeviceId = DeviceId::new("CPU").unwrap();

crate::impl_thermal_hid_relay!(
    Thermal: Service;
    sensors: [(DeviceId::new("CPU").unwrap(), CPU_SENSOR_INSTANCE_ID),
              (DeviceId::new("SKIN").unwrap(), SKIN_SENSOR_INSTANCE_ID)];
    fans: [(DeviceId::new("LEFT").unwrap(), LEFT_FAN_INSTANCE_ID),
           (DeviceId::new("RIGHT").unwrap(), RIGHT_FAN_INSTANCE_ID)];
);
const SENSOR_DEVICE_ID: DeviceId = DeviceId::new("CPUTEMP0").unwrap();
const FAN_DEVICE_ID: DeviceId = DeviceId::new("LEFTFAN0").unwrap();
crate::impl_thermal_hid_relay!(
    SensorsOnly: Service; sensors: [(SENSOR_DEVICE_ID, CPU_SENSOR_INSTANCE_ID)]; fans: [];
);
crate::impl_thermal_hid_relay!(
    FansOnly: Service; sensors: []; fans: [(FAN_DEVICE_ID, LEFT_FAN_INSTANCE_ID)];
);
crate::impl_thermal_hid_relay!(MissingSensor: Service; sensors: [(CPU_ID, 0)]; fans: [];);
mod full {
    // The underlying aggregate constructor takes one argument per child device.
    #![allow(clippy::too_many_arguments)]

    use super::{CPU_SENSOR_INSTANCE_ID, DeviceId, LEFT_FAN_INSTANCE_ID, Service};

    // Unique host IDs reuse the existing mocks to fill all 16 aggregate slots.
    crate::impl_thermal_hid_relay!(
        pub(super) FullThermal: Service;
        sensors: [(DeviceId::new("SENSOR0").unwrap(), CPU_SENSOR_INSTANCE_ID),
                  (DeviceId::new("SENSOR1").unwrap(), CPU_SENSOR_INSTANCE_ID),
                  (DeviceId::new("SENSOR2").unwrap(), CPU_SENSOR_INSTANCE_ID),
                  (DeviceId::new("SENSOR3").unwrap(), CPU_SENSOR_INSTANCE_ID),
                  (DeviceId::new("SENSOR4").unwrap(), CPU_SENSOR_INSTANCE_ID),
                  (DeviceId::new("SENSOR5").unwrap(), CPU_SENSOR_INSTANCE_ID),
                  (DeviceId::new("SENSOR6").unwrap(), CPU_SENSOR_INSTANCE_ID),
                  (DeviceId::new("SENSOR7").unwrap(), CPU_SENSOR_INSTANCE_ID)];
        fans: [(DeviceId::new("FAN0").unwrap(), LEFT_FAN_INSTANCE_ID),
               (DeviceId::new("FAN1").unwrap(), LEFT_FAN_INSTANCE_ID),
               (DeviceId::new("FAN2").unwrap(), LEFT_FAN_INSTANCE_ID),
               (DeviceId::new("FAN3").unwrap(), LEFT_FAN_INSTANCE_ID),
               (DeviceId::new("FAN4").unwrap(), LEFT_FAN_INSTANCE_ID),
               (DeviceId::new("FAN5").unwrap(), LEFT_FAN_INSTANCE_ID),
               (DeviceId::new("FAN6").unwrap(), LEFT_FAN_INSTANCE_ID),
               (DeviceId::new("FAN7").unwrap(), LEFT_FAN_INSTANCE_ID)];
    );
}

async fn get(device: &mut impl HidDevice, kind: GetHidReportType, id: u8) -> Vec<u8> {
    device
        .process_get_report(kind, ReportId(id), async |report| report.data().to_vec())
        .await
        .unwrap()
}

#[tokio::test]
async fn aggregate_identifies_and_routes_every_configured_instance() {
    let service = Service::default();
    let mut resources = ThermalResources::new();
    let mut device = Thermal::from_service(&mut resources, service.clone()).unwrap();
    assert_eq!(
        device.report_descriptor().max_report_sizes(),
        MaxReportSizes {
            input: 2,
            output: 2,
            feature: 15
        }
    );
    for (id, name) in [(1, "CPU"), (2, "SKIN"), (3, "LEFT"), (4, "RIGHT")] {
        let report = get(&mut device, GetHidReportType::Feature, id).await;
        assert_eq!(report.get(..8).unwrap(), DeviceId::new(name).unwrap().as_bytes());
    }
    for (id, value) in [(1, 3231_u16), (2, 2931), (3, 600), (4, 1200)] {
        assert_eq!(get(&mut device, GetHidReportType::Input, id).await, value.to_le_bytes());
    }
    for (rpm, command) in [
        (1400_u16, FanCommand::SetRpm(1400)),
        (0, FanCommand::Stop),
        (AUTO_RPM, FanCommand::Auto),
    ] {
        device
            .set_report(&SetHidReport::Output(HidReport::new(ReportId(4), &rpm.to_le_bytes())))
            .await
            .unwrap();
        assert_eq!(service.right.0.get(), rpm);
        assert_eq!(service.right.1.get(), Some(command));
        assert_eq!(service.left.0.get(), 600);
        assert_eq!(service.left.1.get(), None);
    }
}

#[tokio::test]
async fn construction_validates_instances_and_routes_typed_ids() {
    let mut missing = MissingSensorResources::new();
    assert!(matches!(
        MissingSensor::from_service(&mut missing, Service::default()),
        Err(InitError::MissingDevice)
    ));
    let mut sensors = SensorsOnlyResources::new();
    let mut sensors = SensorsOnly::from_service(&mut sensors, Service::default()).unwrap();
    assert_eq!(
        get(&mut sensors, GetHidReportType::Input, 1).await,
        3231_u16.to_le_bytes()
    );
    let mut fans = FansOnlyResources::new();
    let mut fans = FansOnly::from_service(&mut fans, Service::default()).unwrap();
    assert_eq!(
        get(&mut fans, GetHidReportType::Feature, 1).await,
        FAN_DEVICE_ID.as_bytes()
    );
    assert_eq!(
        get(&mut sensors, GetHidReportType::Feature, 1).await.get(..8).unwrap(),
        SENSOR_DEVICE_ID.as_bytes()
    );
}

#[tokio::test]
async fn aggregate_supports_sixteen_unique_devices() {
    let mut full = full::FullThermalResources::new();
    let mut full = full::FullThermal::from_service(&mut full, Service::default()).unwrap();
    for (report_id, name) in (1..=16).zip([
        "SENSOR0", "SENSOR1", "SENSOR2", "SENSOR3", "SENSOR4", "SENSOR5", "SENSOR6", "SENSOR7", "FAN0", "FAN1", "FAN2",
        "FAN3", "FAN4", "FAN5", "FAN6", "FAN7",
    ]) {
        let report = get(&mut full, GetHidReportType::Feature, report_id).await;
        assert_eq!(report.get(..8).unwrap(), DeviceId::new(name).unwrap().as_bytes());
    }
}

#[tokio::test]
async fn one_shot_reports_survive_cancellation_and_are_relabelled() {
    let service = Service::default();
    let mut resources = ThermalResources::new();
    let mut device = Thermal::from_service(&mut resources, service.clone()).unwrap();
    let request = ReadConfig {
        min: DeciKelvin(2900),
        max: DeciKelvin(3000),
        timeout_ms: Some(200),
    };
    let feature = serialize_sensor_feature_report((request, DeviceId::new("SKIN").unwrap()));
    device
        .set_report(&SetHidReport::Feature(HidReport::new(ReportId(2), &feature)))
        .await
        .unwrap();
    assert_eq!(get(&mut device, GetHidReportType::Feature, 2).await, feature);

    // Dropping the aggregate's selected wait futures must not restart the deadline.
    for _ in 0..3 {
        assert!(
            tokio::time::timeout(core::time::Duration::from_millis(10), device.wait_for_input_report())
                .await
                .is_err()
        );
    }
    tokio::time::sleep(core::time::Duration::from_millis(250)).await;
    // The original deadline has elapsed; restarting it on this call must fail the test.
    tokio::time::timeout(core::time::Duration::from_millis(75), device.wait_for_input_report())
        .await
        .unwrap();
    assert!(device.has_pending_input_report());
    assert!(
        tokio::time::timeout(
            core::time::Duration::from_millis(10),
            device.process_next_input_report(async |_| core::future::pending::<()>().await),
        )
        .await
        .is_err()
    );
    assert!(device.has_pending_input_report());
    service.skin.0.set(100.0);
    assert_eq!(
        get(&mut device, GetHidReportType::Input, 2).await,
        3731_u16.to_le_bytes()
    );
    assert!(device.has_pending_input_report());
    let (id, data) = device
        .process_next_input_report(async |report| (report.id(), report.data().to_vec()))
        .await
        .unwrap();
    assert_eq!(id, ReportId(2));
    assert_eq!(data, 2931_u16.to_le_bytes());
    assert!(!device.has_pending_input_report());
}

#[tokio::test]
async fn aggregate_preserves_both_simultaneously_ready_sensor_reports() {
    let mut resources = ThermalResources::new();
    let mut device = Thermal::from_service(&mut resources, Service::default()).unwrap();
    for (id, name) in [(1, "CPU"), (2, "SKIN")] {
        let feature = serialize_sensor_feature_report((
            ReadConfig {
                max: DeciKelvin(0),
                ..ReadConfig::default()
            },
            DeviceId::new(name).unwrap(),
        ));
        device
            .set_report(&SetHidReport::Feature(HidReport::new(ReportId(id), &feature)))
            .await
            .unwrap();
    }
    let mut reports = Vec::new();
    for _ in 0..2 {
        reports.push(
            tokio::time::timeout(
                core::time::Duration::from_secs(1),
                device.process_next_input_report(async |report| (report.id(), report.data().to_vec())),
            )
            .await
            .unwrap()
            .unwrap(),
        );
    }
    reports.sort_unstable_by_key(|(id, _)| id.0);
    assert_eq!(
        reports,
        [
            (ReportId(1), 3231_u16.to_le_bytes().to_vec()),
            (ReportId(2), 2931_u16.to_le_bytes().to_vec()),
        ]
    );
    assert!(!device.has_pending_input_report());
    assert!(
        tokio::time::timeout(core::time::Duration::from_millis(30), device.wait_for_input_report())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn sensor_validates_features_and_suppresses_in_range_and_powered_off_reports() {
    let service = Service::default();
    let mut sensor = SensorHidRelay::new(service.cpu.clone(), CPU_ID).unwrap();
    sensor.set_power_state(HidDevicePowerState::On).await.unwrap();
    let id = DeviceId::new("CPU").unwrap();
    let request = ReadConfig {
        min: DeciKelvin(3231),
        max: DeciKelvin(3231),
        timeout_ms: None,
    };
    sensor
        .set_report(&SetHidReport::Feature(HidReport::new(
            ReportId(1),
            &serialize_sensor_feature_report((request, id)),
        )))
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(core::time::Duration::from_millis(30), sensor.wait_for_input_report())
            .await
            .is_err()
    );
    let other_id = serialize_sensor_feature_report((request, DeviceId::new("SKIN").unwrap()));
    sensor
        .set_report(&SetHidReport::Feature(HidReport::new(ReportId(1), &other_id)))
        .await
        .unwrap();
    let mut invalid_id = other_id;
    *invalid_id.first_mut().unwrap() = 0xFF;
    assert_eq!(
        sensor
            .set_report(&SetHidReport::Feature(HidReport::new(ReportId(1), &invalid_id)))
            .await,
        Err(HidError::TriggerReset)
    );
    assert_eq!(
        sensor
            .set_report(&SetHidReport::Feature(HidReport::new(ReportId(1), &[0; 13])))
            .await,
        Err(HidError::TriggerReset)
    );
    assert_eq!(
        get(&mut sensor, GetHidReportType::Feature, 1).await,
        serialize_sensor_feature_report((request, id))
    );
    sensor.set_power_state(HidDevicePowerState::Off).await.unwrap();
    service.cpu.0.set(100.0);
    assert!(
        tokio::time::timeout(core::time::Duration::from_millis(30), sensor.wait_for_input_report())
            .await
            .is_err()
    );
    sensor.set_power_state(HidDevicePowerState::On).await.unwrap();
    tokio::time::timeout(core::time::Duration::from_secs(1), sensor.wait_for_input_report())
        .await
        .unwrap();
    assert!(sensor.has_pending_input_report());
}

#[tokio::test]
async fn fan_rejects_malformed_outputs_and_ignores_unsupported_reports() {
    let service = Service::default();
    let mut fan = FanHidRelay::new(service.left.clone(), DeviceId::new("FAN").unwrap()).unwrap();
    assert_eq!(
        fan.set_report(&SetHidReport::Output(HidReport::new(ReportId(1), &[0; 4])))
            .await,
        Err(HidError::TriggerReset)
    );
    for report in [
        SetHidReport::Feature(HidReport::new(ReportId(1), &[0; 8])),
        SetHidReport::Output(HidReport::new(ReportId(2), &[0, 0])),
    ] {
        fan.set_report(&report).await.unwrap();
        assert_eq!(service.left.0.get(), 600);
        assert_eq!(service.left.1.get(), None);
    }
}

#[tokio::test]
async fn sensor_reset_discards_active_and_pending_reads_and_restores_power() {
    for pending_sample in [false, true] {
        let service = Service::default();
        let mut sensor = SensorHidRelay::new(service.cpu.clone(), CPU_ID).unwrap();
        let feature = serialize_sensor_feature_report((
            ReadConfig {
                min: DeciKelvin(3000),
                max: DeciKelvin(3500),
                timeout_ms: Some(10),
            },
            CPU_ID,
        ));
        sensor
            .set_report(&SetHidReport::Feature(HidReport::new(ReportId(1), &feature)))
            .await
            .unwrap();
        if pending_sample {
            service.cpu.0.set(100.0);
            tokio::time::timeout(core::time::Duration::from_secs(1), sensor.wait_for_input_report())
                .await
                .unwrap();
            assert!(sensor.has_pending_input_report());
        } else {
            sensor.set_power_state(HidDevicePowerState::Off).await.unwrap();
        }

        sensor.reset().await;
        assert!(!sensor.has_pending_input_report());
        assert_eq!(
            get(&mut sensor, GetHidReportType::Feature, 1).await,
            serialize_sensor_feature_report((ReadConfig::default(), CPU_ID))
        );
        service.cpu.0.set(100.0);
        assert!(
            tokio::time::timeout(core::time::Duration::from_millis(30), sensor.wait_for_input_report())
                .await
                .is_err()
        );

        sensor
            .set_report(&SetHidReport::Feature(HidReport::new(ReportId(1), &feature)))
            .await
            .unwrap();
        tokio::time::timeout(core::time::Duration::from_secs(1), sensor.wait_for_input_report())
            .await
            .unwrap();
        assert!(sensor.has_pending_input_report());
    }
}

#[tokio::test]
async fn sensor_is_idle_until_armed_and_returns_exactly_one_report_per_write() {
    let mut sensor = SensorHidRelay::new(Service::default().cpu, CPU_ID).unwrap();
    sensor.set_power_state(HidDevicePowerState::On).await.unwrap();
    let id = DeviceId::new("CPU").unwrap();
    assert_eq!(
        get(&mut sensor, GetHidReportType::Feature, 1).await,
        serialize_sensor_feature_report((ReadConfig::default(), id))
    );
    assert_eq!(
        get(&mut sensor, GetHidReportType::Input, 1).await,
        3231_u16.to_le_bytes()
    );
    assert!(
        tokio::time::timeout(core::time::Duration::from_millis(30), sensor.wait_for_input_report())
            .await
            .is_err()
    );

    for request in [
        ReadConfig {
            min: DeciKelvin(3300),
            ..ReadConfig::default()
        },
        ReadConfig {
            max: DeciKelvin(3200),
            ..ReadConfig::default()
        },
        ReadConfig {
            min: DeciKelvin(3500),
            max: DeciKelvin(3000),
            ..ReadConfig::default()
        },
    ] {
        sensor
            .set_report(&SetHidReport::Feature(HidReport::new(
                ReportId(1),
                &serialize_sensor_feature_report((request, id)),
            )))
            .await
            .unwrap();
        let report = tokio::time::timeout(
            core::time::Duration::from_millis(100),
            sensor.process_next_input_report(async |report| report.data().to_vec()),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(report, 3231_u16.to_le_bytes());
        assert!(!sensor.has_pending_input_report());
        assert!(
            tokio::time::timeout(core::time::Duration::from_millis(30), sensor.wait_for_input_report())
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn sensor_timeout_survives_cancellation_and_power_off() {
    let mut sensor = SensorHidRelay::new(Service::default().cpu, CPU_ID).unwrap();
    let request = ReadConfig {
        min: DeciKelvin(3231),
        max: DeciKelvin(3231),
        timeout_ms: Some(80),
    };
    sensor
        .set_report(&SetHidReport::Feature(HidReport::new(
            ReportId(1),
            &serialize_sensor_feature_report((request, DeviceId::new("CPU").unwrap())),
        )))
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(core::time::Duration::from_millis(20), sensor.wait_for_input_report())
            .await
            .is_err()
    );
    sensor.set_power_state(HidDevicePowerState::Off).await.unwrap();
    assert!(
        tokio::time::timeout(core::time::Duration::from_millis(100), sensor.wait_for_input_report())
            .await
            .is_err()
    );
    sensor.set_power_state(HidDevicePowerState::On).await.unwrap();
    tokio::time::timeout(core::time::Duration::from_millis(30), sensor.wait_for_input_report())
        .await
        .unwrap();
    assert!(sensor.has_pending_input_report());
}

#[tokio::test]
async fn sensor_feature_write_replaces_active_and_undelivered_reads() {
    let service = Service::default();
    let mut sensor = SensorHidRelay::new(service.cpu.clone(), CPU_ID).unwrap();
    let id = DeviceId::new("CPU").unwrap();
    let immediate = serialize_sensor_feature_report((
        ReadConfig {
            min: DeciKelvin(4095),
            max: DeciKelvin(0),
            ..ReadConfig::default()
        },
        id,
    ));
    sensor
        .set_report(&SetHidReport::Feature(HidReport::new(ReportId(1), &immediate)))
        .await
        .unwrap();
    tokio::time::timeout(core::time::Duration::from_secs(1), sensor.wait_for_input_report())
        .await
        .unwrap();
    assert!(sensor.has_pending_input_report());
    service.cpu.0.set(20.0);
    assert_eq!(
        get(&mut sensor, GetHidReportType::Input, 1).await,
        2931_u16.to_le_bytes()
    );
    assert!(sensor.has_pending_input_report());

    sensor
        .set_report(&SetHidReport::Feature(HidReport::new(
            ReportId(1),
            &serialize_sensor_feature_report((ReadConfig::default(), id)),
        )))
        .await
        .unwrap();
    assert!(!sensor.has_pending_input_report());
    assert!(
        tokio::time::timeout(core::time::Duration::from_millis(30), sensor.wait_for_input_report())
            .await
            .is_err()
    );
    sensor
        .set_report(&SetHidReport::Feature(HidReport::new(ReportId(1), &immediate)))
        .await
        .unwrap();
    let report = tokio::time::timeout(
        core::time::Duration::from_secs(1),
        sensor.process_next_input_report(async |report| report.data().to_vec()),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(report, 2931_u16.to_le_bytes());
}

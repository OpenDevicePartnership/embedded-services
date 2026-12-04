//! Integration test for UCSI
#![allow(dead_code)]
#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use embedded_usb_pd::type_c::ConnectionState;
use embedded_usb_pd::ucsi::v1_2::cci::GlobalCci;
use embedded_usb_pd::ucsi::v1_2::lpm::get_connector_status::{
    BatteryChargingCapabilityStatus, ConnectedStatus, ConnectorStatusChange,
};
use embedded_usb_pd::ucsi::v1_2::lpm::{self, ResponseData as LpmResponseData};
use embedded_usb_pd::ucsi::v1_2::ppm::{
    self, ack_cc_ci::Ack, get_capability::ResponseData as PpmCapabilities, set_notification_enable::NotificationEnable,
};
use embedded_usb_pd::ucsi::v1_2::{GlobalCommand, ResponseData as UcsiResponseData};
use embedded_usb_pd::{GlobalPortId, PdError, PowerRole};
use log::info;
use tcpm_interface::control::pd::PortStatus;

use crate::common::ucsi::{ack_command, execute_and_assert, get_connector_status_command, port_capability};
use crate::common::{
    DEFAULT_TEST_DURATION, PowerPolicyServiceReceiver, Test, TestPort, TypeCServiceMutexType, TypeCServiceReceiver,
};

mod common;

/// Test LPM commands for a single port: GetConnectorCapability, connect, GetConnectorStatus, AckCcCi.
async fn test_lpm(
    service: &TypeCServiceMutexType<'_, '_>,
    _type_c_receiver: &TypeCServiceReceiver<'_, '_>,
    port: &TestPort<'_, '_>,
    port_id: GlobalPortId,
) {
    info!("Testing error path for port {port_id:?}");

    let status_change = ConnectorStatusChange {
        connect_change: true,
        battery_charging_status_change: true,
        ..Default::default()
    };
    let connected_status = ConnectedStatus {
        battery_charging_status: Some(BatteryChargingCapabilityStatus::Nominal),
        ..Default::default()
    };
    let connected_response = LpmResponseData::GetConnectorStatus(lpm::get_connector_status::ResponseData {
        status_change,
        connect_status: true,
        status: Some(connected_status),
    });

    // GetConnectorStatus returning an error.
    info!("Testing error for port {}", port_id.0);
    {
        let mut mock = port.mock.lock().await;
        mock.next_result_execute_lpm_command
            .push_back(Err(PdError::IncompatiblePartner));
    }
    execute_and_assert(
        service,
        get_connector_status_command(port_id),
        true,
        GlobalCci {
            cmd_complete: true,
            error: true,
            ..Default::default()
        },
        Err(PdError::IncompatiblePartner),
    )
    .await;

    // Fetch error from previous command
    execute_and_assert(
        service,
        GlobalCommand::PpmCommand(ppm::Command::GetErrorStatus),
        true,
        GlobalCci {
            cmd_complete: true,
            data_len: 16,
            ..Default::default()
        },
        Ok(Some(UcsiResponseData::Ppm(ppm::ResponseData::GetErrorStatus(
            ppm::get_error_status::ResponseData {
                information: ppm::get_error_status::Information {
                    incompatible_partner: true,
                    ..Default::default()
                },
                vendor: [0u8; _],
            },
        )))),
    )
    .await;
    ack_command(service).await;

    // Previous command should have cleared error
    execute_and_assert(
        service,
        GlobalCommand::PpmCommand(ppm::Command::GetErrorStatus),
        true,
        GlobalCci {
            cmd_complete: true,
            data_len: 16,
            ..Default::default()
        },
        Ok(Some(UcsiResponseData::Ppm(ppm::ResponseData::GetErrorStatus(
            ppm::get_error_status::ResponseData {
                information: ppm::get_error_status::Information::default(),
                vendor: [0u8; _],
            },
        )))),
    )
    .await;
    ack_command(service).await;

    // Verify that command acknowledgement clears any pending error
    {
        let mut mock = port.mock.lock().await;
        mock.next_result_execute_lpm_command
            .push_back(Err(PdError::IncompatiblePartner));
    }
    execute_and_assert(
        service,
        get_connector_status_command(port_id),
        true,
        GlobalCci {
            cmd_complete: true,
            error: true,
            ..Default::default()
        },
        Err(PdError::IncompatiblePartner),
    )
    .await;

    {
        let mut mock = port.mock.lock().await;
        mock.next_result_execute_lpm_command
            .push_back(Ok(Some(connected_response.clone())));
        // Filling in the battery charging capability re-reads the port status.
        mock.next_result_get_port_status.push_back(Ok(PortStatus {
            connection_state: Some(ConnectionState::Attached),
            power_role: PowerRole::Sink,
            ..Default::default()
        }));
    }

    execute_and_assert(
        service,
        get_connector_status_command(port_id),
        true,
        GlobalCci {
            cmd_complete: true,
            data_len: 11,
            connector_change: GlobalPortId(0),
            ..Default::default()
        },
        Ok(Some(UcsiResponseData::Lpm(connected_response))),
    )
    .await;
    ack_command(service).await;

    // Command ack should have cleared error
    execute_and_assert(
        service,
        GlobalCommand::PpmCommand(ppm::Command::GetErrorStatus),
        true,
        GlobalCci {
            cmd_complete: true,
            data_len: 16,
            ..Default::default()
        },
        Ok(Some(UcsiResponseData::Ppm(ppm::ResponseData::GetErrorStatus(
            ppm::get_error_status::ResponseData {
                information: ppm::get_error_status::Information::default(),
                vendor: [0u8; _],
            },
        )))),
    )
    .await;
    ack_command(service).await;

    // Check an error is generated for an invalid PPM state transition
    {
        let mut mock = port.mock.lock().await;
        mock.next_result_execute_lpm_command
            .push_back(Err(PdError::IncompatiblePartner));
    }
    execute_and_assert(
        service,
        get_connector_status_command(port_id),
        true,
        GlobalCci {
            cmd_complete: true,
            error: true,
            ..Default::default()
        },
        Err(PdError::IncompatiblePartner),
    )
    .await;

    // Shouldn't ack after a command fails
    execute_and_assert(
        service,
        GlobalCommand::PpmCommand(ppm::Command::AckCcCi(ppm::ack_cc_ci::Args {
            ack: Ack {
                command_complete: true,
                ..Default::default()
            },
        })),
        true,
        GlobalCci {
            cmd_complete: true,
            error: true,
            ..Default::default()
        },
        Err(PdError::Failed),
    )
    .await;

    // The above should have set an error
    execute_and_assert(
        service,
        GlobalCommand::PpmCommand(ppm::Command::GetErrorStatus),
        true,
        GlobalCci {
            cmd_complete: true,
            data_len: 16,
            ..Default::default()
        },
        Ok(Some(UcsiResponseData::Ppm(ppm::ResponseData::GetErrorStatus(
            ppm::get_error_status::ResponseData {
                information: ppm::get_error_status::Information {
                    undefined: true,
                    ..Default::default()
                },
                vendor: [0u8; _],
            },
        )))),
    )
    .await;
    ack_command(service).await;
}

struct TestUcsi;

impl Test for TestUcsi {
    async fn run<'port, 'ch>(
        &mut self,
        service: &TypeCServiceMutexType<'port, 'ch>,
        type_c_receiver: TypeCServiceReceiver<'port, 'ch>,
        _power_policy_receiver: PowerPolicyServiceReceiver<'port, 'ch>,
        port0: TestPort<'port, 'ch>,
        port1: TestPort<'port, 'ch>,
        port2: TestPort<'port, 'ch>,
    ) {
        // Reset the PPM.
        info!("PPM reset");
        execute_and_assert(
            service,
            GlobalCommand::PpmCommand(ppm::Command::PpmReset),
            // OPM is expected to poll for the reset complete flag.
            false,
            GlobalCci {
                reset_complete: true,
                ..Default::default()
            },
            Ok(None),
        )
        .await;

        // Enable notifications.
        info!("Enabling notifications");
        let notifications = NotificationEnable {
            cmd_complete: true,
            connect_change: true,
            ..Default::default()
        };
        execute_and_assert(
            service,
            GlobalCommand::PpmCommand(ppm::Command::SetNotificationEnable(
                ppm::set_notification_enable::Args {
                    notification_enable: notifications,
                },
            )),
            true,
            GlobalCci {
                cmd_complete: true,
                ..Default::default()
            },
            Ok(None),
        )
        .await;

        // Acknowledge the command completion.
        execute_and_assert(
            service,
            GlobalCommand::PpmCommand(ppm::Command::AckCcCi(ppm::ack_cc_ci::Args {
                ack: Ack {
                    command_complete: true,
                    ..Default::default()
                },
            })),
            true,
            GlobalCci {
                ack_command: true,
                ..Default::default()
            },
            Ok(None),
        )
        .await;

        test_lpm(service, &type_c_receiver, &port0, GlobalPortId(0)).await;
        test_lpm(service, &type_c_receiver, &port1, GlobalPortId(1)).await;
        test_lpm(service, &type_c_receiver, &port2, GlobalPortId(2)).await;
    }
}

#[tokio::test]
async fn ucsi() {
    common::run_test(
        DEFAULT_TEST_DURATION,
        tcpm_service::service::config::Config {
            ucsi_capabilities: PpmCapabilities {
                num_connectors: 3,
                bcd_usb_pd_spec: 0x0300,
                bcd_type_c_spec: 0x0200,
                bcd_battery_charging_spec: 0x0120,
                ..Default::default()
            },
            ucsi_port_capabilities: Some(port_capability()),
            ..Default::default()
        },
        Default::default(),
        TestUcsi,
    )
    .await;
}

//! Utility functions for UCSI tests.
#![allow(dead_code)]
#![allow(clippy::expect_used)]

use embassy_time::with_timeout;
use embedded_usb_pd::type_c::ConnectionState;
use embedded_usb_pd::ucsi::v1_2::cci::GlobalCci;
use embedded_usb_pd::ucsi::v1_2::lpm;
use embedded_usb_pd::ucsi::v1_2::lpm::get_connector_capability::{
    OperationModeFlags, ResponseData as UcsiConnectorCapability,
};
use embedded_usb_pd::ucsi::v1_2::ppm::{self, ack_cc_ci::Ack};
use embedded_usb_pd::ucsi::v1_2::{GlobalCommand, ResponseData as UcsiResponseData};
use embedded_usb_pd::{GlobalPortId, PdError, PowerRole};
use tcpm_interface::control::pd::PortStatus;
use tcpm_interface::port::event::{PortEvent, PortStatusEventBitfield};
use tcpm_interface::service::event::EventData;
use tcpm_service::controller::event::Event;

use crate::common::{DEFAULT_PER_CALL_TIMEOUT, TestPort, TypeCServiceMutexType, TypeCServiceReceiver};

/// Execute a UCSI command against the service and assert the resulting response fields.
///
/// The response type does not implement `PartialEq`, so fields are compared individually rather than as a whole.
pub async fn execute_and_assert(
    service: &TypeCServiceMutexType<'_, '_>,
    command: GlobalCommand,
    expected_notify_opm: bool,
    expected_cci: GlobalCci,
    expected_data: Result<Option<UcsiResponseData>, PdError>,
) {
    let response = with_timeout(DEFAULT_PER_CALL_TIMEOUT, async {
        service.lock().await.process_ucsi_command(&command).await
    })
    .await
    .expect("UCSI command timed out");
    assert_eq!(response.notify_opm, expected_notify_opm);
    assert_eq!(response.cci, expected_cci, "unexpected CCI");
    assert_eq!(response.data, expected_data);
}

/// Simulate a plug event that attaches a sink so the service raises a UCSI connector change.
pub async fn connect_port(port: &TestPort<'_, '_>) {
    port.mock
        .lock()
        .await
        .next_result_get_port_status
        .push_back(Ok(PortStatus {
            connection_state: Some(ConnectionState::Attached),
            power_role: PowerRole::Sink,
            ..Default::default()
        }));

    let mut status_event = PortStatusEventBitfield::none();
    status_event.set_plug_inserted_or_removed(true);
    port.port
        .lock()
        .await
        .process_event(Event::PortEvent(PortEvent::StatusChanged(status_event)))
        .await
        .unwrap();
}

/// Simulate an unplug event so the service raises a UCSI connector change.
pub async fn disconnect_port(port: &TestPort<'_, '_>) {
    port.mock
        .lock()
        .await
        .next_result_get_port_status
        .push_back(Ok(PortStatus::default()));

    let mut status_event = PortStatusEventBitfield::none();
    status_event.set_plug_inserted_or_removed(true);
    port.port
        .lock()
        .await
        .process_event(Event::PortEvent(PortEvent::StatusChanged(status_event)))
        .await
        .unwrap();
}

/// Receive a single UCSI connector-change notification and assert it targets `port_id`.
pub async fn expect_ucsi_cci(receiver: &TypeCServiceReceiver<'_, '_>, port_id: GlobalPortId) {
    let event = with_timeout(DEFAULT_PER_CALL_TIMEOUT, receiver.receive())
        .await
        .expect("did not receive UCSI connector change notification");
    match event.event {
        EventData::UsciChangeIndicator(data) => {
            assert_eq!(data.port, port_id);
            assert!(data.notify_opm, "expected notify_opm to be set");
        }
        other => panic!("expected UsciChangeIndicator, got {other:?}"),
    }
}

pub fn get_connector_status_command(port_id: GlobalPortId) -> GlobalCommand {
    GlobalCommand::LpmCommand(lpm::GlobalCommand::new(lpm::CommandData::GetConnectorStatus(
        lpm::get_connector_status::Args {
            connector_number: port_id,
        },
    )))
}

pub async fn ack_command_and_connector_change(service: &TypeCServiceMutexType<'_, '_>) {
    execute_and_assert(
        service,
        GlobalCommand::PpmCommand(ppm::Command::AckCcCi(ppm::ack_cc_ci::Args {
            ack: Ack {
                command_complete: true,
                connector_change: true,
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
}

pub async fn ack_command(service: &TypeCServiceMutexType<'_, '_>) {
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
}

pub fn port_capability() -> UcsiConnectorCapability {
    UcsiConnectorCapability {
        operation_mode: OperationModeFlags {
            drp: true,
            usb2: true,
            usb3: true,
            ..Default::default()
        },
        consumer: true,
        provider: true,
        swap_to_dfp: true,
        swap_to_snk: true,
        swap_to_src: true,
        ..Default::default()
    }
}

use super::*;
use crate::{uart::packet::UARTPacket, usb_service::fs_service::UsbFilesystem};
use msla_core::types::{
    model::{Model, ir::PrintingIR},
    printer_manager::PrintingTaskMeta,
};
use std::{
    sync::{Arc, Weak},
    time::Instant,
};
use tempfile::tempdir;
use tokio::sync::{mpsc, watch};

struct Display {
    rt: Runtime,
    peripheral: PeripheralController,
    commands: mpsc::Receiver<PrinterCommand>,
    sender: mpsc::Sender<PrinterCommand>,
}

impl Display {
    fn new() -> Self {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let peripheral = rt.block_on(PeripheralController::new()).unwrap();
        let (sender, commands) = mpsc::channel(4);
        Self {
            rt,
            peripheral,
            commands,
            sender,
        }
    }

    fn command(&self, id: u8, payload: &[u8], state: PrinterState) -> Result<Option<UARTPacket>> {
        let (_state, rx) = watch::channel(state);
        let reply = handle_command(CommandContext {
            tokio_rt: &self.rt,
            packet: UARTPacket::new(id, payload),
            sender: self.sender.clone(),
            state: rx,
            peripheral: self.peripheral.clone(),
        })?;
        Ok(reply.send())
    }

    fn assert_no_commands(&mut self) {
        assert!(matches!(
            self.commands.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
    }
}

fn print_meta(model: Weak<Model>) -> PrintingTaskMeta {
    let now = Instant::now();
    PrintingTaskMeta {
        printing_layer: 2,
        current_ir_index: 0,
        current_ir_elapsed: now,
        total_elapsed: now,
        model,
    }
}

#[test]
fn ping_returns_an_empty_pong_without_queuing_a_command() {
    let mut display = Display::new();
    let reply = display
        .command(0, &[], PrinterState::Idle)
        .unwrap()
        .unwrap();
    assert_eq!(reply.packet_id, 1);
    assert!(reply.payload.is_empty());
    display.assert_no_commands();
}

#[test]
fn unknown_opcode_does_not_reach_the_printer() {
    let mut display = Display::new();
    assert!(display.command(99, &[], PrinterState::Idle).is_err());
    display.assert_no_commands();
}

#[test]
fn home_cannot_be_queued_during_a_print() {
    let mut display = Display::new();
    let printing = PrinterState::Printing(print_meta(Weak::new()));
    display.command(56, &[], printing).unwrap();
    display.assert_no_commands();

    display.command(56, &[], PrinterState::Idle).unwrap();
    assert!(matches!(
        display.commands.try_recv().unwrap(),
        PrinterCommand::Home
    ));
}

#[test]
fn bed_level_move_rejects_a_truncated_position() {
    let mut display = Display::new();
    assert!(display.command(60, &[0; 7], PrinterState::Idle).is_err());
    display.assert_no_commands();
}

#[test]
fn bed_level_move_uses_the_calibration_speed_and_reports_the_target() {
    let mut display = Display::new();
    let reply = display
        .command(60, &1.25_f64.to_le_bytes(), PrinterState::Idle)
        .unwrap()
        .unwrap();
    assert_eq!(reply.packet_id, 61);
    assert_eq!(reply.payload, [0, 0, 0, 0xa0, 0x3f]);
    assert!(
        matches!(display.commands.try_recv().unwrap(), PrinterCommand::MoveTo {pos, speed} if pos == 1.25 && speed == 30.0)
    );
}

#[test]
fn finished_status_reports_elapsed_seconds_in_little_endian() {
    let display = Display::new();
    let reply = display
        .command(
            10,
            &[],
            PrinterState::Finished {
                total_elapsed: Duration::from_secs(258),
            },
        )
        .unwrap()
        .unwrap();
    assert_eq!(reply.packet_id, 11);
    assert_eq!(reply.payload, [6, 2, 1, 0, 0]);
}

#[test]
fn paused_status_reports_layer_and_frozen_remaining_time() {
    let display = Display::new();
    let model = Arc::new(Model::new(
        vec![PrintingIR::Wait(Duration::from_secs(4)).to_timed_ir()],
        msla_core::types::model::GlobalPrintingMeta {
            total_layer_count: 5,
            ..Default::default()
        },
        Arc::new(tempdir().unwrap()),
        None,
    ));
    let mut meta = print_meta(Arc::downgrade(&model));
    meta.current_ir_elapsed = Instant::now() - Duration::from_secs(20);
    let reply = display
        .command(10, &[], PrinterState::Paused(meta))
        .unwrap()
        .unwrap();
    assert_eq!(reply.packet_id, 11);
    assert_eq!(reply.payload.len(), 29);
    assert_eq!(
        &reply.payload[..25],
        &[
            2, 2, 0, 5, 0, 0, 0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0
        ]
    );
}

#[test]
fn mechanical_status_reports_uv_and_axis_position() {
    let display = Display::new();
    display.rt.block_on(async {
        display.peripheral.home_z(2.5).await.unwrap();
        display.peripheral.turn_uv(true).await.unwrap();
    });
    let reply = display
        .command(12, &[], PrinterState::Idle)
        .unwrap()
        .unwrap();
    assert_eq!(reply.packet_id, 13);
    assert_eq!(reply.payload, [1, 0, 0, 0x20, 0x40]);
}

#[test]
fn usb_listing_past_the_last_page_returns_an_empty_page_and_the_total() {
    let display = Display::new();
    let root = tempdir().unwrap();
    std::fs::write(root.path().join("sample.zip"), []).unwrap();
    UsbFilesystem::init(root.path().to_owned()).unwrap();
    display.rt.block_on(async {
        UsbFilesystem::get_filesystem()
            .unwrap()
            .write()
            .await
            .set_available(true);
    });

    let reply = display
        .command(70, &[0, 0, 0, 128, 2, 0], PrinterState::Idle)
        .unwrap()
        .unwrap();
    assert_eq!(reply.packet_id, 71);
    assert_eq!(reply.payload, [0, 0, 0, 0, 1, 0]);
}

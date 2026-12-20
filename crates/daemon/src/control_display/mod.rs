use crate::{
    control_display::{
        bed_leveling::{BedLevelMoveCommandHandler, BedLevelSavePosCommandHandler},
        commands::{
            AbortCommandHandler,
            HomeCommandHandler,
            PauseCommandHandler,
            ResumeCommandHandler,
        },
        general_status::{
            GeneralMachineInfoResponse,
            GeneralNetworkStatusResponse,
            GeneralStatusResponse,
            MechanicalStatusResponse,
            PingResponse,
        },
        preview_loader::{PrintingPreviewResponse, UsbPreviewResponse},
        response_builder::{CommandContext, DisplayUartResponse},
        usb::{
            ListDirContentsResponse,
            StartUsbPrintHandler,
            UsbFlags,
            model_info::UsbModelInfoResponse,
        },
    },
    peripheral::PeripheralController,
    uart::Uart,
};
use anyhow::Result;
use msla_core::types::printer_manager::{PrinterCommand, PrinterState};
use std::{
    io,
    thread::{self, sleep},
    time::Duration,
};
use tokio::{
    runtime::Runtime,
    sync::{mpsc::Sender, watch::Receiver},
};
use tracing::{error, info};

mod bed_leveling;
mod commands;
mod general_status;
mod preview_loader;
mod response_builder;
pub mod usb;
mod wifi;

#[cfg(all(test, target_os = "windows"))]
mod tests;

/// Create display thread
pub fn spawn_control_display_thread(
    mut uart: Uart,
    sender: Sender<PrinterCommand>,
    receiver: Receiver<PrinterState>,
    peripheral: PeripheralController,
) -> Result<()> {
    thread::spawn(move || {
        let tokio_rt = Runtime::new().unwrap();
        loop {
            match uart.read() {
                Ok(Some(packet)) => {
                    let ctx = CommandContext {
                        tokio_rt: &tokio_rt,
                        packet,
                        sender: sender.clone(),
                        state: receiver.clone(),
                        peripheral: peripheral.clone(),
                    };
                    match handle_command(ctx) {
                        Ok(res) => {
                            if let Some(packet) = res.send() {
                                let _ = uart.send(packet);
                            }
                        },
                        Err(e) => error!("Error at display request handle: {e}"),
                    }
                },
                Ok(None) => continue,
                Err(err) => {
                    error!("Failed to read from Uart: {err}");

                    if err.kind() == io::ErrorKind::BrokenPipe {
                        info!("Detected broken pipe error! Trying to reinit serial...");
                        match uart.reinit() {
                            Ok(_) => info!("Serial reinit success! Continue work..."),
                            Err(e) => {
                                error!("Could not reinit serial: {e}");
                                sleep(Duration::from_secs(5));
                            },
                        }
                    }
                    continue;
                },
            }
        }
    });

    Ok(())
}

/// Handles incoming display packet and returns DisplayUartResponse
fn handle_command(ctx: CommandContext) -> Result<Box<dyn DisplayUartResponse>> {
    macro_rules! dispatch {
        ($($id:expr => $type:ty),+ $(,)?) => {
            match ctx.packet.packet_id {
                $(
                    $id => Ok(Box::new(<$type>::build(ctx)?)),
                )+
                _ => Err(anyhow::anyhow!("Unknown packet_id: {}", ctx.packet.packet_id)),
            }
        };
    }

    dispatch! {
        // Ping-pong
        0 => PingResponse,

        // Info things
        10 => GeneralStatusResponse,
        12 => MechanicalStatusResponse,
        14 => GeneralMachineInfoResponse,
        16 => GeneralNetworkStatusResponse,
        20 => PrintingPreviewResponse,

        // Commands
        40 => AbortCommandHandler,
        42 => PauseCommandHandler,
        44 => ResumeCommandHandler,

        // Oh, id is 56, cuz I wanna make this
        // more looks like peripheral protocol
        // but who cares about legacy, right? :)
        56 => HomeCommandHandler,

        // Home leveling
        60 => BedLevelMoveCommandHandler,
        62 => BedLevelSavePosCommandHandler,

        // Usb printing
        70 => ListDirContentsResponse,
        72 => UsbModelInfoResponse,
        74 => UsbPreviewResponse,
        76 => StartUsbPrintHandler,
        78 => UsbFlags,
    }
}

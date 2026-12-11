use crate::{
    control_display::{
        preview_loader::utils::get_preview_bytes,
        response_builder::{CommandContext, DisplayUartResponse},
        usb::utils::load_fs_model,
    },
    uart::packet::UARTPacket,
};
use anyhow::{Result, anyhow};
use msla_core::types::printer_manager::PrinterState;
use std::path::PathBuf;
use tracing::error;
mod utils;

/// Loads image from fs and puts bytes into provided buffer
fn write_image_bytes(
    path: Option<PathBuf>,
    side: u16,
    count: u16,
    offset: u16,
    p: &mut UARTPacket,
) -> Result<()> {
    let path = path.ok_or(anyhow!("Preview not available"))?;
    match get_preview_bytes(path, side, count, offset) {
        Ok(result) => {
            p.write_u8(0); // SUCCESS
            p.write_u16(offset / 2);
            p.write_u16(result.len() as u16);
            p.payload.extend(result);
        },
        Err(e) => {
            error!("Preview load error: {e}");

            p.write_u8(1); // ERROR
        },
    };

    Ok(())
}

/// Preview of currently printing model
pub struct PrintingPreviewResponse {
    packet: UARTPacket,
}

impl DisplayUartResponse for PrintingPreviewResponse {
    fn build(mut context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let side = context
            .packet
            .read_u16()
            .ok_or(anyhow!("can't parse preview side"))?;
        let count = context
            .packet
            .read_u16()
            .ok_or(anyhow!("can't parse preview pixels count"))?;
        let offset = context
            .packet
            .read_u16()
            .ok_or(anyhow!("can't parse preview offset"))?;

        let path = match context.state.borrow().clone() {
            PrinterState::Printing(st) | PrinterState::Paused(st) => st.model.model_preview.clone(),
            s => anyhow::bail!("Wrong printer state: {}", s.as_str()),
        };

        let mut p = UARTPacket::new_empty(context.get_response_packet_id());
        write_image_bytes(path, side, count, offset, &mut p)?;

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

/// Preview of opened USB model
pub struct USBPreviewResponse {
    packet: UARTPacket,
}

impl DisplayUartResponse for USBPreviewResponse {
    fn build(mut context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let file_id = context
            .packet
            .read_u16()
            .ok_or(anyhow!("can't parse preview file id"))?;
        let side = context
            .packet
            .read_u16()
            .ok_or(anyhow!("can't parse preview side"))?;
        let count = context
            .packet
            .read_u16()
            .ok_or(anyhow!("can't parse preview pixels count"))?;
        let offset = context
            .packet
            .read_u16()
            .ok_or(anyhow!("can't parse preview offset"))?;

        let mut p = UARTPacket::new_empty(context.get_response_packet_id());

        match context.tokio_rt.block_on(load_fs_model(file_id)) {
            Ok(model) => {
                write_image_bytes(model.model_preview.clone(), side, count, offset, &mut p)?;
            },
            Err(e) => {
                error!("Model load error: {e}");

                p.write_u8(1); // ERROR
            },
        }

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

use crate::{
    control_display::{
        response_builder::{CommandContext, DisplayUartResponse},
        usb::utils::list_dir,
    },
    uart::packet::UARTPacket,
    usb_service::fs_service::UsbFilesystem,
};
use anyhow::{Result, anyhow};
use msla_core::types::printer_manager::PrinterCommand;
use tracing::error;

pub mod model_info;
pub mod utils;

/// List all contained dirs and available print files
/// In other words - `ls`
pub struct ListDirContentsResponse {
    packet: UARTPacket,
}

impl DisplayUartResponse for ListDirContentsResponse {
    fn build(mut context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let entry_id = context
            .packet
            .read_u16()
            .ok_or(anyhow!("can't parse entry id"))?;
        let page = context
            .packet
            .read_u16()
            .ok_or(anyhow!("can't parse page"))?;
        let take = context
            .packet
            .read_u16()
            .ok_or(anyhow!("can't parse take"))?;

        let mut p = UARTPacket::new_empty(context.get_response_packet_id());

        match context.tokio_rt.block_on(list_dir(entry_id, page, take)) {
            Ok(l) => p.extend(l),
            Err(e) => {
                error!("Error during usb listing: {e}");
                p.write_u16(0); // Entries len
                p.write_u16(0); // Total len
            },
        }

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

/// Start printing from usb flash disk
pub struct StartUsbPrintHandler {
    packet: UARTPacket,
}

impl DisplayUartResponse for StartUsbPrintHandler {
    fn build(mut context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let mut p = UARTPacket::new_empty(context.get_response_packet_id());

        if context.state.borrow().is_busy() {
            p.write_u8(1);
            p.write_string("Cannot start print: Printer is busy");
            return Ok(Self { packet: p });
        }

        let f = async {
            let file_id = context
                .packet
                .read_u16()
                .ok_or(anyhow!("can't parse file id"))?;

            let fs = UsbFilesystem::get_filesystem().ok_or(anyhow!("Fs not init"))?;
            let mut fs_write = fs.write().await;

            let model = fs_write.load_fs_model(file_id).await?;

            context
                .sender
                .send(PrinterCommand::StartPrint(model))
                .await?;

            fs_write.invalidate_model_cache().await;

            Ok::<(), anyhow::Error>(())
        };

        match context.tokio_rt.block_on(f) {
            Ok(_) => p.write_u8(0), // Success
            Err(e) => {
                p.write_u8(1); // Error

                let e_str = e.to_string();
                error!("Cannot start print: {}", e_str);
                p.write_string(e_str);
            },
        }

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

/// Usb flags
///
/// 0 - usb availability
pub struct UsbFlags {
    packet: UARTPacket,
}

impl DisplayUartResponse for UsbFlags {
    fn build(context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let mut p = UARTPacket::new_empty(context.get_response_packet_id());
        let fs = context.tokio_rt.block_on(async {
            let Some(fs) = UsbFilesystem::get_filesystem() else {
                return false;
            };

            fs.read().await.available
        });

        // Flags array
        let flags: u8 = fs as u8; // Usb availability
        // flags |= (true as u8) << 1;

        // Flags
        p.write_u8(flags);

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

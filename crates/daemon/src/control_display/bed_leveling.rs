use crate::{
    RUNTIME_CONFIG,
    control_display::response_builder::{CommandContext, DisplayUartResponse},
    uart::packet::UARTPacket,
};
use anyhow::{Result, anyhow};
use msla_core::{modify_config, types::printer_manager::PrinterCommand};
use tracing::{error, info};

/// Move Z axis during bed leveling process
pub struct BedLevelMoveCommandHandler {
    packet: UARTPacket,
}

impl DisplayUartResponse for BedLevelMoveCommandHandler {
    fn build(mut context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let mut p = UARTPacket::new_empty(context.get_response_packet_id());
        if !context.state.borrow().is_busy() {
            let pos = context
                .packet
                .read_f64()
                .ok_or(anyhow!("can't parse requested pos"))?;
            let _ = context
                .sender
                .blocking_send(PrinterCommand::MoveTo { pos, speed: 30.0 });

            p.write_u8(0);
            p.write_f32(pos as f32); // Return latest targeted pos
        } else {
            p.write_u8(1);
        }

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

/// Save bed position
pub struct BedLevelSavePosCommandHandler {
    packet: UARTPacket,
}

impl DisplayUartResponse for BedLevelSavePosCommandHandler {
    fn build(mut context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let mut p = UARTPacket::new_empty(context.get_response_packet_id());
        if !context.state.borrow().is_busy() {
            let pos = context
                .packet
                .read_f64()
                .ok_or(anyhow!("can't parse requested pos"))?;

            let res: Result<()> = context.tokio_rt.block_on(async {
                modify_config!(RUNTIME_CONFIG, leveling.bed_level_offset = pos);
                RUNTIME_CONFIG.store_config().await?;

                Ok(())
            });

            match res {
                Ok(_) => {
                    info!("Config stored!");
                    p.write_u8(0);
                },
                Err(e) => {
                    error!("Cannot store config: {e}");
                    p.write_u8(1);
                    p.write_string(e.to_string());
                },
            }
        } else {
            p.write_u8(1);
            p.write_string("Printer is busy");
        }

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

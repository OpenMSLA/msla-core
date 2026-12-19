use crate::{
    control_display::response_builder::{CommandContext, DisplayUartResponse},
    uart::packet::UARTPacket,
    usb_service::fs_service::UsbFilesystem,
};
use anyhow::{Result, anyhow};
use tracing::error;

pub struct UsbModelInfoResponse {
    packet: UARTPacket,
}

impl UsbModelInfoResponse {
    /// Loads model from fs and return info
    async fn build_model_info(model_id: u16) -> Result<UARTPacket> {
        let mut p = UARTPacket::new_empty(0);
        let model = UsbFilesystem::get_filesystem()
            .ok_or(anyhow!("Fs not init"))?
            .write()
            .await
            .load_fs_model(model_id)
            .await?;

        let file_size = {
            let fs = UsbFilesystem::get_filesystem().ok_or(anyhow!("FS not available"))?;
            fs.read()
                .await
                .file_index
                .get(&model_id)
                .ok_or(anyhow!("Cannot load model: File not found"))
                .map(|e| e.file_size)
        }?;

        // total layers
        p.write_u16(model.model_meta.total_layer_count as u16);

        // full estimated printing time
        p.write_u32(model.model_meta.estimated_printing_time as u32);

        // Layer height
        p.write_f32(model.model_meta.layer_height.unwrap_or_default() as f32);

        // File size in bytes
        p.write_u32(file_size);

        if let Some(ref name) = model.model_meta.file_name {
            p.write_u8(1);
            p.write_string(deunicode::deunicode(name));
        } else {
            p.write_u8(0); // No name
        }

        Ok(p)
    }
}

impl DisplayUartResponse for UsbModelInfoResponse {
    fn build(mut context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let mut p = UARTPacket::new_empty(context.get_response_packet_id());
        let file_id = context.packet.read_u16().ok_or(anyhow!("can't parse"))?;

        match context.tokio_rt.block_on(Self::build_model_info(file_id)) {
            Ok(data) => {
                p.write_u8(0); // Success
                p.extend(data);
            },
            Err(e) => {
                p.write_u8(1); // Error

                error!("Cannot get model info print: {e}");
                p.write_string(e.to_string());
            },
        }

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

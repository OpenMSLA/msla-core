use crate::{peripheral::PeripheralController, uart::packet::UARTPacket};
use anyhow::Result;
use msla_core::types::printer_manager::{PrinterCommand, PrinterState};
use tokio::{
    runtime::Runtime,
    sync::{mpsc::Sender, watch::Receiver},
};

/// Shared printer context structure
pub struct CommandContext<'a> {
    pub tokio_rt: &'a Runtime,
    pub packet: UARTPacket,
    pub sender: Sender<PrinterCommand>,
    pub state: Receiver<PrinterState>,
    pub peripheral: PeripheralController,
}

impl<'a> CommandContext<'a> {
    /// Get packet id for response packet (pack id + 1)
    pub fn get_response_packet_id(&self) -> u8 {
        self.packet.packet_id + 1
    }
}

/// Abstract UART response
pub trait DisplayUartResponse {
    /// Build a new Display UART Response instance
    fn build(context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized;

    /// Return an optional UART packet to send
    fn send(self: Box<Self>) -> Option<UARTPacket>;
}

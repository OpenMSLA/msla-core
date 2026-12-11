use crate::{
    control_display::response_builder::{CommandContext, DisplayUartResponse},
    uart::packet::UARTPacket,
};
use anyhow::Result;
use msla_core::types::printer_manager::{PrinterCommand, PrinterState};

/// No comments.
pub struct AbortCommandHandler {}

impl DisplayUartResponse for AbortCommandHandler {
    fn build(context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        context.sender.blocking_send(PrinterCommand::Abort)?;
        Ok(Self {})
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        None
    }
}

// Я люблю зефир, а вы?
pub struct PauseCommandHandler {}

impl DisplayUartResponse for PauseCommandHandler {
    fn build(context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        if matches!(&*context.state.borrow(), &PrinterState::Printing(_)) {
            context.sender.blocking_send(PrinterCommand::Pause)?;
        }

        Ok(Self {})
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        None
    }
}

// Я обожаю зефирку
pub struct ResumeCommandHandler {}

impl DisplayUartResponse for ResumeCommandHandler {
    fn build(context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        if matches!(&*context.state.borrow(), &PrinterState::Paused(_)) {
            context.sender.blocking_send(PrinterCommand::Resume)?;
        }

        Ok(Self {})
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        None
    }
}

/// I wanna go home too :sob:
pub struct HomeCommandHandler {}

impl DisplayUartResponse for HomeCommandHandler {
    fn build(context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        if !context.state.borrow().is_busy() {
            context.sender.blocking_send(PrinterCommand::Home)?;
        }

        Ok(Self {})
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        None
    }
}

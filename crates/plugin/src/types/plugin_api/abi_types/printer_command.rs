use crate::abi_types::abi_arg::AbiReturn;
use msla_core::types::printer_manager::PrinterCommand;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum PluginPrinterCommand {
    /// Request that the host load a model from a UTF-8 path and start printing.
    LoadAndStart(PathBuf),
    Pause,
    Resume,
    Abort,
    Home,
    DisableStepper,
    MoveTo {
        pos: f64,
        speed: f64,
    },
}

#[repr(C)]
pub enum AbiPrinterCommand {
    LoadAndStart(<PathBuf as AbiReturn>::Wire),
    Pause,
    Resume,
    Abort,
    Home,
    DisableStepper,
    MoveTo { pos: f64, speed: f64 },
}

unsafe impl AbiReturn for PluginPrinterCommand {
    type Wire = AbiPrinterCommand;

    fn into_wire(self) -> Self::Wire {
        match self {
            Self::LoadAndStart(path) => Self::Wire::LoadAndStart(path.into_wire()),
            Self::Pause => Self::Wire::Pause,
            Self::Resume => Self::Wire::Resume,
            Self::Abort => Self::Wire::Abort,
            Self::Home => Self::Wire::Home,
            Self::DisableStepper => Self::Wire::DisableStepper,
            Self::MoveTo { pos, speed } => Self::Wire::MoveTo { pos, speed },
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        match wire {
            AbiPrinterCommand::LoadAndStart(path) => {
                Self::LoadAndStart(unsafe { PathBuf::from_wire(path) })
            },
            AbiPrinterCommand::Pause => Self::Pause,
            AbiPrinterCommand::Resume => Self::Resume,
            AbiPrinterCommand::Abort => Self::Abort,
            AbiPrinterCommand::Home => Self::Home,
            AbiPrinterCommand::DisableStepper => Self::DisableStepper,
            AbiPrinterCommand::MoveTo { pos, speed } => Self::MoveTo { pos, speed },
        }
    }
}

impl From<PluginPrinterCommand> for PrinterCommand {
    fn from(value: PluginPrinterCommand) -> Self {
        match value {
            PluginPrinterCommand::LoadAndStart(path_buf) => PrinterCommand::LoadAndStart(path_buf),
            PluginPrinterCommand::Pause => PrinterCommand::Resume,
            PluginPrinterCommand::Resume => PrinterCommand::Resume,
            PluginPrinterCommand::Abort => PrinterCommand::Abort,
            PluginPrinterCommand::Home => PrinterCommand::Home,
            PluginPrinterCommand::DisableStepper => PrinterCommand::DisableStepper,
            PluginPrinterCommand::MoveTo { pos, speed } => PrinterCommand::MoveTo { pos, speed },
        }
    }
}

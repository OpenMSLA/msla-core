use crate::{
    AbiArg,
    abi_types::{abi_arg::AbiReturn, model::PluginModelRef, string::AbiOwnedString},
};
use msla_core::types::printer_manager::{PrinterState, PrintingError, PrintingTaskMeta};
use msla_plugin_macro::Abi;
use std::time::{Duration, Instant};

#[derive(Abi, Clone, Debug)]
// Metadata describing a plugin print task's layer, current IR index, elapsed times, and model reference.
pub struct PluginPrintTaskMeta {
    pub printing_layer: u64,
    pub current_ir_index: u64,
    pub current_ir_elapsed: Instant,
    pub total_elapsed: Instant,
    pub model: PluginModelRef,
}

#[repr(C)]
// Defines an ABI-stable printer state enum used to transfer printer status across the FFI boundary.
pub enum AbiPrinterState {
    Idle,
    Printing(PluginPrintTaskMetaWire),
    Paused(PluginPrintTaskMetaWire),
    Pausing(PluginPrintTaskMetaWire),
    Resuming(PluginPrintTaskMetaWire),
    Finished { total_elapsed: f64 },
    Aborted,
    Busy,
    Error(AbiOwnedString),
}

#[derive(Clone, Debug)]
pub enum PluginPrinterState {
    Idle,
    Printing(PluginPrintTaskMeta),
    Paused(PluginPrintTaskMeta),
    Pausing(PluginPrintTaskMeta),
    Resuming(PluginPrintTaskMeta),
    Finished { total_elapsed: Duration },
    Aborted,
    Busy,
    Error(PrintingError),
}

unsafe impl AbiArg for PluginPrinterState {
    type Wire = AbiPrinterState;

    fn as_wire(&self) -> Self::Wire {
        match self {
            PluginPrinterState::Idle => Self::Wire::Idle,
            PluginPrinterState::Printing(m) => {
                Self::Wire::Printing(PluginPrintTaskMeta::as_wire(&m))
            },
            PluginPrinterState::Paused(m) => Self::Wire::Paused(PluginPrintTaskMeta::as_wire(&m)),
            PluginPrinterState::Pausing(m) => Self::Wire::Pausing(PluginPrintTaskMeta::as_wire(&m)),
            PluginPrinterState::Resuming(m) => {
                Self::Wire::Resuming(PluginPrintTaskMeta::as_wire(&m))
            },
            PluginPrinterState::Error(e) => {
                Self::Wire::Error(<String as AbiReturn>::into_wire(e.to_string()))
            },
            PluginPrinterState::Busy => Self::Wire::Busy,
            PluginPrinterState::Aborted => Self::Wire::Aborted,
            PluginPrinterState::Finished { total_elapsed } => Self::Wire::Finished {
                total_elapsed: total_elapsed.as_wire(),
            },
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        match wire {
            AbiPrinterState::Idle => PluginPrinterState::Idle,
            AbiPrinterState::Printing(m) => PluginPrinterState::Printing(unsafe {
                <PluginPrintTaskMeta as AbiArg>::from_wire(m)
            }),
            AbiPrinterState::Paused(m) => {
                PluginPrinterState::Paused(unsafe { <PluginPrintTaskMeta as AbiArg>::from_wire(m) })
            },
            AbiPrinterState::Pausing(m) => PluginPrinterState::Pausing(unsafe {
                <PluginPrintTaskMeta as AbiArg>::from_wire(m)
            }),
            AbiPrinterState::Resuming(m) => PluginPrinterState::Resuming(unsafe {
                <PluginPrintTaskMeta as AbiArg>::from_wire(m)
            }),
            AbiPrinterState::Finished { total_elapsed } => PluginPrinterState::Finished {
                total_elapsed: unsafe { <Duration as AbiArg>::from_wire(total_elapsed) },
            },
            AbiPrinterState::Aborted => PluginPrinterState::Aborted,
            AbiPrinterState::Busy => PluginPrinterState::Busy,
            AbiPrinterState::Error(e) => PluginPrinterState::Error(PrintingError::new(unsafe {
                <String as AbiReturn>::from_wire(e)
            })),
        }
    }
}

impl From<PrintingTaskMeta> for PluginPrintTaskMeta {
    fn from(st: PrintingTaskMeta) -> Self {
        Self {
            printing_layer: st.printing_layer as u64,
            current_ir_index: st.current_ir_index as u64,
            current_ir_elapsed: st.current_ir_elapsed,
            total_elapsed: st.total_elapsed,
            model: st.model.into(),
        }
    }
}

impl From<PrinterState> for PluginPrinterState {
    fn from(st: PrinterState) -> Self {
        match st {
            PrinterState::Idle => PluginPrinterState::Idle,
            PrinterState::Printing(m) => PluginPrinterState::Printing(m.into()),
            PrinterState::Paused(m) => PluginPrinterState::Paused(m.into()),
            PrinterState::Pausing(m) => PluginPrinterState::Pausing(m.into()),
            PrinterState::Resuming(m) => PluginPrinterState::Resuming(m.into()),
            PrinterState::Error(e) => PluginPrinterState::Error(e),
            PrinterState::Busy => PluginPrinterState::Busy,
            PrinterState::Aborted => PluginPrinterState::Aborted,
            PrinterState::Finished { total_elapsed } => {
                PluginPrinterState::Finished { total_elapsed }
            },
        }
    }
}

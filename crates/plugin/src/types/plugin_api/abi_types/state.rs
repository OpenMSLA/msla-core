use crate::{AbiArg, abi_types::string::ABIString};
use msla_core::types::printer_manager::{PrinterState, PrintingError, PrintingTaskMeta};
use msla_plugin_macro::Abi;
use std::{
    sync::Weak,
    time::{Duration, Instant},
};

#[derive(Abi)]
/// Currently, this structure does not contain a reference to the model currently being printed
pub struct AbiPrintTaskMeta {
    pub printing_layer: u64,
    pub current_ir_index: u64,
    pub current_ir_elapsed: Instant,
    pub total_elapsed: Instant,
}

impl AbiPrintTaskMeta {
    /// Converts printing task metadata into ABI-compatible metadata,
    /// casting progress counters to u64 and copying elapsed times.
    pub fn from_meta(meta: &PrintingTaskMeta) -> Self {
        AbiPrintTaskMeta {
            printing_layer: meta.printing_layer as u64,
            current_ir_index: meta.current_ir_index as u64,
            current_ir_elapsed: meta.current_ir_elapsed,
            total_elapsed: meta.total_elapsed,
        }
    }

    /// Converts the printing task into PrintingTaskMeta,
    /// copying progress fields and initializing an empty model weak reference.
    pub fn to_meta(self) -> PrintingTaskMeta {
        PrintingTaskMeta {
            printing_layer: self.printing_layer as usize,
            current_ir_index: self.current_ir_index as usize,
            current_ir_elapsed: self.current_ir_elapsed,
            total_elapsed: self.total_elapsed,
            model: Weak::new(),
        }
    }
}

#[repr(C)]
// Defines an ABI-stable printer state enum used to transfer printer status across the FFI boundary.
pub enum AbiPrinterState {
    Idle,
    Printing(AbiPrintTaskMetaWire),
    Paused(AbiPrintTaskMetaWire),
    Pausing(AbiPrintTaskMetaWire),
    Resuming(AbiPrintTaskMetaWire),
    Finished { total_elapsed: f64 },
    Aborted,
    Busy,
    Error(ABIString),
}

unsafe impl AbiArg for PrinterState {
    type Wire = AbiPrinterState;

    fn as_wire(&self) -> Self::Wire {
        match self {
            PrinterState::Idle => Self::Wire::Idle,
            PrinterState::Printing(m) => {
                Self::Wire::Printing(AbiPrintTaskMeta::from_meta(m).as_wire())
            },
            PrinterState::Paused(m) => Self::Wire::Paused(AbiPrintTaskMeta::from_meta(m).as_wire()),
            PrinterState::Pausing(m) => {
                Self::Wire::Pausing(AbiPrintTaskMeta::from_meta(m).as_wire())
            },
            PrinterState::Resuming(m) => {
                Self::Wire::Resuming(AbiPrintTaskMeta::from_meta(m).as_wire())
            },
            PrinterState::Error(e) => Self::Wire::Error(e.to_string().as_wire()),
            PrinterState::Busy => Self::Wire::Busy,
            PrinterState::Aborted => Self::Wire::Aborted,
            PrinterState::Finished { total_elapsed } => Self::Wire::Finished {
                total_elapsed: total_elapsed.as_wire(),
            },
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        match wire {
            AbiPrinterState::Idle => PrinterState::Idle,
            AbiPrinterState::Printing(m) => PrinterState::Printing(
                unsafe { <AbiPrintTaskMeta as AbiArg>::from_wire(m) }.to_meta(),
            ),
            AbiPrinterState::Paused(m) => PrinterState::Printing(
                unsafe { <AbiPrintTaskMeta as AbiArg>::from_wire(m) }.to_meta(),
            ),
            AbiPrinterState::Pausing(m) => PrinterState::Printing(
                unsafe { <AbiPrintTaskMeta as AbiArg>::from_wire(m) }.to_meta(),
            ),
            AbiPrinterState::Resuming(m) => PrinterState::Printing(
                unsafe { <AbiPrintTaskMeta as AbiArg>::from_wire(m) }.to_meta(),
            ),
            AbiPrinterState::Finished { total_elapsed } => PrinterState::Finished {
                total_elapsed: unsafe { <Duration as AbiArg>::from_wire(total_elapsed) },
            },
            AbiPrinterState::Aborted => PrinterState::Aborted,
            AbiPrinterState::Busy => PrinterState::Busy,
            AbiPrinterState::Error(e) => PrinterState::Error(PrintingError::new(unsafe {
                <String as AbiArg>::from_wire(e)
            })),
        }
    }
}

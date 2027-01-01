use crate::abi_types::abi_arg::AbiReturn;
use msla_core::types::{
    model::{
        GlobalPrintingMeta,
        ir::{PrintingIR, ZMoving},
    },
    peripheral::StepperPositioning,
};
use msla_plugin_macro::AbiReturn;
use std::{path::PathBuf, time::Duration};

unsafe impl AbiReturn for PrintingIR {
    type Wire = PrintingIRAbi;

    fn into_wire(self) -> Self::Wire {
        match self {
            PrintingIR::Home => PrintingIRAbi::Home,
            PrintingIR::MoveZ(zmoving) => PrintingIRAbi::MoveZ {
                pos: zmoving.pos,
                speed: zmoving.speed,
                positioning: if matches!(zmoving.positioning, StepperPositioning::Absolute) {
                    0
                } else {
                    1
                },
            },
            PrintingIR::TurnUV(v) => PrintingIRAbi::TurnUV(v),
            PrintingIR::ShowImage(path_buf) => {
                PrintingIRAbi::ShowImage(<PathBuf as AbiReturn>::into_wire(path_buf))
            },
            PrintingIR::RequestLayer {
                plugin_id,
                layer_id,
            } => PrintingIRAbi::RequestLayer {
                plugin_id: plugin_id.into_wire(),
                layer_id,
            },
            PrintingIR::Wait(duration) => {
                PrintingIRAbi::Wait(<Duration as AbiReturn>::into_wire(duration))
            },
            PrintingIR::DisableSteppers => PrintingIRAbi::DisableSteppers,
            PrintingIR::EnableSteppers => PrintingIRAbi::EnableSteppers,
            PrintingIR::SetStepperCurrent(c) => PrintingIRAbi::SetStepperCurrent(c),
            PrintingIR::ForceErr(e) => PrintingIRAbi::ForceErr(<String as AbiReturn>::into_wire(e)),
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        match wire {
            PrintingIRAbi::Home => PrintingIR::Home,
            PrintingIRAbi::MoveZ {
                pos,
                speed,
                positioning,
            } => PrintingIR::MoveZ(ZMoving::new(
                pos,
                speed,
                if positioning == 0 {
                    StepperPositioning::Absolute
                } else {
                    StepperPositioning::Relative
                },
            )),
            PrintingIRAbi::TurnUV(u) => PrintingIR::TurnUV(u),
            PrintingIRAbi::ShowImage(p) => {
                PrintingIR::ShowImage(unsafe { <PathBuf as AbiReturn>::from_wire(p) })
            },
            PrintingIRAbi::RequestLayer {
                plugin_id,
                layer_id,
            } => PrintingIR::RequestLayer {
                plugin_id: unsafe { <String as AbiReturn>::from_wire(plugin_id) },
                layer_id,
            },
            PrintingIRAbi::Wait(t) => {
                PrintingIR::Wait(unsafe { <Duration as AbiReturn>::from_wire(t) })
            },
            PrintingIRAbi::DisableSteppers => PrintingIR::DisableSteppers,
            PrintingIRAbi::EnableSteppers => PrintingIR::EnableSteppers,
            PrintingIRAbi::SetStepperCurrent(c) => PrintingIR::SetStepperCurrent(c),
            PrintingIRAbi::ForceErr(e) => {
                PrintingIR::ForceErr(unsafe { <String as AbiReturn>::from_wire(e) })
            },
        }
    }
}

#[repr(C)]
pub enum PrintingIRAbi {
    Home,
    MoveZ {
        pos: f64,
        speed: f64,
        positioning: u8,
    },
    TurnUV(bool),
    ShowImage(<PathBuf as AbiReturn>::Wire),
    RequestLayer {
        plugin_id: <String as AbiReturn>::Wire,
        layer_id: u32,
    },
    Wait(<Duration as AbiReturn>::Wire),
    DisableSteppers,
    EnableSteppers,
    SetStepperCurrent(u16),
    ForceErr(<String as AbiReturn>::Wire),
}

#[repr(C)]
pub struct TimedIRAbi {
    ir: PrintingIRAbi,
}

#[repr(C)]
pub struct PrintTaskMetaAbi {
    file_name: <Option<String> as AbiReturn>::Wire,
    total_layer_count: u64,
    estimated_printing_time: u64,
    volume: <Option<f32> as AbiReturn>::Wire,
    weight: <Option<f32> as AbiReturn>::Wire,
    price: <Option<f32> as AbiReturn>::Wire,
    layer_height: <Option<f32> as AbiReturn>::Wire,
}

unsafe impl AbiReturn for GlobalPrintingMeta {
    type Wire = PrintTaskMetaAbi;

    fn into_wire(self) -> Self::Wire {
        PrintTaskMetaAbi {
            file_name: self.file_name.into_wire(),
            total_layer_count: self.total_layer_count as u64,
            estimated_printing_time: self.estimated_printing_time as u64,
            volume: self.volume.into_wire(),
            weight: self.weight.into_wire(),
            price: self.price.into_wire(),
            layer_height: self.layer_height.into_wire(),
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        Self {
            file_name: unsafe { <Option<String> as AbiReturn>::from_wire(wire.file_name) },
            total_layer_count: wire.total_layer_count as usize,
            estimated_printing_time: wire.estimated_printing_time as usize,
            volume: unsafe { <Option<f32> as AbiReturn>::from_wire(wire.volume) },
            weight: unsafe { <Option<f32> as AbiReturn>::from_wire(wire.weight) },
            price: unsafe { <Option<f32> as AbiReturn>::from_wire(wire.price) },
            layer_height: unsafe { <Option<f32> as AbiReturn>::from_wire(wire.layer_height) },
        }
    }
}

#[derive(AbiReturn)]
pub struct PluginParsedModel {
    pub ir: Vec<PrintingIR>,
    pub model_meta: GlobalPrintingMeta,
    pub model_preview: Option<PathBuf>,
}

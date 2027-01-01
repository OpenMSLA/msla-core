use crate::abi_types::string::ABIString;

pub mod abi_arg;
pub mod error;
pub mod model;
pub mod option;
pub mod parser_model;
pub mod printer_command;
pub mod result;
pub mod state;
pub mod string;
pub mod vector;

#[repr(C)]
pub struct AbiFeatureList {
    pub ptr: *const ABIString,
    pub len: usize,
}

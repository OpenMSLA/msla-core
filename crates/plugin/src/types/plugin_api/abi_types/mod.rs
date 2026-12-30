use crate::abi_types::string::ABIString;

pub mod abi_arg;
pub mod array;
pub mod error;
pub mod option;
pub mod result;
pub mod state;
pub mod string;
pub mod vector;

#[repr(C)]
pub struct AbiFeatureList {
    pub ptr: *const ABIString,
    pub len: usize,
}

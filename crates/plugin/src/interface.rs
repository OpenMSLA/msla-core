#[doc(hidden)]
pub unsafe trait Feature: 'static {
    type VTable: 'static;
    const SYMBOL: &'static [u8];
}

pub struct Interface<'a, F: Feature> {
    pub instance: *mut std::ffi::c_void,
    pub vtable: &'a F::VTable,
}

impl<'a, T: Feature> Interface<'a, T> {
    /// Create new interface
    pub fn new(i: *mut std::ffi::c_void, vtable: &'a T::VTable) -> Self {
        Self {
            instance: i,
            vtable,
        }
    }
}

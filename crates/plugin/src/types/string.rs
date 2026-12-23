use core::slice;

#[repr(C)]
/// С-ABI String representation
pub struct ABIString {
    pub ptr: *const u8,
    pub len: usize,
}

impl ABIString {
    /// Lossy converts pointed string into native rust str
    pub fn to_string(self) -> String {
        let bytes = unsafe { slice::from_raw_parts(self.ptr, self.len) };
        String::from_utf8_lossy(bytes).into_owned()
    }
}

pub trait ToABIString {
    /// Converts rust str into ABI repr
    fn to_abi_string(&self) -> ABIString;
}

impl ToABIString for &str {
    fn to_abi_string(&self) -> ABIString {
        ABIString {
            ptr: self.as_ptr(),
            len: self.len(),
        }
    }
}

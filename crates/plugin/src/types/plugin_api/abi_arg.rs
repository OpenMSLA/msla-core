use crate::{
    string::AbiOwnedString,
    types::string::{ABIString, ToABIString},
};
use std::slice;

pub unsafe trait AbiValue: Copy + AbiArg<Wire = Self> {}

pub unsafe trait AbiArg {
    type Wire;

    fn as_wire(&self) -> Self::Wire;

    unsafe fn from_wire(wire: Self::Wire) -> Self;
}

unsafe impl AbiArg for &'static str {
    type Wire = ABIString;

    fn as_wire(&self) -> Self::Wire {
        self.to_abi_string()
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        unsafe {
            let bytes = slice::from_raw_parts(wire.ptr, wire.len);
            str::from_utf8_unchecked(bytes)
        }
    }
}

unsafe impl AbiArg for String {
    type Wire = ABIString;

    fn as_wire(&self) -> Self::Wire {
        Self::Wire {
            ptr: self.as_ptr(),
            len: self.len(),
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        unsafe {
            let bytes = slice::from_raw_parts(wire.ptr, wire.len);
            String::from_utf8_lossy(bytes).into_owned()
        }
    }
}

macro_rules! impl_abi_arg {
    ($($ty:ty),* $(,)?) => {
        $(
            unsafe impl AbiArg for $ty {
                type Wire = $ty;

                fn as_wire(&self) -> Self::Wire {
                    *self
                }

                unsafe fn from_wire(wire: Self::Wire) -> Self {
                    wire
                }
            }

            unsafe impl AbiValue for $ty {}
        )*
    };
}

impl_abi_arg!(
    u8, u16, u32, u64, u128, i8, i16, i32, i64, i128, f32, f64, bool,
);

pub unsafe trait AbiReturn {
    type Wire;

    fn into_wire(self) -> Self::Wire;

    unsafe fn from_wire(wire: Self::Wire) -> Self;
}

unsafe impl<T: AbiValue> AbiReturn for T {
    type Wire = T;

    fn into_wire(self) -> Self::Wire {
        self
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        wire
    }
}

unsafe impl AbiReturn for String {
    type Wire = AbiOwnedString;

    fn into_wire(self) -> Self::Wire {
        unsafe extern "C" fn free_str(ptr: *mut u8, len: usize) {
            let slice = core::ptr::slice_from_raw_parts_mut(ptr, len);
            unsafe { drop(Box::from_raw(slice)) };
        }

        let bytes = self.into_bytes().into_boxed_slice();
        let len = bytes.len();

        Self::Wire {
            ptr: Box::into_raw(bytes) as *mut u8,
            len,
            free: free_str,
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        let bytes = unsafe { core::slice::from_raw_parts(wire.ptr, wire.len) };
        String::from_utf8_lossy(bytes).into_owned()
    }
}

use crate::abi_types::{
    error::{AbiPluginError, PluginError},
    option::AbiOption,
    result::AbiResult,
    string::{ABIString, AbiOwnedString, ToABIString},
};
use std::{path::PathBuf, slice};

#[doc(hidden)]
pub unsafe trait AbiValue: Copy + AbiArg<Wire = Self> {}

#[doc(hidden)]
/// ABI-safe wire for rust types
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

unsafe impl AbiArg for PathBuf {
    type Wire = ABIString;

    fn as_wire(&self) -> Self::Wire {
        let s = self.to_str().unwrap_or_default();
        Self::Wire {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        let s = wire.to_string();
        PathBuf::from(s)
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
    u8,
    u16,
    u32,
    u64,
    u128,
    i8,
    i16,
    i32,
    i64,
    i128,
    f32,
    f64,
    bool,
    ()
);

/// C represented Return type
#[doc(hidden)]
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

/// Returned string should own the value for prevent default drop behavior
/// Internal edge type takes an ownership of string and disables automatic drop
///
/// After AbiOwnedString runs out of scope drop implementation calls a dll callback
/// that frees the string memory inside DLL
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

/// Abi-compatible result API
unsafe impl<T: AbiReturn, E: AbiReturn> AbiReturn for Result<T, E> {
    type Wire = AbiResult<T::Wire, E::Wire>;

    fn into_wire(self) -> Self::Wire {
        match self {
            Ok(value) => AbiResult::Ok(T::into_wire(value)),
            Err(error) => AbiResult::Err(E::into_wire(error)),
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        match wire {
            AbiResult::Ok(value) => Ok(unsafe { T::from_wire(value) }),
            AbiResult::Err(error) => Err(unsafe { E::from_wire(error) }),
        }
    }
}

/// ABI-safe plugin error wiring
unsafe impl AbiReturn for PluginError {
    type Wire = AbiPluginError;

    fn into_wire(self) -> Self::Wire {
        AbiPluginError {
            message: String::into_wire(self.message),
            kind: self.kind,
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        PluginError::new(
            unsafe { <String as AbiReturn>::from_wire(wire.message) },
            wire.kind,
        )
    }
}

/// Abi-compatible option API
unsafe impl<T: AbiReturn> AbiReturn for Option<T> {
    type Wire = AbiOption<T::Wire>;

    fn into_wire(self) -> Self::Wire {
        match self {
            Some(value) => AbiOption::Some(T::into_wire(value)),
            None => AbiOption::None,
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        match wire {
            AbiOption::Some(value) => Some(unsafe { T::from_wire(value) }),
            AbiOption::None => None,
        }
    }
}

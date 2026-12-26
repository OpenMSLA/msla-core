use std::marker::PhantomData;

#[repr(C)]
#[doc(hidden)]
/// С-ABI array representation
pub struct ABISlice<'a, T> {
    pub ptr: *const T,
    pub len: usize,

    _marker: std::marker::PhantomData<&'a [T]>,
}

impl<'a, T> From<&'a [T]> for ABISlice<'a, T> {
    /// Get ABISlice from slice
    fn from(slice: &'a [T]) -> Self {
        Self {
            ptr: slice.as_ptr(),
            len: slice.len(),
            _marker: PhantomData,
        }
    }
}

#[doc(hidden)]
impl<'a, T> ABISlice<'a, T> {
    pub unsafe fn as_slice(&self) -> &'a [T] {
        if self.ptr.is_null() || self.len == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

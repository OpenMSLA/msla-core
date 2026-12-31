#[doc(hidden)]
#[repr(C)]
pub struct AbiOwnedVector<T> {
    pub ptr: *mut T,
    pub len: usize,
    pub cap: usize,
    pub free: unsafe extern "C" fn(*mut T, usize, usize),
}

impl<T> Drop for AbiOwnedVector<T> {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.cap > 0 {
            unsafe { (self.free)(self.ptr, self.len, self.cap) };
        }
    }
}

use msla_core::types::model::Model;

use crate::{AbiArg, abi_types::abi_arg::AbiReturn};
use std::{ffi::c_void, path::PathBuf, sync::Weak};

#[repr(C)]
#[derive(Debug)]
pub struct AbiModelRef {
    instance: *const c_void,
    vtable: *const ModelVTable,
}

#[repr(C)]
pub struct ModelVTable {
    pub ir_len: unsafe extern "C" fn(*const c_void) -> <Option<u64> as AbiReturn>::Wire,
    pub layer_count: unsafe extern "C" fn(*const c_void) -> <Option<u64> as AbiReturn>::Wire,
    pub estimated_printing_time:
        unsafe extern "C" fn(*const c_void) -> <Option<u64> as AbiReturn>::Wire,
    pub file_name: unsafe extern "C" fn(*const c_void) -> <Option<String> as AbiReturn>::Wire,
    pub working_dir: unsafe extern "C" fn(*const c_void) -> <Option<PathBuf> as AbiReturn>::Wire,
    pub model_preview: unsafe extern "C" fn(*const c_void) -> <Option<PathBuf> as AbiReturn>::Wire,
    pub clone_ref: unsafe extern "C" fn(*const c_void) -> *const c_void,
    pub drop_ref: unsafe extern "C" fn(*const c_void),
}

unsafe extern "C" fn ir_len(instance: *const c_void) -> <Option<u64> as AbiReturn>::Wire {
    let weak = unsafe { &*instance.cast::<Weak<Model>>() };
    weak.upgrade()
        .map(|model| model.ir.len() as u64)
        .into_wire()
}

unsafe extern "C" fn layer_count(instance: *const c_void) -> <Option<u64> as AbiReturn>::Wire {
    let weak = unsafe { &*instance.cast::<Weak<Model>>() };
    weak.upgrade()
        .map(|model| model.model_meta.total_layer_count as u64)
        .into_wire()
}

unsafe extern "C" fn estimated_printing_time(
    instance: *const c_void,
) -> <Option<u64> as AbiReturn>::Wire {
    let weak = unsafe { &*instance.cast::<Weak<Model>>() };
    weak.upgrade()
        .map(|model| model.model_meta.estimated_printing_time as u64)
        .into_wire()
}

unsafe extern "C" fn file_name(instance: *const c_void) -> <Option<String> as AbiReturn>::Wire {
    let weak = unsafe { &*instance.cast::<Weak<Model>>() };
    weak.upgrade()
        .and_then(|model| model.model_meta.file_name.clone())
        .into_wire()
}

unsafe extern "C" fn working_dir(instance: *const c_void) -> <Option<PathBuf> as AbiReturn>::Wire {
    let weak = unsafe { &*instance.cast::<Weak<Model>>() };
    weak.upgrade()
        .map(|model| model.working_dir.path().to_path_buf())
        .into_wire()
}

unsafe extern "C" fn model_preview(
    instance: *const c_void,
) -> <Option<PathBuf> as AbiReturn>::Wire {
    let weak = unsafe { &*instance.cast::<Weak<Model>>() };
    weak.upgrade()
        .and_then(|model| model.model_preview.clone())
        .into_wire()
}

unsafe extern "C" fn clone_ref(instance: *const c_void) -> *const c_void {
    let weak = unsafe { &*instance.cast::<Weak<Model>>() };
    Box::into_raw(Box::new(weak.clone())).cast::<c_void>()
}

unsafe extern "C" fn drop_ref(instance: *const c_void) {
    drop(unsafe { Box::from_raw(instance.cast_mut().cast::<Weak<Model>>()) });
}

static MODEL_VTABLE: ModelVTable = ModelVTable {
    ir_len,
    layer_count,
    file_name,
    estimated_printing_time,
    working_dir,
    model_preview,
    clone_ref,
    drop_ref,
};

impl From<Weak<Model>> for PluginModelRef {
    fn from(model: Weak<Model>) -> Self {
        Self {
            inner: AbiModelRef {
                instance: Box::into_raw(Box::new(model)).cast(),
                vtable: &MODEL_VTABLE,
            },
        }
    }
}

// Defines a plugin-facing wrapper around an ABI model reference.
#[derive(Debug)]
pub struct PluginModelRef {
    inner: AbiModelRef,
}

impl PluginModelRef {
    /// Get model IR length
    pub fn ir_len(&self) -> Option<u64> {
        unsafe {
            let vtable = &*self.inner.vtable;
            let result = (vtable.ir_len)(self.inner.instance);

            <Option<u64> as AbiReturn>::from_wire(result)
        }
    }

    /// Get model layer count
    pub fn layer_count(&self) -> Option<u64> {
        unsafe {
            let vtable = &*self.inner.vtable;
            let result = (vtable.layer_count)(self.inner.instance);

            <Option<u64> as AbiReturn>::from_wire(result)
        }
    }

    /// Get model filename
    pub fn file_name(&self) -> Option<String> {
        unsafe {
            let vtable = &*self.inner.vtable;
            let result = (vtable.file_name)(self.inner.instance);

            <Option<String> as AbiReturn>::from_wire(result)
        }
    }

    /// Get model estimated print time
    pub fn estimated_printing_time(&self) -> Option<u64> {
        unsafe {
            let vtable = &*self.inner.vtable;
            let result = (vtable.estimated_printing_time)(self.inner.instance);

            <Option<u64> as AbiReturn>::from_wire(result)
        }
    }

    /// Get model location
    pub fn working_dir(&self) -> Option<PathBuf> {
        unsafe {
            let vtable = &*self.inner.vtable;
            let result = (vtable.working_dir)(self.inner.instance);

            <Option<PathBuf> as AbiReturn>::from_wire(result)
        }
    }

    /// Get model preview if exists
    pub fn preview(&self) -> Option<PathBuf> {
        unsafe {
            let vtable = &*self.inner.vtable;
            let result = (vtable.model_preview)(self.inner.instance);

            <Option<PathBuf> as AbiReturn>::from_wire(result)
        }
    }
}

unsafe impl AbiArg for PluginModelRef {
    type Wire = AbiModelRef;

    fn as_wire(&self) -> Self::Wire {
        unsafe {
            let vtable = &*self.inner.vtable;

            AbiModelRef {
                instance: (vtable.clone_ref)(self.inner.instance),
                vtable: self.inner.vtable,
            }
        }
    }

    unsafe fn from_wire(wire: Self::Wire) -> Self {
        Self { inner: wire }
    }
}

impl Clone for PluginModelRef {
    fn clone(&self) -> Self {
        Self {
            inner: self.as_wire(),
        }
    }
}

impl Drop for AbiModelRef {
    fn drop(&mut self) {
        unsafe {
            ((*self.vtable).drop_ref)(self.instance);
        }
    }
}

// SAFETY: The instance owns a boxed sync::Weak<Model>.
// Model is Send + Sync, and all host callbacks are thread-safe.
// The host vtable remains valid for the entire lifetime of the handle.
unsafe impl Send for PluginModelRef {}

/// Model Send + Sync check
const _: () = {
    fn assert_send_sync<T: Send + Sync>() {}
    let _ = assert_send_sync::<Model>;
};

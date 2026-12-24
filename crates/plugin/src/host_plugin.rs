use crate::interface::{Feature, Interface};
use anyhow::{Result, anyhow};
use libloading::Library;
use std::{
    any::{Any, TypeId},
    collections::HashMap,
    env::consts::DLL_EXTENSION,
    os::raw::c_void,
    path::Path,
};

pub struct HostPlugin {
    instance: *mut c_void,
    vtables: HashMap<TypeId, Box<dyn Any>>,
    _lib: libloading::Library,
}

impl HostPlugin {
    /// Load plugin from .dll/.so
    pub fn load(path: &Path) -> Result<Self> {
        let filename = path
            .file_name()
            .ok_or(anyhow!("unknown filename"))?
            .to_string_lossy()
            .to_string();

        let lib =
            unsafe { Library::new(path).map_err(|e| anyhow!("Cannot load {filename}: {e}"))? };

        let create_plugin = unsafe {
            lib.get::<unsafe extern "C" fn() -> *mut std::ffi::c_void>(b"create_plugin")
                .map_err(|e| {
                    anyhow!(
                        "Cannot get 'create_plugin' function inside {filename}. \
                    Is this {DLL_EXTENSION} is a OpenMSLA plugin?: {e}"
                    )
                })?
        };

        Ok(Self {
            instance: unsafe { create_plugin() },
            vtables: HashMap::new(),
            _lib: lib,
        })
    }

    /// Get loaded vtable or load if not loaded
    fn get_vtable<T: Feature>(&mut self) -> Option<&T::VTable> {
        let type_id = TypeId::of::<T>();

        if !self.vtables.contains_key(&type_id) {
            let vtable_fn: libloading::Symbol<'_, unsafe extern "C" fn() -> T::VTable> =
                unsafe { self._lib.get(T::SYMBOL).ok()? };

            let vtable = Box::new(unsafe { vtable_fn() });
            self.vtables.insert(type_id, vtable);
        }

        self.vtables.get(&type_id)?.downcast_ref::<T::VTable>()
    }

    /// Get the plugin feature interface
    ///
    /// e.g. plugin.interface::<Greet>().print_greet();
    pub fn interface<T: Feature>(&mut self) -> Option<Interface<'_, T>> {
        let instance = self.instance;
        let vtable = self.get_vtable::<T>()? as *const T::VTable;
        Some(Interface::new(instance, unsafe { &*vtable }))
    }
}

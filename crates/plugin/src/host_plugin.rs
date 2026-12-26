use crate::{
    Lifecycle,
    abi_types::AbiFeatureList,
    interface::{Feature, Interface},
};
use anyhow::{Result, anyhow};
use libloading::Library;
use std::{
    any::{Any, TypeId},
    collections::HashMap,
    env::consts::DLL_EXTENSION,
    os::raw::c_void,
    path::Path,
    slice,
    str::Utf8Error,
};
use tracing::error;

pub enum VTableState {
    Loaded(Box<dyn Any>),
    Unavailable,
}

pub struct HostPlugin {
    instance: *mut c_void,
    vtables: HashMap<TypeId, VTableState>,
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
            lib.get::<unsafe extern "C" fn() -> *mut std::ffi::c_void>(b"create_plugin_v1")
                .map_err(|e| {
                    anyhow!(
                        "Cannot get 'create_plugin_v1' function inside {filename}. \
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
            let vtable = match unsafe {
                self._lib
                    .get::<libloading::Symbol<'_, unsafe extern "C" fn() -> T::VTable>>(T::SYMBOL)
            } {
                Ok(vtable_fn) => VTableState::Loaded(Box::new(unsafe { vtable_fn() })),
                Err(_) => VTableState::Unavailable,
            };

            self.vtables.insert(type_id, vtable);
        }

        match self.vtables.get(&type_id) {
            Some(VTableState::Loaded(v)) => v.downcast_ref::<T::VTable>(),
            Some(VTableState::Unavailable) => None,
            None => unreachable!(),
        }
    }

    /// Get the plugin feature interface
    ///
    /// e.g. plugin.interface::<Greet>().print_greet();
    pub fn interface<T: Feature>(&mut self) -> Option<Interface<'_, T>> {
        let vtable = self.get_vtable::<T>()? as *const T::VTable;
        Some(Interface::new(self.instance, unsafe { &*vtable }))
    }

    /// Returns list of plugin feature interface
    pub fn get_features(&self) -> Result<Vec<String>> {
        let plugin_features = unsafe {
            self._lib
                .get::<libloading::Symbol<'_, unsafe extern "C" fn() -> AbiFeatureList>>(
                    b"plugin_features_v1",
                )
        }?;

        let abi_features = unsafe { plugin_features() };

        if abi_features.len == 0 {
            return Ok(Vec::new());
        }

        let entries = unsafe { slice::from_raw_parts(abi_features.ptr, abi_features.len) };
        entries
            .iter()
            .map(|entry| {
                if entry.len == 0 {
                    return Ok(String::new());
                }

                let bytes = unsafe { slice::from_raw_parts(entry.ptr, entry.len) };
                str::from_utf8(bytes).map(str::to_owned)
            })
            .collect::<Result<Vec<String>, Utf8Error>>()
            .map_err(|e| anyhow!("Cannot parse features list: {e}"))
    }
}

impl Drop for HostPlugin {
    fn drop(&mut self) {
        if let Some(mut lc) = self.interface::<Lifecycle>() {
            lc.on_unload();
        }

        match unsafe {
            self._lib
                .get::<unsafe extern "C" fn(*mut std::ffi::c_void) -> *mut std::ffi::c_void>(
                    b"destroy_plugin_v1",
                )
        } {
            Ok(destroy_plugin) => unsafe {
                destroy_plugin(self.instance);
            },
            Err(e) => error!("Cannot get destroy_plugin_v1 method: {e}"),
        }
    }
}

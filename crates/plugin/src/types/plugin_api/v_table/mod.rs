use crate::types::{plugin_api::PluginInfo, string::ABIString};
use std::ffi::c_void;
pub mod macros;

pub type CreatePluginFunctionType = extern "C" fn() -> PluginVTable;

#[repr(C)]
pub struct PluginVTable {
    pub instance: *mut c_void,

    /// General plugin lifecycle
    pub lifecycle: PluginLifecycle,

    /// Plugin features
    pub features: PluginFeatures,
}

#[repr(C)]
/// Main lifecycle of plugin (on_load and on_unload functions)
pub struct PluginLifecycle {
    /// Called once on plugin loaded
    pub on_load: unsafe extern "C" fn(*mut c_void),

    /// Called once on plugin unloaded
    pub on_unload: unsafe extern "C" fn(*mut c_void),

    /// Get plugin info
    pub get_info: unsafe extern "C" fn(*mut c_void) -> PluginInfo,

    /// Called for free plugin data
    pub destroy: unsafe extern "C" fn(*mut c_void),
}

#[repr(C)]
#[derive(Default)]
pub struct PluginFeatures {
    pub greet: *const PluginGreetFeature,
}

#[repr(C)]
pub struct PluginGreetFeature {
    /// Prints test plugin greet
    pub print_greet: unsafe extern "C" fn(*mut c_void, ABIString),
}

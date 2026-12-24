use crate::types::string::ABIString;
use enum_iterator::Sequence;
use msla_plugin_macro::{Abi, plugin_feat_internal};
use serde::Deserialize;

pub mod abi_arg;
pub mod host;

#[repr(C)]
#[derive(Deserialize, Clone, Copy, Debug)]
pub enum PluginType {
    LCD,
    Network,
}

#[repr(C)]
#[derive(Clone, Copy, Abi)]
pub struct PluginInfo {
    /// Plugin version (as increment)
    pub ver: u16,

    /// Plugin id (e.g. ru.andcool.lcd.hdmi_adapter)
    pub plugin_id: ABIString,

    /// Used to identify plugin in system
    pub plugin_type: PluginType,
}

/// Main plugin lifecycle trait
///
/// Should be implemented in every plugin
#[plugin_feat_internal(main)]
pub trait PluginLifecycle {
    /// Called once on plugin loaded
    fn on_load(&mut self);

    /// Called once on plugin unloaded
    fn on_unload(&mut self);

    /// Should return main plugin info
    fn get_info(&self) -> PluginInfo;
}

#[derive(Sequence, Debug, PartialEq)]
/// Enum of all features of the plugin
pub enum Features {
    Greet,
}

#[plugin_feat_internal(greet)]
pub trait PluginGreet<'a> {
    /// Prints test plugin greet
    fn print_greet(&mut self, name: String);

    fn print_number(&self, n: u8);

    fn return_str(&self) -> String;
}

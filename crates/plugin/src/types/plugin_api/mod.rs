use crate::types::string::ABIString;
use enum_iterator::Sequence;
use serde::Deserialize;

pub mod host;
pub mod v_table;

#[repr(C)]
#[derive(Deserialize, Clone, Debug)]
pub enum PluginType {
    LCD,
    Network,
}

#[repr(C)]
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

pub trait PluginGreetFeature {
    /// Prints test plugin greet
    fn print_greet(&mut self, name: ABIString);
}

use crate::abi_types::error::PluginError;
use anyhow::Result;
use msla_plugin_macro::{Abi, AbiReturn, plugin_feat_internal};
use serde::Deserialize;

pub mod abi_types;

#[repr(C)]
#[derive(Deserialize, Clone, Copy, Debug, Abi)]
pub enum PluginType {
    LCDAdapter,
    Network,
}

#[derive(AbiReturn, Clone)]
pub struct PluginInfo {
    /// Plugin version (as increment)
    pub ver: u16,

    /// Plugin id (e.g. ru.andcool.lcd.hdmi_adapter)
    pub plugin_id: String,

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

#[plugin_feat_internal(greet)]
pub trait PluginGreet {
    /// Prints test plugin greet
    fn print_greet(&mut self, name: String);

    fn print_number(&self, n: u8);

    fn return_str(&self) -> String;

    fn return_ok(&self) -> Result<String, PluginError>;

    fn return_err(&self) -> Result<(), PluginError>;

    fn return_some(&self) -> Option<String>;

    fn return_none(&self) -> Option<String>;
}

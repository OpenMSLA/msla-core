use crate::abi_types::error::PluginError;
use anyhow::Result;
use msla_core::types::printer_manager::PrinterState;
use msla_plugin_macro::{AbiReturn, plugin_feat_internal};
use serde::Deserialize;
use std::path::PathBuf;

pub mod abi_types;

#[derive(AbiReturn, Clone, Deserialize)]
pub struct PluginInfo {
    /// Plugin version (as increment)
    pub ver: u16,

    /// Plugin id (e.g. ru.andcool.lcd.hdmi_adapter)
    pub plugin_id: String,
}

/// Main plugin lifecycle trait
///
/// Should be implemented in every plugin
#[plugin_feat_internal(main)]
pub trait PluginLifecycle {
    /// Called once on plugin loaded
    fn on_load(&mut self) -> Result<(), PluginError>;

    /// Called once on plugin unloaded
    fn on_unload(&mut self);

    /// Should return main plugin info
    fn get_info(&self) -> PluginInfo;
}

#[plugin_feat_internal(lcd_adapter)]
pub trait PluginLCDAdapter {
    /// Display image on the lcd
    ///
    /// image_path - Absolute path to the png image, that should be displayed
    fn display_image(&mut self, image_path: PathBuf) -> Result<(), PluginError>;

    /// Clears the display (fills black)
    fn clear_display(&mut self) -> Result<(), PluginError>;
}

#[plugin_feat_internal(state)]
pub trait PluginStateLifecycle {
    /// Called whenever the global printer state changes
    fn poll_state(&mut self, state: PrinterState);

    /// The host periodically calls this method to retrieve new commands
    /// The plugin must return the vector of commands accumulated between calls to get_command
    /// Note that the plugin must clear its internal vector itself after sending
    /// since the host system does not check for duplicate commands, which can cause repeated triggering
    fn get_command(&mut self) -> Vec<()>;
}

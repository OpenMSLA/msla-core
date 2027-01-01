use crate::abi_types::{
    error::PluginError,
    parser_model::PluginParsedModel,
    printer_command::PluginPrinterCommand,
    state::PluginPrinterState,
};
use anyhow::Result;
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
    fn poll_state(&mut self, state: PluginPrinterState);

    /// Return pending commands in order, draining the queue to avoid duplicate execution.
    /// Return an empty vector if there are no new commands.
    fn get_command(&mut self) -> Vec<PluginPrinterCommand>;
}

#[plugin_feat_internal(model_loader)]
pub trait PluginModelLoader {
    /// Must return a vector of extensions ["zip", "ctb"]
    /// that this plugin can process
    ///
    /// Host will call parse_model with provided model path
    /// in order that plugins loaded
    ///
    /// If two or more plugins can handle same model extension,
    /// plugin will call method in first plugin. If plugin fails,
    /// host will try to call next plugin associated with this extension
    fn get_acceptable_extensions(&self) -> Vec<String>;

    /// Request for parsing a model
    ///
    /// model_path – Path to the locally placed model
    /// working_dir_path – Path to the dir where all temporal resources should be saved (e.g. layer images)
    /// working_dir_path is a temporal dir, managed by daemon.
    fn parse_model(
        &mut self,
        model_path: PathBuf,
        working_dir_path: PathBuf,
    ) -> Result<PluginParsedModel, PluginError>;

    /// Get path to the requested layer image if needed
    fn extract_layer_image(
        &mut self,
        working_dir_path: PathBuf,
        layer_id: u32,
    ) -> Result<PathBuf, PluginError>;
}

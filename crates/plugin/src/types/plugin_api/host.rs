#![allow(async_fn_in_trait)]

use crate::types::plugin_api::PluginInfo;

/// Main plugin lifecycle trait
pub trait PluginHostLifecycle {
    /// Called once on plugin loaded
    async fn on_load(&self);

    /// Called once on plugin unloaded
    async fn on_unload(&self);

    /// Should return main plugin info
    async fn get_info(&self, name: &str) -> Option<PluginInfo>;
}

pub trait PluginHostGreetFeature {
    /// Prints test plugin greet
    async fn print_greet(&self, name: String);
}

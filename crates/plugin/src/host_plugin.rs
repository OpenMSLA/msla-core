use anyhow::{Result, anyhow};
use enum_iterator::all;
use libloading::Library;
use std::{env::consts::DLL_EXTENSION, path::Path};

use crate::types::{
    plugin_api::{
        Features,
        PluginGreetFeature,
        PluginInfo,
        PluginLifecycle,
        v_table::{CreatePluginFunctionType, PluginVTable},
    },
    string::ABIString,
};

pub struct Plugin {
    plugin_v_table: PluginVTable,

    /// List of allowed features
    features: Vec<Features>,

    _lib: Library,
}

impl Plugin {
    /// Returns a vector, containing all allowed features in this plugin
    fn get_features_from_v_table(v_table: &PluginVTable) -> Vec<Features> {
        all::<Features>()
            .filter(|feat| match feat {
                Features::Greet => !v_table.features.greet.is_null(),
            })
            .collect()
    }

    /// Load new Plugin from path
    pub fn load(path: &Path) -> Result<Self> {
        let filename = path
            .file_name()
            .ok_or(anyhow!("unknown filename"))?
            .to_string_lossy()
            .to_string();

        let lib =
            unsafe { Library::new(path).map_err(|e| anyhow!("Cannot load {filename}: {e}"))? };

        let symbol = unsafe {
            lib.get::<CreatePluginFunctionType>(b"create_plugin")
                .map_err(|e| {
                    anyhow!(
                        "Cannot get 'create_plugin' function inside {filename}. \
                    Is this {DLL_EXTENSION} is a OpenMSLA plugin?: {e}"
                    )
                })?
        };

        let v_table = symbol();

        Ok(Self {
            features: Self::get_features_from_v_table(&v_table),
            plugin_v_table: v_table,
            _lib: lib,
        })
    }

    /// Returns a slice of allowed features
    pub fn get_features(&self) -> &[Features] {
        &self.features
    }
}

impl PluginLifecycle for Plugin {
    fn on_load(&mut self) {
        unsafe { (self.plugin_v_table.lifecycle.on_load)(self.plugin_v_table.instance) }
    }

    fn on_unload(&mut self) {
        unsafe { (self.plugin_v_table.lifecycle.on_unload)(self.plugin_v_table.instance) }
    }

    fn get_info(&self) -> PluginInfo {
        unsafe { (self.plugin_v_table.lifecycle.get_info)(self.plugin_v_table.instance) }
    }
}

macro_rules! check_feature {
    ($this:ident, $v:path, $fallback:expr) => {
        if !$this.features.contains(&$v) {
            return $fallback;
        }
    };
}

impl PluginGreetFeature for Plugin {
    fn print_greet(&mut self, name: ABIString) {
        check_feature!(self, Features::Greet, ());
        unsafe {
            ((*self.plugin_v_table.features.greet).print_greet)(self.plugin_v_table.instance, name)
        }
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        self.on_unload();
        unsafe { (self.plugin_v_table.lifecycle.destroy)(self.plugin_v_table.instance) };
    }
}

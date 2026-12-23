pub mod host_plugin;
pub mod types;
use std::{collections::HashMap, env::consts::DLL_EXTENSION, ffi::OsStr, path::Path, sync::Arc};

use crate::{
    host_plugin::Plugin,
    types::{
        plugin_api::{
            Features,
            PluginGreetFeature,
            PluginInfo,
            PluginLifecycle,
            host::{PluginHostGreetFeature, PluginHostLifecycle},
        },
        string::ToABIString,
    },
};
use anyhow::Result;
use tokio::{fs::read_dir, sync::RwLock};
use tracing::{debug, error, info, warn};

fn print_features(features: &[Features]) {
    for (i, feat) in features.iter().enumerate() {
        info!(
            " {} {:?} feature",
            if i == features.len() - 1 {
                '└'
            } else {
                '├'
            },
            feat
        )
    }
}

pub struct PluginHost {
    plugins: Arc<RwLock<HashMap<String, Plugin>>>,
}

impl PluginHost {
    /// Create new plugin host
    pub fn new() -> Self {
        Self {
            plugins: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn load(&self, plugins_dir_path: &Path) -> Result<()> {
        let mut dir_reader = read_dir(&plugins_dir_path).await?;

        while let Some(file) = dir_reader.next_entry().await? {
            let filename = file.file_name().to_string_lossy().to_string();
            let path = Path::new(&filename);

            if file.file_type().await?.is_dir() {
                warn!("{} is a folder, skipping it...", filename);
                continue;
            }

            if path
                .extension()
                .is_none_or(|ext| ext != OsStr::new(DLL_EXTENSION))
            {
                warn!("{} is not a {DLL_EXTENSION}, skipping it...", filename);
                continue;
            }

            debug!("Loading {filename}...");

            let plugin = match Plugin::load(&plugins_dir_path.join(filename)) {
                Ok(p) => p,
                Err(e) => {
                    error!("Cannot load plugin: {e}");
                    continue;
                },
            };

            let plugin_info = plugin.get_info();
            let plugin_id = plugin_info.plugin_id.to_string();

            if self.plugins.read().await.contains_key(&plugin_id) {
                error!("Plugin with same id ({}) already loaded", plugin_id);
                continue;
            }

            info!("Plugin \"{}\" loaded (ver. {})", plugin_id, plugin_info.ver);
            print_features(plugin.get_features());

            self.plugins.write().await.insert(plugin_id, plugin);
        }

        Ok(())
    }
}

impl PluginHostLifecycle for PluginHost {
    async fn on_load(&self) {
        self.plugins
            .write()
            .await
            .values_mut()
            .for_each(|pl| pl.on_load());
    }

    async fn on_unload(&self) {
        self.plugins
            .write()
            .await
            .values_mut()
            .for_each(|pl| pl.on_unload());
    }

    async fn get_info(&self, name: &str) -> Option<PluginInfo> {
        self.plugins.read().await.get(name).map(|pl| pl.get_info())
    }
}

impl PluginHostGreetFeature for PluginHost {
    async fn print_greet(&self, name: String) {
        self.plugins
            .write()
            .await
            .values_mut()
            .for_each(|pl| pl.print_greet(name.as_str().to_abi_string()));
    }
}

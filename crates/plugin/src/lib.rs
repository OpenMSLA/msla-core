pub mod host_plugin;
pub mod interface;
pub mod types;
use std::{collections::HashMap, env::consts::DLL_EXTENSION, ffi::OsStr, path::Path, sync::Arc};

use crate::host_plugin::HostPlugin;
pub use crate::types::{plugin_api::abi_types::abi_arg::AbiArg, *};
use anyhow::{Result, anyhow};
use tokio::{fs::read_dir, sync::RwLock};
use tracing::{debug, error, info, warn};

pub struct PluginHost {
    plugins: Arc<RwLock<HashMap<String, HostPlugin>>>,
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

            let mut plugin = match HostPlugin::load(&plugins_dir_path.join(filename)) {
                Ok(p) => p,
                Err(e) => {
                    error!("Cannot load plugin: {e}");
                    continue;
                },
            };

            let mut plugin_lifecycle = plugin.interface::<Lifecycle>().ok_or(anyhow!(
                "No plugin Lifecycle implemented in {DLL_EXTENSION}"
            ))?;
            let plugin_info = plugin_lifecycle.get_info();
            let plugin_id = plugin_info.plugin_id.to_string();

            if self.plugins.read().await.contains_key(&plugin_id) {
                error!("Plugin with same id ({}) already loaded", plugin_id);
                continue;
            }

            info!("Plugin \"{}\" loaded (ver. {})", plugin_id, plugin_info.ver);
            plugin_lifecycle.on_load();

            let interface_greet = plugin.interface::<Greet>().unwrap();
            println!("return_ok(): {:?}", interface_greet.return_ok());
            println!("return_err(): {:?}", interface_greet.return_err());
            println!("return_some(): {:?}", interface_greet.return_some());
            println!("return_none(): {:?}", interface_greet.return_none());

            self.plugins.write().await.insert(plugin_id, plugin);
        }

        Ok(())
    }
}

/*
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
            .for_each(|pl| pl.print_greet(name.clone()));
    }
}
*/

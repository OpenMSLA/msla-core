pub mod host_interface;
pub mod host_plugin;
pub mod interface;
pub mod plugin_worker;
mod sanity_check;
pub mod types;
use std::{
    collections::HashMap,
    env::consts::DLL_EXTENSION,
    ffi::OsStr,
    path::Path,
    sync::Arc,
    time::Duration,
};

pub use crate::types::{plugin_api::abi_types::abi_arg::AbiArg, *};
use crate::{
    host_interface::{Job, PluginHostInterface},
    interface::Feature,
    plugin_worker::spawn_plugin,
};
use anyhow::Result;
use msla_core::types::printer_manager::{PrinterCommand, PrinterState};
use tokio::{
    fs::read_dir,
    sync::{
        mpsc::{self, Sender},
        watch::Receiver,
    },
    time::sleep,
};
use tracing::{debug, error, info, warn};

type Channels = Arc<HashMap<String, Arc<HashMap<String, mpsc::Sender<Job>>>>>;

/// Main control point of all loaded plugins
#[derive(Clone)]
pub struct PluginHost {
    tx_channels: Channels,
}

impl PluginHost {
    /// Create new plugin host and load all plugins
    pub async fn load(plugins_dir_path: &Path) -> Result<Self> {
        let mut dir_reader = read_dir(&plugins_dir_path).await?;
        let mut loaded_plugins = Vec::new();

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

            let plugin_worker = match spawn_plugin(plugins_dir_path.join(filename)).await {
                Ok(w) => w,
                Err(e) => {
                    error!("Cannot load plugin: {e}");
                    continue;
                },
            };

            loaded_plugins.push(plugin_worker);
        }

        let mut by_feature = HashMap::new();

        for plugin in &loaded_plugins {
            let (info, features) = &plugin.info;

            for feature in features {
                by_feature
                    .entry(feature.clone())
                    .or_insert_with(HashMap::new)
                    .insert(info.plugin_id.clone(), plugin.sender.clone());
            }
        }

        let instance = Self {
            tx_channels: Arc::new(
                by_feature
                    .into_iter()
                    .map(|(feature, senders)| (feature, Arc::new(senders)))
                    .collect(),
            ),
        };

        if let Err(e) = sanity_check::sanity_check(&instance).await {
            error!("Error during checking your plugins configuration: {e}");
            anyhow::bail!("Sanity check error");
        }

        Ok(instance)
    }

    /// Get main host features interface
    pub fn interface<T: Feature>(&self) -> Option<PluginHostInterface<T>> {
        let symbol = String::from_utf8_lossy(T::SYMBOL);
        let map = self.tx_channels.get(symbol.as_ref())?;
        Some(PluginHostInterface::create(map.clone()))
    }

    /// Runs a async state thread
    pub fn start_async_state_thread(
        &self,
        command_sender: Sender<PrinterCommand>,
        state_receiver: Receiver<PrinterState>,
    ) {
        let Some(mut state_iface) = self.interface::<StateLifecycle>() else {
            warn!("Cannot start state thread: No one watching to updates");
            return;
        };

        tokio::spawn(async move {
            let mut s = state_receiver.clone();
            s.mark_changed();
            loop {
                let Ok(changed) = s.has_changed() else {
                    info!("Plugin state thread has lost external control. Exiting...");
                    break;
                };

                if changed {
                    let state = s.borrow_and_update().clone();
                    state_iface.poll_state_all(state.into()).await;
                }

                for (id, result) in state_iface.get_command_all().await {
                    if let Ok(commands) = result {
                        for command in commands {
                            if let Err(e) = command_sender.send(command.into()).await {
                                error!("Error while sending command from plugin {id}: {e}");
                                break;
                            }
                        }
                    }
                }

                sleep(Duration::from_secs(1)).await;
            }
        });
    }
}

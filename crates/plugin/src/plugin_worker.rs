use crate::{Lifecycle, PluginInfo, host_interface::Job, host_plugin::HostPlugin};
use anyhow::{Context, Result, anyhow};
use std::{path::PathBuf, thread};
use tokio::sync::{mpsc, oneshot};
use tracing::info;

fn print_features(features: &[String]) {
    for (i, feat) in features.iter().enumerate() {
        info!(
            " {} {} feature",
            if i == features.len() - 1 {
                '└'
            } else {
                '├'
            },
            feat
        )
    }
}

pub struct PluginWorker {
    pub info: (PluginInfo, Vec<String>),
    pub sender: mpsc::Sender<Job>,
    pub thread: thread::JoinHandle<()>,
}

pub async fn spawn_plugin(path: PathBuf) -> Result<PluginWorker> {
    let (sender, mut jobs) = mpsc::channel::<Job>(32);
    let (ready_tx, ready_rx) = oneshot::channel::<Result<(PluginInfo, Vec<String>)>>();

    let thread = thread::Builder::new()
        .name(format!("plugin:{}", path.display()))
        .spawn(move || {
            let initialized = (|| -> Result<(HostPlugin, PluginInfo, Vec<String>)> {
                let mut plugin = HostPlugin::load(&path)?;
                let features = plugin.get_features()?;
                let mut lifecycle = plugin
                    .interface::<Lifecycle>()
                    .ok_or(anyhow!("Plugin has no lifecycle interface"))?;

                let info = lifecycle.get_info();
                lifecycle.on_load()?;

                info!("Plugin \"{}\" loaded (ver. {})", info.plugin_id, info.ver);
                print_features(&features);

                Ok((plugin, info, features))
            })();

            match initialized {
                Ok((mut plugin, plugin_info, features)) => {
                    if ready_tx.send(Ok((plugin_info, features))).is_err() {
                        return;
                    }

                    while let Some(job) = jobs.blocking_recv() {
                        job(&mut plugin);
                    }
                },
                Err(error) => {
                    let _ = ready_tx.send(Err(error));
                },
            }
        })?;

    let info = ready_rx
        .await
        .context("Plugin worker exited before reporting readiness")??;

    info!("Plugin worker thread for \"{}\" started", info.0.plugin_id);

    Ok(PluginWorker {
        info,
        sender,
        thread,
    })
}

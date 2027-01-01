mod broadcast;
mod control_display;
pub mod model_loader;
mod peripheral;
mod printer_manager;
mod rest;
mod start_art;
mod sys_fan;
mod uart;
mod usb_service;

use std::{
    net::{Ipv4Addr, SocketAddrV4},
    str::FromStr,
    sync::{Arc, OnceLock},
};

use anyhow::Result;
use msla_core::{
    config,
    dyn_config::DynConfig,
    logging,
    shutdown::shutdown_signal,
    types::{
        dyn_config::DaemonDynConfigType,
        printer_manager::{PrinterCommand, PrinterState},
    },
};
use msla_plugin_system::PluginHost;
use tokio::sync::{Notify, mpsc, watch};
use tracing::{Level, error, info};

use crate::{
    broadcast::start_broadcast,
    control_display::spawn_control_display_thread,
    model_loader::fulfill_extension_mapping,
    peripheral::PeripheralController,
    printer_manager::PrinterManager,
    rest::build_rest_api,
    start_art::print_start_art,
    sys_fan::start_fan,
    uart::Uart,
    usb_service::{fs_service::UsbFilesystem, start_usb_service},
};

/// Daemon runtime-available dynamic config
pub static RUNTIME_CONFIG: DynConfig<DaemonDynConfigType> = DynConfig::new("msla_daemon_config");
/// Global plugin host
pub static PLUGIN_HOST: OnceLock<PluginHost> = OnceLock::new();

/// Returns the initialized global plugin host, panicking if it has not yet been initialized.
pub fn get_plugin_host() -> &'static PluginHost {
    PLUGIN_HOST.get().expect("Plugin host not yet inited")
}

#[tokio::main]
async fn main() -> Result<()> {
    print_start_art();

    RUNTIME_CONFIG.init_config().await?;

    // Set up logger
    let reload_handle = logging::init_logger(tracing::Level::DEBUG, true);

    // Load config from file
    config::load("./config.toml").await.map_err(|e| {
        error!("{}", e);
        std::process::exit(-1);
    });

    let config = config::get_config().await;

    logging::set_log_level(
        reload_handle,
        logging::str_to_log_level(&config.global.logging_level).unwrap_or(Level::INFO),
    );

    // Create printer command channel - main communication tunnel
    // between parts of code
    let (command_tx, command_rx) = mpsc::channel::<PrinterCommand>(128);

    // Global printer state
    let (state_tx, state_rx) = watch::channel(PrinterState::default());

    // Load and init plugins
    let plugin_host = PluginHost::load(&config.plugins.path).await?;
    plugin_host.start_async_state_thread(command_tx.clone(), state_rx.clone());

    // Returns error only when already init
    // that case is unreachable
    let _ = PLUGIN_HOST.set(plugin_host);
    fulfill_extension_mapping().await;

    // Create peripheral controller - a bridge between high-level code
    // and middle- and low-level protocol
    let peripheral_controller = PeripheralController::new().await?;

    // Start fan controlling cycle
    let fan_controller = peripheral_controller.clone();
    tokio::spawn(async {
        if let Err(e) = start_fan(fan_controller).await {
            error!("System fan service error: {e}")
        }
    });

    // Start usb mounter service task
    tokio::spawn(async {
        if let Err(e) = start_usb_service().await {
            error!("Usb service error: {e}")
        }
    });

    // Build and run REST API
    let rest = build_rest_api(
        SocketAddrV4::new(
            Ipv4Addr::from_str(&config.rest_api.addr)?,
            config.rest_api.port,
        ),
        state_rx.clone(),
        command_tx.clone(),
    )?;

    tokio::spawn(rest);

    // Spawn thread for UI display
    let display_uart = Uart::open(
        config.control_display.uart.clone(),
        config.control_display.baud_rate,
    );

    match display_uart {
        Ok(du) => {
            spawn_control_display_thread(du, command_tx, state_rx, peripheral_controller.clone())?;
            info!("Control display thread started");
        },
        Err(e) => error!("Display connection failed: {e}, starting without it..."),
    }

    // Start broadcast server
    tokio::spawn(async { start_broadcast().await });

    // Some graceful shutdown things
    let shutdown_notify = Arc::new(Notify::new());

    // Graceful shutdown notifier task
    tokio::spawn({
        let shutdown_notify = shutdown_notify.clone();

        async move {
            shutdown_signal().await;
            shutdown_notify.notify_one();
        }
    });

    // Create printer manager instance and run it
    let mut printer = PrinterManager::new(command_rx, state_tx, peripheral_controller);

    tokio::select! {
        r = printer.run() => if let Err(e) = r { error!("{e}") },
        _ = shutdown_notify.notified() => {
            info!("Shutting down the daemon...");

            printer.shutdown().await;
            info!("Printer manager stopped");

            if let Some(fs) = UsbFilesystem::get_filesystem() {
                fs.write().await.invalidate_model_cache().await;
                info!("Freed model cache");
            }

        }
    }

    Ok(())
}

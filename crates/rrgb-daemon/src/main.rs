#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ipc_server;
mod supervisor;
mod tray;
mod win_sys;

use crate::supervisor::DaemonSupervisor;
use crate::win_sys::SingleInstanceGuard;
use rrgb_core::{AppConfig, PIPE_NAME};
use rrgb_drivers::RealHidTransport;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let Some(_instance_guard) = SingleInstanceGuard::acquire("Local\\RRGB_Daemon_SingleInstance") else {
        tracing::info!("RRGB daemon is already running; exiting duplicate instance.");
        return Ok(());
    };

    let headless = std::env::args().any(|a| a == "--headless");
    let config_path = AppConfig::default_path();
    let config = AppConfig::load_or_default(&config_path)?;
    let _ = config.save_to(&config_path);

    let shutdown_notify = Arc::new(tokio::sync::Notify::new());
    let transport = Arc::new(RealHidTransport::new());
    let supervisor = DaemonSupervisor::new(
        config,
        config_path,
        transport,
        Arc::clone(&shutdown_notify),
    );

    let render_join = supervisor.start_render_loop();
    let cooling_join = supervisor.start_cooling_loop();
    let hotplug_join = supervisor.start_hotplug_loop();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;

    let ipc_sup = Arc::clone(&supervisor);
    let ipc_notify = Arc::clone(&shutdown_notify);
    let ipc_handle = rt.spawn(async move {
        if let Err(e) = ipc_server::run_ipc_server(PIPE_NAME.to_string(), ipc_sup, ipc_notify).await {
            tracing::error!("IPC server error: {e}");
        }
    });

    if headless {
        rt.block_on(async {
            shutdown_notify.notified().await;
        });
    } else {
        tray::run_tray_and_power_loop(Arc::clone(&supervisor));
    }

    supervisor.request_shutdown();
    let _ = rt.block_on(ipc_handle);
    let _ = render_join.join();
    let _ = cooling_join.join();
    let _ = hotplug_join.join();
    Ok(())
}

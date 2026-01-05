#![cfg(unix)]

use anyhow::Result;
use std::path::Path;
use std::sync::Arc;
use teal_core::config::GlobalConfig;
use teal_core::db::Database;
use tokio::sync::{broadcast, mpsc};

use crate::server::IpcServer;
use crate::supervisor::Supervisor;

pub async fn run() -> Result<()> {
    let config = load_config()?;

    tracing::info!(socket = %config.daemon.socket_path, "Initializing daemon");

    let db = Database::connect(Path::new(&config.daemon.db_path)).await?;
    tracing::info!(db = %config.daemon.db_path, "Database connected");

    let (shutdown_tx, _) = broadcast::channel::<()>(1);
    let (command_tx, command_rx) = mpsc::channel(100);

    let db = Arc::new(db);
    let config = Arc::new(config);

    let supervisor = Supervisor::new(db.clone(), config.clone(), command_rx, shutdown_tx.subscribe());

    let ipc_server = IpcServer::new(
        &config.daemon.socket_path,
        command_tx,
        shutdown_tx.subscribe(),
    );

    tokio::select! {
        result = supervisor.run() => {
            if let Err(e) = result {
                tracing::error!(error = %e, "Supervisor error");
            }
        }
        result = ipc_server.run() => {
            if let Err(e) = result {
                tracing::error!(error = %e, "IPC server error");
            }
        }
        _ = tokio::signal::ctrl_c() => {
            tracing::info!("Received shutdown signal");
            let _ = shutdown_tx.send(());
        }
    }

    tracing::info!("Daemon shutdown complete");
    Ok(())
}

fn load_config() -> Result<GlobalConfig> {
    let config_path = GlobalConfig::default_path();

    if config_path.exists() {
        tracing::info!(path = ?config_path, "Loading configuration");
        Ok(GlobalConfig::load(config_path)?)
    } else {
        tracing::warn!(path = ?config_path, "Config file not found, using defaults");
        Ok(GlobalConfig::default())
    }
}

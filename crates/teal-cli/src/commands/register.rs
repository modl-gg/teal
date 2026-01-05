use anyhow::Result;
use console::style;
use std::path::Path;
use teal_core::config::AppConfig;
use teal_core::ipc::{Request, Response};

use crate::client::DaemonClient;

pub async fn execute(config_path: &str) -> Result<()> {
    let path = Path::new(config_path);

    if !path.exists() {
        eprintln!(
            "{} Config file not found: {}",
            style("Error:").red(),
            config_path
        );
        std::process::exit(1);
    }

    match AppConfig::load(path) {
        Ok(config) => {
            println!(
                "Valid configuration for app: {}",
                config.app.name
            );
        }
        Err(e) => {
            eprintln!("{} Invalid configuration: {}", style("Error:").red(), e);
            std::process::exit(1);
        }
    }

    let abs_path = path.canonicalize()?.to_string_lossy().to_string();

    let client = DaemonClient::default_socket();

    match client
        .send(Request::RegisterApp {
            config_path: abs_path.clone(),
        })
        .await
    {
        Ok(Response::Success(_)) => {
            println!("Application registered successfully");
        }
        Ok(Response::Error { message, .. }) => {
            eprintln!("{} {}", style("Error:").red(), message);
            std::process::exit(1);
        }
        Err(teal_core::error::IpcError::ConnectionRefused) => {
            eprintln!(
                "{} Cannot connect to daemon. Is it running?",
                style("Error:").red()
            );
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("{} {}", style("Error:").red(), e);
            std::process::exit(1);
        }
    }

    Ok(())
}

pub async fn unregister(app_name: &str) -> Result<()> {
    let client = DaemonClient::default_socket();

    match client
        .send(Request::UnregisterApp {
            app_name: app_name.to_string(),
        })
        .await
    {
        Ok(Response::Success(_)) => {
            println!("Application unregistered");
        }
        Ok(Response::Error { message, .. }) => {
            eprintln!("{} {}", style("Error:").red(), message);
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("{} {}", style("Error:").red(), e);
            std::process::exit(1);
        }
    }

    Ok(())
}

pub async fn start(app_name: &str) -> Result<()> {
    let client = DaemonClient::default_socket();

    println!(
        "Starting {}...",
        style(app_name).bold()
    );

    match client
        .send(Request::StartApp {
            app_name: app_name.to_string(),
        })
        .await
    {
        Ok(Response::Success(_)) => {
            println!("Application started");
        }
        Ok(Response::Error { message, .. }) => {
            eprintln!("{} {}", style("Error:").red(), message);
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("{} {}", style("Error:").red(), e);
            std::process::exit(1);
        }
    }

    Ok(())
}

pub async fn stop(app_name: &str) -> Result<()> {
    let client = DaemonClient::default_socket();

    println!(
        "Stopping {}...",
        style(app_name).bold()
    );

    match client
        .send(Request::StopApp {
            app_name: app_name.to_string(),
        })
        .await
    {
        Ok(Response::Success(_)) => {
            println!("Application stopped");
        }
        Ok(Response::Error { message, .. }) => {
            eprintln!("{} {}", style("Error:").red(), message);
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("{} {}", style("Error:").red(), e);
            std::process::exit(1);
        }
    }

    Ok(())
}

pub async fn restart(app_name: &str) -> Result<()> {
    let client = DaemonClient::default_socket();

    println!(
        "Restarting {}...",
        style(app_name).bold()
    );

    match client
        .send(Request::RestartApp {
            app_name: app_name.to_string(),
        })
        .await
    {
        Ok(Response::Success(_)) => {
            println!("Application restarted");
        }
        Ok(Response::Error { message, .. }) => {
            eprintln!("{} {}", style("Error:").red(), message);
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("{} {}", style("Error:").red(), e);
            std::process::exit(1);
        }
    }

    Ok(())
}

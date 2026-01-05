use anyhow::Result;
use console::style;
use std::path::Path;
use teal_core::config::AppConfig;
use teal_core::ipc::{Request, Response};

use crate::client::DaemonClient;

pub async fn execute(app_name: &str) -> Result<()> {
    let config_path = crate::commands::logs::get_config_path_for_app(app_name).await?;
    let path = Path::new(&config_path);

    if !path.exists() {
        eprintln!(
            "{} Config file not found: {}",
            style("Error:").red(),
            config_path
        );
        std::process::exit(1);
    }

    let original_content = std::fs::read_to_string(path)?;

    let editor = std::env::var("EDITOR")
        .or_else(|_| std::env::var("VISUAL"))
        .unwrap_or_else(|_| "nano".to_string());

    let status = std::process::Command::new(&editor)
        .arg(path)
        .status()?;

    if !status.success() {
        eprintln!("{} Editor exited with error", style("Error:").red());
        std::process::exit(1);
    }

    let new_content = std::fs::read_to_string(path)?;

    if new_content == original_content {
        println!("No changes made");
        return Ok(());
    }

    match AppConfig::load(path) {
        Ok(_) => {
            println!("Configuration is valid");
        }
        Err(e) => {
            eprintln!("{} Invalid configuration: {}", style("Error:").red(), e);

            let restore = dialoguer::Confirm::new()
                .with_prompt("Restore original configuration?")
                .default(true)
                .interact()?;

            if restore {
                std::fs::write(path, original_content)?;
                println!("Original configuration restored");
            } else {
                println!(
                    "{} Invalid configuration saved. Fix it before reloading.",
                    style("!").yellow()
                );
            }

            return Ok(());
        }
    }

    let reload = dialoguer::Confirm::new()
        .with_prompt("Reload configuration in daemon?")
        .default(true)
        .interact()?;

    if reload {
        let client = DaemonClient::default_socket();

        match client
            .send(Request::ReloadAppConfig {
                app_name: app_name.to_string(),
            })
            .await
        {
            Ok(Response::Success(_)) => {
                println!("Configuration reloaded");
            }
            Ok(Response::Error { message, .. }) => {
                eprintln!("{} Failed to reload: {}", style("Error:").red(), message);
            }
            Err(e) => {
                eprintln!("{} {}", style("Error:").red(), e);
            }
        }
    }

    Ok(())
}

use anyhow::Result;
use console::style;
use std::path::Path;
use teal_core::config::GlobalConfig;

pub async fn list() -> Result<()> {
    let config_path = GlobalConfig::default_path();

    if !config_path.exists() {
        eprintln!(
            "{} Config file not found: {}",
            style("Error:").red(),
            config_path.display()
        );
        eprintln!("Run 'sudo teal install' to create it.");
        std::process::exit(1);
    }

    let config = GlobalConfig::load(config_path)?;

    println!("{}", style("Global Configuration").cyan().bold());
    println!();
    println!("[daemon]");
    println!("  socket_path = \"{}\"", config.daemon.socket_path);
    println!("  db_path = \"{}\"", config.daemon.db_path);
    println!("  log_level = \"{}\"", config.daemon.log_level);
    println!();
    println!("[notifications]");
    println!("  enabled = {}", config.notifications.enabled);
    println!("  discord webhooks = {}", config.notifications.discord.len());

    Ok(())
}

pub async fn get(key: &str) -> Result<()> {
    let config_path = GlobalConfig::default_path();

    if !config_path.exists() {
        eprintln!("{} Config file not found", style("Error:").red());
        std::process::exit(1);
    }

    let config = GlobalConfig::load(config_path)?;

    let value = match key {
        "daemon.socket_path" => Some(config.daemon.socket_path.clone()),
        "daemon.db_path" => Some(config.daemon.db_path.clone()),
        "daemon.log_level" => Some(config.daemon.log_level.clone()),
        "notifications.enabled" => Some(config.notifications.enabled.to_string()),
        _ => None,
    };

    match value {
        Some(v) => println!("{}", v),
        None => {
            eprintln!("{} Unknown key: {}", style("Error:").red(), key);
            eprintln!();
            eprintln!("Available keys:");
            eprintln!("  daemon.socket_path");
            eprintln!("  daemon.db_path");
            eprintln!("  daemon.log_level");
            eprintln!("  notifications.enabled");
            std::process::exit(1);
        }
    }

    Ok(())
}

pub async fn set(key: &str, value: &str) -> Result<()> {
    let config_path = GlobalConfig::default_path();

    if !config_path.exists() {
        eprintln!("{} Config file not found", style("Error:").red());
        std::process::exit(1);
    }

    let mut config = GlobalConfig::load(config_path)?;

    match key {
        "daemon.socket_path" => config.daemon.socket_path = value.to_string(),
        "daemon.db_path" => config.daemon.db_path = value.to_string(),
        "daemon.log_level" => config.daemon.log_level = value.to_string(),
        "notifications.enabled" => {
            config.notifications.enabled = value.parse().map_err(|_| {
                anyhow::anyhow!("Invalid boolean value. Use 'true' or 'false'")
            })?;
        }
        _ => {
            eprintln!("{} Unknown key: {}", style("Error:").red(), key);
            std::process::exit(1);
        }
    }

    config.save(config_path)?;
    println!("Updated {} = {}", key, value);

    println!();
    println!("Restart the daemon for changes to take effect:");
    println!("  sudo systemctl restart teal");

    Ok(())
}

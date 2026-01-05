use anyhow::Result;
use console::style;
use dialoguer::{Input, Select};
use std::path::Path;
use teal_core::config::{
    AppConfig, AppMetadata, AppType, DeploymentConfig, LogConfig, PathConfig, ProxyConfig,
    ProxyType, ResilienceConfig,
};

use crate::client::DaemonClient;
use teal_core::ipc::{Request, Response};

pub async fn execute() -> Result<()> {
    println!("{}", style("Teal - New Application Setup").cyan().bold());
    println!();

    let app_name: String = Input::new()
        .with_prompt("Application name")
        .interact_text()?;

    let app_dir: String = Input::new()
        .with_prompt("Application directory")
        .default(format!("/var/apps/{}", app_name))
        .interact_text()?;

    let app_types = vec!["Java (JAR)", "Shell Script"];
    let app_type_idx = Select::new()
        .with_prompt("Application type")
        .items(&app_types)
        .default(0)
        .interact()?;

    let app_type = match app_type_idx {
        0 => AppType::Java,
        _ => AppType::Shell,
    };

    let start_command: String = Input::new()
        .with_prompt("Start command")
        .default(match app_type {
            AppType::Java => "java -jar app.jar --server.port={PORT}".to_string(),
            AppType::Shell => "./start.sh {PORT}".to_string(),
        })
        .interact_text()?;

    let run_as_user: String = Input::new()
        .with_prompt("Run as user")
        .default(whoami::username())
        .interact_text()?;

    let health_check_url: String = Input::new()
        .with_prompt("Health check URL")
        .default("http://localhost:{PORT}/actuator/health".to_string())
        .interact_text()?;

    let domain: String = Input::new()
        .with_prompt("Domain name")
        .default(format!("{}.local", app_name))
        .interact_text()?;

    let blue_port: u16 = Input::new()
        .with_prompt("Blue port")
        .default(8081u16)
        .interact_text()?;

    let green_port: u16 = Input::new()
        .with_prompt("Green port")
        .default(8082u16)
        .interact_text()?;

    let config = AppConfig {
        app: AppMetadata {
            name: app_name.clone(),
            app_type,
            run_as_user,
        },
        deployment: DeploymentConfig {
            start_command,
            health_check_url,
            health_check_timeout_seconds: 60,
            stop_signal: "SIGTERM".to_string(),
            blue_port,
            green_port,
        },
        resilience: ResilienceConfig::default(),
        logs: LogConfig::default(),
        proxy: ProxyConfig {
            proxy_type: ProxyType::Nginx,
            domain,
        },
        paths: PathConfig::default(),
    };

    let app_path = Path::new(&app_dir);

    std::fs::create_dir_all(app_path)?;
    std::fs::create_dir_all(app_path.join("original"))?;
    std::fs::create_dir_all(app_path.join("blue"))?;
    std::fs::create_dir_all(app_path.join("green"))?;
    std::fs::create_dir_all(app_path.join("logs"))?;
    std::fs::create_dir_all(app_path.join("history"))?;

    let config_path = app_path.join("config.toml");
    config.save(&config_path)?;

    println!();
    println!(
        "Created application structure at {}",
        app_dir
    );
    println!(
        "Configuration saved to {}",
        config_path.display()
    );

    let register = dialoguer::Confirm::new()
        .with_prompt("Register with daemon now?")
        .default(true)
        .interact()?;

    if register {
        let client = DaemonClient::default_socket();
        let config_path_str = config_path.to_string_lossy().to_string();

        match client.send(Request::RegisterApp { config_path: config_path_str }).await {
            Ok(Response::Success(_)) => {
                println!("Application registered with daemon");
            }
            Ok(Response::Error { message, .. }) => {
                println!(
                    "Failed to register: {}",
                    message
                );
                println!("You can register manually with: teal register {}", config_path.display());
            }
            Err(e) => {
                println!(
                    "Could not connect to daemon: {}",
                    e
                );
                println!("Make sure the daemon is running: sudo systemctl start teal");
                println!("Then register with: teal register {}", config_path.display());
            }
        }
    } else {
        println!();
        println!("To register later, run:");
        println!("  teal register {}", config_path.display());
    }

    println!();
    println!("{}", style("Next steps:").cyan());
    println!("  1. Place your application artifacts in {}/original", app_dir);
    println!("  2. Start the application with: teal start {}", app_name);
    println!("  3. Deploy updates with: teal redeploy {}", app_name);

    Ok(())
}

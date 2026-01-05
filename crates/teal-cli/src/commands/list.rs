use anyhow::Result;
use console::style;
use tabled::{Table, Tabled};
use teal_core::ipc::{AppStatusInfo, Request, Response, ResponseData};

use crate::client::DaemonClient;

#[derive(Tabled)]
struct AppRow {
    #[tabled(rename = "NAME")]
    name: String,
    #[tabled(rename = "COLOR")]
    color: String,
    #[tabled(rename = "PORT")]
    port: u16,
    #[tabled(rename = "PID")]
    pid: String,
    #[tabled(rename = "STATUS")]
    status: String,
    #[tabled(rename = "RESTARTS")]
    restarts: u32,
    #[tabled(rename = "UPTIME")]
    uptime: String,
}

impl From<AppStatusInfo> for AppRow {
    fn from(info: AppStatusInfo) -> Self {
        let status = match info.status.as_str() {
            "HEALTHY" => style(&info.status).green().to_string(),
            "UNHEALTHY" => style(&info.status).yellow().to_string(),
            "CRASHED" => style(&info.status).red().to_string(),
            "STARTING" => style(&info.status).cyan().to_string(),
            "STOPPING" => style(&info.status).yellow().to_string(),
            "STOPPED" => style(&info.status).dim().to_string(),
            _ => info.status.clone(),
        };

        let color = match info.active_color.as_str() {
            "blue" => style(&info.active_color).blue().to_string(),
            "green" => style(&info.active_color).green().to_string(),
            _ => info.active_color.clone(),
        };

        Self {
            name: info.name,
            color,
            port: info.port,
            pid: info.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".to_string()),
            status,
            restarts: info.restart_count,
            uptime: info.uptime,
        }
    }
}

pub async fn execute() -> Result<()> {
    let client = DaemonClient::default_socket();

    match client.send(Request::GetAppList).await {
        Ok(Response::Success(ResponseData::AppList(apps))) => {
            if apps.is_empty() {
                println!("No applications registered.");
                println!();
                println!("To add an application, run:");
                println!("  teal new");
                return Ok(());
            }

            let rows: Vec<AppRow> = apps.into_iter().map(AppRow::from).collect();
            let table = Table::new(rows).to_string();
            println!("{}", table);
        }
        Ok(Response::Error { message, .. }) => {
            eprintln!("{} {}", style("Error:").red(), message);
            std::process::exit(1);
        }
        Ok(_) => {
            eprintln!("{} Unexpected response from daemon", style("Error:").red());
            std::process::exit(1);
        }
        Err(teal_core::error::IpcError::ConnectionRefused) => {
            eprintln!(
                "{} Cannot connect to daemon. Is it running?",
                style("Error:").red()
            );
            eprintln!();
            eprintln!("Start the daemon with:");
            eprintln!("  sudo systemctl start teal");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("{} {}", style("Error:").red(), e);
            std::process::exit(1);
        }
    }

    Ok(())
}

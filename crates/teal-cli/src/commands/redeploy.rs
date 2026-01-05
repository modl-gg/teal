use anyhow::Result;
use console::style;
use teal_core::ipc::{Request, Response};

use crate::client::DaemonClient;

pub async fn execute(app_name: &str) -> Result<()> {
    println!(
        "Triggering blue/green deployment for {}...",
        style(app_name).bold()
    );

    let client = DaemonClient::default_socket();

    match client
        .send(Request::Redeploy {
            app_name: app_name.to_string(),
        })
        .await
    {
        Ok(Response::Success(_)) => {
            println!(
                "Deployment completed successfully!"
            );
        }
        Ok(Response::Error { code, message }) => {
            eprintln!("Deployment failed: {}", message);
            eprintln!("Error code: {:?}", code);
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

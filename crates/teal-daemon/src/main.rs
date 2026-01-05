mod daemon;
mod deployment;
mod notification;
mod proxy;
mod runner;
#[cfg(unix)]
mod server;
mod supervisor;

use anyhow::Result;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    #[cfg(not(unix))]
    {
        tracing::error!("teald daemon is only supported on Unix/Linux");
        std::process::exit(1);
    }

    #[cfg(unix)]
    {
        tracing::info!("Starting teald daemon");
        daemon::run().await
    }
}

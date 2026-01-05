mod config;
mod edit;
mod install;
mod list;
mod logs;
mod new;
mod redeploy;
mod register;

use anyhow::Result;
use crate::cli::{Cli, Commands, ConfigAction};

pub async fn execute(cli: Cli) -> Result<()> {
    match cli.command {
        Commands::New => new::execute().await,
        Commands::List => list::execute().await,
        Commands::Redeploy { app_name } => redeploy::execute(&app_name).await,
        Commands::Logs { app_name, lines, follow } => logs::execute(&app_name, lines, follow).await,
        Commands::Start { app_name } => register::start(&app_name).await,
        Commands::Stop { app_name } => register::stop(&app_name).await,
        Commands::Restart { app_name } => register::restart(&app_name).await,
        Commands::Install => install::execute().await,
        Commands::Config { action } => match action {
            ConfigAction::List => config::list().await,
            ConfigAction::Get { key } => config::get(&key).await,
            ConfigAction::Set { key, value } => config::set(&key, &value).await,
        },
        Commands::Edit { app_name } => edit::execute(&app_name).await,
        Commands::Register { config_path } => register::execute(&config_path).await,
        Commands::Unregister { app_name } => register::unregister(&app_name).await,
    }
}

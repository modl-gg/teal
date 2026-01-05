use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "teal")]
#[command(about = "Blue/Green deployment manager for zero-downtime deployments")]
#[command(version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,

    #[arg(short, long, global = true)]
    pub verbose: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    New,
    List,
    Redeploy {
        app_name: String,
    },
    Logs {
        app_name: String,

        #[arg(short = 'n', long, default_value = "50")]
        lines: usize,

        #[arg(short, long)]
        follow: bool,
    },
    Start {
        app_name: String,
    },
    Stop {
        app_name: String,
    },
    Restart {
        app_name: String,
    },
    Install,
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    Edit {
        app_name: String,
    },
    Register {
        config_path: String,
    },
    Unregister {
        app_name: String,
    },
}

#[derive(Subcommand)]
pub enum ConfigAction {
    List,
    Get {
        key: String,
    },
    Set {
        key: String,
        value: String,
    },
}

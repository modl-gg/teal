use anyhow::Result;
use console::style;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::Path;
use teal_core::config::AppConfig;
use teal_core::ipc::{Request, Response, ResponseData};

use crate::client::DaemonClient;

pub async fn execute(app_name: &str, lines: usize, follow: bool) -> Result<()> {
    let client = DaemonClient::default_socket();

    let config_path = match client
        .send(Request::GetAppStatus {
            app_name: app_name.to_string(),
        })
        .await
    {
        Ok(Response::Success(ResponseData::AppStatus(info))) => {
            get_config_path_for_app(app_name).await?
        }
        Ok(Response::Error { message, .. }) => {
            eprintln!("{} {}", style("Error:").red(), message);
            std::process::exit(1);
        }
        Ok(_) => {
            eprintln!("{} Unexpected response", style("Error:").red());
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("{} {}", style("Error:").red(), e);
            std::process::exit(1);
        }
    };

    let config_dir = Path::new(&config_path).parent().unwrap();
    let app_config = AppConfig::load(Path::new(&config_path))?;
    let log_path = config_dir.join(&app_config.logs.dir).join(&app_config.logs.stdout_file);

    if !log_path.exists() {
        eprintln!(
            "{} Log file not found: {}",
            style("Error:").red(),
            log_path.display()
        );
        std::process::exit(1);
    }

    if follow {
        follow_logs(&log_path, lines).await?;
    } else {
        show_last_lines(&log_path, lines)?;
    }

    Ok(())
}

pub async fn get_config_path_for_app(app_name: &str) -> Result<String> {
    let db_path = Path::new("/var/lib/teal/teal.db");
    if !db_path.exists() {
        anyhow::bail!("Database not found");
    }

    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .connect(&format!("sqlite:{}", db_path.display()))
        .await?;

    let row: Option<(String,)> = sqlx::query_as("SELECT config_path FROM apps WHERE name = ?")
        .bind(app_name)
        .fetch_optional(&pool)
        .await?;

    match row {
        Some((path,)) => Ok(path),
        None => anyhow::bail!("App not found"),
    }
}

fn show_last_lines(path: &Path, n: usize) -> Result<()> {
    let file = std::fs::File::open(path)?;
    let reader = BufReader::new(file);

    let all_lines: Vec<String> = reader.lines().collect::<std::io::Result<Vec<_>>>()?;

    let start = if all_lines.len() > n {
        all_lines.len() - n
    } else {
        0
    };

    for line in &all_lines[start..] {
        println!("{}", line);
    }

    Ok(())
}

async fn follow_logs(path: &Path, initial_lines: usize) -> Result<()> {
    show_last_lines(path, initial_lines)?;

    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::End(0))?;

    let mut reader = BufReader::new(file);
    let mut line = String::new();

    println!("{}", style("--- Following log output (Ctrl+C to stop) ---").dim());

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => {
                tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
            }
            Ok(_) => {
                print!("{}", line);
            }
            Err(e) => {
                eprintln!("Error reading log: {}", e);
                break;
            }
        }
    }

    Ok(())
}

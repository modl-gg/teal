use anyhow::Result;
use console::style;
use std::path::Path;

pub async fn execute() -> Result<()> {
    #[cfg(not(unix))]
    {
        eprintln!(
            "{} Teal requires Linux. Installation is not supported on this platform.",
            style("Error:").red()
        );
        std::process::exit(1);
    }

    #[cfg(unix)]
    {
        run_install().await
    }
}

#[cfg(unix)]
async fn run_install() -> Result<()> {
    println!("{}", style("Teal Installation").cyan().bold());
    println!();

    if !is_root() {
        eprintln!(
            "{} This command requires root privileges. Run with sudo.",
            style("Error:").red()
        );
        std::process::exit(1);
    }

    create_directories()?;
    create_global_config()?;
    create_systemd_service()?;
    create_sudoers_config()?;
    create_logrotate_config()?;
    create_nginx_include()?;

    println!();
    println!("{}", style("Installation complete!").green().bold());
    println!();
    println!("Next steps:");
    println!("  1. Start the daemon:    sudo systemctl start teal");
    println!("  2. Enable on boot:      sudo systemctl enable teal");
    println!("  3. Create an app:       teal new");
    println!();
    println!("To check daemon status:   sudo systemctl status teal");

    Ok(())
}

#[cfg(unix)]
fn is_root() -> bool {
    nix::unistd::geteuid().is_root()
}

#[cfg(unix)]
fn create_directories() -> Result<()> {
    let dirs = [
        "/etc/teal",
        "/var/lib/teal",
        "/var/run/teal",
        "/var/log/teal",
        "/etc/nginx/conf.d/teal",
    ];

    for dir in dirs {
        std::fs::create_dir_all(dir)?;
        println!("Created {}", dir);
    }

    Ok(())
}

#[cfg(unix)]
fn create_global_config() -> Result<()> {
    let config_path = Path::new("/etc/teal/global.toml");

    if config_path.exists() {
        println!(
            "Config already exists, skipping: {}",
            config_path.display()
        );
        return Ok(());
    }

    let config = r#"[daemon]
socket_path = "/var/run/teal.sock"
db_path = "/var/lib/teal/teal.db"
log_level = "info"

[notifications]
enabled = false
# Uncomment and configure to enable Discord notifications
# [[notifications.discord]]
# webhook_url = "https://discord.com/api/webhooks/..."
# events = ["crash", "deployment_failure"]
"#;

    std::fs::write(config_path, config)?;
    println!("Created {}", config_path.display());

    Ok(())
}

#[cfg(unix)]
fn create_systemd_service() -> Result<()> {
    let service_path = Path::new("/etc/systemd/system/teal.service");

    let service = r#"[Unit]
Description=Teal Blue/Green Deployment Daemon
After=network.target

[Service]
Type=simple
ExecStart=/usr/local/bin/teald
Restart=on-failure
RestartSec=5
Environment=RUST_LOG=info

[Install]
WantedBy=multi-user.target
"#;

    std::fs::write(service_path, service)?;
    println!("Created {}", service_path.display());

    std::process::Command::new("systemctl")
        .args(["daemon-reload"])
        .status()?;
    println!("Reloaded systemd");

    Ok(())
}

#[cfg(unix)]
fn create_sudoers_config() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let sudoers_path = Path::new("/etc/sudoers.d/teal");

    let sudoers = r#"# Allow teal to reload nginx without password
%teal ALL=(ALL) NOPASSWD: /usr/sbin/nginx -s reload
%teal ALL=(ALL) NOPASSWD: /usr/bin/nginx -s reload
"#;

    std::fs::write(sudoers_path, sudoers)?;

    std::fs::set_permissions(sudoers_path, std::fs::Permissions::from_mode(0o440))?;
    println!("Created {}", sudoers_path.display());

    Ok(())
}

#[cfg(unix)]
fn create_logrotate_config() -> Result<()> {
    let logrotate_path = Path::new("/etc/logrotate.d/teal");

    let logrotate = r#"/var/apps/*/logs/*.log {
    daily
    rotate 7
    compress
    delaycompress
    missingok
    notifempty
    create 0644 root root
    sharedscripts
}
"#;

    std::fs::write(logrotate_path, logrotate)?;
    println!(
        "Created {}",
        logrotate_path.display()
    );

    Ok(())
}

#[cfg(unix)]
fn create_nginx_include() -> Result<()> {
    let nginx_conf = Path::new("/etc/nginx/nginx.conf");

    if !nginx_conf.exists() {
        println!(
            "Nginx not found, skipping include setup"
        );
        return Ok(());
    }

    let include_line = "include /etc/nginx/conf.d/teal/*.conf;";

    let content = std::fs::read_to_string(nginx_conf)?;
    if content.contains(include_line) {
        println!(
            "Nginx include already configured"
        );
        return Ok(());
    }

    println!(
        "[!] Add this line to your nginx.conf http block:"
    );
    println!("    {}", include_line);

    Ok(())
}

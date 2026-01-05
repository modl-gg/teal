use super::{Proxy, UpstreamConfig};
use async_trait::async_trait;
use std::path::{Path, PathBuf};
use std::process::Command;
use teal_core::error::DeploymentError;

pub struct NginxProxy {
    config_dir: PathBuf,
}

impl NginxProxy {
    pub fn new(config_dir: impl Into<PathBuf>) -> Self {
        Self {
            config_dir: config_dir.into(),
        }
    }

    pub fn default_config_dir() -> PathBuf {
        PathBuf::from("/etc/nginx/conf.d/teal")
    }

    fn config_path(&self, app_name: &str) -> PathBuf {
        self.config_dir.join(format!("{}.conf", app_name))
    }

    fn validate_app_name(name: &str) -> Result<(), DeploymentError> {
        if name.is_empty() || name.len() > 64 {
            return Err(DeploymentError::ProxyConfigFailed(
                "App name must be 1-64 characters".into(),
            ));
        }

        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(DeploymentError::ProxyConfigFailed(
                "App name may only contain alphanumeric characters, underscores, and hyphens".into(),
            ));
        }

        if name.starts_with('-') || name.starts_with('_') {
            return Err(DeploymentError::ProxyConfigFailed(
                "App name must start with alphanumeric character".into(),
            ));
        }

        Ok(())
    }

    fn validate_domain(domain: &str) -> Result<(), DeploymentError> {
        if domain.is_empty() || domain.len() > 253 {
            return Err(DeploymentError::ProxyConfigFailed(
                "Domain must be 1-253 characters".into(),
            ));
        }

        let invalid_chars = [';', '{', '}', '"', '\'', '\\', '\n', '\r', '\t', ' ', '$'];
        if domain.chars().any(|c| invalid_chars.contains(&c)) {
            return Err(DeploymentError::ProxyConfigFailed(
                "Domain contains invalid characters".into(),
            ));
        }

        let valid_domain = domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
                && !label.starts_with('-')
                && !label.ends_with('-')
        });

        if !valid_domain {
            return Err(DeploymentError::ProxyConfigFailed(
                "Invalid domain format".into(),
            ));
        }

        Ok(())
    }

    fn generate_config(&self, config: &UpstreamConfig) -> Result<String, DeploymentError> {
        Self::validate_app_name(&config.app_name)?;
        Self::validate_domain(&config.domain)?;

        Ok(format!(
            r#"# Managed by Teal - do not edit manually
upstream {app_name}_backend {{
    server 127.0.0.1:{port};
}}

server {{
    listen 80;
    server_name {domain};

    location / {{
        proxy_pass http://{app_name}_backend;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header Connection "";
        proxy_connect_timeout 60s;
        proxy_send_timeout 60s;
        proxy_read_timeout 60s;
    }}
}}
"#,
            app_name = config.app_name,
            domain = config.domain,
            port = config.backend_port
        ))
    }
}

#[async_trait]
impl Proxy for NginxProxy {
    fn name(&self) -> &'static str {
        "nginx"
    }

    async fn configure_upstream(&self, config: &UpstreamConfig) -> Result<(), DeploymentError> {
        Self::validate_app_name(&config.app_name)?;

        std::fs::create_dir_all(&self.config_dir).map_err(|e| {
            DeploymentError::ProxyConfigFailed(format!("Failed to create config dir: {}", e))
        })?;

        let config_content = self.generate_config(config)?;
        let config_path = self.config_path(&config.app_name);

        std::fs::write(&config_path, config_content).map_err(|e| {
            DeploymentError::ProxyConfigFailed(format!("Failed to write config: {}", e))
        })?;

        tracing::info!(
            app = %config.app_name,
            path = ?config_path,
            port = config.backend_port,
            "Nginx upstream configured"
        );

        Ok(())
    }

    async fn remove_upstream(&self, app_name: &str) -> Result<(), DeploymentError> {
        Self::validate_app_name(app_name)?;
        let config_path = self.config_path(app_name);

        if config_path.exists() {
            std::fs::remove_file(&config_path).map_err(|e| {
                DeploymentError::ProxyConfigFailed(format!("Failed to remove config: {}", e))
            })?;
            tracing::info!(app = %app_name, path = ?config_path, "Nginx config removed");
        }

        Ok(())
    }

    async fn reload(&self) -> Result<(), DeploymentError> {
        let output = Command::new("nginx")
            .args(["-s", "reload"])
            .output()
            .map_err(|e| {
                DeploymentError::ProxyConfigFailed(format!("Failed to execute nginx: {}", e))
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(DeploymentError::ProxyConfigFailed(format!(
                "nginx reload failed: {}",
                stderr
            )));
        }

        tracing::info!("Nginx reloaded");
        Ok(())
    }

    async fn validate_config(&self) -> Result<(), DeploymentError> {
        let output = Command::new("nginx")
            .args(["-t"])
            .output()
            .map_err(|e| {
                DeploymentError::ProxyConfigFailed(format!("Failed to execute nginx: {}", e))
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(DeploymentError::ProxyConfigFailed(format!(
                "nginx config invalid: {}",
                stderr
            )));
        }

        Ok(())
    }
}

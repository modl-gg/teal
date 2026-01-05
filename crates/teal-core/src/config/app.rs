use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub app: AppMetadata,
    pub deployment: DeploymentConfig,
    #[serde(default)]
    pub resilience: ResilienceConfig,
    #[serde(default)]
    pub logs: LogConfig,
    pub proxy: ProxyConfig,
    #[serde(default)]
    pub paths: PathConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppMetadata {
    pub name: String,
    #[serde(rename = "type")]
    pub app_type: AppType,
    pub run_as_user: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppType {
    Java,
    Shell,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeploymentConfig {
    pub start_command: String,
    #[serde(default = "default_health_check_url")]
    pub health_check_url: String,
    #[serde(default = "default_health_timeout")]
    pub health_check_timeout_seconds: u32,
    #[serde(default = "default_stop_signal")]
    pub stop_signal: String,
    pub blue_port: u16,
    pub green_port: u16,
}

fn default_health_check_url() -> String {
    "http://localhost:{PORT}/".into()
}

fn default_health_timeout() -> u32 {
    60
}

fn default_stop_signal() -> String {
    "SIGTERM".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResilienceConfig {
    #[serde(default)]
    pub restart_policy: RestartPolicy,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default = "default_restart_delay")]
    pub restart_delay_ms: u64,
    #[serde(default = "default_report_errors")]
    pub report_errors: bool,
}

fn default_max_retries() -> u32 {
    5
}

fn default_restart_delay() -> u64 {
    3000
}

fn default_report_errors() -> bool {
    true
}

impl Default for ResilienceConfig {
    fn default() -> Self {
        Self {
            restart_policy: RestartPolicy::default(),
            max_retries: default_max_retries(),
            restart_delay_ms: default_restart_delay(),
            report_errors: default_report_errors(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RestartPolicy {
    Always,
    #[default]
    OnFailure,
    No,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogConfig {
    #[serde(default = "default_log_dir")]
    pub dir: String,
    #[serde(default = "default_stdout_file")]
    pub stdout_file: String,
    #[serde(default = "default_stderr_file")]
    pub stderr_file: String,
}

fn default_log_dir() -> String {
    "./logs".into()
}

fn default_stdout_file() -> String {
    "app.out.log".into()
}

fn default_stderr_file() -> String {
    "app.err.log".into()
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            dir: default_log_dir(),
            stdout_file: default_stdout_file(),
            stderr_file: default_stderr_file(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyConfig {
    #[serde(rename = "type")]
    pub proxy_type: ProxyType,
    pub domain: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyType {
    Nginx,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathConfig {
    #[serde(default = "default_original")]
    pub original: String,
    #[serde(default = "default_blue")]
    pub blue: String,
    #[serde(default = "default_green")]
    pub green: String,
}

fn default_original() -> String {
    "./original".into()
}

fn default_blue() -> String {
    "./blue".into()
}

fn default_green() -> String {
    "./green".into()
}

impl Default for PathConfig {
    fn default() -> Self {
        Self {
            original: default_original(),
            blue: default_blue(),
            green: default_green(),
        }
    }
}

impl AppConfig {
    pub fn load(path: &Path) -> Result<Self, crate::error::ConfigError> {
        let content = std::fs::read_to_string(path)?;
        let config: AppConfig = toml::from_str(&content)?;
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> Result<(), crate::error::ConfigError> {
        let content = toml::to_string_pretty(self)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, content)?;
        Ok(())
    }

    pub fn port_for_color(&self, color: crate::models::Color) -> u16 {
        match color {
            crate::models::Color::Blue => self.deployment.blue_port,
            crate::models::Color::Green => self.deployment.green_port,
        }
    }
}

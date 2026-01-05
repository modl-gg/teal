use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    Blue,
    Green,
}

impl Color {
    pub fn opposite(&self) -> Self {
        match self {
            Color::Blue => Color::Green,
            Color::Green => Color::Blue,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Color::Blue => "blue",
            Color::Green => "green",
        }
    }
}

impl std::fmt::Display for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for Color {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "blue" => Ok(Color::Blue),
            "green" => Ok(Color::Green),
            _ => Err(format!("Invalid color: {}", s)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProcessStatus {
    Starting,
    Healthy,
    Unhealthy,
    Crashed,
    Stopping,
    Stopped,
}

impl ProcessStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProcessStatus::Starting => "STARTING",
            ProcessStatus::Healthy => "HEALTHY",
            ProcessStatus::Unhealthy => "UNHEALTHY",
            ProcessStatus::Crashed => "CRASHED",
            ProcessStatus::Stopping => "STOPPING",
            ProcessStatus::Stopped => "STOPPED",
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(
            self,
            ProcessStatus::Starting | ProcessStatus::Healthy | ProcessStatus::Unhealthy
        )
    }
}

impl std::fmt::Display for ProcessStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for ProcessStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_uppercase().as_str() {
            "STARTING" => Ok(ProcessStatus::Starting),
            "HEALTHY" => Ok(ProcessStatus::Healthy),
            "UNHEALTHY" => Ok(ProcessStatus::Unhealthy),
            "CRASHED" => Ok(ProcessStatus::Crashed),
            "STOPPING" => Ok(ProcessStatus::Stopping),
            "STOPPED" => Ok(ProcessStatus::Stopped),
            _ => Err(format!("Invalid process status: {}", s)),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessState {
    pub app_id: Uuid,
    pub active_color: Color,
    pub pid: Option<i32>,
    pub port: u16,
    pub status: ProcessStatus,
    pub restart_count: u32,
    pub started_at: Option<DateTime<Utc>>,
    pub last_health_check: Option<DateTime<Utc>>,
}

impl ProcessState {
    pub fn new(app_id: Uuid, color: Color, port: u16) -> Self {
        Self {
            app_id,
            active_color: color,
            pid: None,
            port,
            status: ProcessStatus::Stopped,
            restart_count: 0,
            started_at: None,
            last_health_check: None,
        }
    }

    pub fn uptime(&self) -> Option<chrono::Duration> {
        self.started_at.map(|started| Utc::now() - started)
    }

    pub fn uptime_display(&self) -> String {
        match self.uptime() {
            Some(duration) => {
                let total_secs = duration.num_seconds();
                let days = total_secs / 86400;
                let hours = (total_secs % 86400) / 3600;
                let mins = (total_secs % 3600) / 60;

                if days > 0 {
                    format!("{}d {}h", days, hours)
                } else if hours > 0 {
                    format!("{}h {}m", hours, mins)
                } else {
                    format!("{}m", mins)
                }
            }
            None => "-".to_string(),
        }
    }
}

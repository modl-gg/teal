use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Color;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeploymentHistory {
    pub id: Uuid,
    pub app_id: Uuid,
    pub from_color: Color,
    pub to_color: Color,
    pub outcome: DeploymentOutcome,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub error_message: Option<String>,
}

impl DeploymentHistory {
    pub fn new(app_id: Uuid, from_color: Color, to_color: Color) -> Self {
        Self {
            id: Uuid::new_v4(),
            app_id,
            from_color,
            to_color,
            outcome: DeploymentOutcome::InProgress,
            started_at: Utc::now(),
            completed_at: None,
            error_message: None,
        }
    }

    pub fn mark_success(&mut self) {
        self.outcome = DeploymentOutcome::Success;
        self.completed_at = Some(Utc::now());
    }

    pub fn mark_failed(&mut self, error: String) {
        self.outcome = DeploymentOutcome::Failed;
        self.completed_at = Some(Utc::now());
        self.error_message = Some(error);
    }

    pub fn mark_rolled_back(&mut self, reason: String) {
        self.outcome = DeploymentOutcome::RolledBack;
        self.completed_at = Some(Utc::now());
        self.error_message = Some(reason);
    }

    pub fn duration(&self) -> Option<chrono::Duration> {
        self.completed_at.map(|completed| completed - self.started_at)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentOutcome {
    Success,
    Failed,
    RolledBack,
    InProgress,
}

impl DeploymentOutcome {
    pub fn as_str(&self) -> &'static str {
        match self {
            DeploymentOutcome::Success => "success",
            DeploymentOutcome::Failed => "failed",
            DeploymentOutcome::RolledBack => "rolled_back",
            DeploymentOutcome::InProgress => "in_progress",
        }
    }
}

impl std::fmt::Display for DeploymentOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for DeploymentOutcome {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "success" => Ok(DeploymentOutcome::Success),
            "failed" => Ok(DeploymentOutcome::Failed),
            "rolled_back" => Ok(DeploymentOutcome::RolledBack),
            "in_progress" => Ok(DeploymentOutcome::InProgress),
            _ => Err(format!("Invalid deployment outcome: {}", s)),
        }
    }
}

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use teal_core::config::NotificationEvent;

pub struct Notification {
    pub event: NotificationEvent,
    pub app_name: String,
    pub message: String,
    pub timestamp: DateTime<Utc>,
    pub details: Option<String>,
}

#[async_trait]
pub trait Notifier: Send + Sync {
    fn name(&self) -> &'static str;

    fn supports_event(&self, event: &NotificationEvent) -> bool;

    async fn send(&self, notification: &Notification) -> Result<(), NotifyError>;
}

#[derive(Debug, thiserror::Error)]
pub enum NotifyError {
    #[error("HTTP request failed: {0}")]
    HttpError(#[from] reqwest::Error),

    #[error("Notification failed: {0}")]
    Failed(String),
}

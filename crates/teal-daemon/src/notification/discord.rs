use super::{Notification, Notifier, NotifyError};
use async_trait::async_trait;
use serde::Serialize;
use teal_core::config::NotificationEvent;

pub struct DiscordNotifier {
    webhook_url: String,
    events: Vec<NotificationEvent>,
    client: reqwest::Client,
}

impl DiscordNotifier {
    pub fn new(webhook_url: String, events: Vec<NotificationEvent>) -> Self {
        Self {
            webhook_url,
            events,
            client: reqwest::Client::new(),
        }
    }
}

#[derive(Serialize)]
struct DiscordMessage {
    content: Option<String>,
    embeds: Vec<DiscordEmbed>,
}

#[derive(Serialize)]
struct DiscordEmbed {
    title: String,
    description: String,
    color: u32,
    fields: Vec<DiscordField>,
    timestamp: String,
}

#[derive(Serialize)]
struct DiscordField {
    name: String,
    value: String,
    inline: bool,
}

#[async_trait]
impl Notifier for DiscordNotifier {
    fn name(&self) -> &'static str {
        "discord"
    }

    fn supports_event(&self, event: &NotificationEvent) -> bool {
        self.events.contains(event)
    }

    async fn send(&self, notification: &Notification) -> Result<(), NotifyError> {
        let color = match notification.event {
            NotificationEvent::Crash => 0xFF0000,
            NotificationEvent::DeploymentFailure => 0xFF6600,
            NotificationEvent::DeploymentSuccess => 0x00FF00,
            NotificationEvent::HealthCheckFailure => 0xFFFF00,
        };

        let title = match notification.event {
            NotificationEvent::Crash => "Application Crashed",
            NotificationEvent::DeploymentFailure => "Deployment Failed",
            NotificationEvent::DeploymentSuccess => "Deployment Successful",
            NotificationEvent::HealthCheckFailure => "Health Check Failed",
        };

        let mut fields = vec![DiscordField {
            name: "Application".to_string(),
            value: notification.app_name.clone(),
            inline: true,
        }];

        if let Some(details) = &notification.details {
            fields.push(DiscordField {
                name: "Details".to_string(),
                value: details.clone(),
                inline: false,
            });
        }

        let message = DiscordMessage {
            content: None,
            embeds: vec![DiscordEmbed {
                title: title.to_string(),
                description: notification.message.clone(),
                color,
                fields,
                timestamp: notification.timestamp.to_rfc3339(),
            }],
        };

        let response = self
            .client
            .post(&self.webhook_url)
            .json(&message)
            .send()
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(NotifyError::Failed(format!(
                "Discord webhook returned {}: {}",
                status, body
            )));
        }

        tracing::info!(
            event = ?notification.event,
            app = %notification.app_name,
            "Discord notification sent"
        );

        Ok(())
    }
}

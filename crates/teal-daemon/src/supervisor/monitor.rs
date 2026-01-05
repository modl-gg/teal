use std::sync::Arc;
use std::time::Duration;
use teal_core::config::AppConfig;
use teal_core::db::Database;
use teal_core::models::{App, ProcessStatus};
use tokio::sync::mpsc;
use uuid::Uuid;

use super::adoption;
use super::MonitorEvent;

pub struct ProcessMonitor {
    app_id: Uuid,
    app_name: String,
    pid: i32,
    health_check_url: String,
    #[allow(dead_code)]
    timeout_seconds: u32,
    db: Arc<Database>,
    command_rx: mpsc::Receiver<MonitorCommand>,
    event_tx: mpsc::Sender<MonitorEvent>,
}

pub enum MonitorCommand {
    Stop,
    CheckNow,
}

impl ProcessMonitor {
    pub fn new(
        app: &App,
        config: &AppConfig,
        pid: i32,
        port: u16,
        db: Arc<Database>,
        command_rx: mpsc::Receiver<MonitorCommand>,
        event_tx: mpsc::Sender<MonitorEvent>,
    ) -> Self {
        let health_check_url = config
            .deployment
            .health_check_url
            .replace("{PORT}", &port.to_string());

        Self {
            app_id: app.id,
            app_name: app.name.clone(),
            pid,
            health_check_url,
            timeout_seconds: config.deployment.health_check_timeout_seconds,
            db,
            command_rx,
            event_tx,
        }
    }

    pub async fn run(mut self) {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();

        let mut health_interval = tokio::time::interval(Duration::from_secs(10));
        let mut pid_interval = tokio::time::interval(Duration::from_secs(5));
        let mut consecutive_failures = 0u32;
        let mut was_healthy = false;
        let mut reported_unhealthy = false;

        loop {
            tokio::select! {
                _ = pid_interval.tick() => {
                    // Check if process is still alive
                    if !adoption::is_process_alive(self.pid) {
                        tracing::warn!(
                            app = %self.app_name,
                            pid = self.pid,
                            "Process no longer alive, sending ProcessDied event"
                        );
                        let _ = self.event_tx.send(MonitorEvent::ProcessDied {
                            app_id: self.app_id,
                            pid: self.pid,
                        }).await;
                        break;
                    }
                }
                _ = health_interval.tick() => {
                    let healthy = self.check_health(&client).await;

                    if healthy {
                        // First time becoming healthy
                        if !was_healthy {
                            tracing::info!(
                                app = %self.app_name,
                                "First successful health check, marking as healthy"
                            );
                            let _ = self.event_tx.send(MonitorEvent::BecameHealthy {
                                app_id: self.app_id,
                            }).await;
                            was_healthy = true;
                        }

                        // Recovery from unhealthy state
                        if reported_unhealthy {
                            tracing::info!(
                                app = %self.app_name,
                                "Health check recovered after failures"
                            );
                            let _ = self.event_tx.send(MonitorEvent::HealthCheckRecovered {
                                app_id: self.app_id,
                            }).await;
                            reported_unhealthy = false;
                        }

                        consecutive_failures = 0;

                        // Update database
                        if let Err(e) = self.db.update_health_check(self.app_id, ProcessStatus::Healthy).await {
                            tracing::error!(error = %e, app = %self.app_name, "Failed to update health status");
                        }
                    } else {
                        consecutive_failures += 1;

                        tracing::debug!(
                            app = %self.app_name,
                            failures = consecutive_failures,
                            "Health check failed"
                        );

                        // Report unhealthy after 3 consecutive failures
                        if consecutive_failures >= 3 && !reported_unhealthy {
                            tracing::warn!(
                                app = %self.app_name,
                                failures = consecutive_failures,
                                "Health check failing repeatedly, marking as unhealthy"
                            );
                            let _ = self.event_tx.send(MonitorEvent::HealthCheckFailed {
                                app_id: self.app_id,
                                consecutive_failures,
                            }).await;
                            reported_unhealthy = true;

                            if let Err(e) = self.db.update_health_check(self.app_id, ProcessStatus::Unhealthy).await {
                                tracing::error!(error = %e, app = %self.app_name, "Failed to update health status");
                            }
                        }
                    }
                }
                Some(cmd) = self.command_rx.recv() => {
                    match cmd {
                        MonitorCommand::Stop => {
                            tracing::info!(app = %self.app_name, "Monitor received stop command");
                            break;
                        }
                        MonitorCommand::CheckNow => {
                            let healthy = self.check_health(&client).await;
                            let status = if healthy { ProcessStatus::Healthy } else { ProcessStatus::Unhealthy };
                            let _ = self.db.update_health_check(self.app_id, status).await;
                        }
                    }
                }
            }
        }

        tracing::debug!(app = %self.app_name, "Monitor loop exiting");
    }

    async fn check_health(&self, client: &reqwest::Client) -> bool {
        match client.get(&self.health_check_url).send().await {
            Ok(resp) => resp.status().is_success(),
            Err(e) => {
                tracing::debug!(
                    app = %self.app_name,
                    url = %self.health_check_url,
                    error = %e,
                    "Health check request failed"
                );
                false
            }
        }
    }
}

pub async fn wait_for_healthy(
    health_check_url: &str,
    timeout_seconds: u32,
) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_seconds as u64);
    let mut interval = tokio::time::interval(Duration::from_secs(2));

    while tokio::time::Instant::now() < deadline {
        interval.tick().await;

        match client.get(health_check_url).send().await {
            Ok(resp) if resp.status().is_success() => {
                tracing::info!(url = %health_check_url, "Health check passed");
                return Ok(());
            }
            Ok(resp) => {
                tracing::debug!(url = %health_check_url, status = %resp.status(), "Health check returned non-success");
            }
            Err(e) => {
                tracing::debug!(url = %health_check_url, error = %e, "Health check request failed");
            }
        }
    }

    Err(format!(
        "Health check did not pass within {} seconds",
        timeout_seconds
    ))
}

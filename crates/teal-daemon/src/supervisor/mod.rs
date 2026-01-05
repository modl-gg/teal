mod adoption;
pub mod manager;
pub mod monitor;

pub use manager::{is_alive, spawn_process, stop_process};
pub use monitor::MonitorCommand;

use anyhow::Result;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use teal_core::config::{AppConfig, GlobalConfig, NotificationEvent, RestartPolicy};
use teal_core::db::Database;
use teal_core::ipc::{AppStatusInfo, ErrorCode, Request, Response, ResponseData};
use teal_core::models::{App, Color, ProcessState, ProcessStatus};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::notification::{DiscordNotifier, Notification, Notifier};

pub struct SupervisorCommand {
    pub request: Request,
    pub response_tx: oneshot::Sender<Response>,
}

/// Events sent from ProcessMonitor back to Supervisor
#[derive(Debug)]
pub enum MonitorEvent {
    ProcessDied { app_id: Uuid, pid: i32 },
    BecameHealthy { app_id: Uuid },
    HealthCheckFailed { app_id: Uuid, consecutive_failures: u32 },
    HealthCheckRecovered { app_id: Uuid },
}

/// Tracks restart attempts for backoff logic
#[derive(Debug, Default)]
struct RestartTracker {
    attempts: u32,
    last_restart: Option<Instant>,
}

pub struct Supervisor {
    db: Arc<Database>,
    config: Arc<GlobalConfig>,
    command_rx: mpsc::Receiver<SupervisorCommand>,
    shutdown_rx: broadcast::Receiver<()>,
    processes: HashMap<Uuid, ProcessHandle>,
    event_tx: mpsc::Sender<MonitorEvent>,
    event_rx: mpsc::Receiver<MonitorEvent>,
    notifiers: Vec<Box<dyn Notifier + Send + Sync>>,
}

struct ProcessHandle {
    app: App,
    app_config: AppConfig,
    state: ProcessState,
    monitor_tx: Option<mpsc::Sender<MonitorCommand>>,
    monitor_handle: Option<JoinHandle<()>>,
    restart_tracker: RestartTracker,
}

impl Supervisor {
    pub fn new(
        db: Arc<Database>,
        config: Arc<GlobalConfig>,
        command_rx: mpsc::Receiver<SupervisorCommand>,
        shutdown_rx: broadcast::Receiver<()>,
    ) -> Self {
        let (event_tx, event_rx) = mpsc::channel(100);
        let notifiers = Self::build_notifiers(&config);

        Self {
            db,
            config,
            command_rx,
            shutdown_rx,
            processes: HashMap::new(),
            event_tx,
            event_rx,
            notifiers,
        }
    }

    fn build_notifiers(config: &GlobalConfig) -> Vec<Box<dyn Notifier + Send + Sync>> {
        let mut notifiers: Vec<Box<dyn Notifier + Send + Sync>> = Vec::new();

        if config.notifications.enabled {
            for discord in &config.notifications.discord {
                tracing::info!(
                    webhook = %discord.webhook_url.chars().take(50).collect::<String>(),
                    events = ?discord.events,
                    "Registered Discord notifier"
                );
                notifiers.push(Box::new(DiscordNotifier::new(
                    discord.webhook_url.clone(),
                    discord.events.clone(),
                )));
            }
        }

        notifiers
    }

    pub async fn run(mut self) -> Result<()> {
        self.adopt_existing_processes().await?;

        loop {
            tokio::select! {
                Some(command) = self.command_rx.recv() => {
                    let response = self.handle_command(command.request).await;
                    let _ = command.response_tx.send(response);
                }
                Some(event) = self.event_rx.recv() => {
                    self.handle_monitor_event(event).await;
                }
                _ = self.shutdown_rx.recv() => {
                    tracing::info!("Supervisor shutting down");
                    self.stop_all_monitors().await;
                    break;
                }
            }
        }

        Ok(())
    }

    async fn handle_monitor_event(&mut self, event: MonitorEvent) {
        match event {
            MonitorEvent::ProcessDied { app_id, pid } => {
                self.handle_process_death(app_id, pid).await;
            }
            MonitorEvent::BecameHealthy { app_id } => {
                self.handle_became_healthy(app_id).await;
            }
            MonitorEvent::HealthCheckFailed { app_id, consecutive_failures } => {
                self.handle_health_failure(app_id, consecutive_failures).await;
            }
            MonitorEvent::HealthCheckRecovered { app_id } => {
                self.handle_health_recovered(app_id).await;
            }
        }
    }

    async fn handle_process_death(&mut self, app_id: Uuid, pid: i32) {
        // Extract all needed data first to avoid borrow conflicts
        let (app_name, report_errors, restart_policy, max_retries, delay_ms, current_attempts) = {
            let handle = match self.processes.get_mut(&app_id) {
                Some(h) => h,
                None => return,
            };

            let app_name = handle.app.name.clone();

            tracing::warn!(
                app = %app_name,
                pid = pid,
                "Process died unexpectedly"
            );

            // Update state
            handle.state.pid = None;
            handle.state.status = ProcessStatus::Crashed;
            handle.monitor_tx = None;
            handle.monitor_handle = None;

            if let Err(e) = self.db.save_process_state(&handle.state).await {
                tracing::error!(error = %e, "Failed to save process state");
            }

            (
                app_name,
                handle.app_config.resilience.report_errors,
                handle.app_config.resilience.restart_policy,
                handle.app_config.resilience.max_retries,
                handle.app_config.resilience.restart_delay_ms,
                handle.restart_tracker.attempts,
            )
        };

        // Send crash notification if enabled (outside the borrow scope)
        if report_errors {
            self.send_notification(
                NotificationEvent::Crash,
                &app_name,
                format!("Process (PID {}) crashed unexpectedly", pid),
            ).await;
        }

        // Check restart policy
        let should_restart = match restart_policy {
            RestartPolicy::Always => true,
            RestartPolicy::OnFailure => true,
            RestartPolicy::No => false,
        };

        if !should_restart {
            tracing::info!(app = %app_name, policy = ?restart_policy, "Restart policy prevents restart");
            return;
        }

        // Check max retries
        if current_attempts >= max_retries {
            tracing::error!(
                app = %app_name,
                attempts = current_attempts,
                max = max_retries,
                "Max restart attempts reached, not restarting"
            );
            return;
        }

        // Update restart tracker (need to borrow again)
        {
            let handle = match self.processes.get_mut(&app_id) {
                Some(h) => h,
                None => return,
            };

            handle.restart_tracker.attempts += 1;
            handle.restart_tracker.last_restart = Some(Instant::now());
            handle.state.restart_count += 1;
        }

        if let Err(e) = self.db.increment_restart_count(app_id).await {
            tracing::error!(error = %e, "Failed to increment restart count");
        }

        tracing::info!(
            app = %app_name,
            attempt = current_attempts + 1,
            max = max_retries,
            delay_ms = delay_ms,
            "Scheduling restart"
        );

        // Wait before restart
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;

        // Restart the process
        self.restart_process_internal(app_id).await;
    }

    async fn restart_process_internal(&mut self, app_id: Uuid) {
        let handle = match self.processes.get_mut(&app_id) {
            Some(h) => h,
            None => return,
        };

        let app_name = handle.app.name.clone();

        match manager::spawn_process(&handle.app, &handle.app_config, &handle.state).await {
            Ok(pid) => {
                handle.state.pid = Some(pid);
                handle.state.status = ProcessStatus::Starting;
                handle.state.started_at = Some(chrono::Utc::now());

                if let Err(e) = self.db.save_process_state(&handle.state).await {
                    tracing::error!(error = %e, "Failed to save process state");
                }

                tracing::info!(app = %app_name, pid = pid, "Process restarted");

                // Start monitor for new process
                self.start_monitor_for_process(app_id, pid);
            }
            Err(e) => {
                tracing::error!(app = %app_name, error = %e, "Restart failed");
            }
        }
    }

    async fn handle_became_healthy(&mut self, app_id: Uuid) {
        let handle = match self.processes.get_mut(&app_id) {
            Some(h) => h,
            None => return,
        };

        tracing::info!(app = %handle.app.name, "Process became healthy");

        handle.state.status = ProcessStatus::Healthy;
        // Reset restart tracker on successful health
        handle.restart_tracker.attempts = 0;

        if let Err(e) = self.db.save_process_state(&handle.state).await {
            tracing::error!(error = %e, "Failed to save process state");
        }
    }

    async fn handle_health_failure(&mut self, app_id: Uuid, consecutive_failures: u32) {
        let handle = match self.processes.get_mut(&app_id) {
            Some(h) => h,
            None => return,
        };

        let app_name = handle.app.name.clone();

        tracing::warn!(
            app = %app_name,
            failures = consecutive_failures,
            "Health check failing"
        );

        handle.state.status = ProcessStatus::Unhealthy;

        if let Err(e) = self.db.save_process_state(&handle.state).await {
            tracing::error!(error = %e, "Failed to save process state");
        }

        // Send notification if enabled
        if handle.app_config.resilience.report_errors {
            self.send_notification(
                NotificationEvent::HealthCheckFailure,
                &app_name,
                format!("Health check failed {} consecutive times", consecutive_failures),
            ).await;
        }
    }

    async fn handle_health_recovered(&mut self, app_id: Uuid) {
        let handle = match self.processes.get_mut(&app_id) {
            Some(h) => h,
            None => return,
        };

        tracing::info!(app = %handle.app.name, "Health check recovered");

        handle.state.status = ProcessStatus::Healthy;

        if let Err(e) = self.db.save_process_state(&handle.state).await {
            tracing::error!(error = %e, "Failed to save process state");
        }
    }

    async fn send_notification(&self, event: NotificationEvent, app_name: &str, message: String) {
        let notification = Notification {
            event: event.clone(),
            app_name: app_name.to_string(),
            message,
            timestamp: chrono::Utc::now(),
            details: None,
        };

        for notifier in &self.notifiers {
            if notifier.supports_event(&event) {
                if let Err(e) = notifier.send(&notification).await {
                    tracing::error!(
                        notifier = notifier.name(),
                        error = %e,
                        "Failed to send notification"
                    );
                }
            }
        }
    }

    fn start_monitor_for_process(&mut self, app_id: Uuid, pid: i32) {
        let handle = match self.processes.get_mut(&app_id) {
            Some(h) => h,
            None => return,
        };

        let (monitor_cmd_tx, monitor_cmd_rx) = mpsc::channel(10);

        let monitor = monitor::ProcessMonitor::new(
            &handle.app,
            &handle.app_config,
            pid,
            handle.state.port,
            self.db.clone(),
            monitor_cmd_rx,
            self.event_tx.clone(),
        );

        let app_name = handle.app.name.clone();
        let monitor_handle = tokio::spawn(async move {
            tracing::debug!(app = %app_name, "Monitor task started");
            monitor.run().await;
            tracing::debug!(app = %app_name, "Monitor task ended");
        });

        handle.monitor_tx = Some(monitor_cmd_tx);
        handle.monitor_handle = Some(monitor_handle);
    }

    async fn stop_monitor_for_process(&mut self, app_id: Uuid) {
        let handle = match self.processes.get_mut(&app_id) {
            Some(h) => h,
            None => return,
        };

        if let Some(tx) = handle.monitor_tx.take() {
            let _ = tx.send(MonitorCommand::Stop).await;
        }

        if let Some(jh) = handle.monitor_handle.take() {
            // Give monitor time to exit gracefully
            let _ = tokio::time::timeout(Duration::from_secs(2), jh).await;
        }
    }

    async fn stop_all_monitors(&mut self) {
        let app_ids: Vec<Uuid> = self.processes.keys().copied().collect();
        for app_id in app_ids {
            self.stop_monitor_for_process(app_id).await;
        }
    }

    async fn adopt_existing_processes(&mut self) -> Result<()> {
        let apps = self.db.get_all_apps().await?;

        for app in apps {
            if let Some(state) = self.db.get_process_state(app.id).await? {
                let config_path = Path::new(&app.config_path);
                if let Ok(app_config) = AppConfig::load(config_path) {
                    let adopted = if let Some(pid) = state.pid {
                        adoption::is_process_alive(pid)
                    } else {
                        false
                    };

                    let state = if adopted {
                        tracing::info!(app = %app.name, pid = ?state.pid, "Adopted running process");
                        state
                    } else if state.status.is_running() {
                        tracing::warn!(app = %app.name, "Process no longer running, marking as stopped");
                        let mut new_state = state.clone();
                        new_state.status = ProcessStatus::Stopped;
                        new_state.pid = None;
                        self.db.save_process_state(&new_state).await?;
                        new_state
                    } else {
                        state
                    };

                    let app_id = app.id;
                    let pid = state.pid;
                    let was_adopted = adopted;

                    self.processes.insert(
                        app.id,
                        ProcessHandle {
                            app,
                            app_config,
                            state,
                            monitor_tx: None,
                            monitor_handle: None,
                            restart_tracker: RestartTracker::default(),
                        },
                    );

                    // Start monitor for adopted running process
                    if was_adopted {
                        if let Some(p) = pid {
                            self.start_monitor_for_process(app_id, p);
                        }
                    }
                }
            }
        }

        Ok(())
    }

    async fn handle_command(&mut self, request: Request) -> Response {
        match request {
            Request::Ping => Response::success(ResponseData::Pong {
                version: env!("CARGO_PKG_VERSION").to_string(),
            }),

            Request::GetAppList => {
                let apps = self.get_app_list().await;
                Response::success(ResponseData::AppList(apps))
            }

            Request::GetAppStatus { app_name } => {
                match self.get_app_status(&app_name).await {
                    Some(status) => Response::success(ResponseData::AppStatus(status)),
                    None => Response::error(ErrorCode::AppNotFound, format!("App not found: {}", app_name)),
                }
            }

            Request::RegisterApp { config_path } => {
                self.register_app(&config_path).await
            }

            Request::UnregisterApp { app_name } => {
                self.unregister_app(&app_name).await
            }

            Request::StartApp { app_name } => {
                self.start_app(&app_name).await
            }

            Request::StopApp { app_name } => {
                self.stop_app(&app_name).await
            }

            Request::RestartApp { app_name } => {
                self.restart_app(&app_name).await
            }

            Request::Redeploy { app_name } => {
                self.redeploy_app(&app_name).await
            }

            Request::ReloadAppConfig { app_name } => {
                self.reload_app_config(&app_name).await
            }
        }
    }

    fn find_app_id_by_name(&self, name: &str) -> Option<Uuid> {
        self.processes
            .values()
            .find(|h| h.app.name == name)
            .map(|h| h.app.id)
    }

    async fn get_app_list(&self) -> Vec<AppStatusInfo> {
        self.processes
            .values()
            .map(|handle| AppStatusInfo {
                name: handle.app.name.clone(),
                active_color: handle.state.active_color.to_string(),
                port: handle.state.port,
                pid: handle.state.pid,
                status: handle.state.status.to_string(),
                restart_count: handle.state.restart_count,
                uptime: handle.state.uptime_display(),
            })
            .collect()
    }

    async fn get_app_status(&self, name: &str) -> Option<AppStatusInfo> {
        self.processes.values().find(|h| h.app.name == name).map(|handle| {
            AppStatusInfo {
                name: handle.app.name.clone(),
                active_color: handle.state.active_color.to_string(),
                port: handle.state.port,
                pid: handle.state.pid,
                status: handle.state.status.to_string(),
                restart_count: handle.state.restart_count,
                uptime: handle.state.uptime_display(),
            }
        })
    }

    async fn register_app(&mut self, config_path: &str) -> Response {
        let path = Path::new(config_path);

        let app_config = match AppConfig::load(path) {
            Ok(c) => c,
            Err(e) => {
                return Response::error(ErrorCode::InvalidConfig, e.to_string());
            }
        };

        let app_name = app_config.app.name.clone();

        if self.processes.values().any(|h| h.app.name == app_name) {
            return Response::error(
                ErrorCode::AppAlreadyExists,
                format!("App already registered: {}", app_name),
            );
        }

        let app = App::new(app_name.clone(), config_path.to_string());

        if let Err(e) = self.db.register_app(&app).await {
            return Response::error(ErrorCode::InternalError, e.to_string());
        }

        let initial_color = Color::Blue;
        let port = app_config.port_for_color(initial_color);
        let state = ProcessState::new(app.id, initial_color, port);

        if let Err(e) = self.db.save_process_state(&state).await {
            return Response::error(ErrorCode::InternalError, e.to_string());
        }

        self.processes.insert(
            app.id,
            ProcessHandle {
                app,
                app_config,
                state,
                monitor_tx: None,
                monitor_handle: None,
                restart_tracker: RestartTracker::default(),
            },
        );

        tracing::info!(app = %app_name, "App registered");
        Response::ok()
    }

    async fn unregister_app(&mut self, name: &str) -> Response {
        let app_id = match self.find_app_id_by_name(name) {
            Some(id) => id,
            None => return Response::error(ErrorCode::AppNotFound, format!("App not found: {}", name)),
        };

        if let Some(handle) = self.processes.get(&app_id) {
            if handle.state.status.is_running() {
                return Response::error(
                    ErrorCode::ProcessError,
                    "Cannot unregister running app. Stop it first.",
                );
            }
        }

        if let Err(e) = self.db.unregister_app(name).await {
            return Response::error(ErrorCode::InternalError, e.to_string());
        }

        self.processes.remove(&app_id);
        tracing::info!(app = name, "App unregistered");
        Response::ok()
    }

    async fn start_app(&mut self, name: &str) -> Response {
        let app_id = match self.find_app_id_by_name(name) {
            Some(id) => id,
            None => return Response::error(ErrorCode::AppNotFound, format!("App not found: {}", name)),
        };

        let handle = match self.processes.get_mut(&app_id) {
            Some(h) => h,
            None => return Response::error(ErrorCode::InternalError, "Process handle disappeared"),
        };

        if handle.state.status.is_running() {
            return Response::error(ErrorCode::ProcessError, "App is already running");
        }

        match manager::spawn_process(&handle.app, &handle.app_config, &handle.state).await {
            Ok(pid) => {
                handle.state.pid = Some(pid);
                handle.state.status = ProcessStatus::Starting;
                handle.state.started_at = Some(chrono::Utc::now());
                handle.restart_tracker = RestartTracker::default(); // Reset on manual start

                if let Err(e) = self.db.save_process_state(&handle.state).await {
                    tracing::error!(error = %e, "Failed to save process state");
                }

                tracing::info!(app = name, pid = pid, "App started");

                // Start monitoring for this process
                self.start_monitor_for_process(app_id, pid);

                Response::ok()
            }
            Err(e) => Response::error(ErrorCode::ProcessError, e.to_string()),
        }
    }

    async fn stop_app(&mut self, name: &str) -> Response {
        let app_id = match self.find_app_id_by_name(name) {
            Some(id) => id,
            None => return Response::error(ErrorCode::AppNotFound, format!("App not found: {}", name)),
        };

        // Stop monitor first
        self.stop_monitor_for_process(app_id).await;

        let handle = match self.processes.get_mut(&app_id) {
            Some(h) => h,
            None => return Response::error(ErrorCode::InternalError, "Process handle disappeared"),
        };

        if !handle.state.status.is_running() {
            return Response::error(ErrorCode::ProcessError, "App is not running");
        }

        if let Some(pid) = handle.state.pid {
            let signal = &handle.app_config.deployment.stop_signal;
            if let Err(e) = manager::stop_process(pid, signal) {
                return Response::error(ErrorCode::ProcessError, e.to_string());
            }
        }

        handle.state.pid = None;
        handle.state.status = ProcessStatus::Stopped;
        handle.state.started_at = None;

        if let Err(e) = self.db.save_process_state(&handle.state).await {
            tracing::error!(error = %e, "Failed to save process state");
        }

        tracing::info!(app = name, "App stopped");
        Response::ok()
    }

    async fn restart_app(&mut self, name: &str) -> Response {
        let stop_result = self.stop_app(name).await;
        if let Response::Error { .. } = stop_result {
            if !matches!(stop_result, Response::Error { code: ErrorCode::ProcessError, .. }) {
                return stop_result;
            }
        }

        self.start_app(name).await
    }

    async fn redeploy_app(&mut self, name: &str) -> Response {
        use crate::deployment;

        let app_id = match self.find_app_id_by_name(name) {
            Some(id) => id,
            None => return Response::error(ErrorCode::AppNotFound, format!("App not found: {}", name)),
        };

        // Stop monitor for old process
        self.stop_monitor_for_process(app_id).await;

        let (app, app_config, state) = match self.processes.get(&app_id) {
            Some(h) => (h.app.clone(), h.app_config.clone(), h.state.clone()),
            None => return Response::error(ErrorCode::InternalError, "Process handle disappeared"),
        };

        match deployment::execute_blue_green(&app, &app_config, &state, self.db.as_ref()).await {
            Ok(new_state) => {
                let new_pid = new_state.pid;

                if let Some(handle) = self.processes.get_mut(&app_id) {
                    handle.state = new_state;
                    handle.restart_tracker = RestartTracker::default();
                }

                // Start monitor for new process
                if let Some(pid) = new_pid {
                    self.start_monitor_for_process(app_id, pid);
                }

                Response::ok()
            }
            Err(e) => {
                // Send deployment failure notification
                self.send_notification(
                    NotificationEvent::DeploymentFailure,
                    &app.name,
                    e.to_string(),
                ).await;

                Response::error(ErrorCode::ProcessError, e.to_string())
            }
        }
    }

    async fn reload_app_config(&mut self, name: &str) -> Response {
        let app_id = match self.find_app_id_by_name(name) {
            Some(id) => id,
            None => return Response::error(ErrorCode::AppNotFound, format!("App not found: {}", name)),
        };

        let handle = match self.processes.get_mut(&app_id) {
            Some(h) => h,
            None => return Response::error(ErrorCode::InternalError, "Process handle disappeared"),
        };

        let config_path = Path::new(&handle.app.config_path);

        match AppConfig::load(config_path) {
            Ok(new_config) => {
                handle.app_config = new_config;
                tracing::info!(app = name, "Config reloaded");
                Response::ok()
            }
            Err(e) => Response::error(ErrorCode::InvalidConfig, e.to_string()),
        }
    }
}

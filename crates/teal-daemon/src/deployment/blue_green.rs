use anyhow::Result;
use std::path::Path;
use teal_core::config::AppConfig;
use teal_core::db::Database;
use teal_core::error::DeploymentError;
use teal_core::models::{App, Color, DeploymentHistory, ProcessState, ProcessStatus};

use crate::proxy::{NginxProxy, Proxy, UpstreamConfig};
use crate::supervisor::{manager, monitor};

pub async fn execute_blue_green(
    app: &App,
    config: &AppConfig,
    current_state: &ProcessState,
    db: &Database,
) -> Result<ProcessState> {
    let from_color = current_state.active_color;
    let to_color = from_color.opposite();

    tracing::info!(
        app = %app.name,
        from = %from_color,
        to = %to_color,
        "Starting blue/green deployment"
    );

    let mut deployment = DeploymentHistory::new(app.id, from_color, to_color);
    db.save_deployment(&deployment).await?;

    let config_dir = Path::new(&app.config_path)
        .parent()
        .ok_or_else(|| DeploymentError::ArtifactCopyFailed("Invalid config path".into()))?;

    let original_dir = config_dir.join(&config.paths.original);
    let target_dir = config_dir.join(to_color.as_str());

    prepare_target_directory(&target_dir).await?;

    copy_artifacts(&original_dir, &target_dir).await?;

    let new_port = config.port_for_color(to_color);

    let mut new_state = ProcessState::new(app.id, to_color, new_port);

    match manager::spawn_process(app, config, &new_state).await {
        Ok(pid) => {
            new_state.pid = Some(pid);
            new_state.status = ProcessStatus::Starting;
            new_state.started_at = Some(chrono::Utc::now());
            tracing::info!(app = %app.name, pid = pid, color = %to_color, "New process spawned");
        }
        Err(e) => {
            deployment.mark_failed(e.to_string());
            db.save_deployment(&deployment).await?;
            return Err(e.into());
        }
    }

    let health_url = config
        .deployment
        .health_check_url
        .replace("{PORT}", &new_port.to_string());

    match monitor::wait_for_healthy(&health_url, config.deployment.health_check_timeout_seconds).await {
        Ok(()) => {
            new_state.status = ProcessStatus::Healthy;
            tracing::info!(app = %app.name, "Health check passed");
        }
        Err(e) => {
            tracing::error!(app = %app.name, error = %e, "Health check failed");

            if let Some(pid) = new_state.pid {
                let _ = manager::stop_process(pid, &config.deployment.stop_signal);
            }

            deployment.mark_failed(e.clone());
            db.save_deployment(&deployment).await?;

            return Err(DeploymentError::HealthCheckFailed {
                attempts: config.deployment.health_check_timeout_seconds / 2,
            }
            .into());
        }
    }

    let proxy = NginxProxy::new(NginxProxy::default_config_dir());

    let upstream_config = UpstreamConfig {
        app_name: app.name.clone(),
        domain: config.proxy.domain.clone(),
        backend_port: new_port,
    };

    proxy.configure_upstream(&upstream_config).await?;

    if let Err(e) = proxy.validate_config().await {
        tracing::error!(app = %app.name, error = %e, "Nginx config validation failed");

        if let Some(pid) = new_state.pid {
            let _ = manager::stop_process(pid, &config.deployment.stop_signal);
        }

        deployment.mark_failed(e.to_string());
        db.save_deployment(&deployment).await?;

        return Err(e.into());
    }

    proxy.reload().await?;

    tracing::info!(app = %app.name, "Traffic switched to new deployment");

    if let Some(old_pid) = current_state.pid {
        if manager::is_alive(old_pid) {
            tracing::info!(app = %app.name, pid = old_pid, "Stopping old process");
            let _ = manager::stop_process(old_pid, &config.deployment.stop_signal);
        }
    }

    db.save_process_state(&new_state).await?;

    deployment.mark_success();
    db.save_deployment(&deployment).await?;

    tracing::info!(
        app = %app.name,
        from = %from_color,
        to = %to_color,
        "Blue/green deployment completed successfully"
    );

    Ok(new_state)
}

async fn prepare_target_directory(target_dir: &Path) -> Result<(), DeploymentError> {
    if target_dir.exists() {
        std::fs::remove_dir_all(target_dir).map_err(|e| {
            DeploymentError::ArtifactCopyFailed(format!("Failed to clean target directory: {}", e))
        })?;
    }

    std::fs::create_dir_all(target_dir).map_err(|e| {
        DeploymentError::ArtifactCopyFailed(format!("Failed to create target directory: {}", e))
    })?;

    Ok(())
}

async fn copy_artifacts(source: &Path, target: &Path) -> Result<(), DeploymentError> {
    if !source.exists() {
        return Err(DeploymentError::ArtifactCopyFailed(format!(
            "Source directory does not exist: {:?}",
            source
        )));
    }

    copy_dir_recursive(source, target).map_err(|e| {
        DeploymentError::ArtifactCopyFailed(format!("Failed to copy artifacts: {}", e))
    })?;

    tracing::info!(source = ?source, target = ?target, "Artifacts copied");
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;

    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if ty.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }

    Ok(())
}

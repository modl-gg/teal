#![cfg(unix)]

use super::{Runner, RunnerContext, SpawnedProcess};
use async_trait::async_trait;
use nix::sys::signal::{kill, Signal};
use nix::unistd::Pid;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use teal_core::error::ProcessError;

pub struct JavaRunner;

impl JavaRunner {
    pub fn new() -> Self {
        Self
    }
}

impl Default for JavaRunner {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Runner for JavaRunner {
    fn name(&self) -> &'static str {
        "java"
    }

    async fn spawn(
        &self,
        command: &str,
        context: &RunnerContext,
    ) -> Result<SpawnedProcess, ProcessError> {
        let command = command.replace("{PORT}", &context.port.to_string());

        let parts: Vec<&str> = command.split_whitespace().collect();
        if parts.is_empty() {
            return Err(ProcessError::SpawnFailed("Empty command".into()));
        }

        let (cmd, args) = (parts[0], &parts[1..]);

        if let Some(parent) = context.stdout_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| ProcessError::SpawnFailed(format!("Failed to create log dir: {}", e)))?;
        }

        let stdout = std::fs::File::create(&context.stdout_path)
            .map_err(|e| ProcessError::SpawnFailed(format!("Failed to create stdout: {}", e)))?;
        let stderr = std::fs::File::create(&context.stderr_path)
            .map_err(|e| ProcessError::SpawnFailed(format!("Failed to create stderr: {}", e)))?;

        let mut cmd_builder = Command::new(cmd);
        cmd_builder
            .args(args)
            .current_dir(&context.working_dir)
            .envs(&context.env_vars)
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(stderr));

        let child = unsafe {
            cmd_builder
                .pre_exec(|| {
                    nix::unistd::setsid()
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
                    Ok(())
                })
                .spawn()
                .map_err(|e| ProcessError::SpawnFailed(e.to_string()))?
        };

        let pid = child.id() as i32;
        tracing::info!(runner = "java", pid = pid, command = %command, "Process spawned");

        Ok(SpawnedProcess {
            pid,
            port: context.port,
        })
    }

    async fn stop(&self, pid: i32, signal: &str) -> Result<(), ProcessError> {
        let sig = match signal.to_uppercase().as_str() {
            "SIGTERM" | "TERM" => Signal::SIGTERM,
            "SIGKILL" | "KILL" => Signal::SIGKILL,
            "SIGINT" | "INT" => Signal::SIGINT,
            _ => Signal::SIGTERM,
        };

        kill(Pid::from_raw(pid), sig).map_err(|e| ProcessError::SignalFailed {
            pid,
            signal: signal.to_string(),
            reason: e.to_string(),
        })?;

        Ok(())
    }

    fn is_alive(&self, pid: i32) -> bool {
        kill(Pid::from_raw(pid), None).is_ok()
    }
}

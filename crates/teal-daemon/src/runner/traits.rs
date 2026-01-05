use async_trait::async_trait;
use std::collections::HashMap;
use std::path::PathBuf;
use teal_core::error::ProcessError;

pub struct SpawnedProcess {
    pub pid: i32,
    pub port: u16,
}

pub struct RunnerContext {
    pub working_dir: PathBuf,
    pub port: u16,
    pub run_as_user: String,
    pub stdout_path: PathBuf,
    pub stderr_path: PathBuf,
    pub env_vars: HashMap<String, String>,
}

#[async_trait]
pub trait Runner: Send + Sync {
    fn name(&self) -> &'static str;

    async fn spawn(
        &self,
        command: &str,
        context: &RunnerContext,
    ) -> Result<SpawnedProcess, ProcessError>;

    async fn stop(&self, pid: i32, signal: &str) -> Result<(), ProcessError>;

    fn is_alive(&self, pid: i32) -> bool;
}

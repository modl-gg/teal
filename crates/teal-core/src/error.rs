use thiserror::Error;

#[derive(Error, Debug)]
pub enum TealError {
    #[error("Configuration error: {0}")]
    Config(#[from] ConfigError),

    #[error("Database error: {0}")]
    Database(#[from] DatabaseError),

    #[error("IPC error: {0}")]
    Ipc(#[from] IpcError),

    #[error("Process error: {0}")]
    Process(#[from] ProcessError),

    #[error("Deployment error: {0}")]
    Deployment(#[from] DeploymentError),
}

#[derive(Error, Debug)]
pub enum ConfigError {
    #[error("Failed to read config file: {0}")]
    ReadError(#[from] std::io::Error),

    #[error("Failed to parse config: {0}")]
    ParseError(#[from] toml::de::Error),

    #[error("Failed to serialize config: {0}")]
    SerializeError(#[from] toml::ser::Error),

    #[error("Invalid configuration: {0}")]
    Invalid(String),
}

#[derive(Error, Debug)]
pub enum DatabaseError {
    #[error("SQLx error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("Migration error: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error("App not found: {0}")]
    AppNotFound(String),

    #[error("App already exists: {0}")]
    AppAlreadyExists(String),
}

#[derive(Error, Debug)]
pub enum IpcError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Connection refused - is the daemon running?")]
    ConnectionRefused,

    #[error("Protocol error: {0}")]
    Protocol(String),

    #[error("Timeout waiting for response")]
    Timeout,
}

#[derive(Error, Debug)]
pub enum ProcessError {
    #[error("Failed to spawn process: {0}")]
    SpawnFailed(String),

    #[error("Process {pid} not found")]
    NotFound { pid: i32 },

    #[error("Failed to send signal {signal} to process {pid}: {reason}")]
    SignalFailed {
        pid: i32,
        signal: String,
        reason: String,
    },

    #[error("Failed to drop privileges to user {user}: {reason}")]
    PrivilegeDropFailed { user: String, reason: String },

    #[error("User not found: {0}")]
    UserNotFound(String),
}

#[derive(Error, Debug)]
pub enum DeploymentError {
    #[error("Deployment already in progress for app: {0}")]
    AlreadyInProgress(String),

    #[error("Health check failed after {attempts} attempts")]
    HealthCheckFailed { attempts: u32 },

    #[error("Failed to copy artifacts: {0}")]
    ArtifactCopyFailed(String),

    #[error("Proxy configuration failed: {0}")]
    ProxyConfigFailed(String),

    #[error("Rollback required: {0}")]
    RollbackRequired(String),
}

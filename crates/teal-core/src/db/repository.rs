use crate::error::DatabaseError;
use crate::models::{App, Color, DeploymentHistory, DeploymentOutcome, ProcessState, ProcessStatus};
use chrono::{DateTime, Utc};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Pool, Sqlite};
use std::path::Path;
use std::str::FromStr;
use uuid::Uuid;

#[derive(Clone)]
pub struct Database {
    pool: Pool<Sqlite>,
}

impl Database {
    pub async fn connect(path: &Path) -> Result<Self, DatabaseError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }

        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(std::time::Duration::from_secs(30));

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .acquire_timeout(std::time::Duration::from_secs(10))
            .connect_with(options)
            .await?;

        let db = Self { pool };
        db.run_migrations().await?;
        Ok(db)
    }

    async fn run_migrations(&self) -> Result<(), DatabaseError> {
        sqlx::query("PRAGMA foreign_keys = ON")
            .execute(&self.pool)
            .await?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS apps (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                config_path TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS process_states (
                app_id TEXT PRIMARY KEY REFERENCES apps(id) ON DELETE CASCADE,
                active_color TEXT NOT NULL CHECK(active_color IN ('blue', 'green')),
                pid INTEGER,
                port INTEGER NOT NULL,
                status TEXT NOT NULL,
                restart_count INTEGER NOT NULL DEFAULT 0,
                started_at TEXT,
                last_health_check TEXT
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS deployment_history (
                id TEXT PRIMARY KEY,
                app_id TEXT NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
                from_color TEXT NOT NULL,
                to_color TEXT NOT NULL,
                outcome TEXT NOT NULL,
                started_at TEXT NOT NULL,
                completed_at TEXT,
                error_message TEXT
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_deployment_history_app_id
            ON deployment_history(app_id)
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_deployment_history_started_at
            ON deployment_history(started_at DESC)
            "#,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn register_app(&self, app: &App) -> Result<(), DatabaseError> {
        // Use INSERT OR IGNORE + check to avoid TOCTOU race
        let result = sqlx::query(
            r#"
            INSERT OR IGNORE INTO apps (id, name, config_path, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?)
            "#,
        )
        .bind(app.id.to_string())
        .bind(&app.name)
        .bind(&app.config_path)
        .bind(app.created_at.to_rfc3339())
        .bind(app.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await?;

        if result.rows_affected() == 0 {
            return Err(DatabaseError::AppAlreadyExists(app.name.clone()));
        }

        Ok(())
    }

    pub async fn unregister_app(&self, name: &str) -> Result<(), DatabaseError> {
        let result = sqlx::query("DELETE FROM apps WHERE name = ?")
            .bind(name)
            .execute(&self.pool)
            .await?;

        if result.rows_affected() == 0 {
            return Err(DatabaseError::AppNotFound(name.to_string()));
        }

        Ok(())
    }

    pub async fn get_app_by_name(&self, name: &str) -> Result<Option<App>, DatabaseError> {
        let row: Option<(String, String, String, String, String)> = sqlx::query_as(
            "SELECT id, name, config_path, created_at, updated_at FROM apps WHERE name = ?",
        )
        .bind(name)
        .fetch_optional(&self.pool)
        .await?;

        match row {
            Some((id, name, config_path, created_at, updated_at)) => {
                Ok(Some(Self::parse_app(id, name, config_path, created_at, updated_at)?))
            }
            None => Ok(None),
        }
    }

    pub async fn get_app_by_id(&self, id: Uuid) -> Result<Option<App>, DatabaseError> {
        let row: Option<(String, String, String, String, String)> = sqlx::query_as(
            "SELECT id, name, config_path, created_at, updated_at FROM apps WHERE id = ?",
        )
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await?;

        match row {
            Some((id, name, config_path, created_at, updated_at)) => {
                Ok(Some(Self::parse_app(id, name, config_path, created_at, updated_at)?))
            }
            None => Ok(None),
        }
    }

    pub async fn get_all_apps(&self) -> Result<Vec<App>, DatabaseError> {
        let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
            "SELECT id, name, config_path, created_at, updated_at FROM apps ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|(id, name, config_path, created_at, updated_at)| {
                Self::parse_app(id, name, config_path, created_at, updated_at)
            })
            .collect()
    }

    fn parse_app(
        id: String,
        name: String,
        config_path: String,
        created_at: String,
        updated_at: String,
    ) -> Result<App, DatabaseError> {
        let id = Uuid::parse_str(&id).map_err(|e| {
            DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid UUID in database: {}", e),
            ))))
        })?;

        let created_at = DateTime::parse_from_rfc3339(&created_at)
            .map_err(|e| {
                DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("Invalid created_at timestamp: {}", e),
                ))))
            })?
            .with_timezone(&Utc);

        let updated_at = DateTime::parse_from_rfc3339(&updated_at)
            .map_err(|e| {
                DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("Invalid updated_at timestamp: {}", e),
                ))))
            })?
            .with_timezone(&Utc);

        Ok(App {
            id,
            name,
            config_path,
            created_at,
            updated_at,
        })
    }

    pub async fn save_process_state(&self, state: &ProcessState) -> Result<(), DatabaseError> {
        sqlx::query(
            r#"
            INSERT OR REPLACE INTO process_states
            (app_id, active_color, pid, port, status, restart_count, started_at, last_health_check)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(state.app_id.to_string())
        .bind(state.active_color.as_str())
        .bind(state.pid)
        .bind(state.port as i32)
        .bind(state.status.as_str())
        .bind(state.restart_count as i32)
        .bind(state.started_at.map(|t| t.to_rfc3339()))
        .bind(state.last_health_check.map(|t| t.to_rfc3339()))
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn get_process_state(&self, app_id: Uuid) -> Result<Option<ProcessState>, DatabaseError> {
        let row: Option<(String, String, Option<i32>, i32, String, i32, Option<String>, Option<String>)> =
            sqlx::query_as(
                r#"
                SELECT app_id, active_color, pid, port, status, restart_count, started_at, last_health_check
                FROM process_states WHERE app_id = ?
                "#,
            )
            .bind(app_id.to_string())
            .fetch_optional(&self.pool)
            .await?;

        match row {
            Some(row) => Ok(Some(Self::parse_process_state(row)?)),
            None => Ok(None),
        }
    }

    pub async fn get_all_process_states(&self) -> Result<Vec<ProcessState>, DatabaseError> {
        let rows: Vec<(String, String, Option<i32>, i32, String, i32, Option<String>, Option<String>)> =
            sqlx::query_as(
                r#"
                SELECT app_id, active_color, pid, port, status, restart_count, started_at, last_health_check
                FROM process_states
                "#,
            )
            .fetch_all(&self.pool)
            .await?;

        rows.into_iter()
            .map(Self::parse_process_state)
            .collect()
    }

    fn parse_process_state(
        row: (String, String, Option<i32>, i32, String, i32, Option<String>, Option<String>),
    ) -> Result<ProcessState, DatabaseError> {
        let (app_id_str, color, pid, port, status, restart_count, started_at, last_health_check) = row;

        let app_id = Uuid::parse_str(&app_id_str).map_err(|e| {
            DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid app_id UUID: {}", e),
            ))))
        })?;

        let active_color = Color::from_str(&color).map_err(|e| {
            DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid color: {}", e),
            ))))
        })?;

        let status = ProcessStatus::from_str(&status).map_err(|e| {
            DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid status: {}", e),
            ))))
        })?;

        let started_at = started_at
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|d| d.with_timezone(&Utc)));

        let last_health_check = last_health_check
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|d| d.with_timezone(&Utc)));

        Ok(ProcessState {
            app_id,
            active_color,
            pid,
            port: port as u16,
            status,
            restart_count: restart_count as u32,
            started_at,
            last_health_check,
        })
    }

    pub async fn update_process_pid(
        &self,
        app_id: Uuid,
        pid: Option<i32>,
        status: ProcessStatus,
    ) -> Result<(), DatabaseError> {
        sqlx::query(
            "UPDATE process_states SET pid = ?, status = ?, started_at = ? WHERE app_id = ?",
        )
        .bind(pid)
        .bind(status.as_str())
        .bind(pid.map(|_| Utc::now().to_rfc3339()))
        .bind(app_id.to_string())
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn update_process_status(
        &self,
        app_id: Uuid,
        status: ProcessStatus,
    ) -> Result<(), DatabaseError> {
        sqlx::query("UPDATE process_states SET status = ? WHERE app_id = ?")
            .bind(status.as_str())
            .bind(app_id.to_string())
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    pub async fn update_health_check(&self, app_id: Uuid, status: ProcessStatus) -> Result<(), DatabaseError> {
        sqlx::query(
            "UPDATE process_states SET status = ?, last_health_check = ? WHERE app_id = ?",
        )
        .bind(status.as_str())
        .bind(Utc::now().to_rfc3339())
        .bind(app_id.to_string())
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn increment_restart_count(&self, app_id: Uuid) -> Result<(), DatabaseError> {
        sqlx::query("UPDATE process_states SET restart_count = restart_count + 1 WHERE app_id = ?")
            .bind(app_id.to_string())
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    pub async fn save_deployment(&self, deployment: &DeploymentHistory) -> Result<(), DatabaseError> {
        sqlx::query(
            r#"
            INSERT OR REPLACE INTO deployment_history
            (id, app_id, from_color, to_color, outcome, started_at, completed_at, error_message)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(deployment.id.to_string())
        .bind(deployment.app_id.to_string())
        .bind(deployment.from_color.as_str())
        .bind(deployment.to_color.as_str())
        .bind(deployment.outcome.as_str())
        .bind(deployment.started_at.to_rfc3339())
        .bind(deployment.completed_at.map(|t| t.to_rfc3339()))
        .bind(&deployment.error_message)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn get_deployment_history(
        &self,
        app_id: Uuid,
        limit: u32,
    ) -> Result<Vec<DeploymentHistory>, DatabaseError> {
        let rows: Vec<(String, String, String, String, String, String, Option<String>, Option<String>)> =
            sqlx::query_as(
                r#"
                SELECT id, app_id, from_color, to_color, outcome, started_at, completed_at, error_message
                FROM deployment_history
                WHERE app_id = ?
                ORDER BY started_at DESC
                LIMIT ?
                "#,
            )
            .bind(app_id.to_string())
            .bind(limit as i32)
            .fetch_all(&self.pool)
            .await?;

        rows.into_iter()
            .map(Self::parse_deployment_history)
            .collect()
    }

    fn parse_deployment_history(
        row: (String, String, String, String, String, String, Option<String>, Option<String>),
    ) -> Result<DeploymentHistory, DatabaseError> {
        let (id, app_id, from_color, to_color, outcome, started_at, completed_at, error_message) = row;

        let id = Uuid::parse_str(&id).map_err(|e| {
            DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid deployment id: {}", e),
            ))))
        })?;

        let app_id = Uuid::parse_str(&app_id).map_err(|e| {
            DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid app_id: {}", e),
            ))))
        })?;

        let from_color = Color::from_str(&from_color).map_err(|e| {
            DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid from_color: {}", e),
            ))))
        })?;

        let to_color = Color::from_str(&to_color).map_err(|e| {
            DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid to_color: {}", e),
            ))))
        })?;

        let outcome = DeploymentOutcome::from_str(&outcome).map_err(|e| {
            DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid outcome: {}", e),
            ))))
        })?;

        let started_at = DateTime::parse_from_rfc3339(&started_at)
            .map_err(|e| {
                DatabaseError::Sqlx(sqlx::Error::Decode(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("Invalid started_at: {}", e),
                ))))
            })?
            .with_timezone(&Utc);

        let completed_at = completed_at
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|d| d.with_timezone(&Utc)));

        Ok(DeploymentHistory {
            id,
            app_id,
            from_color,
            to_color,
            outcome,
            started_at,
            completed_at,
            error_message,
        })
    }
}

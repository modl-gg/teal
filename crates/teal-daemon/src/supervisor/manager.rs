#[cfg(unix)]
use nix::sys::signal::{kill, Signal};
#[cfg(unix)]
use nix::unistd::{setgid, setuid, Gid, Pid, Uid};
#[cfg(unix)]
use std::os::unix::process::CommandExt;

use std::path::Path;
use std::process::{Command, Stdio};
use teal_core::config::AppConfig;
use teal_core::error::ProcessError;
use teal_core::models::{App, ProcessState};

#[cfg(unix)]
pub async fn spawn_process(
    app: &App,
    config: &AppConfig,
    state: &ProcessState,
) -> Result<i32, ProcessError> {
    let config_dir = Path::new(&app.config_path)
        .parent()
        .ok_or_else(|| ProcessError::SpawnFailed("Invalid config path".into()))?;

    let color_dir = config_dir.join(state.active_color.as_str());
    let log_dir = config_dir.join(&config.logs.dir);

    std::fs::create_dir_all(&log_dir)
        .map_err(|e| ProcessError::SpawnFailed(format!("Failed to create log dir: {}", e)))?;

    let stdout_path = log_dir.join(&config.logs.stdout_file);
    let stderr_path = log_dir.join(&config.logs.stderr_file);

    let command_template = &config.deployment.start_command;
    let port_str = state.port.to_string();

    let (cmd, args) = parse_command(command_template, &port_str)?;

    let stdout_file = std::fs::File::create(&stdout_path)
        .map_err(|e| ProcessError::SpawnFailed(format!("Failed to create stdout file: {}", e)))?;
    let stderr_file = std::fs::File::create(&stderr_path)
        .map_err(|e| ProcessError::SpawnFailed(format!("Failed to create stderr file: {}", e)))?;

    let run_as_user = config.app.run_as_user.clone();

    let (uid, gid) = get_user_ids(&run_as_user)?;

    let child = unsafe {
        Command::new(&cmd)
            .args(&args)
            .current_dir(&color_dir)
            .stdout(Stdio::from(stdout_file))
            .stderr(Stdio::from(stderr_file))
            .env_clear()
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .env("HOME", format!("/home/{}", run_as_user))
            .env("USER", &run_as_user)
            .env("LANG", "C.UTF-8")
            .pre_exec(move || {
                nix::unistd::setsid()
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

                setgid(gid)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::PermissionDenied, e))?;
                setuid(uid)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::PermissionDenied, e))?;

                Ok(())
            })
            .spawn()
            .map_err(|e| ProcessError::SpawnFailed(format!("Failed to spawn process: {}", e)))?
    };

    let pid = child.id() as i32;
    tracing::info!(
        pid = pid,
        command = %cmd,
        user = %run_as_user,
        "Process spawned"
    );

    Ok(pid)
}

#[cfg(not(unix))]
pub async fn spawn_process(
    _app: &App,
    _config: &AppConfig,
    _state: &ProcessState,
) -> Result<i32, ProcessError> {
    Err(ProcessError::SpawnFailed(
        "Process spawning is only supported on Unix".into(),
    ))
}

fn parse_command(template: &str, port: &str) -> Result<(String, Vec<String>), ProcessError> {
    let command = template.replace("{PORT}", port);

    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_single_quote = false;
    let mut in_double_quote = false;
    let mut escape_next = false;

    for ch in command.chars() {
        if escape_next {
            current.push(ch);
            escape_next = false;
            continue;
        }

        match ch {
            '\\' if !in_single_quote => {
                escape_next = true;
            }
            '\'' if !in_double_quote => {
                in_single_quote = !in_single_quote;
            }
            '"' if !in_single_quote => {
                in_double_quote = !in_double_quote;
            }
            ' ' | '\t' if !in_single_quote && !in_double_quote => {
                if !current.is_empty() {
                    args.push(current.clone());
                    current.clear();
                }
            }
            _ => {
                current.push(ch);
            }
        }
    }

    if !current.is_empty() {
        args.push(current);
    }

    if in_single_quote || in_double_quote {
        return Err(ProcessError::SpawnFailed("Unmatched quote in command".into()));
    }

    if args.is_empty() {
        return Err(ProcessError::SpawnFailed("Empty command".into()));
    }

    let cmd = args.remove(0);

    if cmd.contains("..") || cmd.starts_with('/') && cmd.contains("../") {
        return Err(ProcessError::SpawnFailed("Invalid command path".into()));
    }

    Ok((cmd, args))
}

#[cfg(unix)]
fn get_user_ids(username: &str) -> Result<(Uid, Gid), ProcessError> {
    use std::ffi::CString;

    let username_c = CString::new(username.as_bytes()).map_err(|_| {
        ProcessError::UserNotFound(format!("Invalid username: {}", username))
    })?;

    let passwd = unsafe { libc::getpwnam(username_c.as_ptr()) };

    if passwd.is_null() {
        return Err(ProcessError::UserNotFound(username.to_string()));
    }

    let uid = unsafe { (*passwd).pw_uid };
    let gid = unsafe { (*passwd).pw_gid };

    Ok((Uid::from_raw(uid), Gid::from_raw(gid)))
}

#[cfg(unix)]
pub fn stop_process(pid: i32, signal_name: &str) -> Result<(), ProcessError> {
    let signal = match signal_name.to_uppercase().as_str() {
        "SIGTERM" | "TERM" => Signal::SIGTERM,
        "SIGKILL" | "KILL" => Signal::SIGKILL,
        "SIGINT" | "INT" => Signal::SIGINT,
        "SIGHUP" | "HUP" => Signal::SIGHUP,
        _ => Signal::SIGTERM,
    };

    kill(Pid::from_raw(pid), signal).map_err(|e| ProcessError::SignalFailed {
        pid,
        signal: signal_name.to_string(),
        reason: e.to_string(),
    })?;

    tracing::info!(pid = pid, signal = %signal_name, "Signal sent to process");
    Ok(())
}

#[cfg(not(unix))]
pub fn stop_process(_pid: i32, _signal_name: &str) -> Result<(), ProcessError> {
    Err(ProcessError::SpawnFailed(
        "Process signaling is only supported on Unix".into(),
    ))
}

#[cfg(unix)]
pub fn is_alive(pid: i32) -> bool {
    kill(Pid::from_raw(pid), None).is_ok()
}

#[cfg(not(unix))]
pub fn is_alive(_pid: i32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple_command() {
        let (cmd, args) = parse_command("java -jar app.jar", "8080").unwrap();
        assert_eq!(cmd, "java");
        assert_eq!(args, vec!["-jar", "app.jar"]);
    }

    #[test]
    fn test_parse_command_with_port() {
        let (cmd, args) = parse_command("java -jar app.jar --port={PORT}", "8080").unwrap();
        assert_eq!(cmd, "java");
        assert_eq!(args, vec!["-jar", "app.jar", "--port=8080"]);
    }

    #[test]
    fn test_parse_quoted_command() {
        let (cmd, args) = parse_command(r#"java -jar "my app.jar" --name='test app'"#, "8080").unwrap();
        assert_eq!(cmd, "java");
        assert_eq!(args, vec!["-jar", "my app.jar", "--name=test app"]);
    }

    #[test]
    fn test_parse_empty_command() {
        assert!(parse_command("", "8080").is_err());
    }

    #[test]
    fn test_parse_unmatched_quote() {
        assert!(parse_command(r#"java -jar "app.jar"#, "8080").is_err());
    }
}

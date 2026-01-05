#[cfg(unix)]
use nix::sys::signal::kill;
#[cfg(unix)]
use nix::unistd::Pid;

#[cfg(unix)]
pub fn is_process_alive(pid: i32) -> bool {
    kill(Pid::from_raw(pid), None).is_ok()
}

#[cfg(not(unix))]
pub fn is_process_alive(_pid: i32) -> bool {
    false
}

#[cfg(unix)]
pub fn verify_process_cmdline(pid: i32, expected_pattern: &str) -> bool {
    let cmdline_path = format!("/proc/{}/cmdline", pid);
    if let Ok(cmdline) = std::fs::read_to_string(&cmdline_path) {
        let cmdline = cmdline.replace('\0', " ");
        return cmdline.contains(expected_pattern);
    }
    false
}

#[cfg(not(unix))]
pub fn verify_process_cmdline(_pid: i32, _expected_pattern: &str) -> bool {
    false
}

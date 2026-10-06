//! Whether an operating system process exists.

#[cfg(not(target_os = "linux"))]
use std::process::Command;

/// Tells whether a process with the given id currently exists; zero never does.
///
/// A process that exists but cannot be signalled counts as running.
#[cfg(target_os = "linux")]
pub fn process_running(pid: u64) -> bool {
    pid != 0 && std::path::Path::new(&format!("/proc/{pid}")).exists()
}

/// Tells whether a process with the given id currently exists; zero never does.
///
/// A process that exists but cannot be signalled counts as running.
#[cfg(all(unix, not(target_os = "linux")))]
pub fn process_running(pid: u64) -> bool {
    if pid == 0 {
        return false;
    }
    let Ok(output) = Command::new("kill").arg("-0").arg(pid.to_string()).output() else {
        return false;
    };
    output.status.success() || String::from_utf8_lossy(&output.stderr).contains("not permitted")
}

/// Tells whether a process with the given id currently exists; zero never does.
#[cfg(windows)]
pub fn process_running(pid: u64) -> bool {
    if pid == 0 {
        return false;
    }
    let Ok(output) = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
    else {
        return false;
    };
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
}

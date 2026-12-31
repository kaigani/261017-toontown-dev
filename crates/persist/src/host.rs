//! The identity of this process on this machine (locks, recovery data): user, host, process ID, and whether another
//! process is still running (LOCK-02 "process known dead on the same host", REC-01).
//!
//! Process liveness is asked of the operating system's own tool (`tasklist` on Windows, `kill -0` elsewhere), so no
//! native calls are needed; when the tool cannot answer within [`LIVENESS_TIMEOUT`], liveness is unknown and only the
//! heartbeat decides. A process id says nothing once the process is gone (ids are reused): locks rely on their
//! holder's open, protected handle instead (`lock::probe`), and the id is only the fallback (C1.4 obligation 2).

use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The longest a liveness question waits for the operating system's tool.
pub const LIVENESS_TIMEOUT: Duration = Duration::from_secs(2);

/// Runs a tool, giving up (and killing it) after [`LIVENESS_TIMEOUT`].
fn bounded(cmd: &mut Command) -> Option<Output> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().ok(),
            Ok(None) if start.elapsed() < LIVENESS_TIMEOUT => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

static MEMORY_MB: OnceLock<u64> = OnceLock::new();

/// Tells the kernel the computer's memory in whole megabytes, once, at the host's start. The desktop host does; the
/// kernel asks the system nothing itself, because the library that answers links a window system library the headless
/// build must not have.
pub fn set_memory_mb(mb: u64) {
    if mb > 0 {
        let _ = MEMORY_MB.set(mb);
    }
}

/// The computer's memory in whole megabytes, as the host told it; `None` when no host did.
#[must_use]
pub fn memory_mb() -> Option<u64> {
    MEMORY_MB.get().copied()
}

/// The user name (`USERNAME` / `USER`), or `unknown`.
#[must_use]
pub fn user() -> String {
    std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "unknown".to_owned())
}

/// The host name (`COMPUTERNAME` / `HOSTNAME` / `hostname`), or `unknown`.
#[must_use]
pub fn host() -> String {
    static HOST: OnceLock<String> = OnceLock::new();
    HOST.get_or_init(|| {
        if let Ok(h) = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME"))
            && !h.trim().is_empty()
        {
            return h.trim().to_owned();
        }
        Command::new("hostname")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".to_owned())
    })
    .clone()
}

/// Whether a recorded host name names this machine. Host names compare case-insensitively (RFC 4343): `COMPUTERNAME`
/// and `hostname` can spell the same Windows machine `K-AI` and `k-AI`, and a process started with a reduced
/// environment reads the second (found by scenario E1 in M3 C3.4).
#[must_use]
pub fn is_this_host(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case(&host())
}

/// This process's ID.
#[must_use]
pub fn pid() -> u32 {
    std::process::id()
}

/// Whether a process with this ID runs on this machine: `Some(true)`, `Some(false)`, or `None` when unknown.
#[must_use]
pub fn process_alive(pid: u32) -> Option<bool> {
    if pid == std::process::id() {
        return Some(true);
    }
    if cfg!(windows) {
        let out = bounded(Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"]))?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        Some(text.contains(&format!("\"{pid}\"")))
    } else {
        let out = bounded(Command::new("kill").args(["-0", &pid.to_string()]))?;
        if out.status.success() {
            return Some(true);
        }
        // EPERM: the process exists but belongs to someone else.
        let err = String::from_utf8_lossy(&out.stderr).to_lowercase();
        if err.contains("not permitted") {
            return Some(true);
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_process_is_alive_and_a_bogus_one_is_not() {
        assert_eq!(process_alive(pid()), Some(true));
        // PID 4_000_000_000 does not exist on any supported system.
        assert_ne!(process_alive(4_000_000_000), Some(true));
        assert!(!host().is_empty() && !user().is_empty());
    }
}

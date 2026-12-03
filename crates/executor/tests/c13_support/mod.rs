//! Shared helpers of the C1.3 executor tests: temporary folders, executors with known user folders, jobs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, dead_code, reason = "test helpers")]

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, ExecutorOptions, Maintenance, PersistOptions, UserDirs};

use crate::common::ok;

pub fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("tt-c13-{}", tt_persist::fsx::random_token(6)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub fn spawn(dirs: &Path) -> ExecutorHandle {
    spawn_with(dirs, tt_persist::migrate::CHAIN)
}

pub fn spawn_with(dirs: &Path, migrations: &'static [tt_persist::migrate::Migration]) -> ExecutorHandle {
    ExecutorHandle::spawn_with_options(ExecutorOptions {
        config: ExecutorConfig { budget: Duration::from_secs(60) },
        persist: PersistOptions {
            user_dirs: Some(UserDirs::under(dirs)),
            maintenance: Maintenance { tick: Duration::ZERO, ..Maintenance::default() },
            migrations,
        },
    })
    .unwrap()
}

/// Waits for a job and returns its final record.
pub fn wait(h: &ExecutorHandle, started: &Value) -> Value {
    let id = started["jobId"].as_str().unwrap().to_owned();
    let r = ok(h, "job.wait", json!({ "jobId": id, "timeoutMs": 60_000 }));
    let rec = if r.get("record").is_some() { r["record"].clone() } else { r };
    assert!(rec["state"] == "succeeded" || rec["state"] == "failed" || rec["state"] == "cancelled", "{rec}");
    rec
}

/// The system font list read before a job starts (ruling E-43, SI-215): a render job that meets text or checks missing
/// fonts waits for the list at most 20 s and then refuses `fontsLoading` for a later retry. On a slow runner the first
/// read took longer (run 47103485832, `c33_range::names_conflicts_and_formats` on `windows-latest`); these tests are
/// about the jobs, not the scan, so they wait for it first, generously.
pub fn fonts_read() {
    let _ = tt_vector::fonts::ready_within(Duration::from_secs(300));
}

pub fn job_ok(h: &ExecutorHandle, id: &str, params: Value) -> Value {
    fonts_read();
    let started = ok(h, id, params.clone());
    let rec = wait(h, &started);
    assert_eq!(rec["state"], "succeeded", "{id} {params}: {rec}");
    rec["result"].clone()
}

pub fn job_err(h: &ExecutorHandle, id: &str, params: Value) -> Value {
    fonts_read();
    let started = ok(h, id, params.clone());
    let rec = wait(h, &started);
    assert_eq!(rec["state"], "failed", "{id} {params}: {rec}");
    rec["error"].clone()
}

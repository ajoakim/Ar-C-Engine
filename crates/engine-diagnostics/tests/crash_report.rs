//! Subprocess tests: a real panic in a child process writes a readable report.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use engine_diagnostics::{CrashConfig, DiagnosticsConfig, install_crash_hook, memory};

/// Runs only inside the child process (env `ARC_CRASH_CHILD` set); a no-op otherwise.
#[test]
fn child_scenario() {
    let Ok(mode) = std::env::var("ARC_CRASH_CHILD") else {
        return;
    };
    let dir = PathBuf::from(std::env::var("ARC_CRASH_DIR_TEST").unwrap());
    let cfg = || CrashConfig {
        app: "crash-test".into(),
        version: "9.9.9".into(),
        dir: dir.clone(),
    };
    assert!(install_crash_hook(cfg()));
    assert!(!install_crash_hook(cfg()), "second install must be a no-op");
    engine_diagnostics::init(&DiagnosticsConfig {
        filter: "info".into(),
        ansi: false,
    })
    .unwrap();
    tracing::info!("recent line marker");
    engine_diagnostics::crash::set_frame(42, 0.016);
    engine_diagnostics::crash::set_adapter("Test GPU (mock)");
    memory::set("test.counter", 2048);
    if mode == "twice" {
        let r = std::panic::catch_unwind(|| panic!("first boom"));
        assert!(r.is_err());
    }
    if mode == "flood" {
        for i in 0..100 {
            let _ = std::panic::catch_unwind(|| panic!("caught boom {i}"));
        }
    }
    panic!("final boom");
}

fn run_child(mode: &str, dir: &Path) -> Output {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["child_scenario", "--exact", "--nocapture"])
        .env("ARC_CRASH_CHILD", mode)
        .env("ARC_CRASH_DIR_TEST", dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        if start.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            panic!("child hung");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn reports(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| std::fs::read_to_string(e.path()).unwrap())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("arc-crash-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn panic_writes_readable_report_and_keeps_default_output() {
    let dir = scratch("basic");
    let out = run_child("basic", &dir);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("final boom") && err.contains("panicked at"),
        "{err}"
    );
    let r = reports(&dir);
    assert_eq!(r.len(), 1, "{err}");
    for lit in [
        "message: final boom",
        "crash_report.rs",
        "app: crash-test 9.9.9",
        "frame: 42 (last dt 16.000 ms)",
        "adapter: Test GPU (mock)",
        "test.counter: 2048 bytes",
        "recent line marker",
        "backtrace:",
    ] {
        assert!(r[0].contains(lit), "missing {lit:?} in\n{}", r[0]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_panics_both_report_and_do_not_hang() {
    let dir = scratch("twice");
    let out = run_child("twice", &dir);
    assert!(!out.status.success());
    let r = reports(&dir);
    assert_eq!(r.len(), 2);
    assert!(r.iter().any(|t| t.contains("message: first boom")));
    assert!(r.iter().any(|t| t.contains("message: final boom")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn caught_panic_flood_writes_a_bounded_number_of_reports() {
    let dir = scratch("flood");
    let out = run_child("flood", &dir);
    assert!(!out.status.success());
    let n = reports(&dir).len();
    assert!((1..=16).contains(&n), "wrote {n} reports");
    let _ = std::fs::remove_dir_all(&dir);
}

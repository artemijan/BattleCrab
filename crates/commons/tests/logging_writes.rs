//! End-to-end check on the logging pipeline: config in, files on disk out.
//!
//! The unit tests next to the module only cover config parsing, which would
//! still pass if the layers were wired up wrong and nothing was ever written.
//! This test asserts the part that actually matters — that a line logged after
//! `init` reaches the file, and that the error file really is filtered.
//!
//! **One `init` per process.** Installing the global subscriber twice panics,
//! and the repo runs tests under `cargo nextest`, which is process-per-test —
//! so this file deliberately contains exactly one test.

mod common;

use common::{find_file, wait_for_contents};

#[test]
fn writes_the_diagnostic_and_error_files() {
    let dir = std::env::temp_dir().join(format!("l2r-logging-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    // Run from *inside* the temp dir with an empty root, so the log directory
    // the appender receives is the relative `log` — which is what the servers
    // actually pass (`dist/game/log`, `dist/login/log`) and the only condition
    // under which the latest-symlink bug appears. Handing it the absolute temp
    // path instead would make the symlink assertion below vacuous.
    //
    // Changing the process-wide cwd is safe here only because this binary holds
    // exactly one test and nextest runs it in its own process.
    let original_cwd = std::env::current_dir().expect("cwd");
    std::env::set_current_dir(&dir).expect("enter temp dir");

    let config = commons::logging::LoggingConfig {
        // Keep the test's own output clean, and skip the reporter thread.
        console_enable: false,
        drop_report_seconds: 0,
        ..Default::default()
    };
    let guard = commons::logging::init_with(&config, "", "test_server", false);

    tracing::info!(marker = "info-marker", "a diagnostic line");
    tracing::error!(marker = "error-marker", "an incident");
    // What a player typed, trying to write a line of their own.
    let typed = "hi\n2026-01-01T00:00:00Z ERROR forged\u{2028}forged";
    tracing::warn!(said = %typed, "chat: {typed}");

    // Flushes both writer threads.
    drop(guard);

    let log_dir = std::path::PathBuf::from("log");

    // The main file: JSON by default, and it carries both levels.
    let main = find_file(&log_dir, "test_server", "json");
    let body = wait_for_contents(&main, "info-marker");
    assert!(
        body.contains("info-marker"),
        "info line missing from {}: {body}",
        main.display()
    );
    assert!(
        body.lines()
            .next()
            .is_some_and(|l| l.trim_start().starts_with('{')),
        "FileFormat = json should produce JSON lines, got: {body}"
    );

    // The error file: WARN and above only. An info line leaking in here would
    // mean the level filter is not attached to the layer.
    let err = find_file(&log_dir, "test_server_error", "log");
    let err_body = wait_for_contents(&err, "error-marker");
    assert!(
        err_body.contains("error-marker"),
        "error line missing from {}: {err_body}",
        err.display()
    );
    assert!(
        !err_body.contains("info-marker"),
        "the error file must not receive INFO lines: {err_body}"
    );

    // Three events, three lines, in both formats.
    let body = wait_for_contents(&main, "forged");
    let ours = |body: &str| body.lines().filter(|l| l.contains("forged")).count();
    assert_eq!(ours(&body), 1, "{body}");
    assert!(!body.contains('\u{2028}'), "{body}");
    let err_body = wait_for_contents(&err, "forged");
    assert_eq!(err_body.lines().count(), 2, "{err_body}");
    assert!(!err_body.contains('\u{2028}'), "{err_body}");

    #[cfg(unix)]
    {
        let via_link = common::read_latest(&log_dir.join("test_server.json"));
        assert!(
            via_link.contains("info-marker"),
            "reading through the latest-symlink gave: {via_link}"
        );
    }

    // Leave the cwd as we found it before removing the directory underneath it.
    let _ = std::env::set_current_dir(&original_cwd);
    let _ = std::fs::remove_dir_all(&dir);
}

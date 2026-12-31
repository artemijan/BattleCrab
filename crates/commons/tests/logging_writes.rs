//! One test only: installing the global subscriber twice panics.

mod common;

use common::{ScratchCwd, find_file, wait_for_contents};

#[test]
fn writes_the_diagnostic_and_error_files() {
    // An empty root, so the appender gets the relative `log`: the only
    // condition under which a dangling "latest" symlink shows up.
    let scratch = ScratchCwd::enter("logging");

    let config = commons::logging::LoggingConfig {
        console_enable: false,
        drop_report_seconds: 0,
        ..Default::default()
    };
    let guard = commons::logging::init_with(&config, "", "test_server", false);

    tracing::info!(marker = "info-marker", "a diagnostic line");
    tracing::error!(marker = "error-marker", "an incident");
    let typed = "hi\n2026-01-01T00:00:00Z ERROR forged\u{2028}forged";
    tracing::warn!(said = %typed, "chat: {typed}");

    drop(guard);

    let log_dir = std::path::PathBuf::from("log");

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

    scratch.leave();
}

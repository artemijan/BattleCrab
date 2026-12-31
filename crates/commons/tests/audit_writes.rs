//! End-to-end check on the audit sink: records in, NDJSON on disk out.
//!
//! **One `init` per process.** The sink lives in a `OnceLock`, and the repo
//! runs tests under `cargo nextest`, which is process-per-test — so this file
//! deliberately contains exactly one test.

mod common;

use common::{find_file, wait_for_contents};
use commons::audit::{self, AuditConfig, Category};
use serde_json::Value;

#[test]
fn writes_ndjson_per_category() {
    let dir = std::env::temp_dir().join(format!("l2r-audit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    // Run from inside the temp dir with a relative audit directory — the same
    // shape the servers use (`dist/game/log/audit`), and the only condition
    // under which a bad symlink target shows up.
    let original_cwd = std::env::current_dir().expect("cwd");
    std::env::set_current_dir(&dir).expect("enter temp dir");

    let config = AuditConfig {
        directory: "log/audit".to_string(),
        ..Default::default()
    };
    let guard = audit::init("", &config);

    audit::record(
        Category::Chat,
        serde_json::json!({"char_name": "Tester", "text": "hello\u{85}\u{2028}"}),
    );
    audit::record(
        Category::GmAudit,
        serde_json::json!({"gm": "Admin", "command": "//help"}),
    );

    // Joins the writer, so everything queued is on disk after this.
    drop(guard);

    let audit_dir = std::path::PathBuf::from("log/audit");

    // Each category gets its own file — a chat record must not land in the GM
    // file, which is the whole point of separate categories.
    let chat = wait_for_contents(&find_file(&audit_dir, "chat", "ndjson"), "\n");
    assert!(chat.contains("Tester"), "chat record missing: {chat}");
    assert!(
        !chat.contains("//help"),
        "the GM record leaked into the chat file: {chat}"
    );

    let gm = wait_for_contents(&find_file(&audit_dir, "gmaudit", "ndjson"), "\n");
    assert!(gm.contains("//help"), "gm record missing: {gm}");

    // NDJSON: one complete JSON object per line, with the timestamp the sink
    // adds so no call site has to remember one.
    let first = chat.lines().next().expect("at least one line");
    let parsed: Value =
        serde_json::from_str(first).unwrap_or_else(|e| panic!("not valid JSON ({e}): {first}"));
    assert_eq!(parsed["char_name"], "Tester");
    // Escaped in the file, the same text to whoever parses it.
    assert!(!first.contains(['\u{85}', '\u{2028}']), "{first}");
    assert_eq!(parsed["text"], "hello\u{85}\u{2028}");
    assert!(
        parsed
            .get("ts")
            .and_then(|t| t.as_str())
            .is_some_and(|t| t.contains('T')),
        "record has no RFC3339 ts: {first}"
    );

    #[cfg(unix)]
    {
        let via_link = common::read_latest(&audit_dir.join("chat.ndjson"));
        assert!(via_link.contains("Tester"));
    }

    let _ = std::env::set_current_dir(&original_cwd);
    let _ = std::fs::remove_dir_all(&dir);
}

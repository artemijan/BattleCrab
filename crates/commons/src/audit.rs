use std::collections::HashMap;
use std::io::Write;
use std::sync::OnceLock;
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::thread::JoinHandle;

use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tracing_appender::rolling::{RollingFileAppender, Rotation};

use crate::config::{IniSection, PropertiesParser};
use crate::logging::{LineFormat, escape_line};
use crate::number::ToNumber;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::IntoStaticStr)]
#[strum(serialize_all = "lowercase")]
pub enum Category {
    Accounting,
    Chat,
    Item,
    Enchant,
    Olympiad,
    #[strum(serialize = "audit")]
    Illegal,
    GmAudit,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Self::Accounting,
        Self::Chat,
        Self::Item,
        Self::Enchant,
        Self::Olympiad,
        Self::Illegal,
        Self::GmAudit,
    ];

    #[must_use]
    pub fn file_stem(self) -> &'static str {
        self.into()
    }
}

#[derive(Debug, Clone)]
pub struct AuditConfig {
    pub enable: bool,
    pub directory: String,
    pub retention: usize,
    pub queue_capacity: usize,
}

impl Default for AuditConfig {
    fn default() -> Self {
        Self {
            enable: true,
            directory: "log/audit".to_string(),
            retention: 180,
            queue_capacity: 16_384,
        }
    }
}

impl IniSection for AuditConfig {
    const FILE: &'static str = crate::logging::LOGGING_CONFIG_FILE;

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enable: p.get_bool("AuditEnable", d.enable),
            directory: p.get_string("AuditDirectory", &d.directory),
            retention: p.get_int("AuditRetention", d.retention.to_i32()).to_usize(),
            queue_capacity: p
                .get_int("AuditQueueCapacity", d.queue_capacity.to_i32())
                .max(1)
                .to_usize(),
        }
    }
}

enum Msg {
    Line(Category, String),
    Shutdown,
}

struct Sink {
    tx: SyncSender<Msg>,
}

static SINK: OnceLock<Sink> = OnceLock::new();

fn blocked() -> &'static crate::metrics::Counter {
    static C: OnceLock<crate::metrics::Counter> = OnceLock::new();
    C.get_or_init(|| crate::metrics::counter("audit_blocked"))
}

fn written() -> &'static crate::metrics::Counter {
    static C: OnceLock<crate::metrics::Counter> = OnceLock::new();
    C.get_or_init(|| crate::metrics::counter("audit_written"))
}

#[must_use = "dropping the guard stops the audit writer and loses queued records"]
pub struct AuditGuard {
    handle: Option<JoinHandle<()>>,
}

impl Drop for AuditGuard {
    fn drop(&mut self) {
        if let Some(sink) = SINK.get() {
            let _ = sink.tx.send(Msg::Shutdown);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

pub fn init(root: &str, config: &AuditConfig) -> AuditGuard {
    if !config.enable {
        tracing::info!("audit: disabled by AuditEnable");
        return AuditGuard { handle: None };
    }
    written();
    blocked();

    let relative_dir = format!("{root}{}", config.directory);
    if let Err(e) = std::fs::create_dir_all(&relative_dir) {
        tracing::error!("audit: could not create {relative_dir}: {e} — audit records are OFF");
        return AuditGuard { handle: None };
    }
    let dir = std::fs::canonicalize(&relative_dir)
        .map(|p| p.display().to_string())
        .unwrap_or(relative_dir);

    let (tx, rx) = sync_channel::<Msg>(config.queue_capacity);
    let retention = config.retention;
    let writer_dir = dir.clone();

    let handle = std::thread::Builder::new()
        .name("audit-writer".to_string())
        .spawn(move || {
            let mut files: HashMap<Category, RollingFileAppender> = HashMap::new();
            while let Ok(msg) = rx.recv() {
                let (category, line) = match msg {
                    Msg::Line(c, l) => (c, l),
                    Msg::Shutdown => break,
                };
                let file = match files.entry(category) {
                    std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::hash_map::Entry::Vacant(e) => {
                        match open_appender(&writer_dir, category, retention) {
                            Ok(f) => e.insert(f),
                            Err(err) => {
                                tracing::error!(
                                    "audit: cannot open the {} file: {err}",
                                    category.file_stem()
                                );
                                continue;
                            }
                        }
                    }
                };
                if let Err(e) = writeln!(file, "{line}") {
                    tracing::error!("audit: write to {} failed: {e}", category.file_stem());
                } else {
                    written().incr();
                }
            }
            while let Ok(Msg::Line(category, line)) = rx.try_recv() {
                if let Some(file) = files.get_mut(&category) {
                    let _ = writeln!(file, "{line}");
                }
            }
        })
        .ok();

    if handle.is_some() {
        let _ = SINK.set(Sink { tx });
        tracing::info!(dir = %dir, retention, "audit records enabled");
    } else {
        tracing::error!("audit: could not spawn the writer thread — audit records are OFF");
    }
    AuditGuard { handle }
}

/// Can block: a full queue waits for the writer instead of dropping the record.
/// A no-op when the sink was never started; a `ts` field is added here.
pub fn record(category: Category, mut value: Value) {
    let Some(sink) = SINK.get() else {
        return;
    };
    if let Value::Object(map) = &mut value {
        map.insert("ts".to_string(), Value::String(timestamp()));
    }
    let line = escape_line(&value.to_string(), LineFormat::Json).into_owned();
    match sink.tx.try_send(Msg::Line(category, line)) {
        Ok(()) | Err(TrySendError::Disconnected(_)) => {}
        Err(TrySendError::Full(msg)) => {
            blocked().incr();
            // Blocking on purpose: an audit record is never dropped.
            let _ = sink.tx.send(msg);
        }
    }
}

fn open_appender(
    dir: &str,
    category: Category,
    retention: usize,
) -> Result<RollingFileAppender, tracing_appender::rolling::InitError> {
    let stem = category.file_stem();
    let builder = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(stem)
        .filename_suffix("ndjson")
        .max_log_files(retention);
    #[cfg(unix)]
    let builder = builder.latest_symlink(format!("{stem}.ndjson"));
    builder.build(dir)
}

fn timestamp() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "unknown".to_string())
}

pub mod testing {
    use super::{AuditConfig, AuditGuard, Category, Value, init};

    pub struct Recording {
        root: std::path::PathBuf,
        guard: AuditGuard,
    }

    impl Recording {
        /// # Panics
        ///
        /// When the temporary folder cannot be made.
        #[must_use]
        pub fn start(tag: &str) -> Self {
            let root = std::env::temp_dir().join(format!("l2r-audit-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).expect("a temp dir");
            let guard = init(&format!("{}/", root.display()), &AuditConfig::default());
            Self { root, guard }
        }

        /// # Panics
        ///
        /// When the audit files cannot be read or a line is not JSON.
        #[must_use]
        pub fn finish(self, category: Category) -> Vec<Value> {
            drop(self.guard); // joins the writer
            let prefix = format!("{}.", category.file_stem());
            let mut files: Vec<_> = std::fs::read_dir(self.root.join("log/audit"))
                .expect("the audit directory")
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| !path.is_symlink())
                .filter(|path| {
                    path.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with(&prefix))
                })
                .collect();
            files.sort();
            let records = files
                .iter()
                .flat_map(|path| {
                    let text = std::fs::read_to_string(path).expect("an audit file");
                    text.lines()
                        .map(|line| serde_json::from_str(line).expect("a JSON line"))
                        .collect::<Vec<_>>()
                })
                .collect();
            let _ = std::fs::remove_dir_all(&self.root);
            records
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_have_distinct_java_matching_stems() {
        let mut stems: Vec<&str> = Category::ALL.iter().map(|c| c.file_stem()).collect();
        stems.sort_unstable();
        let count = stems.len();
        stems.dedup();
        assert_eq!(stems.len(), count, "two categories share a filename");
        assert!(stems.contains(&"accounting"));
        assert!(stems.contains(&"gmaudit"));
        assert!(stems.contains(&"audit"));
    }

    #[test]
    fn record_without_init_is_a_no_op() {
        record(Category::Chat, serde_json::json!({"msg": "hello"}));
    }

    #[test]
    fn config_parses_and_clamps() {
        let p = PropertiesParser::from_content(
            "Logging.ini",
            "AuditEnable = False\nAuditRetention = -1\nAuditQueueCapacity = 0\n",
        );
        let config = AuditConfig::from_parser(&p);
        assert!(!config.enable);
        assert_eq!(config.retention, 0);
        assert_eq!(config.queue_capacity, 1);
    }

    #[test]
    fn a_timestamp_is_the_time_now_in_rfc3339() {
        let before = crate::util::now_millis();
        let ts = timestamp();
        let after = crate::util::now_millis();
        let read = crate::logsearch::time::parse_rfc3339(ts.as_bytes()).expect("RFC 3339");
        assert!((before..=after).contains(&read), "{ts}");
        assert!(ts.ends_with('Z'), "should be UTC: {ts}");
    }
}

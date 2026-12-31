//! Reading back the files the logging sinks write.

// Compiled as a test binary of its own as well, where nothing uses these.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Reads `path` until it contains `needle`, or the deadline passes.
///
/// A sink's guard joins the writer thread when it drops, so the content is
/// normally there immediately; the retry only keeps the test off a knife edge
/// if the flush and the filesystem disagree about timing.
pub fn wait_for_contents(path: &Path, needle: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut last = String::new();
    while Instant::now() < deadline {
        last = std::fs::read_to_string(path).unwrap_or_default();
        if last.contains(needle) {
            return last;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    last
}

/// The one file of `dir` named `<stem>.….<extension>`.
///
/// Symlinks are skipped so the "latest" link cannot stand in for the real
/// file: [`read_latest`] checks it separately, and picking it up by read_dir
/// order would make a test pass with a dangling link.
pub fn find_file(dir: &Path, stem: &str, extension: &str) -> PathBuf {
    let listing: Vec<String> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("log dir {} unreadable: {e}", dir.display()))
        .filter_map(|e| e.ok())
        .filter(|e| !e.path().is_symlink())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let found = listing
        .iter()
        .find(|n| n.starts_with(&format!("{stem}.")) && n.ends_with(&format!(".{extension}")))
        .unwrap_or_else(|| {
            panic!(
                "no {stem} .{extension} file in {}: {listing:?}",
                dir.display()
            )
        });
    dir.join(found)
}

/// What the stable path an operator tails leads to.
///
/// Rotation dates the real filenames. `tracing-appender` builds the link target
/// by joining the log directory onto the filename and then places the link
/// *inside* that same directory, so the target only resolves when the directory
/// handed to the appender is absolute. Hand it a relative one and every link
/// dangles, which is exactly what this fails on.
#[cfg(unix)]
pub fn read_latest(link: &Path) -> String {
    assert!(link.is_symlink(), "no latest-symlink at {}", link.display());
    std::fs::read_to_string(link).unwrap_or_else(|e| {
        panic!(
            "the latest-symlink dangles ({e}); it points at {:?}",
            std::fs::read_link(link)
        )
    })
}

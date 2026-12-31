#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Changing the cwd is safe only because each of these test binaries holds one
/// test, in its own process.
pub struct ScratchCwd {
    dir: PathBuf,
    original_cwd: PathBuf,
}

impl ScratchCwd {
    /// # Panics
    ///
    /// When the folder cannot be made or entered.
    #[must_use]
    pub fn enter(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("l2r-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let original_cwd = std::env::current_dir().expect("cwd");
        std::env::set_current_dir(&dir).expect("enter temp dir");
        Self { dir, original_cwd }
    }

    pub fn leave(self) {
        let _ = std::env::set_current_dir(&self.original_cwd);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[must_use]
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

/// Skips symlinks, so the "latest" link cannot stand in for the real file.
///
/// # Panics
///
/// When `dir` cannot be read or has no such file.
pub fn find_file(dir: &Path, stem: &str, extension: &str) -> PathBuf {
    let listing: Vec<String> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("log dir {} unreadable: {e}", dir.display()))
        .filter_map(std::result::Result::ok)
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

/// # Panics
///
/// When there is no link or it leads nowhere.
#[cfg(unix)]
#[must_use]
pub fn read_latest(link: &Path) -> String {
    assert!(link.is_symlink(), "no latest-symlink at {}", link.display());
    std::fs::read_to_string(link).unwrap_or_else(|e| {
        panic!(
            "the latest-symlink dangles ({e}); it points at {:?}",
            std::fs::read_link(link)
        )
    })
}

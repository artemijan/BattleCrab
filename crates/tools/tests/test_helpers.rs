//! Keeps the game loop's tests on their shared helpers
//! (`game_loop/testutils`). It reads the sources as text.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const GAME_LOOP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../gameserver/src/game_loop");

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a source folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every file under `dir`: its path below the folder, and its text.
fn read(dir: &str) -> Vec<(String, String)> {
    let root = Path::new(GAME_LOOP).join(dir);
    let mut paths = Vec::new();
    sources(&root, &mut paths);
    assert!(!paths.is_empty(), "no sources in {}", root.display());
    paths.sort();
    let name = |p: &Path| p.strip_prefix(&root).unwrap().display().to_string();
    paths
        .iter()
        .map(|p| (name(p), std::fs::read_to_string(p).unwrap()))
        .collect()
}

/// The functions at the top level of a file, tests not among them.
fn helpers(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut is_test = false;
    for line in text.lines() {
        if line.starts_with("#[") {
            is_test |= line.contains("test]") || line.contains("test(");
            continue;
        }
        let code = line
            .trim_start_matches("pub(crate) ")
            .trim_start_matches("pub(super) ")
            .trim_start_matches("pub ")
            .trim_start_matches("async ");
        if let Some(rest) = code.strip_prefix("fn ") {
            let end = rest.find(['(', '<']).unwrap_or(rest.len());
            if !std::mem::take(&mut is_test) {
                found.push(&rest[..end]);
            }
        }
    }
    found
}

/// A helper of its own in a test file wins over the shared one of the same
/// name without a warning, and the two seldom do the same.
#[test]
fn a_test_file_does_not_hide_a_shared_helper() {
    let shared = read("testutils");
    // `story` is imported by name, so its helpers hide nothing.
    let shared: BTreeMap<&str, &str> = shared
        .iter()
        .filter(|(file, _)| file != "story.rs")
        .flat_map(|(file, text)| helpers(text).into_iter().map(move |h| (h, file.as_str())))
        .collect();
    assert!(shared.contains_key("test_world"), "the scan reads helpers");
    let tests = read("tests");
    let hidden: Vec<String> = tests
        .iter()
        .flat_map(|(file, text)| {
            helpers(text)
                .into_iter()
                .filter(|h| shared.contains_key(h))
                .map(move |h| format!("{file}: {h}"))
        })
        .collect();
    assert!(
        hidden.is_empty(),
        "use the shared helper, or name what differs:\n{}",
        hidden.join("\n")
    );
}

#[test]
fn the_scan_tells_helpers_from_tests() {
    let text = "#[test]\nfn a() {}\n\n#[tokio::test]\nasync fn b() {}\n\n\
                fn c<T>(x: T) {}\npub(crate) fn d() {}\n    fn nested() {}\n";
    assert_eq!(helpers(text), ["c", "d"]);
}

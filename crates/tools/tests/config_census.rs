//! Config keys the datapack ships and no Rust code names.
//!
//! A key counts as read when its name is a string literal somewhere under
//! `crates/`. That is a text scan and it errs one way: a key whose name the
//! code assembles at run time (the flood protectors' `FloodProtector{Name}
//! Interval`, the siege tower and fortress commander lists) is counted as
//! unread although it is read. So the number is a ceiling on the real gap, and
//! the test is a ratchet: it may only go down.
//!
//! What it is for: a value the server hard-codes where Java reads the ini.
//! `Siege.ini`'s `SiegeClanMinLevel` and `BloodAllianceReward` were found that
//! way, with constants still holding the Interlude values.

use std::collections::BTreeSet;
use std::path::Path;

const CONFIG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/game/config");
const CRATES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

/// Keys in no string literal, 2026-12-30. Lower it when a key gets a reader.
/// Raised by 12 then: the `Chat` and `ClanSearch` flood slots, whose keys are
/// read under names put together like those of the other slots.
const UNREAD_KEYS: usize = 559;

fn walk(dir: &Path, extension: &str, visit: &mut dyn FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        panic!("config census: cannot read {}", dir.display());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, extension, visit);
        } else if path.extension().and_then(|e| e.to_str()) == Some(extension) {
            visit(&path);
        }
    }
}

/// `Key = value` lines of an ini file.
fn ini_keys(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| {
        let line = line.trim();
        let (key, _) = line.split_once('=')?;
        let key = key.trim();
        let named = key.starts_with(|c: char| c.is_ascii_alphabetic())
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
        named.then_some(key)
    })
}

/// Every `"Identifier"` string literal in a Rust source.
fn literals(source: &str, out: &mut BTreeSet<String>) {
    for piece in source.split('"').skip(1).step_by(2) {
        let named = piece.starts_with(|c: char| c.is_ascii_alphabetic())
            && piece
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
        if named {
            out.insert(piece.to_string());
        }
    }
}

#[test]
fn unread_config_keys_do_not_grow() {
    let mut named = BTreeSet::new();
    walk(Path::new(CRATES), "rs", &mut |path| {
        literals(
            &std::fs::read_to_string(path).unwrap_or_default(),
            &mut named,
        );
    });

    let mut unread = Vec::new();
    let mut total = 0usize;
    walk(Path::new(CONFIG), "ini", &mut |path| {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let file = path
            .strip_prefix(CONFIG)
            .unwrap_or(path)
            .display()
            .to_string();
        for key in ini_keys(&text) {
            total += 1;
            if !named.contains(key) {
                unread.push(format!("{file}: {key}"));
            }
        }
    });
    unread.sort();

    assert!(total > 1000, "only {total} config keys found");
    assert!(
        unread.len() <= UNREAD_KEYS,
        "{} config keys are named nowhere in the code (the limit is {UNREAD_KEYS}). \
         A new key needs a reader, not a constant:\n  {}",
        unread.len(),
        unread.join("\n  ")
    );
    assert_eq!(
        unread.len(),
        UNREAD_KEYS,
        "config keys gained readers: lower UNREAD_KEYS"
    );
}

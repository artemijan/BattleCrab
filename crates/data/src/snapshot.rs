//! A binary cache of the parsed dist catalogues, for test fixtures only. Every
//! failure falls back to parsing.

use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Bump when the meaning of the encoded bytes changes in a way neither the
/// datapack nor [`LAYOUT_SOURCES`] shows.
const SNAPSHOT_FORMAT: u32 = 2;

/// Must cover every source that can change an encoding, or old bytes decode
/// silently wrong.
const LAYOUT_SOURCES: &[&str] = &["src"];

const SKIPPED_DIST_SUBDIR: &str = "geodata";

pub(crate) fn cached<T: Serialize + DeserializeOwned>(
    name: &str,
    dist_root: &str,
    parse: impl FnOnce() -> T,
) -> T {
    if let Some(value) = load(name, dist_root) {
        return value;
    }
    let value = parse();
    store(name, dist_root, &value);
    value
}

pub(crate) fn load<T: DeserializeOwned>(name: &str, dist_root: &str) -> Option<T> {
    read(&snapshot_path(name, dist_root)?)
}

pub(crate) fn store<T: Serialize>(name: &str, dist_root: &str, value: &T) {
    if let Some(path) = snapshot_path(name, dist_root) {
        write(&path, value);
    }
}

fn snapshot_path(name: &str, dist_root: &str) -> Option<PathBuf> {
    let fingerprint = fingerprint(dist_root)?;
    Some(snapshot_dir().join(format!("{name}-{fingerprint:016x}.bin")))
}

fn snapshot_dir() -> PathBuf {
    target_dir().join("dist-snapshots")
}

fn fingerprint(dist_root: &str) -> Option<u64> {
    static MEMO: OnceLock<(String, Option<u64>)> = OnceLock::new();
    let take = || {
        let run = std::env::var("NEXTEST_RUN_ID").ok();
        shared_in_run(&snapshot_dir(), run.as_deref(), dist_root, || {
            let mut h = DefaultHasher::new();
            SNAPSHOT_FORMAT.hash(&mut h);
            h.write_u64(dist_fingerprint(dist_root)?);
            h.write_u64(layout_fingerprint());
            Some(h.finish())
        })
    };
    let (root, fp) = MEMO.get_or_init(|| (dist_root.to_string(), take()));
    if root == dist_root { *fp } else { take() }
}

/// Computed once per nextest run, not per process: a datapack edit is seen by
/// the next run, not by the one in progress.
fn shared_in_run(
    dir: &Path,
    run: Option<&str>,
    dist_root: &str,
    take: impl FnOnce() -> Option<u64>,
) -> Option<u64> {
    let Some(run) = run else { return take() };
    let path = dir.join("run-fingerprint");
    let key = format!("{run} {dist_root} ");
    let left = std::fs::read_to_string(&path).ok();
    if let Some(fp) = left.and_then(|s| s.strip_prefix(&key)?.parse().ok()) {
        return Some(fp);
    }
    let fp = take()?;
    write_bytes(&path, format!("{key}{fp}").as_bytes());
    Some(fp)
}

fn dist_fingerprint(dist_root: &str) -> Option<u64> {
    let mut h = DefaultHasher::new();
    hash_tree(&mut h, Path::new(dist_root), Some(SKIPPED_DIST_SUBDIR))?;
    Some(h.finish())
}

fn layout_fingerprint() -> u64 {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut h = DefaultHasher::new();
    for rel in LAYOUT_SOURCES {
        let path = manifest.join(rel);
        if path.is_dir() {
            hash_tree(&mut h, &path, None);
        } else {
            hash_entry(&mut h, &path);
        }
    }
    h.finish()
}

fn hash_tree(h: &mut DefaultHasher, root: &Path, skip: Option<&str>) -> Option<()> {
    let mut stack = vec![root.to_path_buf()];
    // Directory order is unspecified, so the fold must not depend on order.
    let mut acc = 0u64;
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).ok()?.flatten() {
            let path = entry.path();
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if is_dir {
                if skip.is_some_and(|s| path.file_name().is_some_and(|n| n == s)) {
                    continue;
                }
                stack.push(path);
            } else {
                let mut e = DefaultHasher::new();
                hash_entry(&mut e, &path);
                acc = acc.wrapping_add(e.finish());
            }
        }
    }
    h.write_u64(acc);
    Some(())
}

fn hash_entry(h: &mut DefaultHasher, path: &Path) {
    path.hash(h);
    if let Ok(meta) = std::fs::metadata(path) {
        meta.len().hash(h);
        if let Ok(t) = meta.modified().and_then(|t| {
            t.duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| std::io::Error::other(e.to_string()))
        }) {
            t.as_nanos().hash(h);
        }
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    postcard::from_bytes(&bytes).ok()
}

fn write<T: Serialize>(path: &Path, value: &T) {
    if let Ok(bytes) = postcard::to_allocvec(value) {
        write_bytes(path, &bytes);
    }
}

/// Write to a process-unique temporary and rename, so parallel test processes
/// never read a half-written file.
fn write_bytes(path: &Path, bytes: &[u8]) {
    let Some(dir) = path.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join(format!(
        "{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    if std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn target_dir() -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_takes_the_fingerprint_once_and_the_next_run_again() {
        let dir = std::env::temp_dir().join(format!("l2r-run-fp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ask = |run, root, fp| shared_in_run(&dir, run, root, || Some(fp));
        assert_eq!(ask(Some("run-1"), "dist/", 7), Some(7));
        assert_eq!(ask(Some("run-1"), "dist/", 8), Some(7), "same run");
        assert_eq!(ask(Some("run-1"), "other/", 9), Some(9), "another root");
        assert_eq!(ask(Some("run-2"), "dist/", 10), Some(10), "next run");
        assert_eq!(ask(None, "dist/", 11), Some(11), "not under nextest");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_serialized_source_is_fingerprinted() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let covered: Vec<PathBuf> = LAYOUT_SOURCES.iter().map(|r| manifest.join(r)).collect();
        let mut stray = Vec::new();
        let mut stack = vec![manifest.join("src")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && std::fs::read_to_string(&path).is_ok_and(|s| s.contains("serde::Serialize"))
                    && !covered.iter().any(|c| path.starts_with(c) || path == *c)
                {
                    stray.push(path);
                }
            }
        }
        assert!(
            stray.is_empty(),
            "these carry a serde derive but are outside LAYOUT_SOURCES, so editing \
             them would not invalidate a dist snapshot: {stray:#?}"
        );
    }

    #[test]
    fn a_snapshot_decodes_to_what_the_parse_built() {
        let parsed = crate::SkillData::load_from(crate::DIST_GAME);
        let bytes = postcard::to_allocvec(&parsed).unwrap();
        let decoded: crate::SkillData = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(
            format!("{:?}", decoded.gaps()),
            format!("{:?}", parsed.gaps())
        );
        for (id, level) in [(1, 1), (1177, 5), (247, 3)] {
            assert_eq!(
                format!("{:?}", decoded.get(id, level)),
                format!("{:?}", parsed.get(id, level)),
                "skill {id} level {level}"
            );
        }
    }
}

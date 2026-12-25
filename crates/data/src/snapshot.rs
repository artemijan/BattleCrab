//! A binary cache of the parsed dist catalogues, for the test fixtures only.
//!
//! The suite runs under nextest, which gives every test its own process (see
//! the README for why), so the `LazyLock` catalogues in
//! `data::dist` are shared by exactly one test each: ~170 tests
//! re-parse the same real XML from scratch. That parse is the single largest
//! item in the suite — `SkillData` alone is 627 ms of the 1.15 s a full
//! `GameData::load_from` costs.
//!
//! [`cached`] parses once, writes the result to `target/dist-snapshots/` as
//! postcard, and lets every later process decode it instead: 627 ms → 85 ms for
//! `SkillData`. `GameData` is cached one catalogue per file (`data::dist`), so
//! a test decodes only the tables it reads; the staleness rules below apply
//! to every file alike, since all of them share the one fingerprint. Nothing
//! here is compiled into the server — the module is behind `cfg(test)` or
//! the `test-support` feature, and the running game always parses the
//! datapack it was pointed at.
//!
//! # Staleness
//!
//! A snapshot is only valid for the bytes it was made from *and* for the type
//! layout that wrote it, so the file name carries a hash of both:
//!
//! * every file under the dist root except `data/geodata` (tiles of up to
//!   gigabytes that no catalogue parses) — path, length and mtime;
//! * every source file that can change the encoding — [`LAYOUT_SOURCES`],
//!   guarded by [`tests::every_serialized_source_is_fingerprinted`] so a new
//!   `#[derive(Serialize)]` outside that scope fails the suite rather than
//!   silently decoding old bytes;
//! * [`SNAPSHOT_FORMAT`], for anything the two above cannot see.
//!
//! Deliberately *not* in the hash: the rest of the crate. Test and game-logic
//! edits are the common case, and invalidating on those would mean the cache
//! never survives the edit → build → test loop it exists for.
//!
//! Every failure path — unreadable directory, truncated file, decode error —
//! falls back to parsing. The cache can make the suite slower, never wrong.

use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Bump when the *meaning* of the encoded bytes changes in a way neither the
/// datapack nor [`LAYOUT_SOURCES`] can show — a change of encoding, say.
const SNAPSHOT_FORMAT: u32 = 2;

/// The sources whose contents decide how a catalogue encodes: the loaders and
/// their types. Paths are relative to the crate manifest. Since the loaders and
/// the model types they carry moved into this crate together, that is the
/// whole crate source: a config or model edit that cannot change an encoding
/// also invalidates the snapshots, which costs one re-parse and is never
/// stale.
const LAYOUT_SOURCES: &[&str] = &["src"];

/// The geodata no catalogue parses. Walking it would cost more than
/// the parse the cache is there to skip.
const SKIPPED_DIST_SUBDIR: &str = "geodata";

/// Parse `name`'s catalogue, or decode the snapshot of an earlier parse.
///
/// `dist_root` is the datapack the caller would have parsed; `parse` is that
/// parse, called on a miss (and on any cache failure). The value is written
/// back to the cache only when it was produced by `parse`.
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

/// The snapshot of `name` taken from `dist_root`, if a current one decodes.
/// For a caller whose parse yields more than one catalogue at a time (all of
/// `GameData`'s), so it can [`store`] them all on the one miss.
pub(crate) fn load<T: DeserializeOwned>(name: &str, dist_root: &str) -> Option<T> {
    read(&snapshot_path(name, dist_root)?)
}

/// Write `value` as the current snapshot of `name` taken from `dist_root`.
pub(crate) fn store<T: Serialize>(name: &str, dist_root: &str, value: &T) {
    if let Some(path) = snapshot_path(name, dist_root) {
        write(&path, value);
    }
}

/// `target/dist-snapshots/<name>-<fingerprint>.bin`, or `None` when the
/// fingerprint could not be taken (an unreadable dist root — parse and say
/// nothing, the parse will report the same problem in its own terms).
fn snapshot_path(name: &str, dist_root: &str) -> Option<PathBuf> {
    let fingerprint = fingerprint(dist_root)?;
    Some(snapshot_dir().join(format!("{name}-{fingerprint:016x}.bin")))
}

fn snapshot_dir() -> PathBuf {
    target_dir().join("dist-snapshots")
}

/// The fingerprint of `dist_root`, the layout and the format together. Every
/// caller in the suite passes the same root, so one memo covers a process; a
/// second root recomputes rather than answering wrong.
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

/// `take`'s answer, taken once per nextest run and not once per process.
///
/// The walk stats some 14 000 files, about 50 ms, and with 16 processes at it
/// the file system makes them queue: that was half of the suite's wall time.
/// The first test of a run leaves the answer in one file, under the run's id;
/// the next run has another id and walks again. So an edit to the datapack is
/// seen by the next run, not by the rest of the one in progress.
///
/// Outside nextest (`run` is `None`) every process walks for itself.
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

/// The layout half of the fingerprint, the same for every catalogue.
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

/// Fold every file under `root` (path, length, mtime) into `h`, skipping a
/// named immediate-child subdirectory. `None` when `root` cannot be walked.
///
/// Contents are deliberately not read: 100 MB of XML would cost more than the
/// parse. Length plus mtime is what every build system trusts for the same
/// job, and the datapack is a checked-out tree, not something tests rewrite
/// under themselves.
fn hash_tree(h: &mut DefaultHasher, root: &Path, skip: Option<&str>) -> Option<()> {
    let mut stack = vec![root.to_path_buf()];
    // Directory order is unspecified, so the fold has to be order-independent:
    // each entry hashes on its own and the results are summed.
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

/// Write via a process-unique temporary and rename, so the 16 test processes
/// that miss together cannot read each other's half-written file.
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

/// `CARGO_TARGET_DIR` when it is set (worktrees and CI override it), else the
/// workspace's own `target/`.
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

    /// The guard behind the fingerprint's narrow scope: if a type outside
    /// [`LAYOUT_SOURCES`] gains a serde derive and joins a cached catalogue,
    /// editing it would not invalidate the snapshots and tests would assert
    /// against bytes that no longer mean what they say. Failing here is the
    /// cheap version of that bug: add the file to `LAYOUT_SOURCES` (or, if it
    /// really is unreachable from a cached catalogue, note why below).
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

    /// The round trip the fixtures depend on: what a decode returns is what the
    /// parse produced. `SkillData` is the catalogue that pays for the cache and
    /// the one with the hand-rolled `#[serde(skip)]`-adjacent shapes, so it is
    /// the one worth checking end to end.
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

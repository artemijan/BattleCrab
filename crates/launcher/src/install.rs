//! The install worker: download `client.7z`, unpack it, done.
//!
//! Runs on a plain `std::thread`, not a tokio runtime. The work is a linear sequence
//! of blocking I/O with no concurrency to exploit, so async would add a runtime and
//! buy nothing. All progress reaches the UI over [`crate::progress`].

use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, bail};
use sevenz_rust2::{ArchiveReader, Password};

use crate::progress::{Phase, Reporter};

/// Report at most this often, in bytes moved. Reporting per read floods the channel
/// and costs more than the copy itself.
const REPORT_INTERVAL: u64 = 4 * 1024 * 1024;

/// Cooperative cancellation. Checked inside the copy loops and between archive
/// entries, so a cancel lands within a few megabytes rather than at the end of a
/// multi-gigabyte download.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    fn check(&self) -> anyhow::Result<()> {
        if self.is_cancelled() {
            bail!("cancelled");
        }
        Ok(())
    }
}

pub struct InstallRequest {
    pub client_url: String,
    pub install_dir: PathBuf,
    pub cancel: Cancel,
}

/// Runs a full install, reporting terminal state ([`Phase::Ready`] or
/// [`Phase::Failed`]) before returning so the UI never needs to poll the thread.
pub fn run(req: InstallRequest, reporter: Reporter) {
    match install(&req, &reporter) {
        Ok(()) => {
            tracing::info!("install complete");
            reporter.send(Phase::Ready);
        }
        Err(e) if req.cancel.is_cancelled() => {
            tracing::info!("install cancelled: {e}");
            reporter.send(Phase::Failed("Cancelled".into()));
        }
        Err(e) => {
            // `{e:#}` prints the whole anyhow context chain — the difference between
            // "install failed" and "install failed: connect timed out".
            tracing::error!("install failed: {e:#}");
            reporter.send(Phase::Failed(format!("{e:#}")));
        }
    }
}

fn install(req: &InstallRequest, reporter: &Reporter) -> anyhow::Result<()> {
    reporter.send(Phase::Connecting);

    std::fs::create_dir_all(&req.install_dir)
        .with_context(|| format!("cannot create {}", req.install_dir.display()))?;

    let http = Http::new()?;
    let manifest_url = manifest_url(&req.client_url)?;
    let stop = || req.cancel.is_cancelled();
    let manifest = fetch_manifest(&http, &manifest_url, &stop)?;
    // Checked between every stage, so a cancel during one never runs into the next.
    req.cancel.check()?;
    tracing::info!(
        "{} in {} parts ({} bytes)",
        manifest.archive,
        manifest.parts.len(),
        manifest.size
    );

    // The parts are staged rather than streamed straight into the extractor: 7z is a
    // random-access format whose index lives at the end of the archive, so it cannot
    // be extracted from a forward-only stream at all.
    let staging = req.install_dir.join(".launcher-cache");
    prepare_staging(&staging, &manifest)?;
    req.cancel.check()?;

    download_parts(&http, &manifest_url, &manifest, &staging, req, reporter)?;
    req.cancel.check()?;

    // Read in place as one virtual file — concatenating them first would need another
    // ~9 GB of disk for no benefit.
    let source = MultiPartReader::open(
        manifest
            .parts
            .iter()
            .map(|p| (staging.join(&p.name), p.size)),
    )?;
    extract(
        std::io::BufReader::with_capacity(1 << 20, source),
        &req.install_dir,
        req,
        reporter,
    )?;

    // Frees ~9 GB straight away. Keeping it would allow a re-extract without
    // re-downloading, but not at that price.
    let _ = std::fs::remove_dir_all(&staging);
    Ok(())
}

/// Parts downloaded at once. Each is its own HTTP/1.1 connection: a few parallel TCP
/// streams fill a link far better than one, and much better than multiplexing them
/// all over a single HTTP/2 connection that shares one congestion window.
const PARALLEL_PARTS: usize = 4;

/// Consecutive failed attempts, *without any bytes arriving*, before a part gives
/// up. Attempts that made progress reset the count, so a flaky link that drops every
/// few hundred megabytes still finishes.
const MAX_STALLED_ATTEMPTS: u32 = 6;

/// Name of the manifest the split script writes next to the parts.
const MANIFEST_NAME: &str = "manifest.json";

/// The folder, next to the old single-file URL, that holds the parts.
const PARTS_DIR: &str = "client";

/// The archive as published: one 7z file cut into byte ranges, each a separate file
/// small enough to be cached at the CDN edge (Cloudflare will not cache files over
/// 512 MB).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
struct Manifest {
    archive: String,
    size: u64,
    parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
struct Part {
    name: String,
    size: u64,
}

impl Manifest {
    fn validate(&self) -> anyhow::Result<()> {
        if self.parts.is_empty() {
            bail!("manifest lists no parts");
        }
        for p in &self.parts {
            // Names become both URLs and file names in the staging folder, so they
            // must be plain names — never paths.
            let plain = !p.name.is_empty()
                && p.name != "."
                && p.name != ".."
                && !p.name.contains(['/', '\\', ':'])
                && p.name != MANIFEST_NAME;
            if !plain {
                bail!("manifest has an invalid part name {:?}", p.name);
            }
        }
        let sum: u64 = self.parts.iter().map(|p| p.size).sum();
        if sum != self.size {
            bail!("manifest parts add up to {sum} bytes, not {}", self.size);
        }
        Ok(())
    }
}

/// `https://static.battlecrab.com/` → `https://static.battlecrab.com/client/manifest.json`.
///
/// The baked-in URL is the root everything is downloaded from; the client's parts
/// live in its `client/` folder. A trailing slash is optional.
fn manifest_url(base_url: &str) -> anyhow::Result<String> {
    let base = base_url.trim_end_matches('/');
    let host = base.split_once("://").map(|(_, rest)| rest);
    if host.is_none_or(|h| h.is_empty() || h.starts_with('/')) {
        bail!("download URL {base_url:?} is not an absolute URL");
    }
    Ok(format!("{base}/{PARTS_DIR}/{MANIFEST_NAME}"))
}

/// URL of a part, relative to the manifest that lists it.
fn part_url(manifest_url: &str, name: &str) -> String {
    let base = manifest_url
        .rsplit_once('/')
        .map_or(manifest_url, |(base, _)| base);
    format!("{base}/{name}")
}

/// How long a connection may go without delivering a single byte before it is
/// treated as stalled, dropped, and the part resumed on a fresh one.
const STALL_TIMEOUT: Duration = Duration::from_secs(30);

/// How often a waiting read wakes to check for cancellation.
const CANCEL_POLL: Duration = Duration::from_millis(250);

/// The HTTP client together with the runtime it runs on.
///
/// The async client rather than `reqwest::blocking`, because only it can detect a
/// stall: `read_timeout` bounds each read and resets whenever data arrives. The
/// blocking client accepts that setting but reads the body on the calling thread,
/// outside any runtime, where the timer cannot run (it panics). Its only timeout is
/// a cap on the *whole* transfer, which is wrong for a 500 MB part.
///
/// The worker threads stay ordinary threads; each one drives its own request with
/// [`Http::block_on`].
struct Http {
    rt: tokio::runtime::Runtime,
    client: reqwest::Client,
}

impl Http {
    fn new() -> anyhow::Result<Self> {
        Self::with_stall_timeout(STALL_TIMEOUT)
    }

    fn with_stall_timeout(stall: Duration) -> anyhow::Result<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("launcher-http")
            .enable_all()
            .build()?;
        let client = reqwest::Client::builder()
            .user_agent(concat!("battlecrab-launcher/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(30))
            // No overall timeout: a download may take as long as it needs,
            // provided bytes keep arriving.
            .read_timeout(stall)
            .tcp_keepalive(Duration::from_secs(20))
            .http1_only()
            .build()?;
        Ok(Self { rt, client })
    }

    /// Runs the future `make` builds to completion unless `stop` turns true first,
    /// in which case it is dropped — which aborts any request it has in flight and
    /// closes its connection — and `None` comes back within [`CANCEL_POLL`].
    ///
    /// Every network wait goes through here. A bare `block_on` waits as long as
    /// the network does — up to the connect or stall timeout, 30 s — and that is
    /// exactly how Cancel used to be ignored.
    fn run<F: std::future::Future>(
        &self,
        stop: &(dyn Fn() -> bool + Sync),
        make: impl FnOnce() -> F,
    ) -> Option<F::Output> {
        // Built inside the runtime: reqwest arms its timers when the future is
        // created, and outside a runtime that panics.
        let f = {
            let _guard = self.rt.enter();
            make()
        };
        let mut f = std::pin::pin!(f);
        loop {
            if stop() {
                return None;
            }
            let slice = self
                .rt
                .block_on(async { tokio::time::timeout(CANCEL_POLL, f.as_mut()).await });
            if let Ok(output) = slice {
                return Some(output);
            }
        }
    }
}

fn fetch_manifest(
    http: &Http,
    url: &str,
    stop: &(dyn Fn() -> bool + Sync),
) -> anyhow::Result<Manifest> {
    let mut last_err = None;
    for attempt in 0..3 {
        if attempt > 0 {
            sleep_unless(Duration::from_secs(2), stop);
        }
        let request = async {
            http.client
                .get(url)
                .timeout(Duration::from_secs(30))
                .send()
                .await?
                .error_for_status()?
                .json::<Manifest>()
                .await
        };
        let Some(result) = http.run(stop, || request) else {
            bail!("cancelled");
        };
        match result {
            Ok(m) => {
                m.validate()
                    .with_context(|| format!("bad manifest at {url}"))?;
                return Ok(m);
            }
            // A 404 will not fix itself; anything else might be transient.
            Err(e) if e.status().is_some_and(|s| s.is_client_error()) => {
                return Err(e).with_context(|| format!("requesting {url}"));
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap()).with_context(|| format!("requesting {url}"))
}

/// Keeps parts from an earlier, interrupted run of the *same* archive so they
/// resume, and discards everything if the published archive has changed since —
/// otherwise old and new bytes would be spliced into a corrupt archive.
fn prepare_staging(staging: &Path, manifest: &Manifest) -> anyhow::Result<()> {
    let saved = staging.join(MANIFEST_NAME);
    let same = std::fs::read(&saved)
        .ok()
        .and_then(|b| serde_json::from_slice::<Manifest>(&b).ok())
        .is_some_and(|m| m == *manifest);
    if !same && staging.exists() {
        tracing::info!("discarding staged parts from a different archive");
        std::fs::remove_dir_all(staging)
            .with_context(|| format!("cannot clear {}", staging.display()))?;
    }
    std::fs::create_dir_all(staging)
        .with_context(|| format!("cannot create {}", staging.display()))?;
    std::fs::write(&saved, serde_json::to_vec_pretty(manifest)?)?;
    Ok(())
}

/// Downloads every part, [`PARALLEL_PARTS`] at a time, each resumable and retried on
/// its own. The calling thread only reports aggregate progress.
fn download_parts(
    http: &Http,
    manifest_url: &str,
    manifest: &Manifest,
    staging: &Path,
    req: &InstallRequest,
    reporter: &Reporter,
) -> anyhow::Result<()> {
    let total = manifest.size;
    // Bytes already on disk from an interrupted run count as done from the start.
    let existing: u64 = manifest
        .parts
        .iter()
        .map(|p| file_len(&staging.join(&p.name)).min(p.size))
        .sum();
    let done = AtomicU64::new(existing);
    let next = AtomicUsize::new(0);
    // Set by the first part to fail for good, so the others stop instead of pulling
    // gigabytes for an install that has already failed.
    let abort = AtomicBool::new(false);
    let first_error: Mutex<Option<anyhow::Error>> = Mutex::new(None);

    let stop = || req.cancel.is_cancelled() || abort.load(Ordering::Relaxed);

    std::thread::scope(|s| {
        let workers: Vec<_> = (0..PARALLEL_PARTS.min(manifest.parts.len()))
            .map(|_| {
                s.spawn(|| {
                    loop {
                        if stop() {
                            return;
                        }
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(part) = manifest.parts.get(i) else {
                            return;
                        };
                        let url = part_url(manifest_url, &part.name);
                        let dest = staging.join(&part.name);
                        if let Err(e) = download_part(http, &url, &dest, part.size, &done, &stop) {
                            let mut slot = first_error.lock().unwrap();
                            if slot.is_none() {
                                *slot = Some(e);
                            }
                            abort.store(true, Ordering::Relaxed);
                            return;
                        }
                    }
                })
            })
            .collect();

        while workers.iter().any(|w| !w.is_finished()) {
            // Silent once cancelled: a progress report after Cancel would put the
            // UI straight back into "Downloading" while the workers wind down.
            if !req.cancel.is_cancelled() {
                reporter.send(Phase::Downloading {
                    done: done.load(Ordering::Relaxed),
                    total: Some(total),
                });
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });

    req.cancel.check()?;
    if let Some(e) = first_error.into_inner().unwrap() {
        return Err(e);
    }
    reporter.send(Phase::Downloading {
        done: total,
        total: Some(total),
    });
    Ok(())
}

/// Brings one part on disk to `expected` bytes, resuming from whatever is already
/// there with a `Range` request and retrying with backoff when the connection drops.
fn download_part(
    http: &Http,
    url: &str,
    dest: &Path,
    expected: u64,
    done: &AtomicU64,
    stop: &(dyn Fn() -> bool + Sync),
) -> anyhow::Result<()> {
    let mut stalled = 0u32;
    loop {
        if stop() {
            bail!("cancelled");
        }
        let have = file_len(dest);
        if have == expected {
            return Ok(());
        }
        if have > expected {
            // Not ours, or the part changed under us; start it over.
            done.fetch_sub(expected, Ordering::Relaxed);
            std::fs::remove_file(dest)?;
            continue;
        }

        let before = have;
        match fetch_range(http, url, dest, have, expected, done, stop) {
            Ok(()) => {}
            Err(Attempt::Fatal(e)) => return Err(e),
            Err(Attempt::Retry(e)) => {
                if stop() {
                    bail!("cancelled");
                }
                if file_len(dest) > before {
                    stalled = 0;
                } else {
                    stalled += 1;
                }
                if stalled >= MAX_STALLED_ATTEMPTS {
                    return Err(e.context(format!("giving up on {url}")));
                }
                let wait = Duration::from_secs(1 << stalled.min(4));
                tracing::warn!("{url}: {e:#}; retrying in {wait:?}");
                sleep_unless(wait, stop);
            }
        }
    }
}

enum Attempt {
    /// Worth trying again — a dropped connection, a 5xx, a rate limit.
    Retry(anyhow::Error),
    /// Will not get better by retrying — a missing part, a forbidden URL.
    Fatal(anyhow::Error),
}

/// One request for `dest`'s missing tail, appended as it arrives.
fn fetch_range(
    http: &Http,
    url: &str,
    dest: &Path,
    have: u64,
    expected: u64,
    done: &AtomicU64,
    stop: &(dyn Fn() -> bool + Sync),
) -> Result<(), Attempt> {
    use reqwest::StatusCode;

    let mut request = http.client.get(url);
    if have > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={have}-"));
    }
    let Some(sent) = http.run(stop, || request.send()) else {
        return Err(Attempt::Retry(anyhow::anyhow!("cancelled")));
    };
    let mut resp = sent
        .map_err(|e| Attempt::Retry(anyhow::Error::new(e).context(format!("requesting {url}"))))?;

    let status = resp.status();
    let mut file = match status {
        StatusCode::PARTIAL_CONTENT if have > 0 => std::fs::OpenOptions::new()
            .append(true)
            .open(dest)
            .map_err(|e| Attempt::Fatal(e.into()))?,
        // A full body — either a fresh start, or a server/cache that ignored the
        // range. Either way the file is rewritten from byte zero.
        StatusCode::OK | StatusCode::PARTIAL_CONTENT => {
            done.fetch_sub(have, Ordering::Relaxed);
            File::create(dest).map_err(|e| Attempt::Fatal(e.into()))?
        }
        StatusCode::RANGE_NOT_SATISFIABLE => {
            // What is on disk does not fit the part; drop it and start clean.
            done.fetch_sub(have, Ordering::Relaxed);
            let _ = std::fs::remove_file(dest);
            return Err(Attempt::Retry(anyhow::anyhow!("range not satisfiable")));
        }
        s if s.is_server_error()
            || s == StatusCode::TOO_MANY_REQUESTS
            || s == StatusCode::REQUEST_TIMEOUT =>
        {
            return Err(Attempt::Retry(anyhow::anyhow!("{url} returned {s}")));
        }
        s => return Err(Attempt::Fatal(anyhow::anyhow!("{url} returned {s}"))),
    };

    let mut written = file_len(dest);
    loop {
        // Cancellable even mid-stall. The stall timer lives in the body itself, so
        // it keeps counting while `run` polls in slices.
        let Some(next) = http.run(stop, || resp.chunk()) else {
            return Err(Attempt::Retry(anyhow::anyhow!("cancelled")));
        };
        let chunk = match next {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(e) => {
                let what = if e.is_timeout() {
                    format!(
                        "no data for {}s, connection stalled",
                        STALL_TIMEOUT.as_secs()
                    )
                } else {
                    "connection dropped mid-download".to_string()
                };
                return Err(Attempt::Retry(anyhow::Error::new(e).context(what)));
            }
        };
        let n = chunk.len();
        let buf = &chunk[..];
        if written + n as u64 > expected {
            done.fetch_sub(written, Ordering::Relaxed);
            drop(file);
            let _ = std::fs::remove_file(dest);
            return Err(Attempt::Retry(anyhow::anyhow!(
                "{url} is larger than the manifest says ({expected} bytes)"
            )));
        }
        file.write_all(&buf[..n])
            .map_err(|e| Attempt::Fatal(anyhow::Error::new(e).context("writing to disk")))?;
        written += n as u64;
        done.fetch_add(n as u64, Ordering::Relaxed);
    }
    file.flush().map_err(|e| Attempt::Fatal(e.into()))?;

    if written < expected {
        // The body ended early but cleanly; resume from here next attempt.
        return Err(Attempt::Retry(anyhow::anyhow!(
            "got {written} of {expected} bytes"
        )));
    }
    Ok(())
}

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

/// Sleeps in short slices so a cancel during a retry backoff lands promptly.
fn sleep_unless(total: Duration, stop: &(dyn Fn() -> bool + Sync)) {
    let deadline = std::time::Instant::now() + total;
    while std::time::Instant::now() < deadline && !stop() {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The parts on disk presented as the single archive they were cut from.
struct MultiPartReader {
    files: Vec<File>,
    /// Start offset of each part within the whole; one longer than `files`, the
    /// last entry being the total length.
    starts: Vec<u64>,
    pos: u64,
}

impl MultiPartReader {
    fn open(parts: impl IntoIterator<Item = (PathBuf, u64)>) -> anyhow::Result<Self> {
        let mut files = Vec::new();
        let mut starts = vec![0u64];
        for (path, size) in parts {
            let file =
                File::open(&path).with_context(|| format!("cannot open {}", path.display()))?;
            let actual = file.metadata()?.len();
            if actual != size {
                bail!("{} is {actual} bytes, expected {size}", path.display());
            }
            files.push(file);
            starts.push(starts.last().unwrap() + size);
        }
        Ok(Self {
            files,
            starts,
            pos: 0,
        })
    }

    fn len(&self) -> u64 {
        *self.starts.last().unwrap()
    }
}

impl Read for MultiPartReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        use std::io::{Seek, SeekFrom};
        if buf.is_empty() || self.pos >= self.len() {
            return Ok(0);
        }
        // The part containing `pos`: the last start that is <= pos.
        let i = self.starts.partition_point(|&s| s <= self.pos) - 1;
        let offset = self.pos - self.starts[i];
        let left_in_part = self.starts[i + 1] - self.pos;
        let want = buf.len().min(left_in_part as usize);
        let file = &mut self.files[i];
        file.seek(SeekFrom::Start(offset))?;
        let n = file.read(&mut buf[..want])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl std::io::Seek for MultiPartReader {
    fn seek(&mut self, from: std::io::SeekFrom) -> std::io::Result<u64> {
        use std::io::SeekFrom;
        let target = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(d) => self.len().checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        let Some(target) = target else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "seek before start of archive",
            ));
        };
        self.pos = target;
        Ok(target)
    }
}

/// Unpacks the 7z archive into `install_dir`.
///
/// Progress is in *uncompressed* bytes, which the archive index knows up front — so
/// unlike a streamed tarball this bar is honest about the real total.
///
/// Per-entry CRCs are verified by the decoder, which is where integrity checking
/// comes from now that there is no manifest carrying hashes.
fn extract<R: Read + std::io::Seek>(
    source: R,
    install_dir: &Path,
    req: &InstallRequest,
    reporter: &Reporter,
) -> anyhow::Result<()> {
    let mut reader =
        ArchiveReader::new(source, Password::empty()).context("cannot open the client archive")?;

    let total: u64 = reader
        .archive()
        .files
        .iter()
        .filter(|f| f.has_stream && !f.is_directory)
        .map(|f| f.size)
        .sum();
    tracing::info!("unpacking {} bytes", total);
    reporter.send(Phase::Extracting { done: 0, total });

    let mut done: u64 = 0;
    let mut last_reported = 0u64;
    let cancel = req.cancel.clone();

    reader
        .for_each_entries(|entry, stream| {
            if cancel.is_cancelled() {
                // Ends iteration; `install` turns this into the cancelled path.
                return Ok(false);
            }

            let Some(dest) = safe_join(install_dir, &entry.name) else {
                tracing::warn!("skipping entry outside the install dir: {}", entry.name);
                return Ok(true);
            };

            if entry.is_directory {
                std::fs::create_dir_all(&dest)?;
                return Ok(true);
            }
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }

            let mut out = BufWriter::new(File::create(&dest)?);
            let mut buf = vec![0u8; 1 << 20];
            loop {
                if cancel.is_cancelled() {
                    return Ok(false);
                }
                let n = stream.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n])?;
                done += n as u64;
                if done - last_reported >= REPORT_INTERVAL {
                    last_reported = done;
                    reporter.send(Phase::Extracting { done, total });
                }
            }
            out.flush()?;
            Ok(true)
        })
        .map_err(|e| anyhow::anyhow!("unpacking failed: {e}"))?;

    req.cancel.check()?;
    reporter.send(Phase::Extracting { done: total, total });
    Ok(())
}

/// Joins an archive-supplied path onto `root`, refusing anything that escapes it.
///
/// A malicious or malformed archive can carry `../` components or absolute paths;
/// without this check ("zip slip") an entry could be written anywhere the process can
/// write. Backslashes are normalised because 7z archives built on Windows use them.
fn safe_join(root: &Path, name: &str) -> Option<PathBuf> {
    use std::path::Component;

    let normalised = name.replace('\\', "/");
    let mut out = root.to_path_buf();
    for component in Path::new(&normalised).components() {
        match component {
            Component::Normal(part) => out.push(part),
            // Ignore no-ops; reject anything that climbs or re-roots.
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (out != root).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_accepts_normal_paths() {
        let root = Path::new("/game");
        assert_eq!(
            safe_join(root, "system/l2.exe"),
            Some(PathBuf::from("/game/system/l2.exe"))
        );
        // 7z archives written on Windows use backslashes.
        assert_eq!(
            safe_join(root, "system\\l2.exe"),
            Some(PathBuf::from("/game/system/l2.exe"))
        );
    }

    /// Zip-slip: without this the entry would be written outside the install dir.
    #[test]
    fn safe_join_rejects_escapes() {
        let root = Path::new("/game");
        assert_eq!(safe_join(root, "../evil.exe"), None);
        assert_eq!(safe_join(root, "system/../../evil.exe"), None);
        assert_eq!(safe_join(root, "/etc/passwd"), None);
        assert_eq!(safe_join(root, "..\\evil.exe"), None);
    }

    #[test]
    fn safe_join_rejects_empty_and_self() {
        assert_eq!(safe_join(Path::new("/game"), "."), None);
        assert_eq!(safe_join(Path::new("/game"), ""), None);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("launcher-install-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Builds a real 7z archive laid out like the client, unpacks it through the
    /// production path, and checks the result.
    ///
    /// This is the only test that exercises the actual 7z decoder rather than our
    /// path handling around it — everything else could pass with extraction
    /// completely broken.
    #[test]
    fn extracts_a_real_archive_and_the_game_is_then_findable() {
        let root = scratch("roundtrip");
        let src = root.join("src");
        // Nested under a top-level folder, which is how 7z archives usually arrive.
        std::fs::create_dir_all(src.join("L2_Client/system")).unwrap();
        std::fs::write(src.join("L2_Client/system/l2.exe"), b"MZ fake game").unwrap();
        std::fs::write(src.join("L2_Client/system/l2.ini"), b"[Game]\n").unwrap();

        let archive = root.join("client.7z");
        sevenz_rust2::compress_to_path(&src, &archive).expect("failed to build test archive");

        let install_dir = root.join("install");
        std::fs::create_dir_all(&install_dir).unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let req = InstallRequest {
            client_url: String::new(),
            install_dir: install_dir.clone(),
            cancel: Cancel::default(),
        };

        // Read back through uneven parts, so entries and the trailing index straddle
        // part boundaries — the way the published archive is actually consumed.
        let bytes = std::fs::read(&archive).unwrap();
        let cuts = [0, bytes.len() / 3, bytes.len() / 3 + 7, bytes.len()];
        let parts: Vec<_> = cuts
            .windows(2)
            .enumerate()
            .map(|(i, w)| {
                let path = root.join(format!("client.7z.{:03}", i + 1));
                std::fs::write(&path, &bytes[w[0]..w[1]]).unwrap();
                (path, (w[1] - w[0]) as u64)
            })
            .collect();
        let source = MultiPartReader::open(parts).unwrap();

        extract(source, &install_dir, &req, &Reporter::new(tx, None)).expect("extraction failed");

        let exe = install_dir.join("L2_Client/system/l2.exe");
        assert!(exe.is_file(), "l2.exe should have been unpacked");
        assert_eq!(
            std::fs::read(&exe).unwrap(),
            b"MZ fake game",
            "contents must survive"
        );

        // The whole point of unpacking: the Play button must light up afterwards.
        assert_eq!(
            crate::config::locate_game_exe(&install_dir),
            Some(exe),
            "the launcher must find the game it just installed"
        );
    }

    /// Cancelling must stop promptly rather than unpacking the remaining gigabytes.
    #[test]
    fn extraction_stops_when_cancelled() {
        let root = scratch("cancel");
        let src = root.join("src");
        std::fs::create_dir_all(src.join("system")).unwrap();
        for i in 0..8 {
            std::fs::write(src.join(format!("system/file{i}.dat")), vec![b'x'; 4096]).unwrap();
        }
        let archive = root.join("client.7z");
        sevenz_rust2::compress_to_path(&src, &archive).unwrap();

        let install_dir = root.join("install");
        let cancel = Cancel::default();
        cancel.cancel();
        let (tx, _rx) = std::sync::mpsc::channel();
        let req = InstallRequest {
            client_url: String::new(),
            install_dir: install_dir.clone(),
            cancel,
        };

        let source = File::open(&archive).unwrap();
        let result = extract(source, &install_dir, &req, &Reporter::new(tx, None));
        assert!(
            result.is_err(),
            "a cancelled extraction must not report success"
        );
    }

    #[test]
    fn manifest_sits_in_the_client_folder_under_the_download_url() {
        assert_eq!(
            manifest_url("https://static.example.com/").unwrap(),
            "https://static.example.com/client/manifest.json"
        );
        assert_eq!(
            manifest_url("https://static.example.com").unwrap(),
            "https://static.example.com/client/manifest.json"
        );
        assert_eq!(
            manifest_url("https://cdn.example.com/game/").unwrap(),
            "https://cdn.example.com/game/client/manifest.json"
        );
        assert_eq!(
            part_url(
                "https://cdn.example.com/client/manifest.json",
                "client.7z.001"
            ),
            "https://cdn.example.com/client/client.7z.001"
        );
        assert!(manifest_url("static.example.com").is_err());
        assert!(manifest_url("https:///").is_err());
    }

    #[test]
    fn manifest_rejects_paths_and_bad_totals() {
        let m = |name: &str, size| Manifest {
            archive: "client.7z".into(),
            size,
            parts: vec![Part {
                name: name.into(),
                size: 10,
            }],
        };
        assert!(m("client.7z.001", 10).validate().is_ok());
        assert!(m("../evil", 10).validate().is_err());
        assert!(m("a/b", 10).validate().is_err());
        assert!(m("a\\b", 10).validate().is_err());
        assert!(m("client.7z.001", 11).validate().is_err());
    }

    /// A tiny HTTP/1.1 file server honouring `Range`, which cuts the *first*
    /// response for every part off halfway — so each part has to resume. With
    /// `hang`, it stops sending instead of closing the connection.
    struct FlakyServer {
        port: u16,
        range_requests: Arc<AtomicUsize>,
    }

    impl FlakyServer {
        fn start(files: std::collections::HashMap<String, Vec<u8>>) -> Self {
            Self::start_with(files, false)
        }

        fn start_with(files: std::collections::HashMap<String, Vec<u8>>, hang: bool) -> Self {
            use std::io::{BufRead, BufReader};
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let files = Arc::new(files);
            let served = Arc::new(Mutex::new(std::collections::HashSet::<String>::new()));
            let range_requests = Arc::new(AtomicUsize::new(0));
            let ranges = range_requests.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let (files, served, ranges) = (files.clone(), served.clone(), ranges.clone());
                    std::thread::spawn(move || {
                        let mut reader = BufReader::new(stream.try_clone().unwrap());
                        let mut out = stream;
                        loop {
                            let mut line = String::new();
                            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                                return;
                            }
                            let path = line.split(' ').nth(1).unwrap_or("").to_string();
                            let mut from = 0usize;
                            loop {
                                let mut h = String::new();
                                reader.read_line(&mut h).unwrap();
                                if h.trim().is_empty() {
                                    break;
                                }
                                if let Some(v) = h.to_ascii_lowercase().strip_prefix("range:") {
                                    ranges.fetch_add(1, Ordering::Relaxed);
                                    let v = v.trim().trim_start_matches("bytes=");
                                    from = v.trim_end_matches('-').parse().unwrap();
                                }
                            }
                            let Some(body) = files.get(path.trim_start_matches('/')) else {
                                let _ = out.write_all(
                                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n",
                                );
                                continue;
                            };
                            let slice = &body[from..];
                            let status = if from > 0 {
                                "206 Partial Content"
                            } else {
                                "200 OK"
                            };
                            let head = format!(
                                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n",
                                slice.len()
                            );
                            out.write_all(head.as_bytes()).unwrap();
                            let first_time = served.lock().unwrap().insert(path.clone());
                            if first_time && !path.ends_with(".json") && slice.len() > 1 {
                                // Promise the whole body, deliver half, then
                                // either hang up or go silent with the socket
                                // still open — the stall a read timeout must catch.
                                let _ = out.write_all(&slice[..slice.len() / 2]);
                                let _ = out.flush();
                                if hang {
                                    std::thread::sleep(Duration::from_secs(60));
                                }
                                return;
                            }
                            out.write_all(slice).unwrap();
                        }
                    });
                }
            });
            Self {
                port,
                range_requests,
            }
        }
    }

    /// The whole pipeline: manifest, parallel parts, a dropped connection on every
    /// part resumed with `Range`, then extraction straight from the parts.
    #[test]
    fn installs_from_split_parts_resuming_dropped_connections() {
        let root = scratch("e2e");
        let src = root.join("src");
        std::fs::create_dir_all(src.join("system")).unwrap();
        std::fs::write(src.join("system/l2.exe"), b"MZ fake game").unwrap();
        // Poorly compressible, so the archive is big enough to cut into several parts.
        let noise: Vec<u8> = (0u32..200_000)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        std::fs::write(src.join("system/data.bin"), &noise).unwrap();
        let archive = root.join("client.7z");
        sevenz_rust2::compress_to_path(&src, &archive).unwrap();
        let bytes = std::fs::read(&archive).unwrap();

        let chunk = bytes.len().div_ceil(5);
        let mut files = std::collections::HashMap::new();
        let mut parts = Vec::new();
        for (i, piece) in bytes.chunks(chunk).enumerate() {
            let name = format!("client.7z.{:03}", i + 1);
            files.insert(format!("client/{name}"), piece.to_vec());
            parts.push(Part {
                name,
                size: piece.len() as u64,
            });
        }
        let manifest = Manifest {
            archive: "client.7z".into(),
            size: bytes.len() as u64,
            parts,
        };
        files.insert(
            "client/manifest.json".into(),
            serde_json::to_vec(&manifest).unwrap(),
        );
        let server = FlakyServer::start(files);

        let install_dir = root.join("install");
        let (tx, _rx) = std::sync::mpsc::channel();
        let req = InstallRequest {
            client_url: format!("http://127.0.0.1:{}/", server.port),
            install_dir: install_dir.clone(),
            cancel: Cancel::default(),
        };
        install(&req, &Reporter::new(tx, None)).expect("install failed");

        assert_eq!(
            std::fs::read(install_dir.join("system/data.bin")).unwrap(),
            noise
        );
        assert!(
            server.range_requests.load(Ordering::Relaxed) >= manifest.parts.len(),
            "every part was cut off once, so every part must have resumed"
        );
        assert!(
            !install_dir.join(".launcher-cache").exists(),
            "staged parts must be cleaned up"
        );
    }

    /// A connection that stays open but stops sending must be abandoned after the
    /// stall timeout and the part resumed — not waited on forever.
    #[test]
    fn a_stalled_connection_is_dropped_and_the_part_resumed() {
        let body: Vec<u8> = (0u32..300_000).map(|i| (i % 251) as u8).collect();
        let mut files = std::collections::HashMap::new();
        files.insert("client/client.7z.001".to_string(), body.clone());
        let server = FlakyServer::start_with(files, true);

        let dest = scratch("stall").join("client.7z.001");
        let http = Http::with_stall_timeout(Duration::from_secs(1)).unwrap();
        let url = format!("http://127.0.0.1:{}/client/client.7z.001", server.port);
        let done = AtomicU64::new(0);
        let started = std::time::Instant::now();

        download_part(&http, &url, &dest, body.len() as u64, &done, &|| false)
            .expect("the stalled part should resume and finish");

        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert_eq!(server.range_requests.load(Ordering::Relaxed), 1);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "took {:?}: the stall was waited out, not detected",
            started.elapsed()
        );
    }

    /// Runs a full install against `port`, cancels it after `after`, and returns
    /// how long `install` took to give up after the cancel.
    fn cancel_install_after(port: u16, root: &Path, after: Duration) -> Duration {
        let cancel = Cancel::default();
        let req = InstallRequest {
            client_url: format!("http://127.0.0.1:{port}/"),
            install_dir: root.join("install"),
            cancel: cancel.clone(),
        };
        let (tx, _rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || install(&req, &Reporter::new(tx, None)));
        std::thread::sleep(after);
        let cancelled_at = std::time::Instant::now();
        cancel.cancel();
        let result = worker.join().unwrap();
        let took = cancelled_at.elapsed();
        assert!(result.is_err(), "a cancelled install must not succeed");
        took
    }

    /// The server accepts the connection and never answers — a cancel while
    /// "Connecting" must not wait out the 30 s request timeout.
    #[test]
    fn cancel_stops_a_hung_manifest_request_at_once() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let held: Vec<_> = listener.incoming().flatten().collect();
            drop(held);
        });

        let took = cancel_install_after(
            port,
            &scratch("cancel-manifest"),
            Duration::from_millis(300),
        );
        assert!(took < Duration::from_secs(2), "took {took:?} to stop");
    }

    /// Mid-download, every part's connection goes silent. Cancel must stop at
    /// once (not after the 30 s stall timeout), and nothing may be written after.
    #[test]
    fn cancel_stops_a_stalled_download_at_once_and_nothing_continues() {
        let body: Vec<u8> = (0u32..400_000).map(|i| (i % 251) as u8).collect();
        let manifest = Manifest {
            archive: "client.7z".into(),
            size: body.len() as u64,
            parts: vec![Part {
                name: "client.7z.001".into(),
                size: body.len() as u64,
            }],
        };
        let mut files = std::collections::HashMap::new();
        files.insert("client/client.7z.001".to_string(), body);
        files.insert(
            "client/manifest.json".to_string(),
            serde_json::to_vec(&manifest).unwrap(),
        );
        let server = FlakyServer::start_with(files, true);

        let root = scratch("cancel-download");
        let took = cancel_install_after(server.port, &root, Duration::from_millis(800));
        assert!(took < Duration::from_secs(2), "took {took:?} to stop");

        let part = root.join("install/.launcher-cache/client.7z.001");
        let len = file_len(&part);
        assert!(len > 0, "the half that arrived should be kept for resuming");
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(file_len(&part), len, "nothing may download after Cancel");
    }
}

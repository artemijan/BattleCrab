//! The attribute readers every datapack XML loader in this module opens with.
//!
//! Each loader used to carry its own copy — 26 identical bodies for the string
//! read alone, half of them as a `let attr = |key|` closure over the current
//! element and half as a private `fn attr_str`. They are here instead.
//!
//! What is deliberately *not* here: the loaders whose readers only look alike.
//! `npc_data` unescapes XML entities (`normalized_value`) and `route_data`
//! matches attribute names case-insensitively. Those differences decide what a
//! datapack file means, so each keeps its own reader. Trim-vs-not is a
//! difference too, but it is an *argument* — `attr_i32_trimmed` — not a
//! separate reader. (Strict-vs-lossy UTF-8 used to be one as well; since
//! quick-xml 0.38 every value is already `str`, so there is nothing to decode.)
//!
//! Loaders that want the short `attr("id")` form keep a closure over the
//! current element; the closure body is one call to a reader here, which is the
//! point.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Every event in `content`, stopping at `Eof` **and at the first parse error**.
///
/// The loop body each loader used to open with: build a `Reader`, pump
/// `read_event()`, break on `Eof`, break on `Err`. Written out ~40 times in
/// four spellings — `while let Ok(event) =`, `match … { Ok(e) => e, Err(_) =>
/// break }`, and two flavours of matching the `Result` arm-by-arm — all with
/// the same meaning, which is why they are one iterator now. Yielding only the
/// events lets a caller keep its `match` (and its `continue`) exactly as it was,
/// minus the two arms that were never about the data.
///
/// Swallowing the error is the ported behaviour, not an oversight: a datapack
/// file that goes malformed halfway keeps whatever it declared up to that point,
/// so one bad edit costs the entries after it rather than the whole file. The
/// two loaders that would rather die — `experience` and `stat_bonus`, whose
/// tables the formulas cannot run without — panic in their own `Err` arm and so
/// keep their own loop.
pub fn events(content: &str) -> impl Iterator<Item = Event<'_>> {
    events_with(content, false)
}

/// Every element of `content` called `name`, with or without a body.
pub(crate) fn elements<'a>(content: &'a str, name: &str) -> impl Iterator<Item = BytesStart<'a>> {
    events(content).filter_map(move |event| match event {
        Event::Start(e) | Event::Empty(e) if e.name().as_ref() == name => Some(e),
        _ => None,
    })
}

/// [`events`] with `trim_text(true)`: the text events arrive stripped of the
/// indentation around them, and whitespace-only ones are dropped entirely. What
/// the loaders that read element *text* (`<classId>44</classId>`) want, and
/// nothing the attribute-only ones would notice.
pub(crate) fn events_trimmed(content: &str) -> impl Iterator<Item = Event<'_>> {
    events_with(content, true)
}

fn events_with(content: &str, trim_text: bool) -> impl Iterator<Item = Event<'_>> {
    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(trim_text);
    std::iter::from_fn(move || match reader.read_event() {
        Ok(Event::Eof) | Err(_) => None,
        Ok(event) => Some(event),
    })
}

/// The text of a file the server can run without: empty, with a warning that
/// names `what` was being loaded, when it cannot be read.
pub(crate) fn read_or_warn(what: &str, root: &str, file: &str) -> String {
    let path = format!("{root}{file}");
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        tracing::warn!("{what}: cannot read {path}: {e}");
        String::new()
    })
}

/// A table read from one datapack file. The server can run without the file:
/// the table is then empty, and a warning says so.
pub(crate) trait XmlTable: Default {
    /// Under the datapack root.
    const FILE: &'static str;
    /// What the log calls the table, and what it counts in it.
    const NAME: &'static str;
    const ENTRIES: &'static str;

    fn parse(&mut self, content: &str);
    fn entries(&self) -> usize;

    /// Reads [`Self::FILE`] under `root`, a prefix joined straight onto it.
    fn read(root: &str) -> Self {
        let mut table = Self::default();
        table.parse(&read_or_warn(Self::NAME, root, Self::FILE));
        let (name, count, entries) = (Self::NAME, table.entries(), Self::ENTRIES);
        tracing::info!("{name}: Loaded {count} {entries}.");
        table
    }
}

/// The text of a file that need not exist: empty when it cannot be read.
pub(crate) fn read_or_empty(root: &str, file: &str) -> String {
    std::fs::read_to_string(format!("{root}{file}")).unwrap_or_default()
}

/// The text of a datapack file the server cannot run without; panics with
/// `what` was being loaded when it is not there.
pub(crate) fn read_required(what: &str, root: &str, file: &str) -> String {
    let full_path = format!("{root}{file}");
    std::fs::read_to_string(&full_path).unwrap_or_else(|e| {
        let cwd = std::env::current_dir().unwrap();
        panic!(
            "{what}: cannot read {full_path}: {e}, CWD: {}",
            cwd.display()
        )
    })
}

/// Every `.xml` file directly inside `dir`, **sorted by path**.
///
/// Sorted because `read_dir` order is filesystem-dependent while the load order
/// is not free: the loaders that keep the first entry for a duplicate id (Java's
/// `putIfAbsent`) would otherwise pick a different one per machine. Every
/// caller sorted already; doing it here is what makes them one function.
///
/// A missing or unreadable directory yields an empty list — the datapack ships
/// some of these directories only on certain dists, and a loader with nothing
/// to read is not an error.
///
/// `pub` rather than crate-private because the offline tools and census tests
/// read the same directories the loaders do, and reading them the *same* way
/// is the point.
pub fn xml_files_in(dir: impl AsRef<Path>) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("xml"))
        .collect();
    paths.sort();
    paths
}

/// Every `.xml` file under `dir` **recursively**, sorted by path.
///
/// The [`xml_files_in`] counterpart for the datapack trees that nest by region
/// (`spawns/`, `teleporters/`). Same sort rationale, and unreadable
/// subdirectories are skipped rather than failing the load.
pub(crate) fn xml_files_under(dir: impl AsRef<Path>) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("xml") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir.as_ref(), &mut out);
    out.sort();
    out
}

/// The raw text of attribute `key`, or `None` when the element does not carry
/// it.
///
/// Entity references are **not** expanded — see the module note.
#[must_use]
pub fn attr_str(e: &BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .map(|a| a.value.into_owned())
}

/// [`attr_str`] with the attribute name matched whatever its case.
pub(crate) fn attr_str_ci(e: &BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref().eq_ignore_ascii_case(key))
        .map(|a| a.value.into_owned())
}

/// Attribute `key` parsed as a number or as an enum's datapack name — `None` if
/// absent *or* unparseable, which every caller treats the same way: fall back
/// to a default, or skip the entry.
pub(crate) fn attr_parse<T: FromStr>(e: &BytesStart, key: &str) -> Option<T> {
    attr_str(e, key)?.parse().ok()
}

/// [`attr_parse`] for the type most attributes have.
#[must_use]
pub fn attr_i32(e: &BytesStart, key: &str) -> Option<i32> {
    attr_parse(e, key)
}

/// Attribute `key` parsed as `i32` after trimming. Kept apart from
/// [`attr_i32`] on purpose: `instances.xml` and `ItemAuction.xml` pad some
/// numeric attributes with whitespace, and a plain `parse()` rejects those —
/// while trimming everywhere would quietly start accepting padded values in
/// files that have never contained any.
pub(crate) fn attr_i32_trimmed(e: &BytesStart, key: &str) -> Option<i32> {
    attr_str(e, key).and_then(|v| v.trim().parse().ok())
}

/// Attribute `key` parsed as `i64` — the [`attr_i32`] counterpart for counts and
/// timestamps that outgrow 32 bits.
pub(crate) fn attr_i64(e: &BytesStart, key: &str) -> Option<i64> {
    attr_parse(e, key)
}

/// Attribute `key` parsed as `f64` — chances, multipliers and stat values.
pub(crate) fn attr_f64(e: &BytesStart, key: &str) -> Option<f64> {
    attr_parse(e, key)
}

/// The table a loader's own `parse` makes of `content` alone.
#[cfg(test)]
pub(crate) fn parsed<T: Default>(parse: fn(&mut T, &str), content: &str) -> T {
    let mut data = T::default();
    parse(&mut data, content);
    data
}

/// Every attribute of `e` as `(name, value)` pairs, in document order.
///
/// The readers above answer "what is attribute X"; this one answers "what
/// attributes are there", which is what an attribute-*driven* format needs —
/// `<cond>`'s `<player races="…" level="…"/>`, where the attribute name
/// chooses the condition. Values are raw, matching [`attr_str`].
pub(crate) fn attr_pairs(e: &BytesStart) -> Vec<(String, String)> {
    e.attributes()
        .flatten()
        .map(|a| (a.key.as_ref().to_owned(), a.value.into_owned()))
        .collect()
}

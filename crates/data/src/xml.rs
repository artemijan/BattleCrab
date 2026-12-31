use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Stops at `Eof` and at the first parse error, so a file that goes malformed
/// halfway keeps what it declared up to there.
pub fn events(content: &str) -> impl Iterator<Item = Event<'_>> {
    events_with(content, false)
}

pub(crate) fn elements<'a>(content: &'a str, name: &str) -> impl Iterator<Item = BytesStart<'a>> {
    events(content).filter_map(move |event| match event {
        Event::Start(e) | Event::Empty(e) if e.name().as_ref() == name => Some(e),
        _ => None,
    })
}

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

pub(crate) fn read_or_warn(what: &str, root: &str, file: &str) -> String {
    let path = format!("{root}{file}");
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        tracing::warn!("{what}: cannot read {path}: {e}");
        String::new()
    })
}

pub(crate) trait XmlTable: Default {
    const FILE: &'static str;
    const NAME: &'static str;
    const ENTRIES: &'static str;

    fn parse(&mut self, content: &str);
    fn entries(&self) -> usize;

    /// `root` is a prefix joined straight onto the file path.
    fn read(root: &str) -> Self {
        let mut table = Self::default();
        table.parse(&read_or_warn(Self::NAME, root, Self::FILE));
        let (name, count, entries) = (Self::NAME, table.entries(), Self::ENTRIES);
        tracing::info!("{name}: Loaded {count} {entries}.");
        table
    }
}

pub(crate) fn read_or_empty(root: &str, file: &str) -> String {
    std::fs::read_to_string(format!("{root}{file}")).unwrap_or_default()
}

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

/// Sorted, because `read_dir` order is not fixed and loaders that keep the
/// first duplicate id depend on it. Empty for a missing or unreadable
/// directory.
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

/// Sorted by path, for the same reason as [`xml_files_in`].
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

/// Entity references are not expanded.
#[must_use]
pub fn attr_str(e: &BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .map(|a| a.value.into_owned())
}

pub(crate) fn attr_str_ci(e: &BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref().eq_ignore_ascii_case(key))
        .map(|a| a.value.into_owned())
}

pub(crate) fn attr_parse<T: FromStr>(e: &BytesStart, key: &str) -> Option<T> {
    attr_str(e, key)?.parse().ok()
}

#[must_use]
pub fn attr_i32(e: &BytesStart, key: &str) -> Option<i32> {
    attr_parse(e, key)
}

/// Kept apart from [`attr_i32`]: only some files pad numbers with whitespace,
/// and trimming everywhere would accept padding elsewhere.
pub(crate) fn attr_i32_trimmed(e: &BytesStart, key: &str) -> Option<i32> {
    attr_str(e, key).and_then(|v| v.trim().parse().ok())
}

pub(crate) fn attr_i64(e: &BytesStart, key: &str) -> Option<i64> {
    attr_parse(e, key)
}

pub(crate) fn attr_f64(e: &BytesStart, key: &str) -> Option<f64> {
    attr_parse(e, key)
}

#[cfg(test)]
pub(crate) fn parsed<T: Default>(parse: fn(&mut T, &str), content: &str) -> T {
    let mut data = T::default();
    parse(&mut data, content);
    data
}

pub(crate) fn attr_pairs(e: &BytesStart) -> Vec<(String, String)> {
    e.attributes()
        .flatten()
        .map(|a| (a.key.as_ref().to_owned(), a.value.into_owned()))
        .collect()
}

//! Every page goes through [`read_htm`], which strips html comments, tabs and
//! newlines. The client does not know `<!-- -->`: it shows the closing `-->` as
//! text.

use commons::number::ToNumber;
use rustc_hash::FxHashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{OnceLock, RwLock};

#[derive(Debug, Clone, Copy)]
pub struct HtmlSettings {
    pub check_encoding: bool,
}

impl Default for HtmlSettings {
    fn default() -> Self {
        Self {
            check_encoding: true,
        }
    }
}

static HTML_SETTINGS: OnceLock<HtmlSettings> = OnceLock::new();

pub fn set_html_settings(settings: HtmlSettings) {
    let _ = HTML_SETTINGS.set(settings);
}

fn settings() -> HtmlSettings {
    HTML_SETTINGS.get().copied().unwrap_or_default()
}

/// Carriage returns are deliberately left in.
#[must_use]
pub fn strip_htm(content: &str) -> String {
    strip_htm_with(content, settings(), "")
}

pub fn strip_htm_with(content: &str, settings: HtmlSettings, path: &str) -> String {
    let out = strip_htm_inner(content);
    if settings.check_encoding && !path.is_empty() && !out.is_ascii() {
        let rel = match path.find("data/") {
            Some(i) => &path[i..],
            None => path,
        };
        if !rel.starts_with("data/lang") {
            tracing::warn!("HTML encoding check: File {rel} contains non ASCII content.");
        }
    }
    out
}

fn strip_htm_inner(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        // An unterminated comment stays as it is.
        if let Some(end) = rest[start..].find("-->") {
            rest = &rest[start + end + "-->".len()..];
        } else {
            rest = &rest[start..];
            break;
        }
    }
    out.push_str(rest);
    out.retain(|c| c != '\t' && c != '\n');
    out
}

struct Cache {
    eager: bool,
    files: RwLock<FxHashMap<PathBuf, String>>,
}

static CACHE: OnceLock<Cache> = OnceLock::new();

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CacheStats {
    pub files: usize,
    pub bytes: u64,
}

impl CacheStats {
    #[must_use]
    pub fn megabytes(&self) -> f64 {
        self.bytes.to_f64() / 1_048_576.0
    }
}

pub fn install_cache(root: &str, eager: bool) -> CacheStats {
    let (files, stats) = if eager {
        load_tree(&data_dir(root))
    } else {
        (FxHashMap::default(), CacheStats::default())
    };
    let _ = CACHE.set(Cache {
        eager,
        files: RwLock::new(files),
    });
    stats
}

/// Eager mode reads without the lock and then swaps once.
pub fn reload_cache(root: &str) -> CacheStats {
    let Some(cache) = CACHE.get() else {
        return CacheStats::default();
    };
    if !cache.eager {
        write(cache).clear();
        return CacheStats::default();
    }
    let (files, stats) = load_tree(&data_dir(root));
    *write(cache) = files;
    stats
}

pub fn reload_cache_path(path: &Path) -> Option<CacheStats> {
    if !is_page_path(path) || !path.exists() {
        return None;
    }
    let Some(cache) = CACHE.get() else {
        return Some(CacheStats::default());
    };
    let (files, stats) = if path.is_dir() {
        load_tree(path)
    } else {
        let mut one = FxHashMap::default();
        let mut stats = CacheStats::default();
        if is_html(path)
            && let Some((text, bytes)) = load_file(path)
        {
            one.insert(path.to_path_buf(), text);
            stats = CacheStats { files: 1, bytes };
        }
        (one, stats)
    };
    write(cache).extend(files);
    Some(stats)
}

fn data_dir(root: &str) -> PathBuf {
    PathBuf::from(format!("{root}data"))
}

fn write(cache: &Cache) -> std::sync::RwLockWriteGuard<'_, FxHashMap<PathBuf, String>> {
    cache
        .files
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn is_html(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("htm") || e.eq_ignore_ascii_case("html"))
}

const PAGE_DIRS: [&str; 3] = ["html", "scripts", "lang"];

/// Security: part of a path comes from a client, so it must stay inside a page
/// folder; `..` and backslashes are refused.
fn is_page_path(path: &Path) -> bool {
    let mut parts = path.components().peekable();
    while let Some(part) = parts.next() {
        let in_pages = part.as_os_str() == "data"
            && parts
                .peek()
                .is_some_and(|next| PAGE_DIRS.iter().any(|dir| next.as_os_str() == *dir));
        if in_pages {
            return parts.all(|part| match part {
                Component::Normal(name) => !name.to_string_lossy().contains('\\'),
                _ => false,
            });
        }
    }
    false
}

fn load_tree(dir: &Path) -> (FxHashMap<PathBuf, String>, CacheStats) {
    let mut files = FxHashMap::default();
    let mut stats = CacheStats::default();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => pending.push(path),
                Ok(_) if is_html(&path) => {
                    if let Some((text, bytes)) = load_file(&path) {
                        stats.files += 1;
                        stats.bytes += bytes;
                        files.insert(path, text);
                    }
                }
                _ => {}
            }
        }
    }
    (files, stats)
}

fn load_file(path: &Path) -> Option<(String, u64)> {
    let raw = std::fs::read_to_string(path).ok()?;
    let shown = path.to_string_lossy();
    Some((strip_htm_with(&raw, settings(), &shown), raw.len() as u64))
}

pub fn read_htm(path: impl AsRef<Path>) -> Option<String> {
    let p = path.as_ref();
    if !is_html(p) || !is_page_path(p) {
        return None;
    }
    let Some(cache) = CACHE.get() else {
        return load_file(p).map(|(text, _)| text);
    };
    if let Some(hit) = cache
        .files
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(p)
    {
        return Some(hit.clone());
    }
    if cache.eager {
        return None;
    }
    let (text, _) = load_file(p)?;
    write(cache).insert(p.to_path_buf(), text.clone());
    Some(text)
}

pub fn read_htm_from_disk(path: impl AsRef<Path>) -> Option<String> {
    let p = path.as_ref();
    if !is_html(p) || !is_page_path(p) {
        return None;
    }
    load_file(p).map(|(text, _)| text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pages_inside_the_page_folders_are_read() {
        let root = scratch_root("guard");
        for file in [
            "data/html/default/1.htm",
            "data/scripts/quests/Q1/1.htm",
            "data/secret.htm",
            "data/html/notes.txt",
            "data/html/default/a\\1.htm",
        ] {
            std::fs::write(format!("{root}{file}"), "page").unwrap();
        }
        for good in [
            "data/html/default/1.htm",
            "data/scripts/quests/Q1/1.htm",
            "data//html/./default/1.htm",
            "data/../data/html/default/1.htm",
        ] {
            let path = format!("{root}{good}");
            assert_eq!(read_htm(&path).as_deref(), Some("page"), "{good}");
            assert_eq!(read_htm_from_disk(&path).as_deref(), Some("page"), "{good}");
        }
        for bad in [
            "data/html/../html/default/1.htm",
            "data/html/default/../default/1.htm",
            "data/html/../secret.htm",
            "data/secret.htm",
            "data/html/notes.txt",
            "data/html/default/a\\1.htm",
        ] {
            let path = format!("{root}{bad}");
            assert!(Path::new(&path).exists(), "{bad}: the file is there");
            assert_eq!(read_htm(&path), None, "{bad}");
            assert_eq!(read_htm_from_disk(&path), None, "{bad}");
        }
        let pages = PathBuf::from(format!("{root}data/html"));
        assert_eq!(read_htm(pages.join(format!("{root}data/secret.htm"))), None);
        assert!(reload_cache_path(&pages).is_some());
        assert!(reload_cache_path(&pages.join("..")).is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn strip_htm_drops_comments_tabs_and_newlines() {
        for (html, want) in [
            (
                "<Button action=\"a\">Ask</Button>\n\
                 <!-- <Button action=\"b\">Novices</Button> -->\n\
                 <Button action=\"c\">Quest</Button>\n",
                "<Button action=\"a\">Ask</Button><Button action=\"c\">Quest</Button>",
            ),
            (
                "<html>\n\t<body>hi</body>\n</html>",
                "<html><body>hi</body></html>",
            ),
            ("a<!-- one\ntwo -->b<!--x-->c", "abc"),
            ("keep<!-- dangling", "keep<!-- dangling"),
            ("a\r\nb", "a\rb"),
        ] {
            assert_eq!(strip_htm(html), want, "{html}");
        }
    }

    fn scratch_root(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("htm_cache_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data/html/default")).unwrap();
        std::fs::create_dir_all(dir.join("data/scripts/quests/Q1")).unwrap();
        format!("{}/", dir.display())
    }

    #[test]
    fn tree_load_takes_html_only_and_normalizes() {
        let root = scratch_root("tree");
        let raw = "<html>\n<!-- gone -->hi</html>";
        std::fs::write(format!("{root}data/html/default/30001.htm"), raw).unwrap();
        std::fs::write(format!("{root}data/scripts/quests/Q1/start.HTML"), "x").unwrap();
        std::fs::write(format!("{root}data/html/default/notes.txt"), "no").unwrap();
        std::fs::write(format!("{root}data/Routes.xml"), "<list/>").unwrap();

        let (files, stats) = load_tree(&data_dir(&root));
        assert_eq!(stats.files, 2);
        assert_eq!(stats.bytes, raw.len() as u64 + 1);
        assert_eq!(files.len(), 2);
        let key = PathBuf::from(format!("{root}data/html/default/30001.htm"));
        assert_eq!(files.get(&key).map(String::as_str), Some("<html>hi</html>"));
        assert!(files.contains_key(&PathBuf::from(format!(
            "{root}data/scripts/quests/Q1/start.HTML"
        ))));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn cache_keys_ignore_doubled_separators() {
        let root = scratch_root("keys");
        std::fs::write(format!("{root}data/html/default/1.htm"), "a").unwrap();
        let (files, _) = load_tree(&data_dir(&root));
        let sloppy = PathBuf::from(format!("{root}/data//html/default/1.htm"));
        assert!(files.contains_key(&sloppy));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn html_filter_is_extension_based_and_case_blind() {
        assert!(is_html(Path::new("a/b.htm")));
        assert!(is_html(Path::new("a/b.HTML")));
        assert!(!is_html(Path::new("a/b.htm.bak")));
        assert!(!is_html(Path::new("a/htm")));
    }
}

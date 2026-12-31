//! The `Say2` chat filters — `General.ini`'s `UseChatFilter` /
//! `ChatFilterChars` / `BanChatChannels`, plus the word list in
//! `config/chatfilter.txt`.
//!
//! Two unrelated things share this module because Java reads them from the same
//! block of `Config.java`:
//!
//! * the **say filter**, which rewrites matched words in an outgoing line
//!   (`Say2.checkText`), and
//! * **`BanChatChannels`**, which decides only which channels a chat-*banned*
//!   player gets the prohibition message on. Java's ban itself covers every
//!   channel — the `return` in `Say2` is unconditional — so this list changes
//!   what the player is *told*, not what gets through.
//!
//! The say filter ships **off** on this dist (`UseChatFilter = False`); it is
//! ported anyway, per the standing rule that a disabled flag is not a reason to
//! skip a port.

use super::general::general_ini;
use rustc_hash::FxHashSet;

use commons::config::PropertiesParser;
use regex::Regex;

use crate::enums::ChatType;

/// Java `Config.CHAT_FILTER_FILE`.
pub const CHAT_FILTER_FILE: &str = "config/chatfilter.txt";

#[derive(Debug, Clone, Default)]
pub struct ChatFilterConfig {
    /// `UseChatFilter` (Java's field is `USE_SAY_FILTER` — the key and the
    /// field disagree upstream; the *key* is what an operator sets).
    pub use_say_filter: bool,
    /// `ChatFilterChars` — what a matched word is replaced with (`^_^` here).
    pub filter_chars: String,
    /// The compiled `chatfilter.txt` patterns, in file order.
    ///
    /// Java compiles each line per message, inside `String.replaceAll("(?i)" +
    /// pattern, chars)`. Compiling once at load is the same match semantics,
    /// and it turns a malformed pattern from "every chat line by every player
    /// throws" into one warning at boot — the one deliberate deviation here.
    pub patterns: Vec<Regex>,
    /// `BanChatChannels`.
    pub ban_chat_channels: FxHashSet<ChatType>,
}

impl ChatFilterConfig {
    #[must_use]
    pub fn load_from(root: &str) -> Self {
        let words = crate::xml::read_or_warn("ChatFilter", root, CHAT_FILTER_FILE);
        Self::from_parts(&general_ini(root), &words)
    }

    pub fn from_parts(p: &PropertiesParser, filter_file: &str) -> Self {
        let patterns = compile_patterns(filter_file);
        if !patterns.is_empty() {
            tracing::info!("Loaded {} Filter Words.", patterns.len());
        }
        Self {
            use_say_filter: p.get_bool("UseChatFilter", false),
            filter_chars: p.get_string("ChatFilterChars", "^_^"),
            patterns,
            ban_chat_channels: parse_ban_channels(&p.get_string("BanChatChannels", "")),
        }
    }

    /// Java `Say2.checkText`: replace every match of every pattern, in file
    /// order, case-insensitively. Returns `None` when nothing changed, so the
    /// common case allocates nothing.
    #[must_use]
    pub fn filter(&self, text: &str) -> Option<String> {
        if !self.use_say_filter || self.patterns.is_empty() {
            return None;
        }
        let mut out = std::borrow::Cow::Borrowed(text);
        for pattern in &self.patterns {
            if let std::borrow::Cow::Owned(replaced) =
                pattern.replace_all(&out, self.filter_chars.as_str())
            {
                out = std::borrow::Cow::Owned(replaced);
            }
        }
        match out {
            std::borrow::Cow::Owned(s) => Some(s),
            std::borrow::Cow::Borrowed(_) => None,
        }
    }
}

/// Java: trim, drop blanks and `#` comments, keep the rest as regexes.
fn compile_patterns(body: &str) -> Vec<Regex> {
    body.lines()
        .map(str::trim)
        // A UTF-8 BOM on the first line would otherwise make it a non-comment.
        .map(|l| l.trim_start_matches('\u{feff}'))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|word| match Regex::new(&format!("(?i){word}")) {
            Ok(re) => Some(re),
            Err(e) => {
                tracing::warn!("chatfilter.txt: skipping invalid pattern '{word}': {e}");
                None
            }
        })
        .collect()
}

/// `GENERAL;SHOUT;WORLD;…` — Java `Enum.valueOf(ChatType.class, name)`.
///
/// A name this port has no variant for is skipped with a warning rather than
/// aborting the load.
fn parse_ban_channels(raw: &str) -> FxHashSet<ChatType> {
    raw.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|name| {
            if let Ok(t) = name.parse() {
                Some(t)
            } else {
                tracing::warn!("BanChatChannels: no such chat channel '{name}' — ignored.");
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(ini: &str, words: &str) -> ChatFilterConfig {
        ChatFilterConfig::from_parts(&PropertiesParser::from_content("General.ini", ini), words)
    }

    /// The dist's own word list and replacement string.
    #[test]
    fn matched_words_are_replaced_case_insensitively() {
        let c = cfg(
            "UseChatFilter = True\nChatFilterChars = ^_^\n",
            "# comment\nsuck\nfuck\n",
        );
        assert_eq!(c.filter("you suck").as_deref(), Some("you ^_^"));
        assert_eq!(
            c.filter("SUCK and FuCk").as_deref(),
            Some("^_^ and ^_^"),
            "Java prefixes every pattern with (?i)"
        );
        assert_eq!(c.filter("perfectly fine"), None, "no match → no allocation");
    }

    /// Java matches a bare word anywhere in the line, substring included —
    /// `replaceAll` is not word-anchored. Pinned because it is surprising and
    /// an operator's list depends on it.
    #[test]
    fn a_pattern_matches_inside_a_longer_word() {
        let c = cfg("UseChatFilter = True\n", "ass\n");
        assert_eq!(c.filter("classic").as_deref(), Some("cl^_^ic"));
    }

    /// `UseChatFilter = False` (what this dist ships) leaves every line alone,
    /// even with a loaded word list.
    #[test]
    fn the_filter_is_inert_while_disabled() {
        let c = cfg("UseChatFilter = False\n", "suck\n");
        assert!(!c.use_say_filter);
        assert_eq!(c.filter("you suck"), None);
    }

    /// A comment, a blank line and a bad pattern are skipped, and do not take
    /// the rest of the list with them; a BOM must not turn the first comment
    /// into a pattern.
    #[test]
    fn a_line_that_is_no_pattern_is_skipped() {
        for (words, patterns, said, shown) in [
            (
                "\u{feff}# header\n\n  \nreal\n",
                1,
                "a real word",
                "a ^_^ word",
            ),
            ("good\n[unclosed\nalso_good\n", 2, "good", "^_^"),
        ] {
            let c = cfg("UseChatFilter = True\n", words);
            assert_eq!(c.patterns.len(), patterns, "{words:?}");
            assert_eq!(c.filter(said).as_deref(), Some(shown), "{words:?}");
        }
    }

    /// Every name resolves, `WORLD` included, and one with no `ChatType` is
    /// skipped rather than fatal: the deviation from Java, which throws an
    /// uncaught `IllegalArgumentException` out of `Enum.valueOf`.
    #[test]
    fn ban_channels_resolve_by_name_and_unknown_ones_are_skipped() {
        let c = cfg(
            "BanChatChannels = GENERAL;SHOUT; WORLD ;NOT_A_CHANNEL;;TRADE;HERO_VOICE;WHISPER\n",
            "",
        );
        assert_eq!(
            c.ban_chat_channels,
            FxHashSet::from_iter([
                ChatType::General,
                ChatType::Shout,
                ChatType::World,
                ChatType::Trade,
                ChatType::HeroVoice,
                ChatType::Whisper,
            ])
        );
    }
}

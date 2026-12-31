//! `BanChatChannels` only picks the channels where a chat-banned player is told
//! so; the ban itself covers every channel.

use super::general::general_ini;
use rustc_hash::FxHashSet;

use commons::config::PropertiesParser;
use regex::Regex;

use crate::enums::ChatType;

pub const CHAT_FILTER_FILE: &str = "config/chatfilter.txt";

#[derive(Debug, Clone, Default)]
pub struct ChatFilterConfig {
    pub use_say_filter: bool,
    pub filter_chars: String,
    pub patterns: Vec<Regex>,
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

fn compile_patterns(body: &str) -> Vec<Regex> {
    body.lines()
        .map(str::trim)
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

    #[test]
    fn a_pattern_matches_inside_a_longer_word() {
        let c = cfg("UseChatFilter = True\n", "ass\n");
        assert_eq!(c.filter("classic").as_deref(), Some("cl^_^ic"));
    }

    #[test]
    fn the_filter_is_inert_while_disabled() {
        let c = cfg("UseChatFilter = False\n", "suck\n");
        assert!(!c.use_say_filter);
        assert_eq!(c.filter("you suck"), None);
    }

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

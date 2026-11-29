//! `Custom/MultilingualSupport.ini` — port of
//! `config/custom/MultilingualSupportConfig`, read by `data::localisation`,
//! the player's language and the `.lang` voiced command.
//!
//! Off on this dist. On, every player has a language from the allowed list:
//! html is read from `data/lang/{lang}/` first, and the localisation files
//! there rewrite system messages, npc strings, npc names and `sendMessage`
//! text for a player whose language is not `en`. Java also turns
//! `CheckHtmlEncoding` off when this is on (the boot does the same).

use commons::config::PropertiesParser;
use commons::util::java_split;

pub const MULTILINGUAL_SUPPORT_CONFIG_FILE: &str = "config/Custom/MultilingualSupport.ini";

#[derive(Debug, Clone)]
pub struct MultilingualConfig {
    /// `MultiLangEnable`.
    pub enable: bool,
    /// `MultiLangDefault`, lower-cased: the language of a player whose stored
    /// one is not allowed.
    pub default: String,
    /// `MultiLangAllowed`, `;`-separated and lower-cased, in file order (the
    /// order `.lang` lists its buttons in).
    pub allowed: Vec<String>,
    /// `MultiLangVoiceCommand` — the `.lang` voiced command.
    pub voiced_allow: bool,
}

impl Default for MultilingualConfig {
    /// `MultilingualSupportConfig.load`'s defaults (the file absent).
    fn default() -> Self {
        Self {
            enable: false,
            default: "en".to_string(),
            allowed: vec!["en".to_string()],
            voiced_allow: true,
        }
    }
}

impl MultilingualConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(
            root,
            MULTILINGUAL_SUPPORT_CONFIG_FILE,
        ))
    }

    fn from_parser(p: &PropertiesParser) -> Self {
        let default = p.get_string("MultiLangDefault", "en").to_lowercase();
        let allowed: Vec<String> = java_split(&p.get_string("MultiLangAllowed", &default), ";")
            .into_iter()
            .map(str::to_lowercase)
            .collect();
        if !allowed.contains(&default) {
            tracing::warn!(
                "MultiLang[MultilingualSupportConfig.load()]: default language: {default} is not in allowed list!"
            );
        }
        Self {
            enable: p.get_bool("MultiLangEnable", false),
            default,
            allowed,
            voiced_allow: p.get_bool("MultiLangVoiceCommand", true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dist_file_reads_off_with_en_and_el() {
        let c = MultilingualConfig::from_parser(&PropertiesParser::load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../dist/game/config/Custom/MultilingualSupport.ini"
        )));
        assert!(!c.enable);
        assert_eq!(c.default, "en");
        assert_eq!(c.allowed, ["en", "el"]);
        assert!(c.voiced_allow);
    }
}

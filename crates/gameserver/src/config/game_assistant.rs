//! `GameAssistant.ini` (Java `GameAssistantConfig`): whether `ExOpenHtml`'s
//! type 5 opens the Dimensional Merchant's page. On in this dist.

use commons::config::PropertiesParser;

pub const GAME_ASSISTANT_CONFIG_FILE: &str = "config/GameAssistant.ini";

#[derive(Debug, Clone, Default)]
pub struct GameAssistantConfig {
    /// `GameAssistantEnabled` (Java default False, True here).
    pub enabled: bool,
}

impl GameAssistantConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, GAME_ASSISTANT_CONFIG_FILE);
        Self {
            enabled: p.get_bool("GameAssistantEnabled", false),
        }
    }
}

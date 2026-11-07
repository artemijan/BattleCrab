//! `Custom/OfflinePlay.ini` — port of `config/custom/OfflinePlayConfig`, read
//! by the `.offlineplay` voiced command and `OfflinePlayTable`.
//!
//! An offline player is a character whose client left while auto play kept
//! running: the `Player` stays in the world and goes on hunting.
//! `OfflinePlayAbnormalEffect` marks one with a visual effect, one picked at
//! random from the list as `OfflineAbnormalEffect` does for shops.

use commons::config::PropertiesParser;

pub const OFFLINE_PLAY_CONFIG_FILE: &str = "config/Custom/OfflinePlay.ini";

#[derive(Debug, Clone)]
pub struct OfflinePlayConfig {
    /// `EnableOfflinePlayCommand` — the `.offlineplay` voiced command.
    pub enable_command: bool,
    /// `RestoreAutoPlayOffliners` — store the offline players and bring them
    /// back at boot.
    pub restore_offliners: bool,
    /// `OfflinePlayPremium` — only premium accounts may use the command.
    pub premium: bool,
    /// `OfflinePlayLogoutOnDeath` — a dead offline player's corpse leaves
    /// after ten seconds instead of the usual corpse time.
    pub logout_on_death: bool,
    /// `OfflinePlayDisconnectSameAccount` — seeing the character list of the
    /// account removes its offline players.
    pub disconnect_same_account: bool,
    /// `OfflinePlayLoginMessage` — an announcement at every login, empty for
    /// none.
    pub login_message: String,
    /// `OfflinePlaySetNameColor` / `OfflinePlayNameColor` (bare hex).
    pub set_name_color: bool,
    pub name_color: i32,
    /// `OfflinePlayAbnormalEffect` — abnormal visual effect names, resolved to
    /// client ids. Unknown names are dropped where Java's `Enum.valueOf` would
    /// throw.
    pub abnormal_effects: Vec<i16>,
}

impl Default for OfflinePlayConfig {
    /// `OfflinePlayConfig.load`'s defaults (the file absent).
    fn default() -> Self {
        Self {
            enable_command: false,
            restore_offliners: true,
            premium: false,
            logout_on_death: true,
            disconnect_same_account: false,
            login_message: String::new(),
            set_name_color: false,
            name_color: 0x0080_8080,
            abnormal_effects: Vec::new(),
        }
    }
}

impl OfflinePlayConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, OFFLINE_PLAY_CONFIG_FILE))
    }

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enable_command: p.get_bool("EnableOfflinePlayCommand", d.enable_command),
            restore_offliners: p.get_bool("RestoreAutoPlayOffliners", d.restore_offliners),
            premium: p.get_bool("OfflinePlayPremium", d.premium),
            logout_on_death: p.get_bool("OfflinePlayLogoutOnDeath", d.logout_on_death),
            disconnect_same_account: p.get_bool(
                "OfflinePlayDisconnectSameAccount",
                d.disconnect_same_account,
            ),
            login_message: p.get_string("OfflinePlayLoginMessage", ""),
            set_name_color: p.get_bool("OfflinePlaySetNameColor", d.set_name_color),
            // Java: `Integer.decode("0x" + value)`.
            name_color: i32::from_str_radix(
                p.get_string("OfflinePlayNameColor", "808080").trim(),
                16,
            )
            .unwrap_or(d.name_color),
            abnormal_effects: p
                .get_string("OfflinePlayAbnormalEffect", "")
                .trim()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .filter_map(crate::model::skill::abnormal::abnormal_visual_client_id)
                .collect(),
        }
    }
}

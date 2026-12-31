use commons::config::{IniSection, PropertiesParser};

pub const OFFLINE_TRADE_CONFIG_FILE: &str = "config/Custom/OfflineTrade.ini";

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of OfflineTrade.ini"
)]
pub struct OfflineTradeConfig {
    pub trade_enable: bool,
    pub craft_enable: bool,
    pub mode_in_peace_zone: bool,
    pub mode_no_damage: bool,
    pub set_name_color: bool,
    pub name_color: i32,
    /// A palette: one effect is picked at random per trader, not all applied.
    /// Unknown names are dropped.
    pub abnormal_effects: Vec<i16>,
    pub fame: bool,
    pub restore_offliners: bool,
    /// 0 disables the check.
    pub max_days: i32,
    pub disconnect_finished: bool,
    pub disconnect_same_account: bool,
    pub store_in_realtime: bool,
    pub enable_offline_command: bool,
}

impl Default for OfflineTradeConfig {
    fn default() -> Self {
        Self {
            trade_enable: false,
            craft_enable: false,
            mode_in_peace_zone: false,
            mode_no_damage: false,
            set_name_color: false,
            name_color: 0x0080_8080,
            abnormal_effects: Vec::new(),
            fame: true,
            restore_offliners: false,
            max_days: 10,
            disconnect_finished: true,
            disconnect_same_account: false,
            store_in_realtime: true,
            enable_offline_command: true,
        }
    }
}

impl OfflineTradeConfig {
    #[must_use]
    pub fn any_enabled(&self) -> bool {
        self.trade_enable || self.craft_enable
    }
}

impl IniSection for OfflineTradeConfig {
    const FILE: &'static str = OFFLINE_TRADE_CONFIG_FILE;

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            trade_enable: p.get_bool("OfflineTradeEnable", d.trade_enable),
            craft_enable: p.get_bool("OfflineCraftEnable", d.craft_enable),
            mode_in_peace_zone: p.get_bool("OfflineModeInPeaceZone", d.mode_in_peace_zone),
            mode_no_damage: p.get_bool("OfflineModeNoDamage", d.mode_no_damage),
            set_name_color: p.get_bool("OfflineSetNameColor", d.set_name_color),
            name_color: i32::from_str_radix(p.get_string("OfflineNameColor", "808080").trim(), 16)
                .unwrap_or(d.name_color),
            fame: p.get_bool("OfflineFame", d.fame),
            abnormal_effects: p
                .get_string("OfflineAbnormalEffect", "")
                .split(&[',', ';'][..])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .filter_map(crate::model::skill::abnormal::abnormal_visual_client_id)
                .collect(),
            restore_offliners: p.get_bool("RestoreOffliners", d.restore_offliners),
            max_days: p.get_int("OfflineMaxDays", d.max_days),
            disconnect_finished: p.get_bool("OfflineDisconnectFinished", d.disconnect_finished),
            disconnect_same_account: p
                .get_bool("OfflineDisconnectSameAccount", d.disconnect_same_account),
            store_in_realtime: p.get_bool("StoreOfflineTradeInRealtime", d.store_in_realtime),
            enable_offline_command: p.get_bool("EnableOfflineCommand", d.enable_offline_command),
        }
    }
}

use commons::ini_settings;

pub const PVP_CONFIG_FILE: &str = "config/PVP.ini";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "the on/off keys of PVP.ini")]
pub struct PvpConfig {
    pub pvp_normal_time_ms: i32,
    pub pvp_pvp_time_ms: i32,
    pub max_reputation: i32,
    pub reputation_increase: i32,
    pub karma_drop_gm: bool,
    pub antifeed_enable: bool,
    pub antifeed_dualbox: bool,
    pub antifeed_disconnected_as_dualbox: bool,
    pub antifeed_interval_ms: i32,
}

impl PvpConfig {
    #[must_use]
    pub fn normal_ticks(&self) -> u64 {
        crate::model::ticks::ms_to_ticks(self.pvp_normal_time_ms)
    }
    #[must_use]
    pub fn pvp_ticks(&self) -> u64 {
        crate::model::ticks::ms_to_ticks(self.pvp_pvp_time_ms)
    }
}

ini_settings!(PvpConfig, PVP_CONFIG_FILE, {
    pvp_normal_time_ms: get_int("PvPVsNormalTime", 120_000),
    pvp_pvp_time_ms: get_int("PvPVsPvPTime", 60_000),
    max_reputation: get_int("MaxReputation", 500),
    reputation_increase: get_int("ReputationIncrease", 100),
    karma_drop_gm: get_bool("CanGMDropEquipment", false),
    antifeed_enable: get_bool("AntiFeedEnable", false),
    antifeed_dualbox: get_bool("AntiFeedDualbox", true),
    antifeed_disconnected_as_dualbox: get_bool("AntiFeedDisconnectedAsDualbox", true),
    antifeed_interval_ms: get_int("AntiFeedInterval", 120),
});

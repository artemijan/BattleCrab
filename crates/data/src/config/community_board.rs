use rustc_hash::{FxHashMap, FxHashSet};

use commons::config::{PropertiesParser, list_entry};

use super::general::general_ini;

pub const CUSTOM_COMMUNITY_BOARD_CONFIG_FILE: &str = "config/Custom/CommunityBoard.ini";

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of CommunityBoard.ini"
)]
pub struct CommunityBoardConfig {
    pub enabled: bool,
    pub bbs_default: String,
    pub custom_enabled: bool,

    pub currency_id: i32,
    pub enable_multisells: bool,
    pub enable_teleports: bool,
    pub enable_buffs: bool,
    pub enable_heal: bool,
    pub enable_delevel: bool,

    pub teleport_price: i64,
    pub buff_price: i64,
    pub heal_price: i64,
    pub delevel_price: i64,

    pub combat_disabled: bool,
    pub karma_disabled: bool,
    pub peace_only: bool,
    pub delevel_remove_abilities: bool,
    pub cast_animations: bool,

    pub community_premium_system: bool,
    pub premium_coin_id: i32,
    pub premium_price_per_day: i64,

    /// Anti-exploit whitelist: a bypass naming any other skill is silently
    /// skipped.
    pub available_buffs: FxHashSet<i32>,
    pub available_teleports: FxHashMap<String, (i32, i32, i32)>,
}

impl Default for CommunityBoardConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bbs_default: "_bbshome".to_string(),
            custom_enabled: false,
            currency_id: 57,
            enable_multisells: true,
            enable_teleports: true,
            enable_buffs: true,
            enable_heal: true,
            enable_delevel: false,
            teleport_price: 0,
            buff_price: 0,
            heal_price: 0,
            delevel_price: 0,
            combat_disabled: true,
            karma_disabled: true,
            peace_only: false,
            delevel_remove_abilities: false,
            cast_animations: false,
            community_premium_system: false,
            premium_coin_id: 57,
            premium_price_per_day: 1_000_000,
            available_buffs: FxHashSet::default(),
            available_teleports: FxHashMap::default(),
        }
    }
}

impl CommunityBoardConfig {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(root: &str) -> Self {
        let general = general_ini(root);
        let cb = PropertiesParser::load_rel(root, CUSTOM_COMMUNITY_BOARD_CONFIG_FILE);
        Self::from_parsers(&general, &cb)
    }

    #[must_use]
    pub fn from_parsers(general: &PropertiesParser, cb: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: general.get_bool("EnableCommunityBoard", d.enabled),
            bbs_default: general.get_string("BBSDefault", &d.bbs_default),
            custom_enabled: cb.get_bool("CustomCommunityBoard", d.custom_enabled),
            currency_id: cb.get_int("CommunityCurrencyId", d.currency_id),
            enable_multisells: cb.get_bool("CommunityEnableMultisells", d.enable_multisells),
            enable_teleports: cb.get_bool("CommunityEnableTeleports", d.enable_teleports),
            enable_buffs: cb.get_bool("CommunityEnableBuffs", d.enable_buffs),
            enable_heal: cb.get_bool("CommunityEnableHeal", d.enable_heal),
            enable_delevel: cb.get_bool("CommunityEnableDelevel", d.enable_delevel),
            teleport_price: cb.get_long("CommunityTeleportPrice", d.teleport_price),
            buff_price: cb.get_long("CommunityBuffPrice", d.buff_price),
            heal_price: cb.get_long("CommunityHealPrice", d.heal_price),
            delevel_price: cb.get_long("CommunityDelevelPrice", d.delevel_price),
            combat_disabled: cb.get_bool("CommunityCombatDisabled", d.combat_disabled),
            karma_disabled: cb.get_bool("CommunityKarmaDisabled", d.karma_disabled),
            peace_only: cb.get_bool("CommunityBoardPeaceOnly", d.peace_only),
            delevel_remove_abilities: cb
                .get_bool("DelevelRemoveAbilities", d.delevel_remove_abilities),
            cast_animations: cb.get_bool("CommunityCastAnimations", d.cast_animations),
            community_premium_system: cb
                .get_bool("CommunityPremiumSystem", d.community_premium_system),
            premium_coin_id: cb.get_int("CommunityPremiumBuyCoinId", d.premium_coin_id),
            premium_price_per_day: cb
                .get_long("CommunityPremiumPricePerDay", d.premium_price_per_day),
            available_buffs: cb.get_list("CommunityAvailableBuffs", "", ','),
            available_teleports: parse_teleport_list(&cb.get_string("CommunityTeleportList", "")),
        }
    }
}

fn parse_teleport_list(raw: &str) -> FxHashMap<String, (i32, i32, i32)> {
    raw.split(';')
        .filter_map(|entry| {
            let parts: Vec<&str> = entry.split(',').collect();
            let [name, x, y, z] = parts[..] else {
                return None;
            };
            Some((
                name.to_string(),
                (
                    list_entry("CommunityTeleportList", x)?,
                    list_entry("CommunityTeleportList", y)?,
                    list_entry("CommunityTeleportList", z)?,
                ),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_teleport_list_by_name() {
        let general = PropertiesParser::from_content("General.ini", "");
        let cb = PropertiesParser::from_content(
            "CommunityBoard.ini",
            "CommunityTeleportList = Old Town, 10,20,-30;Short,1,2;Word,x,2,3;\\\n  Harbor,4,5,6;\n",
        );
        let tps = CommunityBoardConfig::from_parsers(&general, &cb).available_teleports;
        assert_eq!(tps.get("Old Town"), Some(&(10, 20, -30)));
        assert_eq!(
            tps.get("Harbor"),
            Some(&(4, 5, 6)),
            "read past the broken entries and the continued line"
        );
        assert_eq!(tps.len(), 2, "the two broken entries are skipped");
    }
}

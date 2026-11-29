//! `Custom/VipSystem.ini` (Java `VipSystemConfig`): the VIP tiers
//! (`game_loop::character::vip`). Off in this dist.

use commons::config::PropertiesParser;

pub const VIP_CONFIG_FILE: &str = "config/Custom/VipSystem.ini";

/// Java's cap on `MaxVipLevel`.
const VIP_TIER_CAP: i32 = 10;

#[derive(Debug, Clone, Default)]
pub struct VipSystemConfig {
    /// `VipEnabled` (False here).
    pub enabled: bool,
    /// `PrimeAffectPoints`: the prime shop is not ported, so nothing reads
    /// it.
    pub prime_affect: bool,
    /// `LShopAffectPoints`: the limit shop and craft add VIP points.
    pub l_shop_affect: bool,
    /// `MaxVipLevel` (7 here), capped at 10.
    pub max_tier: i32,
}

impl VipSystemConfig {
    /// Java reads the other keys only with `VipEnabled`; off, they keep the
    /// field defaults (false, false, 0).
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, VIP_CONFIG_FILE);
        let enabled = p.get_bool("VipEnabled", false);
        if !enabled {
            return Self::default();
        }
        Self {
            enabled,
            prime_affect: p.get_bool("PrimeAffectPoints", false),
            l_shop_affect: p.get_bool("LShopAffectPoints", false),
            max_tier: p.get_int("MaxVipLevel", 7).min(VIP_TIER_CAP),
        }
    }
}

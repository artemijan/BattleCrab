use commons::config::{IniSection, PropertiesParser};
use commons::number::ToNumber;

#[derive(Debug, Clone)]
pub struct SellBuffsConfig {
    pub enabled: bool,
    /// What a sold cast costs the seller in MP: the skill's `mpConsume` times
    /// this.
    pub mp_multiplier: i32,
    pub payment_id: i32,
    pub min_price: i64,
    pub max_price: i64,
    pub max_buffs: usize,
}

impl Default for SellBuffsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mp_multiplier: 1,
            payment_id: 57,
            min_price: 100_000,
            max_price: 100_000_000,
            max_buffs: 15,
        }
    }
}

impl IniSection for SellBuffsConfig {
    const FILE: &'static str = "config/Custom/SellBuffs.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: p.get_bool("SellBuffEnable", d.enabled),
            mp_multiplier: p.get_int("MpCostMultipler", d.mp_multiplier),
            payment_id: p.get_int("PaymentID", d.payment_id),
            min_price: p.get_long("MinimumPrice", d.min_price),
            max_price: p.get_long("MaximumPrice", d.max_price),
            max_buffs: p.get_int("MaxBuffs", d.max_buffs.to_i32()).to_usize(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_negative_buff_limit_is_none_at_all() {
        for (raw, expected) in [("12", 12), ("-1", 0)] {
            let cfg = SellBuffsConfig::from_parser(&PropertiesParser::from_content(
                "SellBuffs.ini",
                &format!("MaxBuffs = {raw}\n"),
            ));
            assert_eq!(cfg.max_buffs, expected, "MaxBuffs = {raw}");
        }
    }
}

//! `WorldExchange.ini` (Java `WorldExchangeConfig`): the L2-coin market the
//! client opens from its world exchange window
//! (`game_loop::commerce::world_exchange`).

use commons::config::PropertiesParser;

pub const WORLD_EXCHANGE_CONFIG_FILE: &str = "config/WorldExchange.ini";

#[derive(Debug, Clone)]
pub struct WorldExchangeConfig {
    /// `EnableWorldExchange` (True here): the master gate, also of
    /// `ExBRVersion`.
    pub enabled: bool,
    /// `WorldExchangeDefaultLanguage` ("en"). Java sorts by localised names
    /// for any other language, but it looks for `ItemNameLocalisation.xml`
    /// where the datapack ships `ItemNamesLocalisation.xml`, so none ever
    /// loads and the name sort always reads the item names.
    pub default_lang: String,
    /// `BidItemsIntervalStatusCheck` in ms (30000): the expiry sweep's period.
    pub save_interval: i64,
    /// `LCoinFee` (0.05): the cut a sale's payout loses.
    pub lcoin_tax: f64,
    /// `MaxLCoinFee` (20000, -1 for none).
    pub max_lcoin_tax: i64,
    /// `AdenaFee` (10000.0): the adena a listing costs per L2 coin of price.
    pub adena_fee: f64,
    /// `MaxAdenaFee` (-1, none).
    pub max_adena_fee: i64,
    /// `DBLazy` (False here): keep the listing rows in memory until shutdown.
    pub lazy_update: bool,
    /// `ItemSellPeriod` (14), `ItemBackPeriod` (120), `PaymentTakePeriod`
    /// (120), in days: how long a listing stays up, how long an expired one
    /// waits for its owner, and how long a sale's payment does.
    pub item_sell_period: i32,
    pub item_back_period: i32,
    pub payment_take_period: i32,
}

impl Default for WorldExchangeConfig {
    /// Java's defaults, which have the exchange on.
    fn default() -> Self {
        Self {
            enabled: true,
            default_lang: "en".to_string(),
            save_interval: 30000,
            lcoin_tax: 0.05,
            max_lcoin_tax: 20000,
            adena_fee: 10000.0,
            max_adena_fee: -1,
            lazy_update: false,
            item_sell_period: 14,
            item_back_period: 120,
            payment_take_period: 120,
        }
    }
}

impl WorldExchangeConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(
            root,
            WORLD_EXCHANGE_CONFIG_FILE,
        ))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        // `getDouble`: read as f64, where `get_float` would round 0.05 to f32.
        let double = |key: &str, default: f64| {
            p.get_string(key, "")
                .trim()
                .parse::<f64>()
                .unwrap_or(default)
        };
        Self {
            enabled: p.get_bool("EnableWorldExchange", d.enabled),
            default_lang: p.get_string("WorldExchangeDefaultLanguage", &d.default_lang),
            save_interval: p.get_long("BidItemsIntervalStatusCheck", d.save_interval),
            lcoin_tax: double("LCoinFee", d.lcoin_tax),
            max_lcoin_tax: p.get_long("MaxLCoinFee", d.max_lcoin_tax),
            adena_fee: double("AdenaFee", d.adena_fee),
            max_adena_fee: p.get_long("MaxAdenaFee", d.max_adena_fee),
            lazy_update: p.get_bool("DBLazy", d.lazy_update),
            item_sell_period: p.get_int("ItemSellPeriod", d.item_sell_period),
            item_back_period: p.get_int("ItemBackPeriod", d.item_back_period),
            payment_take_period: p.get_int("PaymentTakePeriod", d.payment_take_period),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let c = WorldExchangeConfig::load_from(crate::data::DIST_GAME);
        assert!(c.enabled && !c.lazy_update);
        assert_eq!(c.default_lang, "en");
        assert_eq!(
            (c.save_interval, c.max_lcoin_tax, c.max_adena_fee),
            (30000, 20000, -1)
        );
        assert_eq!((c.lcoin_tax, c.adena_fee), (0.05, 10000.0));
        assert_eq!(
            (
                c.item_sell_period,
                c.item_back_period,
                c.payment_take_period
            ),
            (14, 120, 120)
        );
    }
}

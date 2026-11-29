//! `data/PrimeShop.xml`, as Java's `PrimeShopData.parseDocument` reads it:
//! a `<list enabled="true">` of products (`PrimeShopGroup`), each holding
//! the items it gives (`PrimeShopItem`). The world side is
//! `game_loop::commerce::prime_shop`.
//!
//! As Java reads it:
//! - A list without `enabled="true"` holds nothing. The dist's is disabled.
//! - An item whose template is unknown ends the whole parse there; the
//!   products read before it stay.
//! - A product id read again replaces the first in its place.
//! - The days are read from `daysOfWeek` (default 127); the dist writes
//!   `dayOfWeek`, which nothing reads.

use crate::data::item_data::ItemData;
use crate::data::xml;
use crate::data::xml::{attr_i32, attr_str};
use quick_xml::events::Event;
use tracing::info;

pub const PRIME_SHOP_FILE: &str = "data/PrimeShop.xml";

/// `PrimeShopItem`: an item, its count, and its template's weight and
/// tradeable flag (1 or 0).
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct PrimeShopItem {
    pub id: i32,
    pub count: i32,
    pub weight: i32,
    pub tradable: i32,
}

/// `PrimeShopGroup`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PrimeShopGroup {
    pub br_id: i32,
    pub category: i32,
    pub payment_type: i32,
    pub price: i32,
    pub panel_type: i32,
    pub recommended: i32,
    pub start_sale: i32,
    pub end_sale: i32,
    pub days_of_week: i32,
    pub start_hour: i32,
    pub start_minute: i32,
    pub stop_hour: i32,
    pub stop_minute: i32,
    pub stock: i32,
    pub max_stock: i32,
    pub sale_percent: i32,
    pub min_level: i32,
    pub max_level: i32,
    pub min_birthday: i32,
    pub max_birthday: i32,
    pub account_daily_limit: i32,
    pub account_buy_limit: i32,
    pub is_vip_gift: bool,
    pub vip_tier: i32,
    pub items: Vec<PrimeShopItem>,
}

impl PrimeShopGroup {
    /// `getCount`: the items' counts summed.
    pub fn count(&self) -> i64 {
        self.items.iter().map(|i| i64::from(i.count)).sum()
    }

    /// `getWeight`: the items' weights summed, one each.
    pub fn weight(&self) -> i32 {
        self.items.iter().map(|i| i.weight).sum()
    }
}

/// `PrimeShopData._primeItems`, in insertion order.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PrimeShopData {
    pub items: Vec<PrimeShopGroup>,
}

impl PrimeShopData {
    pub fn load_from(root: &str, item_data: &ItemData) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{PRIME_SHOP_FILE}")) {
            data.parse(&content, item_data);
        }
        if data.items.is_empty() {
            info!("PrimeShopData: System is disabled.");
        } else {
            info!("PrimeShopData: Loaded {} items.", data.items.len());
        }
        data
    }

    fn parse(&mut self, content: &str, item_data: &ItemData) {
        let mut enabled = false;
        let mut depth = 0usize;
        let mut cur: Option<PrimeShopGroup> = None;
        for event in xml::events(content) {
            let (e, empty) = match event {
                Event::Start(e) => (e, false),
                Event::Empty(e) => (e, true),
                Event::End(end) => {
                    if depth == 2
                        && end.name().as_ref().eq_ignore_ascii_case("item")
                        && let Some(group) = cur.take()
                    {
                        self.put(group);
                    }
                    depth = depth.saturating_sub(1);
                    continue;
                }
                _ => continue,
            };
            let name = e.name().as_ref().to_ascii_lowercase();
            let level = depth + 1;
            if !empty {
                depth += 1;
            }
            match (level, name.as_str()) {
                (1, "list") => {
                    enabled =
                        attr_str(&e, "enabled").is_some_and(|v| v.eq_ignore_ascii_case("true"));
                }
                (2, "item") if enabled => {
                    let int = |k: &str, d: i32| attr_i32(&e, k).unwrap_or(d);
                    let group = PrimeShopGroup {
                        br_id: int("id", 0),
                        category: int("cat", 0),
                        payment_type: int("paymentType", 0),
                        price: int("price", 0),
                        panel_type: int("panelType", 0),
                        recommended: int("recommended", 0),
                        start_sale: int("startSale", 0),
                        end_sale: int("endSale", 0),
                        days_of_week: int("daysOfWeek", 127),
                        start_hour: int("startHour", 0),
                        start_minute: int("startMinute", 0),
                        stop_hour: int("stopHour", 0),
                        stop_minute: int("stopMinute", 0),
                        stock: int("stock", 0),
                        max_stock: int("maxStock", -1),
                        sale_percent: int("salePercent", 0),
                        min_level: int("minLevel", 0),
                        max_level: int("maxLevel", 0),
                        min_birthday: int("minBirthday", 0),
                        max_birthday: int("maxBirthday", 0),
                        account_daily_limit: int("accountDailyLimit", 0),
                        account_buy_limit: int("accountBuyLimit", 0),
                        is_vip_gift: attr_str(&e, "isVipGift")
                            .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                        vip_tier: int("vipTier", 0),
                        items: Vec::new(),
                    };
                    if empty {
                        self.put(group);
                    } else {
                        cur = Some(group);
                    }
                }
                (3, "item") => {
                    let Some(group) = cur.as_mut() else {
                        continue;
                    };
                    let item_id = attr_i32(&e, "itemId").unwrap_or(0);
                    let Some(template) = item_data.get(item_id) else {
                        tracing::error!(
                            "PrimeShopData: Item template null for itemId: {item_id} brId: {}",
                            group.br_id
                        );
                        return;
                    };
                    group.items.push(PrimeShopItem {
                        id: item_id,
                        count: attr_i32(&e, "count").unwrap_or(0),
                        weight: template.weight,
                        tradable: i32::from(template.is_tradable()),
                    });
                }
                _ => {}
            }
        }
    }

    /// `LinkedHashMap.put`.
    fn put(&mut self, group: PrimeShopGroup) {
        match self.items.iter_mut().find(|g| g.br_id == group.br_id) {
            Some(slot) => *slot = group,
            None => self.items.push(group),
        }
    }

    /// `getItem`.
    pub fn get(&self, br_id: i32) -> Option<&PrimeShopGroup> {
        self.items.iter().find(|g| g.br_id == br_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> ItemData {
        ItemData::from_templates(vec![crate::data::item_data::template::ItemTemplate {
            item_id: 57,
            weight: 3,
            ..Default::default()
        }])
    }

    /// The dist's list is disabled, so it holds nothing.
    #[test]
    fn the_dist_shop_is_disabled() {
        let data = PrimeShopData::load_from(crate::data::DIST_GAME, &items());
        assert!(data.items.is_empty());
    }

    /// An enabled list reads its products and their items; an unknown item
    /// ends the parse.
    #[test]
    fn an_enabled_list_reads_until_an_unknown_item() {
        let mut data = PrimeShopData::default();
        data.parse(
            r#"<list enabled="true">
                <item id="5" cat="2" price="250" daysOfWeek="3" isVipGift="true" vipTier="2">
                    <item itemId="57" count="10" />
                </item>
                <item id="6" price="1"><item itemId="999999" count="1" /></item>
                <item id="7" price="1" />
            </list>"#,
            &items(),
        );
        assert_eq!(data.items.len(), 1);
        let g = data.get(5).unwrap();
        assert_eq!(
            (g.category, g.price, g.days_of_week, g.max_stock),
            (2, 250, 3, -1)
        );
        assert!(g.is_vip_gift);
        assert_eq!(g.vip_tier, 2);
        assert_eq!(
            (g.items[0].id, g.items[0].count, g.items[0].weight),
            (57, 10, 3)
        );
        assert_eq!(g.count(), 10);
    }
}

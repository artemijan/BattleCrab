//! Port of `data/xml/ClanShopData` — `config/ClanShop.xml`, the clan shop's
//! products (`<clan level item count adena fame>`), in file order.
//!
//! Java drops a product whose item has no template. A product's `TradeItem`
//! is built with count 0, which `RequestExPledgeItemBuy`'s weight and slot
//! checks read (see `game_loop::clans::shop`).

use crate::ItemData;
use crate::xml;
use quick_xml::events::Event;
use tracing::info;

pub const CLAN_SHOP_FILE: &str = "config/ClanShop.xml";

/// Java `ClanShopProductHolder`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ClanShopProduct {
    pub clan_level: i32,
    pub item_id: i32,
    pub count: i32,
    pub adena: i64,
    pub fame: i32,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ClanShopData {
    products: Vec<ClanShopProduct>,
}

impl ClanShopData {
    pub fn load_from(file_path: &str, items: &ItemData) -> Self {
        let full_path = format!("{file_path}{CLAN_SHOP_FILE}");
        let content = std::fs::read_to_string(&full_path).unwrap_or_else(|e| {
            let cwd = std::env::current_dir().unwrap();
            panic!("ClanShopData: cannot read {full_path}: {e}, CWD: {cwd:?}")
        });
        let mut products = Vec::new();
        for event in xml::events(&content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            if e.name().as_ref() != "clan" {
                continue;
            }
            let item_id = xml::attr_i32(&e, "item").unwrap_or(0);
            if items.get(item_id).is_none() {
                info!(
                    "ClanShopData: Could not create clan shop item {item_id}, it does not exist."
                );
                continue;
            }
            products.push(ClanShopProduct {
                clan_level: xml::attr_i32(&e, "level").unwrap_or(0),
                item_id,
                count: xml::attr_i32(&e, "count").unwrap_or(0),
                adena: xml::attr_i64(&e, "adena").unwrap_or(0),
                fame: xml::attr_i32(&e, "fame").unwrap_or(0),
            });
        }
        info!(
            "ClanShopData: Loaded {} clan shop products.",
            products.len()
        );
        Self { products }
    }

    /// Java `getProducts()`.
    pub fn products(&self) -> &[ClanShopProduct] {
        &self.products
    }

    /// Java `getProduct(itemId)` — the first product for the item.
    pub fn product(&self, item_id: i32) -> Option<&ClanShopProduct> {
        self.products.iter().find(|p| p.item_id == item_id)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_for_test(&mut self, p: ClanShopProduct) {
        self.products.push(p);
    }
}

#[cfg(test)]
mod tests {
    use crate::dist;

    /// All 13 shipped products, in file order: the Air Bike first, the
    /// level-10 Stealth Detector last.
    #[test]
    fn loads_the_dist_shop() {
        let d = &dist::game_data().clan_shop;
        let p = d.products();
        assert_eq!(p.len(), 13);
        assert_eq!(
            (p[0].clan_level, p[0].item_id, p[0].adena, p[0].fame),
            (5, 36952, 10_000_000, 50_000)
        );
        let last = d.product(48283).unwrap();
        assert_eq!(
            (last.clan_level, last.adena, last.fame),
            (10, 500_000, 2000)
        );
    }
}

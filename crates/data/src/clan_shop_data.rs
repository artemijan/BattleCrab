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
    #[must_use]
    pub fn load_from(file_path: &str, items: &ItemData) -> Self {
        let content = xml::read_required("ClanShopData", file_path, CLAN_SHOP_FILE);
        Self::parse_str(&content, items)
    }

    fn parse_str(content: &str, items: &ItemData) -> Self {
        let mut products = Vec::new();
        for event in xml::events(content) {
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
    #[must_use]
    pub fn products(&self) -> &[ClanShopProduct] {
        &self.products
    }

    /// Java `getProduct(itemId)` — the first product for the item.
    #[must_use]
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
    use super::*;
    use crate::item_data::template::ItemTemplate;

    #[test]
    fn a_product_needs_an_item_and_the_first_one_answers() {
        let items = ItemData::from_templates(vec![ItemTemplate {
            item_id: 1,
            ..ItemTemplate::for_test()
        }]);
        let d = ClanShopData::parse_str(
            r#"<list>
            <clan level="3" item="9" count="1" adena="5" fame="5" />
            <clan level="4" item="1" count="1" adena="3000000000" fame="6" />
            <clan level="5" item="1" count="1" adena="7" fame="7" />
            </list>"#,
            &items,
        );
        assert_eq!(d.products().len(), 2, "9 is no item");
        let product = d.product(1).unwrap();
        assert_eq!((product.clan_level, product.adena), (4, 3_000_000_000));
        assert!(d.product(9).is_none());
    }
}

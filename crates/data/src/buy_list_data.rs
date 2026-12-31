//! Port of `data/xml/BuyListData` — every `data/buylists/*.xml` merchant
//! list plus `data/buylists/custom/*.xml` (the GM-shop lists opened via
//! `//buy`; Java parses both directories). The file name is the list id.
//!
//! Three of Java's rules live in the **`Product` constructor** rather than in
//! `parseDocument`, which is easy to miss when reading the loader alone:
//!
//! - **An undeclared `price` is not "no price".** `_price = (price < 0) ?
//!   item.getReferencePrice() : price` — a bare `<item id="6902" />` sells at
//!   the item's own reference price. 3079 of the 8198 product lines on the
//!   npc-served lists declare no price, so treating -1 as unbuyable takes 38 %
//!   of the merchant catalogue off the shelves.
//! - `restock_delay` is in **minutes** (`_restockDelay = restockDelay *
//!   60000`).
//! - Limited stock is `_maxCount > -1`, so `count="0"` is a stocked product
//!   with nothing left — not an unlimited one.
//!
//! `CorrectPrices` (General.ini, **True** here) floors a declared price at the
//! item's sell value (reference price / 2), but only `if … &&
//! (buyList.getNpcsAllowed() != null)` — the GM-shop lists under `custom/`
//! have no `<npcs>` block, and that is what keeps their `price="0"` lines free.
//!
//! The mutable half of a `Product` — how many are left and when they restock —
//! is **not** here: `world.data` is shared and immutable, so the counts live on
//! the `World` (`buy_list_stock`) and the rules in `game_loop/commerce/shop.rs`.

use commons::number::ToNumber;
use rustc_hash::FxHashMap;

use quick_xml::events::Event;
use tracing::{info, warn};

use super::item_data::ItemData;
use crate::xml;
use crate::xml::attr_str;

pub const BUYLISTS_DIR: &str = "data/buylists";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Product {
    pub item_id: i32,
    /// Adena price per unit. Never negative: an undeclared `price` was
    /// resolved to the item's reference price at load, exactly as Java's
    /// `Product` constructor does.
    pub price: i64,
    /// `baseTax` percent (the packet/charge multiply by `1 + base_tax/100`).
    pub base_tax: i32,
    /// `count` — the full stock. **-1 = unlimited**, which is what
    /// `has_limited_stock` tests; `0` is a real (empty) stock.
    pub max_count: i64,
    /// `restock_delay` converted from minutes to ms, like Java's constructor.
    /// -60000 when undeclared, which is unreachable: every one of this dist's
    /// 1928 limited-stock lines declares one.
    pub restock_delay_ms: i64,
}

impl Product {
    /// `Product.hasLimitedStock()`.
    #[must_use]
    pub fn has_limited_stock(&self) -> bool {
        self.max_count > -1
    }

    /// `Product.getPrice()` — the stored price, scaled by
    /// `Config.RATE_SIEGE_GUARDS_PRICE` when the item is a `CASTLE_GUARD`
    /// (the mercenary posting tickets, 11 of them on this dist). The rate
    /// ships as 1, so this is an identity here; it is a getter in Java and
    /// stays a getter here rather than being folded in at load, because the
    /// rate is config and the load is not.
    #[must_use]
    pub fn price_at(&self, template: &crate::item_data::template::ItemTemplate, rate: f64) -> i64 {
        if template.etc_item_type == crate::item_data::kinds::EtcItemType::CastleGuard {
            return (self.price.to_f64() * rate).to_i64();
        }
        self.price
    }

    /// Test hook: the shape 10 134 of this dist's 12 062 product lines have.
    #[must_use]
    pub fn unlimited(item_id: i32, price: i64, base_tax: i32) -> Self {
        Self {
            item_id,
            price,
            base_tax,
            max_count: -1,
            restock_delay_ms: -60_000,
        }
    }

    /// Test hook: the other 1928 — `count` in stock, restocking `minutes`
    /// after the first sale.
    #[must_use]
    pub fn limited(item_id: i32, price: i64, count: i64, minutes: i64) -> Self {
        Self {
            max_count: count,
            restock_delay_ms: minutes * 60_000,
            ..Self::unlimited(item_id, price, 0)
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct BuyList {
    pub list_id: i32,
    /// NPC ids allowed to serve this list (empty = nobody, like Java's
    /// null `npcsAllowed` — `isNpcAllowed` fails).
    pub npcs: Vec<i32>,
    pub products: Vec<Product>,
}

impl BuyList {
    #[must_use]
    pub fn is_npc_allowed(&self, npc_id: i32) -> bool {
        self.npcs.contains(&npc_id)
    }
    #[must_use]
    pub fn product(&self, item_id: i32) -> Option<&Product> {
        self.products.iter().find(|p| p.item_id == item_id)
    }
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct BuyListData {
    by_id: FxHashMap<i32, BuyList>,
}

impl BuyListData {
    #[must_use]
    pub fn load(items: &ItemData) -> Self {
        Self::load_from("", items, true, true)
    }

    pub fn load_from(
        file_path: &str,
        items: &ItemData,
        custom: bool,
        correct_prices: bool,
    ) -> Self {
        let mut by_id = FxHashMap::default();
        // Java parses "data/buylists" then "data/buylists/custom"; on an id
        // collision the later (custom) file wins.
        let dir = format!("{file_path}{BUYLISTS_DIR}");
        load_dir(&dir, items, correct_prices, &mut by_id);
        // `CustomBuyListLoad` (**True** here): the 143 GM-shop lists.
        if custom {
            load_dir(&format!("{dir}/custom"), items, correct_prices, &mut by_id);
        }
        info!("BuyListData: Loaded {} buy lists.", by_id.len());
        Self { by_id }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Test hook.
    pub fn insert_for_test(&mut self, list: BuyList) {
        self.by_id.insert(list.list_id, list);
    }

    /// Every list, in unspecified order — for whole-catalogue assertions.
    pub fn lists(&self) -> impl Iterator<Item = &BuyList> {
        self.by_id.values()
    }

    #[must_use]
    pub fn get(&self, list_id: i32) -> Option<&BuyList> {
        self.by_id.get(&list_id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}

fn load_dir(
    dir: &str,
    items: &ItemData,
    correct_prices: bool,
    by_id: &mut FxHashMap<i32, BuyList>,
) {
    for path in xml::xml_files_in(dir) {
        let Some(list_id) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.parse::<i32>().ok())
        else {
            warn!("BuyListData: non-numeric buylist file {}", path.display());
            continue;
        };
        if let Ok(content) = std::fs::read_to_string(&path) {
            by_id.insert(list_id, parse_str(&content, list_id, items, correct_prices));
        }
    }
}

fn parse_str(content: &str, list_id: i32, items: &ItemData, correct_prices: bool) -> BuyList {
    let mut list = BuyList {
        list_id,
        ..Default::default()
    };
    let mut default_base_tax = 0i32;
    let mut in_npcs = false;
    let mut in_npc = false;

    for event in xml::events(content) {
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let attr = |key: &str| attr_str(&e, key);
                match e.name().as_ref() {
                    "list" => {
                        default_base_tax =
                            attr("baseTax").and_then(|v| v.parse().ok()).unwrap_or(0);
                    }
                    "npcs" => in_npcs = true,
                    "npc" if in_npcs => in_npc = true,
                    "item" => {
                        let Some(item_id) = attr("id").and_then(|v| v.parse::<i32>().ok()) else {
                            continue;
                        };
                        let Some(template) = items.get(item_id) else {
                            warn!("BuyListData: item {item_id} not found (buylist {list_id})");
                            continue;
                        };
                        let declared: i64 =
                            attr("price").and_then(|v| v.parse().ok()).unwrap_or(-1);
                        // `Config.CORRECT_PRICES` (**True** on this dist):
                        // never sell below the item's own sell value — but
                        // only on a list an npc serves. The `getNpcsAllowed() != null`
                        // half is what leaves the GM shop's `price="0"` lines
                        // free, and it reads the block parsed *so far*, so it
                        // is document order that decides, like Java's.
                        let sell_price = template.sell_price();
                        let mut price = corrected_price(
                            declared,
                            sell_price,
                            !list.npcs.is_empty(),
                            correct_prices,
                            item_id,
                            list_id,
                        );
                        // `Product`'s constructor, not the parser: an
                        // undeclared price is the item's reference price.
                        if price < 0 {
                            price = template.price;
                        }
                        let base_tax = attr("baseTax")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(default_base_tax);
                        // `ProductList._products` is a `LinkedHashMap` by item
                        // id: a repeated line keeps the first one's place and
                        // takes its own values (129 such lines on the dist).
                        // Round 13: the port listed the item twice.
                        let product = Product {
                            item_id,
                            price,
                            base_tax,
                            max_count: attr("count").and_then(|v| v.parse().ok()).unwrap_or(-1),
                            // `restockDelay * 60000` — the attribute is minutes.
                            restock_delay_ms: attr("restock_delay")
                                .and_then(|v| v.parse::<i64>().ok())
                                .unwrap_or(-1)
                                * 60_000,
                        };
                        match list.products.iter_mut().find(|p| p.item_id == item_id) {
                            Some(slot) => *slot = product,
                            None => list.products.push(product),
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(t) if in_npc => {
                if let Ok(id) = t.into_inner().trim().parse::<i32>() {
                    list.npcs.push(id);
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "npcs" => in_npcs = false,
                "npc" => in_npc = false,
                _ => {}
            },
            _ => {}
        }
    }
    list
}

/// `BuyListData`'s `Config.CORRECT_PRICES` block: a product an npc sells may
/// not go for less than the item's own sell value (`referencePrice / 2`), or
/// players would buy from the shop and sell straight back at a profit.
///
/// Two halves decide whether it applies, and both matter:
///
/// * `getNpcsAllowed() != null` — the GM-shop lists under `custom/` declare no
///   `<npcs>` block, which is what leaves their `price="0"` lines free. It
///   reads the block parsed *so far*, so document order decides, as in Java.
/// * `price > -1` — an undeclared price is resolved to the item's reference
///   price afterwards, and is not floored here.
///
/// **It corrects nothing on the shipped datapack**: no npc-served line
/// undercuts its item's sell value, so the two settings produce identical
/// catalogues. The mechanism is pinned by the unit test below rather than by
/// the data.
fn corrected_price(
    declared: i64,
    sell_price: i64,
    npc_served: bool,
    correct_prices: bool,
    item_id: i32,
    list_id: i32,
) -> i64 {
    if !correct_prices || !npc_served || declared <= -1 || sell_price <= declared {
        return declared;
    }
    warn!(
        "BuyListData: buy price {declared} is less than sell price \
         {sell_price} for ItemID:{item_id} of buylist {list_id}."
    );
    sell_price
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::template::ItemTemplate;

    /// Items 1, 2 and 3, worth 100, 1000 and 1001.
    fn items() -> ItemData {
        ItemData::from_templates(
            [(1, 100), (2, 1000), (3, 1001)]
                .into_iter()
                .map(|(item_id, price)| ItemTemplate {
                    item_id,
                    price,
                    ..ItemTemplate::for_test()
                })
                .collect(),
        )
    }

    #[test]
    fn a_line_takes_the_lists_tax_and_the_items_price() {
        let list = parse_str(
            r#"<list baseTax="20"><npcs><npc>30001</npc></npcs>
            <item id="1" />
            <item id="2" price="600" baseTax="5" count="3" restock_delay="60" />
            <item id="3" price="10" />
            <item id="99" price="10" />
            </list>"#,
            7,
            &items(),
            true,
        );
        assert_eq!(list.list_id, 7);
        assert!(list.is_npc_allowed(30001));
        assert!(!list.is_npc_allowed(30002));
        assert_eq!(list.products.len(), 3, "99 is no item");

        let bare = list.product(1).unwrap();
        assert_eq!((bare.price, bare.base_tax), (100, 20));
        assert!(!bare.has_limited_stock());

        let limited = list.product(2).unwrap();
        assert_eq!((limited.price, limited.base_tax), (600, 5));
        assert!(limited.has_limited_stock());
        assert_eq!(limited.max_count, 3);
        assert_eq!(limited.restock_delay_ms, 3_600_000, "minutes to ms");

        // `CorrectPrices`: half of 1001.
        assert_eq!(list.product(3).unwrap().price, 500);
    }

    /// A repeated item keeps the first line's place and takes the last line's
    /// values; `count="0"` is an empty stock, not an unlimited one.
    #[test]
    fn a_repeated_line_replaces_the_first_in_place() {
        let list = parse_str(
            r#"<list><item id="1" price="60" /><item id="2" price="900" />
            <item id="1" price="70" count="0" restock_delay="1" /></list>"#,
            7,
            &items(),
            true,
        );
        let ids: Vec<i32> = list.products.iter().map(|p| p.item_id).collect();
        assert_eq!(ids, [1, 2]);
        assert_eq!(list.products[0].price, 70);
        assert!(list.products[0].has_limited_stock());
    }

    /// A list with no `<npcs>` is the GM shop's: nobody serves it, and its
    /// free lines stay free.
    #[test]
    fn a_gm_list_is_free_and_served_by_nobody() {
        let list = parse_str(
            r#"<list><item id="2" price="0" /></list>"#,
            7,
            &items(),
            true,
        );
        assert_eq!(list.product(2).unwrap().price, 0);
        assert!(!list.is_npc_allowed(30001));
    }

    /// The floor itself: an npc-served line below the item's sell value is
    /// raised to it.
    #[test]
    fn the_floor_applies_only_to_a_declared_price_on_an_npc_served_list() {
        // Corrected: npc-served, declared, and under the sell value.
        assert_eq!(corrected_price(100, 500, true, true, 1, 1), 500);
        // The GM shop has no `<npcs>`, which is what keeps `price="0"` free.
        assert_eq!(corrected_price(0, 500, false, true, 1, 1), 0);
        // `price > -1`: an undeclared price is resolved to the *reference*
        // price later, not floored here.
        assert_eq!(corrected_price(-1, 500, true, true, 1, 1), -1);
        // Already at or above the floor: untouched.
        assert_eq!(corrected_price(500, 500, true, true, 1, 1), 500);
        assert_eq!(corrected_price(900, 500, true, true, 1, 1), 900);
        // And the key switches the whole thing off.
        assert_eq!(corrected_price(100, 500, true, false, 1, 1), 100);
    }
}

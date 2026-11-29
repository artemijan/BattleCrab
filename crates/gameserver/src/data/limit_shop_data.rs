//! Ports of `data/xml/LimitShopData`, `LimitShopCraftData` and
//! `LimitShopClanData`: `LimitShop.xml` (the L-Coin store, shop 3),
//! `LimitShopCraft.xml` (special craft, shop 4) and `LimitShopClan.xml` (the
//! clan shop, shop 100), as `LimitShopProductHolder`s.
//!
//! Java quirks kept:
//! - The store keeps eight ingredients, craft and clan five; an ingredient
//!   whose item is unknown is skipped (a craft `costN` one is not checked).
//! - The store reads `enchant2` into the second production's enchant and
//!   nothing else of it; the clan shop ignores the production's `count`.
//! - Craft's `chance2` and `chance3` default to 100, `chance4` and `chance5`
//!   to 0.

use crate::data::item_data::ItemData;
use crate::data::xml;
use quick_xml::events::Event;
use tracing::{info, warn};

pub const LIMIT_SHOP_FILE: &str = "data/LimitShop.xml";
pub const LIMIT_SHOP_CRAFT_FILE: &str = "data/LimitShopCraft.xml";
pub const LIMIT_SHOP_CLAN_FILE: &str = "data/LimitShopClan.xml";

/// One of a product's five productions.
#[derive(Debug, Default, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct LimitShopProduction {
    pub id: i32,
    pub count: i64,
    pub chance: f32,
    pub announce: bool,
    pub enchant: i32,
}

/// `LimitShopProductHolder`.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct LimitShopProduct {
    pub id: i32,
    pub category: i32,
    pub min_level: i32,
    pub max_level: i32,
    pub ingredient_ids: Vec<i32>,
    pub ingredient_quantities: Vec<i64>,
    pub ingredient_enchants: Vec<i32>,
    pub productions: [LimitShopProduction; 5],
    pub account_daily_limit: i32,
    pub account_weekly_limit: i32,
    pub account_monthly_limit: i32,
    pub account_buy_limit: i32,
    pub keep_option: bool,
    pub keep_option_fee: i64,
    /// Which `costN` slots are a choice; empty outside craft.
    pub multi_choice: Vec<bool>,
    /// Each ingredient's `costN` slot, -1 for a plain one; empty outside
    /// craft.
    pub slot_mapping: Vec<i32>,
}

impl LimitShopProduct {
    /// `isMultiChoice(slot)`.
    pub fn is_multi_choice(&self, slot: i32) -> bool {
        usize::try_from(slot)
            .ok()
            .and_then(|s| self.multi_choice.get(s))
            .copied()
            .unwrap_or(false)
    }

    /// `getIngredientSlot(index)`.
    pub fn ingredient_slot(&self, index: usize) -> i32 {
        self.slot_mapping.get(index).copied().unwrap_or(-1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Shop,
    Craft,
    Clan,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct LimitShopData {
    pub shop: Vec<LimitShopProduct>,
    pub craft: Vec<LimitShopProduct>,
    pub clan: Vec<LimitShopProduct>,
}

impl LimitShopData {
    pub fn load_from(file_path: &str, items: &ItemData) -> Self {
        let data = Self {
            shop: load(file_path, LIMIT_SHOP_FILE, Kind::Shop, items),
            craft: load(file_path, LIMIT_SHOP_CRAFT_FILE, Kind::Craft, items),
            clan: load(file_path, LIMIT_SHOP_CLAN_FILE, Kind::Clan, items),
        };
        for (name, list) in [
            ("LimitShopData", &data.shop),
            ("LimitShopCraftData", &data.craft),
            ("LimitShopClanData", &data.clan),
        ] {
            if list.is_empty() {
                info!("{name}: System is disabled.");
            } else {
                info!("{name}: Loaded {} items.", list.len());
            }
        }
        data
    }

    /// `LimitShopData.getProduct(id)`.
    pub fn shop_product(&self, id: i32) -> Option<&LimitShopProduct> {
        self.shop.iter().find(|p| p.id == id)
    }

    /// `LimitShopCraftData.getProduct(id)`.
    pub fn craft_product(&self, id: i32) -> Option<&LimitShopProduct> {
        self.craft.iter().find(|p| p.id == id)
    }

    /// `LimitShopClanData.getProduct(id)`.
    pub fn clan_product(&self, id: i32) -> Option<&LimitShopProduct> {
        self.clan.iter().find(|p| p.id == id)
    }
}

/// A new product of `kind` with Java's array sizes and defaults.
fn new_product(kind: Kind, e: &quick_xml::events::BytesStart) -> LimitShopProduct {
    let slots = if kind == Kind::Shop { 8 } else { 5 };
    let mut product = LimitShopProduct {
        id: xml::attr_i32(e, "id").unwrap_or(0),
        category: xml::attr_i32(e, "category").unwrap_or(0),
        min_level: xml::attr_i32(e, "minLevel").unwrap_or(1),
        max_level: xml::attr_i32(e, "maxLevel").unwrap_or(999),
        ingredient_ids: vec![0; slots],
        ingredient_quantities: vec![0; slots],
        ingredient_enchants: vec![0; slots],
        ..Default::default()
    };
    product.productions[0] = LimitShopProduction {
        count: 1,
        chance: 100.0,
        ..Default::default()
    };
    if kind == Kind::Craft {
        product.multi_choice = vec![false; 5];
        product.slot_mapping = vec![-1; 5];
        for (i, production) in product.productions.iter_mut().enumerate().skip(1) {
            production.count = 1;
            production.chance = if i < 3 { 100.0 } else { 0.0 };
        }
    }
    product
}

/// The `<production>` element.
fn read_production(kind: Kind, product: &mut LimitShopProduct, e: &quick_xml::events::BytesStart) {
    let limit = |key| xml::attr_i32(e, key).unwrap_or(0);
    product.account_daily_limit = limit("accountDailyLimit");
    product.account_weekly_limit = limit("accountWeeklyLimit");
    product.account_monthly_limit = limit("accountMonthlyLimit");
    product.account_buy_limit = limit("accountBuyLimit");
    let first = &mut product.productions[0];
    first.id = xml::attr_i32(e, "id").unwrap_or(0);
    match kind {
        Kind::Shop => {
            first.count = xml::attr_i64(e, "count").unwrap_or(1);
            product.productions[1].enchant = xml::attr_i32(e, "enchant2").unwrap_or(0);
        }
        Kind::Clan => {}
        Kind::Craft => {
            for (i, production) in product.productions.iter_mut().enumerate() {
                let key = |name: &str| {
                    if i == 0 {
                        name.to_string()
                    } else {
                        format!("{name}{}", i + 1)
                    }
                };
                let default_chance = production.chance;
                if i > 0 {
                    production.id = xml::attr_i32(e, &key("id")).unwrap_or(0);
                }
                production.count = xml::attr_i64(e, &key("count")).unwrap_or(1);
                production.chance = xml::attr_str(e, &key("chance"))
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(default_chance);
                production.announce = xml::attr_str(e, &key("announce"))
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                production.enchant = xml::attr_i32(e, &key("enchant")).unwrap_or(0);
            }
        }
    }
}

fn load(file_path: &str, file: &str, kind: Kind, items: &ItemData) -> Vec<LimitShopProduct> {
    let Ok(content) = std::fs::read_to_string(format!("{file_path}{file}")) else {
        return Vec::new();
    };
    let mut products = Vec::new();
    let mut enabled = false;
    let mut product: Option<LimitShopProduct> = None;
    let mut ingredient_index = 0usize;
    // The `costN` slot an ingredient is read into.
    let mut cost_slot: Option<usize> = None;
    for event in xml::events_trimmed(&content) {
        match event {
            Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "list" => {
                enabled =
                    xml::attr_str(&e, "enabled").is_some_and(|v| v.eq_ignore_ascii_case("true"));
            }
            Event::Start(e) if enabled && e.name().as_ref() == "product" => {
                product = Some(new_product(kind, &e));
                ingredient_index = 0;
                cost_slot = None;
            }
            Event::Start(e) if kind == Kind::Craft && product.is_some() => {
                let name = e.name().as_ref().to_ascii_lowercase();
                if let Some(slot) = name
                    .strip_prefix("cost")
                    .and_then(|n| n.parse::<usize>().ok())
                    .filter(|n| (1..=5).contains(n))
                {
                    cost_slot = Some(slot - 1);
                    if let Some(p) = product.as_mut() {
                        p.multi_choice[slot - 1] = true;
                    }
                }
            }
            Event::End(e) if e.name().as_ref() == "product" => {
                if let Some(p) = product.take() {
                    products.push(p);
                }
            }
            Event::End(e) if e.name().as_ref().starts_with("cost") => cost_slot = None,
            Event::Empty(e) | Event::Start(e) => {
                let Some(p) = product.as_mut() else {
                    continue;
                };
                match e.name().as_ref() {
                    "ingredient" => {
                        let id = xml::attr_i32(&e, "id").unwrap_or(0);
                        let quantity = xml::attr_i64(&e, "count").unwrap_or(1);
                        let enchant = xml::attr_i32(&e, "enchant").unwrap_or(0);
                        if cost_slot.is_none() && id > 0 && items.get(id).is_none() {
                            warn!(
                                "LimitShop: Item template null for itemId: {id} in productId: {}",
                                p.id
                            );
                            continue;
                        }
                        // The store keeps only real items; craft and clan
                        // also keep virtual ones (honor coins, -700).
                        if kind == Kind::Shop && id <= 0 {
                            continue;
                        }
                        if ingredient_index < p.ingredient_ids.len() {
                            p.ingredient_ids[ingredient_index] = id;
                            p.ingredient_quantities[ingredient_index] = quantity;
                            p.ingredient_enchants[ingredient_index] = enchant;
                            if let Some(slot) = cost_slot {
                                p.slot_mapping[ingredient_index] = slot as i32;
                            }
                            ingredient_index += 1;
                        }
                    }
                    "production" => read_production(kind, p, &e),
                    "keepOption" | "__keepOption__" if kind == Kind::Craft => {
                        p.keep_option = true;
                        p.keep_option_fee = xml::attr_i64(&e, "adena").unwrap_or(0);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    products
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> LimitShopData {
        let items = ItemData::load_from_with(crate::data::DIST_GAME, false);
        LimitShopData::load_from(crate::data::DIST_GAME, &items)
    }

    #[test]
    fn loads_the_three_shops() {
        let data = data();
        assert_eq!(
            (data.shop.len(), data.craft.len(), data.clan.len()),
            (62, 756, 8)
        );

        let escape = data.shop_product(13).unwrap();
        assert_eq!(escape.category, 1);
        assert_eq!(escape.ingredient_ids.len(), 8);
        assert_eq!(
            (escape.ingredient_ids[0], escape.ingredient_quantities[0]),
            (91663, 20)
        );
        assert_eq!(
            (escape.productions[0].id, escape.productions[0].count),
            (91689, 1)
        );
        assert_eq!(escape.productions[0].chance, 100.0);
        assert_eq!(escape.productions[1].id, 0);

        let blessing = data.clan_product(300).unwrap();
        assert_eq!(
            (
                blessing.ingredient_ids[0],
                blessing.ingredient_quantities[0]
            ),
            (-700, 8)
        );
        assert_eq!(blessing.account_daily_limit, 15);
    }

    #[test]
    fn craft_reads_every_production_and_the_cost_slots() {
        let data = data();
        let five = data
            .craft
            .iter()
            .find(|p| p.productions[4].id > 0)
            .expect("an id5 product");
        assert!(five.productions[3].id > 0);
        let multi = data
            .craft
            .iter()
            .find(|p| p.multi_choice.iter().any(|&m| m))
            .expect("a costN product");
        assert!((0..5).any(|i| multi.ingredient_slot(i) >= 0));
        assert!(data.craft.iter().any(|p| p.keep_option));
    }
}

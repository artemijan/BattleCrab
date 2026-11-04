//! Port of the private store search and its sale history
//! (`managers/PrivateStoreHistoryManager`, `World.getSellingOrBuyingPlayers`,
//! `clientpackets/storereview/ExRequestPrivateStoreSearchList` and
//! `ExRequestPrivateStoreSearchStatistics`).
//!
//! Every private store sale is kept (`item_transaction_history`) until the
//! Wednesday weekly reset. The search lists the open stores' lines, filtered
//! by store kind, name and category, then the last `PrivateStoreReviewLimit`
//! sales of each item it found. The statistics are the five most sold items
//! and the five dearest sales.
//!
//! Java quirks kept:
//! - The list of open stores is cached for `PrivateStoreReviewCacheTime` ms,
//!   so a store opened since shows up only after it runs out.
//! - The stores come in `ConcurrentHashMap` order, by object id bucket, and
//!   that map never shrinks; the most sold items come in `HashMap` order, by
//!   item id bucket. Equal counts and prices keep those orders.
//! - A package store's sales are recorded as plain sales.
//! - A sale's price is the line's total; the history shows it per unit,
//!   rounded down.
//! - An unknown store kind finds nothing; an unknown category or subcategory
//!   finds everything.
//! - The history pages break at index 119 and every multiple of 119 after
//!   it, so the first page holds 120 lines and the rest 119.
//!
//! Not kept:
//! - Within one bucket Java's store order follows its player map; here it is
//!   by object id.
//! - A store closed within the cache time is skipped here; Java can still
//!   list its old sell lines when searching every kind.
//! - The statistics items carry object id 0 where Java allocates fresh ids.

use commons::network::PacketReader;

use super::private_store::{STORE_TYPE_BUY, STORE_TYPE_PACKAGE_SELL, STORE_TYPE_SELL};
use crate::data::item_data::kinds::{EtcItemType, ItemHandler, ItemKind};
use crate::data::item_data::template::ItemTemplate;
use crate::data::item_data::{
    SLOT_BROOCH, SLOT_CHEST, SLOT_FEET, SLOT_FULL_ARMOR, SLOT_GLOVES, SLOT_HEAD, SLOT_L_BRACELET,
    SLOT_L_EAR, SLOT_L_FINGER, SLOT_LEGS, SLOT_LR_EAR, SLOT_LR_FINGER, SLOT_NECK, SLOT_R_BRACELET,
    SLOT_R_EAR, SLOT_R_FINGER,
};
use crate::db::{DbCommand, ItemTransactionRow};
use crate::game_loop::World;
use crate::game_loop::helpers;
use crate::game_loop::space::position::maybe_position;
use crate::model::Player;
use crate::model::components::commerce::{PrivateBuyStore, PrivateStore};
use crate::model::inventory::{Inventory, ItemInstance};
use crate::network::server_packets::{self as sp, MAX_ITEM_PER_PAGE, SearchItem, StatLine};

/// `World._allStoreModeBuySellPlayers` and `_nextPrivateStoreUpdate`.
#[derive(Debug, Clone)]
pub struct StoreSearchCache {
    /// Epoch ms after which the list is rebuilt.
    pub next_update: i64,
    /// The open stores' owners, in the map's order.
    pub vendors: Vec<i32>,
    /// The map's table size, which only grows.
    pub table_cap: usize,
}

impl Default for StoreSearchCache {
    fn default() -> Self {
        Self {
            next_update: 0,
            vendors: Vec::new(),
            table_cap: 16,
        }
    }
}

/// `HashMap.hash` / `ConcurrentHashMap.spread` of an `Integer`, masked to the
/// table: the bucket iteration visits.
fn java_bucket(key: i32, cap: usize) -> usize {
    let h = key as u32;
    ((h ^ (h >> 16)) as usize) & (cap - 1)
}

/// `TRANSACTION_TYPE`: 0 a sale from a sell store, 1 from a buy store.
pub(crate) const TRANSACTION_SELL: i32 = 0;
pub(crate) const TRANSACTION_BUY: i32 = 1;

/// `registerTransaction`: kept and stored at once.
pub(crate) fn register_transaction(
    world: &mut World,
    transaction_type: i32,
    item_id: i32,
    enchant_level: i32,
    count: i64,
    price: i64,
) {
    let row = ItemTransactionRow {
        created_time: commons::util::now_millis(),
        item_id,
        transaction_type,
        enchant_level,
        price,
        count,
    };
    world.store_history.push(row);
    let _ = world.db.send(DbCommand::InsertItemTransaction { row });
}

/// `reset`, the Wednesday weekly reset.
pub(crate) fn reset(world: &mut World) {
    world.store_history.clear();
    let _ = world.db.send(DbCommand::TruncateItemTransactions);
    tracing::info!("PrivateStoreHistoryManager: weekly reset.");
}

/// `getHistory()`: newest first, at most `PrivateStoreReviewLimit` per item.
fn history(world: &World) -> Vec<ItemTransactionRow> {
    let mut all = world.store_history.clone();
    all.sort_by_key(|t| std::cmp::Reverse(t.created_time));
    let limit = world.cfg.general.store_review_limit;
    let mut seen: std::collections::HashMap<i32, i32> = std::collections::HashMap::new();
    all.retain(|t| {
        let n = seen.entry(t.item_id).or_insert(0);
        if *n < limit {
            *n += 1;
            true
        } else {
            false
        }
    });
    all
}

/// `getTopMostItem()`: each item's count summed, first sale's price, in
/// `HashMap` order, then the most first.
fn top_most(world: &World) -> Vec<ItemTransactionRow> {
    let mut by_item: Vec<ItemTransactionRow> = Vec::new();
    for t in &world.store_history {
        match by_item.iter_mut().find(|s| s.item_id == t.item_id) {
            Some(s) => s.count += t.count,
            None => by_item.push(ItemTransactionRow {
                enchant_level: 0,
                ..*t
            }),
        }
    }
    // A `HashMap` resizes past three quarters full.
    let mut cap = 16;
    while by_item.len() * 4 > cap * 3 {
        cap *= 2;
    }
    by_item.sort_by_key(|t| java_bucket(t.item_id, cap));
    by_item.sort_by_key(|t| std::cmp::Reverse(t.count));
    by_item
}

/// `getTopHighestItem()`: the dearest sales first.
fn top_highest(world: &World) -> Vec<ItemTransactionRow> {
    let mut all = world.store_history.clone();
    all.sort_by_key(|t| std::cmp::Reverse(t.price));
    all
}

/// `getSellingOrBuyingPlayers()`: the cached open stores.
fn vendors(world: &mut World, now: i64) -> Vec<i32> {
    if now > world.store_search_cache.next_update {
        let mut open: Vec<i32> = world
            .in_game_player_oids()
            .chain(world.offline_traders.keys().copied())
            .filter(|oid| {
                world.objects.get_component::<Player>(oid).is_some_and(|p| {
                    matches!(
                        p.store_type,
                        STORE_TYPE_SELL | STORE_TYPE_BUY | STORE_TYPE_PACKAGE_SELL
                    )
                })
            })
            .collect();
        open.sort_unstable();
        open.dedup();
        let cache = &mut world.store_search_cache;
        // A `ConcurrentHashMap` resizes at three quarters full, and `clear`
        // keeps its table.
        while open.len() * 4 >= cache.table_cap * 3 {
            cache.table_cap *= 2;
        }
        let cap = cache.table_cap;
        open.sort_by_key(|&oid| java_bucket(oid, cap));
        cache.next_update = now + i64::from(world.cfg.general.store_review_cache_time);
        cache.vendors = open;
    }
    world.store_search_cache.vendors.clone()
}

/// `StoreType`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StoreKind {
    Sell,
    Buy,
    All,
}

/// `StoreItemType`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemType {
    All,
    Equipment,
    Enhancement,
    Grocery,
}

/// `StoreSubItemType`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SubType {
    All,
    Weapon,
    Armor,
    Accessory,
    EquipmentMisc,
    EnchantScroll,
    LifeStone,
    Dyes,
    Crystal,
    Spellbook,
    EnhancementMisc,
    PotionScroll,
    Ticket,
    PackCraft,
    GroceryMisc,
}

fn store_kind(id: i8) -> Option<StoreKind> {
    match id {
        0x00 => Some(StoreKind::Sell),
        0x01 => Some(StoreKind::Buy),
        0x03 => Some(StoreKind::All),
        _ => None,
    }
}

fn item_type(id: i8) -> Option<ItemType> {
    match id {
        -1 => Some(ItemType::All),
        0x00 => Some(ItemType::Equipment),
        0x02 => Some(ItemType::Enhancement),
        0x04 => Some(ItemType::Grocery),
        _ => None,
    }
}

fn sub_type(id: i8) -> Option<SubType> {
    Some(match id {
        -1 => SubType::All,
        0x00 => SubType::Weapon,
        0x01 => SubType::Armor,
        0x02 => SubType::Accessory,
        0x03 => SubType::EquipmentMisc,
        0x08 => SubType::EnchantScroll,
        0x0F => SubType::LifeStone,
        0x10 => SubType::Dyes,
        0x11 => SubType::Crystal,
        0x12 => SubType::Spellbook,
        0x13 => SubType::EnhancementMisc,
        0x14 => SubType::PotionScroll,
        0x15 => SubType::Ticket,
        0x16 => SubType::PackCraft,
        0x18 => SubType::GroceryMisc,
        _ => return None,
    })
}

/// The search's category tests (`isItemVisibleForShop` and its helpers).
struct Filter<'a> {
    world: &'a World,
    item_type: Option<ItemType>,
    sub_type: Option<SubType>,
    collection: i8,
}

impl Filter<'_> {
    fn is_equipment_armor(&self, t: &ItemTemplate) -> bool {
        t.kind == ItemKind::Armor
            && matches!(
                t.body_part,
                SLOT_CHEST | SLOT_FULL_ARMOR | SLOT_HEAD | SLOT_LEGS | SLOT_FEET | SLOT_GLOVES
            )
    }

    fn is_accessory(&self, t: &ItemTemplate) -> bool {
        t.kind == ItemKind::Armor
            && matches!(
                t.body_part,
                SLOT_L_BRACELET
                    | SLOT_R_BRACELET
                    | SLOT_BROOCH
                    | SLOT_R_FINGER
                    | SLOT_L_FINGER
                    | SLOT_LR_FINGER
                    | SLOT_NECK
                    | SLOT_R_EAR
                    | SLOT_L_EAR
                    | SLOT_LR_EAR
            )
    }

    fn is_enchant_scroll(&self, t: &ItemTemplate) -> bool {
        t.kind == ItemKind::Etc && t.handler == ItemHandler::EnchantScrolls
    }

    fn is_crystal(&self, t: &ItemTemplate) -> bool {
        self.world.data.ensoul.stone(t.item_id).is_some()
    }

    fn is_life_stone(&self, t: &ItemTemplate) -> bool {
        self.world.data.variations.has_variation(t.item_id)
    }

    fn is_dye(&self, t: &ItemTemplate) -> bool {
        self.world.data.hennas.by_item_id(t.item_id).is_some()
    }

    fn is_spellbook(&self, t: &ItemTemplate) -> bool {
        t.name.contains("Spellbook: ")
    }

    fn is_enhancement_misc(&self, t: &ItemTemplate) -> bool {
        (91031..=91038).contains(&t.item_id)
    }

    fn is_enhancement(&self, t: &ItemTemplate) -> bool {
        self.is_enchant_scroll(t)
            || self.is_crystal(t)
            || self.is_life_stone(t)
            || self.is_dye(t)
            || self.is_spellbook(t)
            || self.is_enhancement_misc(t)
    }

    fn is_ticket(&self, t: &ItemTemplate) -> bool {
        matches!(t.item_id, 90045 | 91462 | 91463 | 91972 | 93903)
    }

    fn is_pack_or_craft(&self, t: &ItemTemplate) -> bool {
        matches!(
            t.item_id,
            92477
                | 91462
                | 92478
                | 92479
                | 92480
                | 92481
                | 49756
                | 93906
                | 93907
                | 93908
                | 93909
                | 93910
                | 91076
        ) || (t.kind == ItemKind::Etc && t.handler == ItemHandler::ExtractableItems)
    }

    fn is_potion_or_scroll(&self, t: &ItemTemplate) -> bool {
        matches!(t.etc_item_type, EtcItemType::Potion | EtcItemType::Scroll)
    }

    fn is_grocery_misc(&self, t: &ItemTemplate) -> bool {
        !t.is_equipable()
            && !self.is_enhancement(t)
            && !self.is_collection(t)
            && !self.is_potion_or_scroll(t)
            && !self.is_ticket(t)
            && !self.is_pack_or_craft(t)
    }

    fn is_collection(&self, t: &ItemTemplate) -> bool {
        self.world
            .data
            .collections
            .all()
            .any(|c| c.items.iter().any(|i| i.id == t.item_id))
    }

    fn visible(&self, t: &ItemTemplate) -> bool {
        use ItemType as I;
        use SubType as S;
        let (Some(it), st) = (self.item_type, self.sub_type) else {
            return true;
        };
        if self.collection == 0 {
            match (it, st) {
                (I::Equipment, Some(S::All)) => return t.is_equipable(),
                (I::Equipment, Some(S::Weapon)) => {
                    return t.is_equipable() && t.kind == ItemKind::Weapon;
                }
                (I::Equipment, Some(S::Armor)) => {
                    return t.is_equipable() && self.is_equipment_armor(t);
                }
                (I::Equipment, Some(S::Accessory)) => {
                    return t.is_equipable() && self.is_accessory(t);
                }
                (I::Equipment, Some(S::EquipmentMisc)) => {
                    return t.is_equipable()
                        && t.kind != ItemKind::Weapon
                        && !self.is_equipment_armor(t)
                        && !self.is_accessory(t);
                }
                (I::Enhancement, Some(S::All)) => return self.is_enhancement(t),
                (I::Enhancement, Some(S::EnchantScroll)) => return self.is_enchant_scroll(t),
                (I::Enhancement, Some(S::Crystal)) => return self.is_crystal(t),
                (I::Enhancement, Some(S::LifeStone)) => return self.is_life_stone(t),
                (I::Enhancement, Some(S::Dyes)) => return self.is_dye(t),
                (I::Enhancement, Some(S::Spellbook)) => return self.is_spellbook(t),
                (I::Enhancement, Some(S::EnhancementMisc)) => {
                    return self.is_enhancement_misc(t);
                }
                (I::Grocery, Some(S::All)) => {
                    return self.is_potion_or_scroll(t)
                        || self.is_ticket(t)
                        || self.is_pack_or_craft(t)
                        || self.is_grocery_misc(t);
                }
                (I::Grocery, Some(S::PotionScroll)) => return self.is_potion_or_scroll(t),
                (I::Grocery, Some(S::Ticket)) => return self.is_ticket(t),
                (I::Grocery, Some(S::PackCraft)) => return self.is_pack_or_craft(t),
                (I::Grocery, Some(S::GroceryMisc)) => return self.is_grocery_misc(t),
                _ => {}
            }
        }
        if self.collection == 1 {
            match it {
                I::All => return self.is_collection(t),
                I::Equipment => return self.is_collection(t) && t.is_equipable(),
                I::Enhancement => return self.is_collection(t) && self.is_spellbook(t),
                I::Grocery => return (93906..=93910).contains(&t.item_id),
            }
        }
        true
    }
}

/// `maxPage`: the pages `n` lines take, at least one.
fn page_count(n: usize) -> usize {
    n.div_ceil(MAX_ITEM_PER_PAGE).max(1)
}

/// `ExRequestPrivateStoreSearchList`.
pub(crate) fn handle_search_list(world: &mut World, client_id: u32, body: &[u8]) {
    handle_search_list_at(world, client_id, body, commons::util::now_millis());
}

pub(crate) fn handle_search_list_at(world: &mut World, client_id: u32, body: &[u8], now: i64) {
    let mut r = PacketReader::new(body);
    let (Some(word), Some(store), Some(item), Some(sub), Some(collection)) = (
        r.read_sized_string(),
        r.read_u8(),
        r.read_u8(),
        r.read_u8(),
        r.read_u8(),
    ) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let store = store_kind(store as i8);
    let vendors = vendors(world, now);
    let filter = Filter {
        world,
        item_type: item_type(item as i8),
        sub_type: sub_type(sub as i8),
        collection: collection as i8,
    };
    let word = word.to_lowercase();

    let mut found: Vec<SearchItem<'_>> = Vec::new();
    let mut item_ids: Vec<i32> = Vec::new();
    for vendor in vendors {
        let Some(p) = world.objects.get_component::<Player>(&vendor) else {
            continue;
        };
        let store_type = p.store_type;
        let wanted = match store {
            Some(StoreKind::All) => true,
            Some(StoreKind::Sell) => {
                store_type == STORE_TYPE_SELL || store_type == STORE_TYPE_PACKAGE_SELL
            }
            Some(StoreKind::Buy) => store_type == STORE_TYPE_BUY,
            None => false,
        };
        let kind = match store_type {
            STORE_TYPE_SELL => 0,
            STORE_TYPE_BUY => 1,
            STORE_TYPE_PACKAGE_SELL => 2,
            _ => continue,
        };
        if !wanted {
            continue;
        }
        let Some(pos) = maybe_position(world, vendor) else {
            continue;
        };
        // The lines: (item, price).
        let lines: Vec<(ItemInstance, i64)> = if store_type == STORE_TYPE_BUY {
            world
                .objects
                .get_component::<PrivateBuyStore>(&vendor)
                .map(|s| {
                    s.items
                        .iter()
                        .map(|w| {
                            (
                                ItemInstance::detached(0, w.item_id, w.count, w.enchant),
                                w.price,
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            let inv = world.objects.get_component::<Inventory>(&vendor);
            world
                .objects
                .get_component::<PrivateStore>(&vendor)
                .map(|s| {
                    s.items
                        .iter()
                        .map(|l| {
                            let mut it = inv
                                .and_then(|inv| {
                                    inv.items().iter().find(|i| i.object_id == l.object_id)
                                })
                                .copied()
                                .unwrap_or_else(|| {
                                    ItemInstance::detached(
                                        l.object_id,
                                        l.item_id,
                                        l.count,
                                        l.enchant,
                                    )
                                });
                            it.count = l.count;
                            (it, l.price)
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        for (it, price) in lines {
            let Some(template) = world.data.item_data.get(it.item_id) else {
                continue;
            };
            if !filter.visible(template) {
                continue;
            }
            if !word.is_empty() && !template.name.to_lowercase().contains(&word) {
                continue;
            }
            found.push(SearchItem {
                owner_name: &p.name,
                owner_object_id: vendor,
                store_kind: kind,
                price,
                x: pos.x,
                y: pos.y,
                z: pos.z,
                item: it,
                template,
            });
            item_ids.push(it.item_id);
        }
    }

    let n = found.len();
    let max_page = page_count(n);
    let mut out = Vec::new();
    for page in 1..=max_page {
        let n_size = if page == max_page {
            if !n.is_multiple_of(MAX_ITEM_PER_PAGE) || n == 0 {
                n % MAX_ITEM_PER_PAGE
            } else {
                MAX_ITEM_PER_PAGE
            }
        } else {
            MAX_ITEM_PER_PAGE
        };
        out.push(sp::ex_private_store_search_item(
            page, max_page, n_size, &found,
        ));
    }

    let history: Vec<ItemTransactionRow> = history(world)
        .into_iter()
        .filter(|t| item_ids.contains(&t.item_id))
        .collect();
    let max_page = page_count(history.len());
    let mut page = 1;
    let mut chunk = Vec::new();
    let last = MAX_ITEM_PER_PAGE - 1;
    for (index, t) in history.iter().enumerate() {
        chunk.push(*t);
        if index == history.len() - 1 || index == last || (index > 0 && index % last == 0) {
            out.push(sp::ex_private_store_search_history(page, max_page, &chunk));
            page += 1;
            chunk.clear();
        }
    }
    if page == 1 {
        out.push(sp::ex_private_store_search_history(1, 1, &chunk));
    }
    for packet in out {
        helpers::send_to_player(world, oid, packet);
    }
}

/// `ExRequestPrivateStoreSearchStatistics`.
pub(crate) fn handle_statistics(world: &mut World, client_id: u32, _body: &[u8]) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let line = |t: &ItemTransactionRow, value: i64| {
        world
            .data
            .item_data
            .get(t.item_id)
            .map(|template| StatLine {
                value,
                item: ItemInstance::detached(0, t.item_id, t.count, 0),
                template,
            })
    };
    let most: Vec<StatLine<'_>> = top_most(world)
        .iter()
        .take(5)
        .filter_map(|t| line(t, t.count))
        .collect();
    let highest: Vec<StatLine<'_>> = top_highest(world)
        .iter()
        .take(5)
        .filter_map(|t| line(t, t.price))
        .collect();
    let packet = sp::ex_private_store_search_statistics(&most, &highest);
    helpers::send_to_player(world, oid, packet);
}

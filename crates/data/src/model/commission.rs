use std::collections::BTreeMap;

use crate::model::inventory::ItemInstance;

pub const INTERACTION_DISTANCE: f64 = 250.0;
pub const ITEMS_LIMIT_PER_REQUEST: usize = 999;
pub const MAX_ITEMS_REGISTERED_PER_PLAYER: usize = 10;
pub const MIN_REGISTRATION_AND_SALE_FEE: i64 = 1000;
pub const REGISTRATION_FEE_PER_DAY: f64 = 0.0001;
pub const SALE_FEE_PER_DAY: f64 = 0.005;
/// Days, indexed by the client's duration type.
pub const DURATION: [i32; 6] = [1, 3, 5, 7, 15, 30];
pub const MAX_CHUNK_SIZE: usize = 120;

pub const EXTENSION_15_DAYS: i32 = 22353;
pub const EXTENSION_30_DAYS: i32 = 22354;
pub const DISCOUNT_30: i32 = 22351;
pub const DISCOUNT_100: i32 = 22352;

const MILLIS_PER_DAY: i64 = 86_400_000;

#[derive(Debug, Clone)]
pub struct CommissionItem {
    pub commission_id: i64,
    pub owner_id: i32,
    pub item: ItemInstance,
    pub price_per_unit: i64,
    pub start_millis: i64,
    pub duration_days: i32,
    pub discount_percent: i32,
}

impl CommissionItem {
    #[must_use]
    pub fn end_millis(&self) -> i64 {
        self.start_millis + i64::from(self.duration_days) * MILLIS_PER_DAY
    }
}

#[derive(Debug, Default)]
pub struct Commission {
    pub items: BTreeMap<i64, CommissionItem>,
    pub next_id: i64,
}

impl Commission {
    #[must_use]
    pub fn get(&self, commission_id: i64) -> Option<&CommissionItem> {
        self.items.get(&commission_id)
    }

    pub fn insert(&mut self, item: CommissionItem) {
        self.next_id = self.next_id.max(item.commission_id + 1);
        self.items.insert(item.commission_id, item);
    }

    pub fn remove(&mut self, commission_id: i64) -> Option<CommissionItem> {
        self.items.remove(&commission_id)
    }

    pub fn alloc_id(&mut self) -> i64 {
        super::alloc_id(&mut self.next_id)
    }

    pub fn owned_by(&self, owner_id: i32) -> impl Iterator<Item = &CommissionItem> {
        self.items.values().filter(move |c| c.owner_id == owner_id)
    }

    #[must_use]
    pub fn has_item_id(&self, owner_id: i32, item_id: i32) -> bool {
        self.owned_by(owner_id).any(|c| c.item.item_id == item_id)
    }
}

#[must_use]
pub fn tree_type(client_id: i32) -> Option<&'static [i32]> {
    Some(match client_id {
        0 => &[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18,
        ],
        1 => &[19, 20, 21, 22, 23, 24, 25, 26, 27, 28],
        2 => &[29, 30, 31, 32, 33, 34],
        3 => &[35, 36, 37, 38, 39, 40],
        4 => &[42, 43],
        5 => &[
            44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59,
        ],
        _ => return None,
    })
}

#[must_use]
pub fn is_item_type(client_id: i32) -> bool {
    (1..=59).contains(&client_id) && client_id != 41
}

#[cfg(test)]
mod tests {
    use super::*;
    use commons::number::ToNumber;

    fn listing(id: i64, owner: i32, item_id: i32) -> CommissionItem {
        CommissionItem {
            commission_id: id,
            owner_id: owner,
            item: ItemInstance::new(100 + id.to_i32(), item_id, 1),
            price_per_unit: 10,
            start_millis: 0,
            duration_days: 3,
            discount_percent: 0,
        }
    }

    #[test]
    fn ids_run_past_every_loaded_listing() {
        let mut c = Commission::default();
        assert_eq!(c.alloc_id(), 1);
        c.insert(listing(7, 1, 57));
        assert_eq!(c.alloc_id(), 8);
        assert_eq!(c.alloc_id(), 9);
        assert!(c.has_item_id(1, 57));
        assert!(!c.has_item_id(2, 57));
        assert_eq!(listing(1, 1, 57).end_millis(), 3 * MILLIS_PER_DAY);
    }

    #[test]
    fn every_item_type_sits_under_exactly_one_tree_type() {
        for t in (1..=59).filter(|&t| is_item_type(t)) {
            let homes = (0..=5)
                .filter(|&tree| tree_type(tree).unwrap().contains(&t))
                .count();
            assert_eq!(homes, 1, "item type {t}");
        }
        assert!(tree_type(6).is_none());
        assert!(!is_item_type(41));
    }
}

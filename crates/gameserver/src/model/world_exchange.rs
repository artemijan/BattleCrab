//! The world exchange's state (Java `WorldExchangeManager`'s maps and
//! `WorldExchangeHolder`) and its pure parts: the fees, the sorts and the
//! paging. The flow lives in `game_loop::commerce::world_exchange`.

use std::collections::{BTreeMap, HashMap};

use crate::model::inventory::ItemInstance;

/// `WorldExchangeItemStatusType`.
pub const REGISTERED: i32 = 0;
pub const SOLD: i32 = 1;
pub const OUT_TIME: i32 = 2;
pub const NONE: i32 = 3;

/// `WorldExchangeItemSubType`'s ids run 0 (`WEAPON`) to 25 (`ETC_SUB_TYPE`).
pub fn is_category(id: i32) -> bool {
    (0..=25).contains(&id)
}

/// `WorldExchangeSortType`.
pub const SORT_NONE: i32 = 0;
pub const SORT_ITEM_NAME_ASCE: i32 = 2;
pub const SORT_ITEM_NAME_DESC: i32 = 3;
pub const SORT_PRICE_ASCE: i32 = 4;
pub const SORT_PRICE_DESC: i32 = 5;
pub const SORT_AMOUNT_ASCE: i32 = 6;
pub const SORT_AMOUNT_DESC: i32 = 7;
pub const SORT_PRICE_PER_PIECE_ASCE: i32 = 8;
pub const SORT_PRICE_PER_PIECE_DESC: i32 = 9;

/// `getWorldExchangeSortType`: `None` for an id the enum lacks (1 among them).
pub fn is_sort_type(id: i32) -> bool {
    matches!(id, 0 | 2..=9)
}

/// `WorldExchangeHolder`. `item` is the live instance Java keeps; its
/// `ItemInfo` snapshot only feeds the soul crystal options, which an item on
/// the exchange cannot change, so one instance serves both.
#[derive(Debug, Clone)]
pub struct Listing {
    pub id: i64,
    pub item: ItemInstance,
    pub price: i64,
    pub old_owner_id: i32,
    pub status: i32,
    pub category: i32,
    pub start_time: i64,
    pub end_time: i64,
    pub has_changes: bool,
}

/// `WorldExchangeManager`'s state.
#[derive(Debug, Clone, Default)]
pub struct WorldExchange {
    /// `_itemBids`, iterated in id order.
    pub listings: BTreeMap<i64, Listing>,
    /// `_itemCategories`: item id → category, filled by the client's item
    /// list requests.
    pub categories: HashMap<i32, i32>,
    /// `_lastWorldExchangeId`.
    pub last_id: i64,
}

impl WorldExchange {
    /// `getNextId`: `_lastWorldExchangeId++`, the value before the increment.
    /// After a restart the first id is the highest loaded one, so the first
    /// listing replaces that row and, if it is live, that listing.
    pub fn next_id(&mut self) -> i64 {
        let id = self.last_id;
        self.last_id += 1;
        id
    }

    /// `getPlayerBids`: the owner's registered, sold and expired listings.
    pub fn player_bids(&self, owner_id: i32) -> [Vec<&Listing>; 3] {
        let mut out: [Vec<&Listing>; 3] = Default::default();
        for l in self.listings.values() {
            if l.old_owner_id == owner_id && matches!(l.status, REGISTERED | SOLD | OUT_TIME) {
                out[l.status as usize].push(l);
            }
        }
        out
    }

    /// `getAveragePriceOfItem`: over every listing of the item, whatever its
    /// status.
    pub fn average_price(&self, item_id: i32) -> i64 {
        let prices: Vec<i64> = self
            .listings
            .values()
            .filter(|l| l.item.item_id == item_id)
            .map(|l| l.price)
            .collect();
        if prices.is_empty() {
            return 0;
        }
        prices.iter().fold(0i64, |a, p| a.wrapping_add(*p)) / prices.len() as i64
    }
}

/// `Math.round(double)`: half up, saturating.
fn java_round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}

/// `calculateFeeForRegister` and its cap: `round(price × AdenaFee)`, the
/// price being the client's per-piece price whatever the amount.
pub fn register_fee(price_for_each: i64, adena_fee: f64, max_adena_fee: i64) -> i64 {
    let fee = java_round(price_for_each as f64 * adena_fee);
    if max_adena_fee != -1 && fee > max_adena_fee {
        max_adena_fee
    } else {
        fee
    }
}

/// `takeBidMoney`'s payout: the fee is `round(price × LCoinFee)` held to
/// 1..=20000, then capped again by `MaxLCoinFee`.
pub fn payout(price: i64, lcoin_tax: f64, max_lcoin_tax: i64) -> i64 {
    let fee = java_round(price as f64 * lcoin_tax * 100.0 / 100.0).clamp(1, 20000);
    let cap = if max_lcoin_tax != -1 {
        max_lcoin_tax
    } else {
        i64::MAX
    };
    price - fee.min(cap)
}

/// `sortList`: `name` gives an entry's sort name. The name and price
/// descents sort ascending and then reverse, so equal entries come out in
/// reverse; the per-piece descent reverses the comparator and keeps them.
/// The amount sorts and `NONE` keep the map order. At most 399 come back.
pub fn sort_list(
    mut list: Vec<&Listing>,
    sort: i32,
    name: impl Fn(&Listing) -> String,
) -> Vec<&Listing> {
    match sort {
        SORT_PRICE_ASCE | SORT_PRICE_PER_PIECE_ASCE => list.sort_by_key(|l| l.price),
        SORT_PRICE_DESC => {
            list.sort_by_key(|l| l.price);
            list.reverse();
        }
        SORT_ITEM_NAME_ASCE => list.sort_by_cached_key(|l| name(l)),
        SORT_ITEM_NAME_DESC => {
            list.sort_by_cached_key(|l| name(l));
            list.reverse();
        }
        SORT_PRICE_PER_PIECE_DESC => list.sort_by_key(|l| std::cmp::Reverse(l.price)),
        _ => {}
    }
    list.truncate(399);
    list
}

/// `WorldExchangeItemList`'s page: 100 a page, page 0 reads as page 1.
/// `None` writes the empty list: nothing listed, or a page past the last.
pub fn page<T>(list: &[T], page: i32) -> Option<&[T]> {
    const ITEMS_PER_PAGE: usize = 100;
    let total_pages = list.len().div_ceil(ITEMS_PER_PAGE);
    if list.is_empty() || page as i64 > total_pages as i64 {
        return None;
    }
    let start = if page <= 0 {
        0
    } else {
        (page as usize - 1) * ITEMS_PER_PAGE
    };
    let end = (start + ITEMS_PER_PAGE).min(list.len());
    Some(&list[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listing(id: i64, price: i64) -> Listing {
        Listing {
            id,
            item: ItemInstance::detached(id as i32, 57, 1, 0),
            price,
            old_owner_id: 1,
            status: REGISTERED,
            category: 3,
            start_time: 0,
            end_time: 0,
            has_changes: false,
        }
    }

    #[test]
    fn the_next_id_is_the_last_before_the_increment() {
        let mut we = WorldExchange {
            last_id: 7,
            ..Default::default()
        };
        assert_eq!((we.next_id(), we.next_id(), we.last_id), (7, 8, 9));
    }

    #[test]
    fn the_fees() {
        assert_eq!(register_fee(3, 10000.0, -1), 30000);
        assert_eq!(register_fee(3, 10000.0, 20000), 20000);
        // 5% of 1000 is 50; of 10 it rounds 0.5 up to 1; of 1 it is held at 1.
        assert_eq!(payout(1000, 0.05, 20000), 950);
        assert_eq!(payout(10, 0.05, 20000), 9);
        assert_eq!(payout(1, 0.05, 20000), 0);
        // Held to 20000 before the configured cap, which only lowers it.
        assert_eq!(payout(1_000_000, 0.05, -1), 980_000);
        assert_eq!(payout(1_000_000, 0.05, 100), 999_900);
    }

    #[test]
    fn the_descents_differ_on_ties() {
        let (a, b, c) = (listing(1, 5), listing(2, 5), listing(3, 9));
        let ids = |v: Vec<&Listing>| v.iter().map(|l| l.id).collect::<Vec<_>>();
        let name = |_: &Listing| String::new();
        assert_eq!(
            ids(sort_list(vec![&a, &b, &c], SORT_PRICE_DESC, name)),
            [3, 2, 1]
        );
        assert_eq!(
            ids(sort_list(vec![&a, &b, &c], SORT_PRICE_PER_PIECE_DESC, name)),
            [3, 1, 2]
        );
        assert_eq!(
            ids(sort_list(vec![&c, &b, &a], SORT_AMOUNT_ASCE, name)),
            [3, 2, 1]
        );
    }

    #[test]
    fn pages() {
        let list: Vec<i32> = (0..250).collect();
        assert_eq!(page(&list, 0).map(|p| (p[0], p.len())), Some((0, 100)));
        assert_eq!(page(&list, 1).map(|p| (p[0], p.len())), Some((0, 100)));
        assert_eq!(page(&list, 3).map(|p| (p[0], p.len())), Some((200, 50)));
        assert!(page(&list, 4).is_none());
        assert!(page::<i32>(&[], 0).is_none());
    }
}

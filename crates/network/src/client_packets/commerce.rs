//! Buying, selling and the player-run shops: NPC buy/sell/refund, private
//! store and manufacture lists, warehouse and trade.

use super::items::read_item_lines;
use commons::network::PacketReader;

/// One purchase line of `RequestBuyItem`.
pub struct BuyLine {
    pub item_id: i32,
    pub count: i64,
}

/// Port of `clientpackets/RequestBuyItem.readImpl`: list id + item lines;
/// any non-positive id/count invalidates the whole request (Java nulls
/// `_items` and the handler answers ActionFailed — here the packet just
/// fails to parse, same net effect as the guards re-run in the handler).
pub struct RequestBuyItem {
    pub list_id: i32,
    /// `None` is Java's `_items == null` (a bad size or line), which the
    /// handler answers with `ActionFailed` after the flood check. The
    /// `MAX_ITEM_IN_PACKET` cap needs the config, so the handler applies it.
    pub items: Option<Vec<BuyLine>>,
}

impl RequestBuyItem {
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        const BATCH_LENGTH: usize = 12;
        let mut r = PacketReader::new(body_after_opcode);
        let list_id = r.read_i32()?;
        let size = r.read_i32()?;
        let refused = Some(Self {
            list_id,
            items: None,
        });
        if size <= 0 || size as usize * BATCH_LENGTH != r.remaining() {
            return refused;
        }
        let mut items = Vec::with_capacity(size as usize);
        for _ in 0..size {
            let item_id = r.read_i32()?;
            let count = r.read_i64()?;
            if item_id < 1 || count < 1 {
                return refused;
            }
            items.push(BuyLine { item_id, count });
        }
        Some(Self {
            list_id,
            items: Some(items),
        })
    }
}

/// Port of `SendWareHouseDepositList` / `SendWareHouseWithDrawList` (`d[dq]`):
/// a count-prefixed list of `(object_id, count)` pairs — the items to move into
/// or out of the warehouse.
pub struct WarehouseItemList {
    pub items: Vec<(i32, i64)>,
}

impl WarehouseItemList {
    /// `SendWareHouseDepositList` / `SendWareHouseWithDrawList` `readImpl`: a
    /// count that is not positive or does not match the bytes left, or a line
    /// with an object id below 1 or a negative count, leaves `_items` null.
    /// The `MAX_ITEM_IN_PACKET` cap needs the config, and deposit also
    /// refuses a zero count, so the handlers apply those.
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        const BATCH_LENGTH: usize = 12;
        let mut r = PacketReader::new(body_after_opcode);
        let count = r.read_i32()?;
        if count <= 0 || count as usize * BATCH_LENGTH != r.remaining() {
            return None;
        }
        let items = read_item_lines(&mut r, count)?;
        Some(Self { items })
    }
}

/// Port of `clientpackets/AddTradeItem` (`ddq`): the trade id, the inventory
/// item object id, and how many to add.
pub struct AddTradeItem {
    pub object_id: i32,
    pub count: i64,
}

impl AddTradeItem {
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        r.read_i32()?; // trade id — unused (one active trade per player)
        let object_id = r.read_i32()?;
        let count = r.read_i64()?;
        Some(Self { object_id, count })
    }
}

/// Port of `SetPrivateStoreListSell` (`dd [dqq]`): the items to offer —
/// `(object_id, count, price)`. `RequestPrivateStoreBuy` (`dd [dqq]`) shares the
/// same trailing layout but leads with the seller's object id.
/// One offered line of `RequestPrivateStoreSell`.
pub struct StoreSellLine {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub price: i64,
}

/// `RequestPrivateStoreSell` — a customer filling someone's buy store.
/// `items` is `None` for Java's `_items == null` (a bad count or line); the
/// handler applies the `MAX_ITEM_IN_PACKET` cap. `object_id` on a line is the
/// 1-based slot in the store's wanted list.
pub struct StoreSellRequest {
    pub store_player: i32,
    pub items: Option<Vec<StoreSellLine>>,
}

/// `RequestPrivateStoreBuy`: the seller and `(object id, count, price)` per
/// line; `items` is `None` for Java's `_items == null`.
pub struct StoreBuyRequest {
    pub store_player: i32,
    pub items: Option<Vec<(i32, i64, i64)>>,
}

/// One line of a buy store's wanted list (`SetPrivateStoreListBuy`).
pub struct WantedLine {
    pub item_id: i32,
    pub enchant: i32,
    pub count: i64,
    pub price: i64,
}

/// The private store packets' item-list readers.
pub struct PrivateStoreItemList;

impl PrivateStoreItemList {
    /// `SetPrivateStoreListSell`: `packageSale(int)` then the item lines.
    /// Returns the leading **package-sale** flag alongside the lines: `1` opens
    /// a `PACKAGE_SELL` store (Java `SetPrivateStoreListSell._packageSale`).
    ///
    /// The lines are `None` (Java `_items == null`) for a count under 1, lines
    /// that do not fill the rest of the packet (20 bytes each), or a bad
    /// line. The `MAX_ITEM_IN_PACKET` cap needs the config; the handler
    /// applies it.
    pub fn read_set_list(body_after_opcode: &[u8]) -> Option<(bool, Option<Vec<(i32, i64, i64)>>)> {
        const BATCH_LENGTH: usize = 20;
        let mut r = PacketReader::new(body_after_opcode);
        let packaged = r.read_i32()? == 1;
        let count = r.read_i32()?;
        if count < 1 || count as usize * BATCH_LENGTH != r.remaining() {
            return Some((packaged, None));
        }
        let mut items = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let object_id = r.read_i32()?;
            let cnt = r.read_i64()?;
            let price = r.read_i64()?;
            if object_id < 1 || cnt < 1 || price < 0 {
                return Some((packaged, None));
            }
            items.push((object_id, cnt, price));
        }
        Some((packaged, Some(items)))
    }

    /// `RequestPrivateStoreBuy`: `storePlayerId(int)` then the item lines,
    /// 20 bytes each, which must fill the rest of the packet.
    pub fn read_buy(body_after_opcode: &[u8]) -> Option<StoreBuyRequest> {
        const BATCH_LENGTH: usize = 20;
        let mut r = PacketReader::new(body_after_opcode);
        let store_player = r.read_i32()?;
        let count = r.read_i32()?;
        let refused = Some(StoreBuyRequest {
            store_player,
            items: None,
        });
        if count <= 0 || count as usize * BATCH_LENGTH != r.remaining() {
            return refused;
        }
        let mut items = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let object_id = r.read_i32()?;
            let cnt = r.read_i64()?;
            let price = r.read_i64()?;
            if object_id < 1 || cnt < 1 || price < 0 {
                return refused;
            }
            items.push((object_id, cnt, price));
        }
        Some(StoreBuyRequest {
            store_player,
            items: Some(items),
        })
    }

    /// `SetPrivateStoreListBuy`: the wanted lines, keyed by **item id** (the
    /// owner doesn't own them yet) with the client's enchant/augment/element/
    /// ensoul tail that this port ignores. The two ensoul arrays are p140's:
    /// without them every line after the first is misread.
    pub fn read_set_list_buy(body_after_opcode: &[u8]) -> Option<Vec<WantedLine>> {
        let mut r = PacketReader::new(body_after_opcode);
        let count = r.read_i32()?;
        if count < 1 {
            return None;
        }
        let mut items = Vec::with_capacity(count.min(500) as usize);
        for _ in 0..count {
            let item_id = r.read_i32()?;
            let enchant = r.read_i16()? as i32;
            let _unknown = r.read_i16()?;
            let cnt = r.read_i64()?;
            let price = r.read_i64()?;
            let _option1 = r.read_i32()?;
            let _option2 = r.read_i32()?;
            // attack element (id + power) then the six defence elements.
            for _ in 0..8 {
                r.read_i16()?;
            }
            let _visual_id = r.read_i32()?;
            // Regular then special soul-crystal option ids.
            for _ in 0..2 {
                let options = r.read_u8()?;
                for _ in 0..options {
                    r.read_i32()?;
                }
            }
            if item_id < 1 || cnt < 1 || price < 0 {
                return None;
            }
            items.push(WantedLine {
                item_id,
                enchant,
                count: cnt,
                price,
            });
        }
        Some(items)
    }

    /// `RequestPrivateStoreSell`: the store owner's object id, then the lines
    /// the customer offers — inventory object id, item id, count and the price
    /// the client believes the store pays, plus a soul-crystal/SA tail this
    /// port skips.
    ///
    /// The tail makes the lines vary in length, so Java cannot compare the
    /// count with the bytes left and only caps it by `MAX_ITEM_IN_PACKET`. Here
    /// a count the bytes left cannot hold is refused before anything is
    /// allocated for it.
    pub fn read_store_sell(body_after_opcode: &[u8]) -> Option<StoreSellRequest> {
        /// A line with both tails empty.
        const MIN_LINE_LENGTH: usize = 42;
        let mut r = PacketReader::new(body_after_opcode);
        let store_player = r.read_i32()?;
        let count = r.read_i32()?;
        let refused = Some(StoreSellRequest {
            store_player,
            items: None,
        });
        if count <= 0 || count as usize > r.remaining() / MIN_LINE_LENGTH {
            return refused;
        }
        let mut items = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let object_id = r.read_i32()?;
            let item_id = r.read_i32()?;
            let _enchant = r.read_i16()?;
            let _unknown = r.read_i16()?;
            let cnt = r.read_i64()?;
            let price = r.read_i64()?;
            let _visual = r.read_i32()?;
            let _option1 = r.read_i32()?;
            let _option2 = r.read_i32()?;
            // Two length-prefixed tails (soul-crystal options, SA effects).
            for _ in 0..2 {
                let extra = r.read_u8()? as i32;
                for _ in 0..extra {
                    r.read_i32()?;
                }
            }
            if item_id < 1 || cnt < 1 || price < 0 {
                return refused;
            }
            items.push(StoreSellLine {
                object_id,
                item_id,
                count: cnt,
                price,
            });
        }
        Some(StoreSellRequest {
            store_player,
            items: Some(items),
        })
    }
}

/// Port of `clientpackets/RequestSellItem` (`dd [dq]`... actually `ddd q` per
/// entry): the buy-list id and the items to sell — `(object_id, item_id, count)`.
pub struct RequestSellItem {
    pub list_id: i32,
    /// `(object id, item id, count)` per line; `None` is Java's `_items ==
    /// null`, which the handler answers with `ActionFailed` (after the flood
    /// check). The `MAX_ITEM_IN_PACKET` cap needs the config, so the handler
    /// applies it.
    pub items: Option<Vec<(i32, i32, i64)>>,
}

impl RequestSellItem {
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        const BATCH_LENGTH: usize = 16;
        let mut r = PacketReader::new(body_after_opcode);
        let list_id = r.read_i32()?;
        let size = r.read_i32()?;
        if size <= 0 || size as usize * BATCH_LENGTH != r.remaining() {
            return Some(Self {
                list_id,
                items: None,
            });
        }
        let mut items = Vec::with_capacity(size as usize);
        for _ in 0..size {
            let object_id = r.read_i32()?;
            let item_id = r.read_i32()?;
            let count = r.read_i64()?;
            if object_id < 1 || item_id < 1 || count < 1 {
                return Some(Self {
                    list_id,
                    items: None,
                });
            }
            items.push((object_id, item_id, count));
        }
        Some(Self {
            list_id,
            items: Some(items),
        })
    }
}

/// Port of `clientpackets/RequestRefundItem` (ex 0x72): buy back items from
/// the refund tab — the buy-list id and the refund-list positions to reclaim.
pub struct RequestRefundItem {
    pub list_id: i32,
    /// `None` is Java's `_items == null` (a bad count); the handler applies
    /// the `MAX_ITEM_IN_PACKET` cap.
    pub indexes: Option<Vec<i32>>,
}

impl RequestRefundItem {
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        const BATCH_LENGTH: usize = 4;
        let mut r = PacketReader::new(body_after_opcode);
        let list_id = r.read_i32()?;
        let count = r.read_i32()?;
        if count <= 0 || count as usize * BATCH_LENGTH != r.remaining() {
            return Some(Self {
                list_id,
                indexes: None,
            });
        }
        let mut indexes = Vec::with_capacity(count as usize);
        for _ in 0..count {
            indexes.push(r.read_i32()?);
        }
        Some(Self {
            list_id,
            indexes: Some(indexes),
        })
    }
}

/// One line of a `RequestRecipeShopListSet` manufacture list: recipe-list id +
/// adena cost.
#[derive(Debug, Clone, Copy)]
pub struct ManufactureLine {
    pub recipe_id: i32,
    pub cost: i64,
}

/// `RequestRecipeShopListSet` (0xBB): the manufacture recipes + prices the
/// seller set. Java: `count(int)` then `count × (id:int, cost:long)`.
///
/// `None` is Java's `_manufactureRecipes == null`, which the handler answers
/// rather than drops: a count that is not positive or does not match the
/// bytes left, or any negative cost. The `MAX_ITEM_IN_PACKET` cap needs the
/// config, so the handler applies it.
pub fn read_recipe_shop_list_set(body: &[u8]) -> Option<Vec<ManufactureLine>> {
    const BATCH_LENGTH: usize = 12;
    let mut r = PacketReader::new(body);
    let count = r.read_i32()?;
    if count <= 0 || count as usize * BATCH_LENGTH != r.remaining() {
        return None;
    }
    let mut items = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let recipe_id = r.read_i32()?;
        let cost = r.read_i64()?;
        if cost < 0 {
            return None;
        }
        items.push(ManufactureLine { recipe_id, cost });
    }
    Some(items)
}

/// The trailing `offeringsCount(int), {objectId(int), count(long)}[]` of the
/// two craft requests: items given up for a better success chance. Java reads
/// nothing past a count that is not positive.
fn read_offerings(r: &mut PacketReader) -> Option<Vec<(i32, i64)>> {
    let count = r.read_i32()?;
    let mut offerings = Vec::new();
    for _ in 0..count.max(0) {
        offerings.push((r.read_i32()?, r.read_i64()?));
    }
    Some(offerings)
}

/// `RequestRecipeItemMakeSelf` (0xB8): `recipeId(int)` and the offerings.
pub fn read_recipe_item_make_self(body: &[u8]) -> Option<(i32, Vec<(i32, i64)>)> {
    let mut r = PacketReader::new(body);
    let id = r.read_i32()?;
    Some((id, read_offerings(&mut r)?))
}

/// `RequestRecipeShopMakeItem` (0xBF).
#[derive(Debug, Clone)]
pub struct RecipeShopMakeItem {
    pub manufacturer: i32,
    pub recipe_id: i32,
    /// The price the buyer saw; the craft is refused when it no longer
    /// matches the shop's.
    pub price: i64,
    pub offerings: Vec<(i32, i64)>,
}

pub fn read_recipe_shop_make_item(body: &[u8]) -> Option<RecipeShopMakeItem> {
    let mut r = PacketReader::new(body);
    Some(RecipeShopMakeItem {
        manufacturer: r.read_i32()?,
        recipe_id: r.read_i32()?,
        price: r.read_i64()?,
        offerings: read_offerings(&mut r)?,
    })
}

/// `RequestRecipeShopMakeInfo` (0xBE): `playerObjectId(int)`, `recipeId(int)`.
pub fn read_recipe_shop_make_info(body: &[u8]) -> Option<(i32, i32)> {
    let mut r = PacketReader::new(body);
    Some((r.read_i32()?, r.read_i32()?))
}

/// The single-int recipe packets (`RequestRecipeBookDestroy` 0xB6,
/// `RequestRecipeItemMakeInfo` 0xB7): one int.
pub fn read_recipe_single_int(body: &[u8]) -> Option<i32> {
    PacketReader::new(body).read_i32()
}

/// `RequestRecipeShopMessageSet` (0xBA): the store title string.
pub fn read_recipe_shop_message_set(body: &[u8]) -> Option<String> {
    PacketReader::new(body).read_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use commons::network::PacketWriter;

    /// `RequestPrivateStoreSell` claiming `count` lines and carrying one for
    /// each entry of `tails`, its number of soul-crystal options.
    fn store_sell(count: i32, tails: &[u8]) -> Option<StoreSellRequest> {
        let mut w = PacketWriter::new();
        w.write_i32(77);
        w.write_i32(count);
        for &options in tails {
            w.write_i32(1);
            w.write_i32(1458);
            w.write_i16(0);
            w.write_i16(0);
            w.write_i64(3);
            w.write_i64(100);
            for _ in 0..3 {
                w.write_i32(0);
            }
            w.write_u8(options);
            for _ in 0..options {
                w.write_i32(7);
            }
            w.write_u8(0);
        }
        PrivateStoreItemList::read_store_sell(&w.into_bytes())
    }

    /// The count is the client's word: lines that are there are read, and a
    /// count the packet has no bytes for never becomes an allocation.
    #[test]
    fn a_store_sell_count_is_held_to_the_bytes_sent() {
        for tails in [&[0][..], &[0, 0], &[2, 0]] {
            let lines = store_sell(tails.len() as i32, tails).unwrap().items;
            assert_eq!(lines.unwrap().len(), tails.len());
        }
        for count in [2, i32::MAX, 0, -1] {
            let request = store_sell(count, &[0]).unwrap();
            assert_eq!(request.store_player, 77);
            assert!(request.items.is_none(), "{count} lines claimed, one sent");
        }
    }

    /// Two wanted lines, the first carrying soul-crystal options: the second
    /// line still reads correctly because both ensoul arrays are consumed.
    #[test]
    fn buy_list_lines_skip_their_ensoul_arrays() {
        let mut w = PacketWriter::new();
        w.write_i32(2);
        for (item_id, regular, special) in [(1458, 2, 1), (1459, 0, 0)] {
            w.write_i32(item_id);
            w.write_i16(0);
            w.write_i16(0);
            w.write_i64(3);
            w.write_i64(100);
            w.write_i32(0);
            w.write_i32(0);
            for _ in 0..8 {
                w.write_i16(0);
            }
            w.write_i32(0);
            w.write_u8(regular);
            for _ in 0..regular {
                w.write_i32(7);
            }
            w.write_u8(special);
            for _ in 0..special {
                w.write_i32(8);
            }
        }
        let lines = PrivateStoreItemList::read_set_list_buy(&w.into_bytes()).unwrap();
        assert_eq!(
            lines.iter().map(|l| l.item_id).collect::<Vec<_>>(),
            [1458, 1459]
        );
        assert!(lines.iter().all(|l| l.count == 3 && l.price == 100));
    }
}

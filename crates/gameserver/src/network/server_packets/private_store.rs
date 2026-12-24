//! Private-store packets, both directions: the owner's manage window
//! (`PrivateStoreManageListSell`/`Buy`), a customer's view of the store
//! (`PrivateStoreListSell`/`Buy`), and the title shown above the owner
//! (`PrivateStoreMsgSell`/`Buy`). All reuse the shared item-block writer.
//!
//! The buy side reads the opposite way round: the owner posts *wanted* items
//! and adena, and the customer sells into it.

use commons::network::PacketWriter;

use super::opcodes;
use crate::data::item_data::template::ItemTemplate;
use crate::model::inventory::ItemInstance;
use crate::network::enter_world::write_item_entry;

/// An item line as shown in a store window: the instance + its unit price.
pub struct StoreLine<'a> {
    pub item: ItemInstance,
    pub template: &'a ItemTemplate,
    pub price: i64,
}

impl StoreLine<'_> {
    /// The price the client pre-fills / shows as a hint: reference price × 2.
    fn suggested_price(&self) -> i64 {
        self.template.price * 2
    }

    /// The item block every store line starts with: a `TradeItem` row
    /// (`new ItemInfo(TradeItem)`, no mana or time).
    fn write_entry(&self, w: &mut PacketWriter) {
        write_item_entry(
            w,
            &super::player_trade::as_trade_item(&self.item),
            self.template,
            false,
        );
    }

    /// The buy-manage window's inventory rows, which Java writes from the
    /// `Item` itself (`getUniqueItems`), mana and time included, and its
    /// owner's `isAvailable()`/`getVisualId()` (`owner`).
    fn write_inventory_entry(
        &self,
        w: &mut PacketWriter,
        owner: &crate::network::enter_world::OwnerRows,
    ) {
        crate::network::enter_world::write_item_row(w, &self.item, self.template, false, owner);
    }

    /// The price pair a line carries once a price is set on it: the owner's
    /// price, then the reference × 2 suggestion.
    fn write_prices(&self, w: &mut PacketWriter) {
        w.write_i64(self.price);
        w.write_i64(self.suggested_price());
    }
}

/// `PrivateStoreManageListSell` (0xA0): the owner's setup window — every
/// inventory item they *could* sell (with the reference-price×2 suggestion) then
/// the items already added to the store (with their set price).
///
/// Sent twice, like every p140 item list. Phase 2 carries the sellable items
/// under a doubled count. Phase 1 is the header: Java writes both lists there
/// too, but behind hard 0 counts, so the client reads neither — kept
/// byte-for-byte.
pub fn manage_list_sell(
    send_type: u8,
    owner_object_id: i32,
    owner_adena: i64,
    sellable: &[StoreLine],
    in_store: &[StoreLine],
    packaged: bool,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PRIVATE_STORE_MANAGE_LIST);
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(sellable.len() as i32);
        w.write_i32(sellable.len() as i32);
        for line in sellable {
            line.write_entry(&mut w);
            w.write_i64(line.suggested_price()); // no price set yet, just the hint
        }
    } else {
        w.write_i32(owner_object_id);
        w.write_i32(i32::from(packaged));
        w.write_i64(owner_adena);
        w.write_i32(0);
        for line in sellable {
            line.write_entry(&mut w);
            w.write_i64(line.suggested_price());
        }
        w.write_i32(0);
        for line in in_store {
            line.write_entry(&mut w);
            line.write_prices(&mut w);
        }
    }
    w.into_bytes()
}

/// `PrivateStoreListSell` (0xA1): a customer's view of `seller`'s store.
pub fn list_sell(
    seller_object_id: i32,
    buyer_adena: i64,
    items: &[StoreLine],
    packaged: bool,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PRIVATE_STORE_LIST);
    w.write_i32(seller_object_id);
    w.write_i32(i32::from(packaged));
    w.write_i64(buyer_adena);
    w.write_i32(0);
    w.write_i32(items.len() as i32);
    for line in items {
        line.write_entry(&mut w);
        line.write_prices(&mut w);
    }
    w.into_bytes()
}

/// `PrivateStoreMsgSell` (0xA2): the store title shown above the owner.
pub fn msg_sell(owner_object_id: i32, title: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PRIVATE_STORE_MSG);
    w.write_i32(owner_object_id);
    w.write_string(title);
    w.into_bytes()
}

/// `PrivateStoreManageListBuy` (0xBD): the owner's buy-store setup window —
/// their whole inventory (as a price reference for what they might want) then
/// the lines already on the wanted list.
///
/// Note the shape difference from the sell window: no package-sell int, and
/// each wanted line carries **price, reference×2 and count** (the sell window's
/// count rides inside the item block, since a sell line is a real item).
///
/// Two phases with the same hard-0 phase-1 counts as
/// [`manage_list_sell`].
pub fn manage_list_buy(
    send_type: u8,
    owner_object_id: i32,
    owner_adena: i64,
    inventory: &[StoreLine],
    wanted: &[StoreLine],
    owner: &crate::network::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PRIVATE_STORE_BUY_MANAGE_LIST);
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(inventory.len() as i32);
        w.write_i32(inventory.len() as i32);
        for line in inventory {
            line.write_inventory_entry(&mut w, owner);
            w.write_i64(line.suggested_price());
        }
    } else {
        w.write_i32(owner_object_id);
        w.write_i64(owner_adena);
        w.write_i32(0);
        for line in inventory {
            line.write_inventory_entry(&mut w, owner);
            w.write_i64(line.suggested_price());
        }
        w.write_i32(0);
        for line in wanted {
            line.write_entry(&mut w);
            line.write_prices(&mut w);
            w.write_i64(line.item.count);
        }
    }
    w.into_bytes()
}

/// `PrivateStoreListBuy` (0xBE): a customer's view of what `owner` is buying.
/// Java sends **every** wanted line (`TradeList.getAvailableItems(viewer
/// inventory)` adjusts each one, it filters none): the item block is the
/// viewer's own copy — its object id and enchant, the count clamped to what
/// the viewer holds, 0 when they hold none to sell — followed by the line's
/// 1-based slot in the full list (what `RequestPrivateStoreSell` sends back),
/// the price pair and the wanted count (`TradeItem.getStoreCount`), which
/// rides beside each line here.
pub fn list_buy(owner_object_id: i32, viewer_adena: i64, items: &[(StoreLine, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PRIVATE_STORE_BUY_LIST);
    w.write_i32(owner_object_id);
    w.write_i64(viewer_adena);
    w.write_i32(0); // "viewer's item count?" — Java writes a hard 0
    w.write_i32(items.len() as i32);
    for (idx, (line, store_count)) in items.iter().enumerate() {
        line.write_entry(&mut w);
        w.write_i32(idx as i32 + 1); // slot in shop, 1-based
        line.write_prices(&mut w);
        w.write_i64(*store_count);
    }
    w.into_bytes()
}

/// `PrivateStoreMsgBuy` (0xBF): the buy-store title shown above the owner.
pub fn msg_buy(owner_object_id: i32, title: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PRIVATE_STORE_BUY_MSG);
    w.write_i32(owner_object_id);
    w.write_string(title);
    w.into_bytes()
}

/// `ExPrivateStoreSetWholeMsg` (0xFE:0x81) — the package store's title, the
/// package-sell counterpart of `PrivateStoreMsgSell`.
pub fn ex_private_store_whole_msg(owner_object_id: i32, title: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PRIVATE_STORE_WHOLE_MSG);
    w.write_i32(owner_object_id);
    w.write_string(title);
    w.into_bytes()
}

/// `ExPrivateStoreSellingResult` (0xFE:0x1C6): tells a sell-store owner what
/// a customer bought — the store line's object id, the count, the buyer's
/// visible name.
pub fn ex_private_store_selling_result(object_id: i32, count: i64, buyer: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PRIVATE_STORE_SELLING_RESULT);
    w.write_i32(object_id);
    w.write_i64(count);
    w.write_string(buyer);
    w.into_bytes()
}

/// `ExPrivateStoreBuyingResult` (0xFE:0x1C5): tells a buy-store owner what a
/// customer sold them — the slot the customer sent, the count, the seller's
/// visible name.
pub fn ex_private_store_buying_result(object_id: i32, count: i64, seller: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PRIVATE_STORE_BUYING_RESULT);
    w.write_i32(object_id);
    w.write_i64(count);
    w.write_string(seller);
    w.into_bytes()
}

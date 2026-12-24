//! Player-to-player trade packets: the incoming request (`SendTradeRequest`),
//! the trade window (`TradeStart`), added-item echoes (`TradeOwnAdd`/
//! `TradeOtherAdd`), the confirm echoes (`TradePressOwnOk`/`TradePressOtherOk`),
//! and completion (`TradeDone`). Item blocks reuse the shared writer.

use commons::network::PacketWriter;

use super::opcodes;
use crate::data::item_data::template::ItemTemplate;
use crate::model::inventory::ItemInstance;
use crate::network::enter_world::{OwnerRows, write_item_entry, write_item_row};

/// `SendTradeRequest` (0x70): a trade ask shown to the target, naming the sender.
pub fn send_trade_request(sender_object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SEND_TRADE_REQUEST);
    w.write_i32(sender_object_id);
    w.into_bytes()
}

/// `TradeStart` mask bit: the partner is a GM, and their level is not shown.
pub const TRADE_MASK_GM: u8 = 0x10;

/// `TradeStart` (0x14): open the trade window against `partner`, listing this
/// player's tradeable items. Sent as `send_type` 1 (the partner, the relation
/// `mask` and, unless they are a GM, their level) and then 2 (the items, with
/// `owner` answering each row's available byte).
pub fn trade_start(
    send_type: u8,
    partner_object_id: i32,
    mask: u8,
    partner_level: u8,
    items: &[(ItemInstance, &ItemTemplate)],
    owner: &OwnerRows,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::TRADE_START);
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(items.len() as i32);
        w.write_i32(items.len() as i32);
        // `writeItem(Item)` → `ItemInfo(item)`: the available byte is the
        // viewer's own `isAvailable()`.
        for (item, template) in items {
            write_item_row(&mut w, item, template, false, owner);
        }
    } else {
        w.write_i32(partner_object_id);
        w.write_u8(mask);
        if mask & TRADE_MASK_GM == 0 {
            w.write_u8(partner_level);
        }
    }
    w.into_bytes()
}

/// `TradeOwnAdd` (0x1A) / `TradeOtherAdd` (0x1B): one item added to the trade,
/// echoed to the adder (`own`) or the partner, as `send_type` 1 and then 2.
pub fn trade_add(
    send_type: u8,
    own: bool,
    item: &ItemInstance,
    template: &ItemTemplate,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(if own {
        opcodes::TRADE_OWN_ADD
    } else {
        opcodes::TRADE_OTHER_ADD
    });
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(1);
    }
    w.write_i32(1); // items added
    write_item_entry(&mut w, &as_trade_item(item), template, false);
    w.into_bytes()
}

/// The row `new ItemInfo(TradeItem)` writes: a trade item carries no mana
/// (-1) and no time (`-9999`, so no restyle countdown either).
///
/// J, fixed: Java's `TradeItem(Item, …)` copies the augmentation's second
/// option into `_augmentationOption1` as well, leaving option 2 at -1, so
/// `ItemInfo(TradeItem)` never shows an augment in a trade row; the port keeps
/// the item's augmentation.
pub(crate) fn as_trade_item(item: &ItemInstance) -> ItemInstance {
    let mut shown = ItemInstance {
        mana_left: -1,
        time: -1,
        ..*item
    };
    shown.appearance.life_time = 0;
    shown
}

/// `TradeUpdate` (0x81): the adder's own inventory entry for an item just
/// offered, showing what is left in the bag. Phase 1 is the bare header.
/// `remaining` is the inventory count less the offered count; the change type
/// is 3 (modified) while a stackable has some left, otherwise 2 (removed).
/// Java's count overload of `writeItem` writes 1 for `customType2`.
pub fn trade_update(
    send_type: u8,
    item: &ItemInstance,
    template: &ItemTemplate,
    remaining: i64,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::TRADE_UPDATE);
    w.write_u8(send_type);
    w.write_i32(1);
    if send_type == 2 {
        w.write_i32(1);
        w.write_i16(if remaining > 0 && template.is_stackable {
            3
        } else {
            2
        });
        let shown = ItemInstance {
            count: remaining,
            custom_type2: 1,
            ..as_trade_item(item)
        };
        write_item_entry(&mut w, &shown, template, false);
    }
    w.into_bytes()
}

/// `TradeOtherDone` (0x82, `TRADE_PRESS_OTHER_OK`): the partner confirmed.
pub fn trade_other_done() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::TRADE_PRESS_OTHER_OK);
    w.into_bytes()
}

/// `TradeDone` (0x1C): `1` = the trade completed, `0` = it was cancelled.
pub fn trade_done(success: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::TRADE_DONE);
    w.write_i32(success as i32);
    w.into_bytes()
}

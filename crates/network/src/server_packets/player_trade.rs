use super::opcodes;
use commons::network::{Opcode, PacketWriter};

use crate::enter_world::{OwnerRows, write_item_entry};
use data::item_data::template::ItemTemplate;
use data::model::inventory::ItemInstance;

#[must_use]
pub fn send_trade_request(sender_object_id: i32) -> Vec<u8> {
    opcodes::SEND_TRADE_REQUEST.ints(&[sender_object_id])
}

pub const TRADE_MASK_GM: u8 = 0x10;

/// Sent twice: `send_type` 1 (partner, relation `mask` and, unless a GM,
/// level), then 2 (the items, with `owner` giving each row's available byte).
#[must_use]
pub fn trade_start(
    send_type: u8,
    partner_object_id: i32,
    mask: u8,
    partner_level: u8,
    items: &[(ItemInstance, &ItemTemplate)],
    owner: &OwnerRows,
) -> Vec<u8> {
    let mut w = opcodes::TRADE_START.writer();
    w.write_u8(send_type);
    if send_type == 2 {
        crate::enter_world::write_counted_rows(&mut w, items, owner);
    } else {
        w.write_i32(partner_object_id);
        w.write_u8(mask);
        if mask & TRADE_MASK_GM == 0 {
            w.write_u8(partner_level);
        }
    }
    w.into_bytes()
}

/// Sent twice, as `send_type` 1 and then 2.
#[must_use]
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
    w.write_i32(1);
    write_item_entry(&mut w, &as_trade_item(item), template, false);
    w.into_bytes()
}

/// A trade row carries no mana (-1) and no time (-9999); it keeps the
/// augmentation.
pub(crate) fn as_trade_item(item: &ItemInstance) -> ItemInstance {
    let mut shown = ItemInstance {
        mana_left: -1,
        time: -1,
        ..*item
    };
    shown.appearance.life_time = 0;
    shown
}

/// Change type 3 (modified) while a stackable still has some left in the bag,
/// otherwise 2 (removed).
#[must_use]
pub fn trade_update(
    send_type: u8,
    item: &ItemInstance,
    template: &ItemTemplate,
    remaining: i64,
) -> Vec<u8> {
    let mut w = opcodes::TRADE_UPDATE.writer();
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

#[must_use]
pub fn trade_other_done() -> Vec<u8> {
    opcodes::TRADE_PRESS_OTHER_OK.packet(&[])
}

#[must_use]
pub fn trade_done(success: bool) -> Vec<u8> {
    opcodes::TRADE_DONE.ints(&[i32::from(success)])
}

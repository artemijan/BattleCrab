use super::opcodes;
use commons::network::{
    Field::{I32, Str},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

use data::item_data::template::ItemTemplate;
use data::model::inventory::ItemInstance;

pub const WH_TYPE_PRIVATE: i16 = 1;
pub const WH_TYPE_CLAN: i16 = 2;

fn write_offered_items(
    w: &mut PacketWriter,
    items: &[(&ItemInstance, &ItemTemplate)],
    owner: &crate::enter_world::OwnerRows,
) {
    for (item, template) in items {
        crate::enter_world::write_item_row(w, item, template, false, owner);
        w.write_i32(item.object_id);
    }
}

#[must_use]
pub fn warehouse_deposit_list(
    send_type: u8,
    wh_type: i16,
    adena: i64,
    items: &[(&ItemInstance, &ItemTemplate)],
    owner: &crate::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = opcodes::WAREHOUSE_DEPOSIT_LIST.writer();
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(i32::from(wh_type));
        w.write_i32(items.len().to_i32());
        write_offered_items(&mut w, items, owner);
    } else {
        w.write_i16(wh_type);
        w.write_i64(adena);
        w.write_i32(
            items
                .iter()
                .filter(|(_, t)| t.is_stackable)
                .count()
                .to_i32(),
        );
        w.write_i32(items.len().to_i32());
    }
    w.into_bytes()
}

#[must_use]
pub fn warehouse_withdrawal_list(
    send_type: u8,
    wh_type: i16,
    adena: i64,
    inv_size: i32,
    items: &[(&ItemInstance, &ItemTemplate)],
    owner: &crate::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = opcodes::WAREHOUSE_WITHDRAW_LIST.writer();
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i16(0);
        w.write_i32(inv_size);
        w.write_i32(items.len().to_i32());
        for (item, template) in items {
            crate::enter_world::write_item_row(&mut w, item, template, false, owner);
            w.write_i32(item.object_id);
            w.write_i32(0);
            w.write_i32(0);
        }
    } else {
        w.write_i16(wh_type);
        w.write_i64(adena);
        w.write_i32(inv_size);
        w.write_i32(items.len().to_i32());
    }
    w.into_bytes()
}

#[must_use]
pub fn package_to_list(chars: &[(i32, String)]) -> Vec<u8> {
    opcodes::PACKAGE_TO_LIST.rows(chars, |(object_id, name)| [I32(*object_id), Str(name)])
}

#[must_use]
pub fn package_sendable_list(
    send_type: u8,
    recipient_object_id: i32,
    adena: i64,
    items: &[(&ItemInstance, &ItemTemplate)],
    owner: &crate::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = opcodes::PACKAGE_SENDABLE_LIST.writer();
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(items.len().to_i32());
        w.write_i32(items.len().to_i32());
        write_offered_items(&mut w, items, owner);
    } else {
        w.write_i32(recipient_object_id);
        w.write_i64(adena);
        w.write_i32(items.len().to_i32());
    }
    w.into_bytes()
}

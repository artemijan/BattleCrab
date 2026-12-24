//! Warehouse window packets: `WareHouseDepositList` (the player's inventory
//! items available to deposit) and `WareHouseWithdrawalList` (the warehouse
//! contents). Both reuse the shared item-block writer
//! ([`write_item_row`](crate::network::enter_world::write_item_row)). Only
//! the personal warehouse (`whType = PRIVATE = 1`) is wired.

use commons::network::PacketWriter;

use super::opcodes;
use crate::data::item_data::template::ItemTemplate;
use crate::model::inventory::ItemInstance;

/// `WareHouseDepositList`/`WareHouseWithdrawalList` `whType` values.
pub const WH_TYPE_PRIVATE: i16 = 1;
pub const WH_TYPE_CLAN: i16 = 2;

/// `serverpackets/WareHouseDepositList` — the deposit window: the inventory
/// items that can go into the warehouse and the player's adena. `wh_type` is
/// `WH_TYPE_PRIVATE`/`_CLAN`. Protocol 140 sends it as `send_type` 1 (the
/// header, with the stackable count in place of Interlude's id list) and then
/// 2 (the items).
pub fn warehouse_deposit_list(
    send_type: u8,
    wh_type: i16,
    adena: i64,
    items: &[(&ItemInstance, &ItemTemplate)],
    owner: &crate::network::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::WAREHOUSE_DEPOSIT_LIST);
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(i32::from(wh_type));
        w.write_i32(items.len() as i32);
        // `writeItem(Item)`: `Item.isAvailable()` on the depositor.
        for (item, template) in items {
            crate::network::enter_world::write_item_row(&mut w, item, template, false, owner);
            w.write_i32(item.object_id);
        }
    } else {
        w.write_i16(wh_type);
        w.write_i64(adena);
        w.write_i32(items.iter().filter(|(_, t)| t.is_stackable).count() as i32);
        w.write_i32(items.len() as i32);
    }
    w.into_bytes()
}

/// `serverpackets/WareHouseWithdrawalList` — the withdraw window: the warehouse
/// contents, the player's adena, and the current inventory fill (`inv_size`),
/// sent as `send_type` 1 (the header) and then 2 (the items).
pub fn warehouse_withdrawal_list(
    send_type: u8,
    wh_type: i16,
    adena: i64,
    inv_size: i32,
    items: &[(&ItemInstance, &ItemTemplate)],
    owner: &crate::network::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::WAREHOUSE_WITHDRAW_LIST);
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i16(0);
        w.write_i32(inv_size);
        w.write_i32(items.len() as i32);
        for (item, template) in items {
            crate::network::enter_world::write_item_row(&mut w, item, template, false, owner);
            w.write_i32(item.object_id);
            w.write_i32(0);
            w.write_i32(0);
        }
    } else {
        w.write_i16(wh_type);
        w.write_i64(adena);
        w.write_i32(inv_size);
        w.write_i32(items.len() as i32);
    }
    w.into_bytes()
}

/// `serverpackets/PackageToList` — the freight "send to" chooser: every other
/// character on the account, by object id and name.
pub fn package_to_list(chars: &[(i32, String)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PACKAGE_TO_LIST);
    w.write_i32(chars.len() as i32);
    for (object_id, name) in chars {
        w.write_i32(*object_id);
        w.write_string(name);
    }
    w.into_bytes()
}

/// `serverpackets/PackageSendableList` — the sender's freightable items and
/// adena, for the character chosen in [`package_to_list`], sent as
/// `send_type` 1 (the header) and then 2 (the items, each written from the
/// `Item`: `owner` is the sender's [`OwnerRows`]).
///
/// [`OwnerRows`]: crate::network::enter_world::OwnerRows
pub fn package_sendable_list(
    send_type: u8,
    recipient_object_id: i32,
    adena: i64,
    items: &[(&ItemInstance, &ItemTemplate)],
    owner: &crate::network::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PACKAGE_SENDABLE_LIST);
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(items.len() as i32);
        w.write_i32(items.len() as i32);
        for (item, template) in items {
            crate::network::enter_world::write_item_row(&mut w, item, template, false, owner);
            w.write_i32(item.object_id);
        }
    } else {
        w.write_i32(recipient_object_id);
        w.write_i64(adena);
        w.write_i32(items.len() as i32);
    }
    w.into_bytes()
}

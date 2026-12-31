//! Elemental-attribute server packets. The flow lives in
//! `game_loop::items::attributes`.

use super::opcodes;
use commons::network::{
    Field::{I16, I32, I64, Short, U8},
    Opcode,
};
use commons::number::ToNumber;
use data::item_data::template::ItemTemplate;
use data::model::inventory::ItemInstance;
use data::model::stats::Element;

/// `ExChooseInventoryAttributeItem` — open the stone's window: the stone,
/// how many there are, a flag per element, the stone's max level and the
/// items it may go on.
#[must_use]
pub fn ex_choose_inventory_attribute_item(
    item_id: i32,
    count: i64,
    element: Element,
    max_level: i32,
    items: &[i32],
) -> Vec<u8> {
    let mut w = opcodes::EX_CHOOSE_INVENTORY_ATTRIBUTE_ITEM.writer();
    w.write_i32(item_id);
    w.write_i64(count);
    for el in Element::ALL {
        w.write_i32(i32::from(el == element));
    }
    w.write_i32(max_level);
    w.write_i32(items.len().to_i32());
    for oid in items {
        w.write_i32(*oid);
    }
    w.into_bytes()
}

/// `ExAttributeEnchantResult` — 0 on any success, 2 when every stone failed.
#[must_use]
pub fn ex_attribute_enchant_result(
    result: i32,
    is_weapon: bool,
    element: Element,
    before: i32,
    after: i32,
    successes: i32,
    failures: i32,
) -> Vec<u8> {
    opcodes::EX_ATTRIBUTE_ENCHANT_RESULT.packet(&[
        I32(result),
        U8(u8::from(is_weapon)),
        I16(element.index().to_i16()),
        Short(before),
        Short(after),
        Short(successes),
        Short(failures),
    ])
}

/// `ExShowBaseAttributeCancelWindow` — every attributed item with its fee.
#[must_use]
pub fn ex_show_base_attribute_cancel_window(items: &[(i32, i64)]) -> Vec<u8> {
    opcodes::EX_SHOW_BASE_ATTRIBUTE_CANCEL_WINDOW
        .rows(items, |&(object_id, price)| [I32(object_id), I64(price)])
}

/// `ExBaseAttributeCancelResult` — always result 1, the item and the element.
#[must_use]
pub fn ex_base_attribute_cancel_result(object_id: i32, element: i32) -> Vec<u8> {
    opcodes::EX_BASE_ATTRIBUTE_CANCEL_RESULT.ints(&[1, object_id, element])
}

/// `ExChangeAttributeItemList` — the window type, the crystal and the
/// weapons it may change, each as `writeItem`.
#[must_use]
pub fn ex_change_attribute_item_list(
    kind: u8,
    crystal_id: i32,
    items: &[(ItemInstance, &ItemTemplate, bool)],
    owner: &crate::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = opcodes::EX_CHANGE_ATTRIBUTE_ITEM_LIST.writer();
    w.write_u8(kind);
    w.write_i32(crystal_id);
    w.write_i32(items.len().to_i32());
    // `writeItem(Item)`: `Item.isAvailable()` on the owner.
    for (item, template, equipped) in items {
        crate::enter_world::write_item_row(&mut w, item, template, *equipped, owner);
    }
    w.into_bytes()
}

/// `ExChangeAttributeInfo` — the crystal, the mask of elements the weapon
/// may change to (every one but its own), and the weapon.
#[must_use]
pub fn ex_change_attribute_info(crystal_id: i32, mask: i32, object_id: i32) -> Vec<u8> {
    opcodes::EX_CHANGE_ATTRIBUTE_INFO.ints(&[crystal_id, mask, object_id])
}

#[must_use]
pub fn ex_change_attribute_ok() -> Vec<u8> {
    opcodes::EX_CHANGE_ATTRIBUTE_OK.packet(&[])
}

#[must_use]
pub fn ex_change_attribute_fail() -> Vec<u8> {
    opcodes::EX_CHANGE_ATTRIBUTE_FAIL.packet(&[])
}

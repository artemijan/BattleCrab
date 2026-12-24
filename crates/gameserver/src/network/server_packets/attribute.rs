//! Elemental-attribute server packets. The flow lives in
//! [`crate::game_loop::items::attributes`].

use super::ex;
use super::opcodes;
use crate::data::item_data::template::ItemTemplate;
use crate::model::inventory::ItemInstance;
use crate::model::stats::Element;

/// `ExChooseInventoryAttributeItem` — open the stone's window: the stone,
/// how many there are, a flag per element, the stone's max level and the
/// items it may go on.
pub fn ex_choose_inventory_attribute_item(
    item_id: i32,
    count: i64,
    element: Element,
    max_level: i32,
    items: &[i32],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHOOSE_INVENTORY_ATTRIBUTE_ITEM);
    w.write_i32(item_id);
    w.write_i64(count);
    for el in Element::ALL {
        w.write_i32(i32::from(el == element));
    }
    w.write_i32(max_level);
    w.write_i32(items.len() as i32);
    for oid in items {
        w.write_i32(*oid);
    }
    w.into_bytes()
}

/// `ExAttributeEnchantResult` — 0 on any success, 2 when every stone failed.
pub fn ex_attribute_enchant_result(
    result: i32,
    is_weapon: bool,
    element: Element,
    before: i32,
    after: i32,
    successes: i32,
    failures: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ATTRIBUTE_ENCHANT_RESULT);
    w.write_i32(result);
    w.write_u8(u8::from(is_weapon));
    w.write_i16(element.index() as i16);
    w.write_i16(before as i16);
    w.write_i16(after as i16);
    w.write_i16(successes as i16);
    w.write_i16(failures as i16);
    w.into_bytes()
}

/// `ExShowBaseAttributeCancelWindow` — every attributed item with its fee.
pub fn ex_show_base_attribute_cancel_window(items: &[(i32, i64)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SHOW_BASE_ATTRIBUTE_CANCEL_WINDOW);
    w.write_i32(items.len() as i32);
    for (oid, price) in items {
        w.write_i32(*oid);
        w.write_i64(*price);
    }
    w.into_bytes()
}

/// `ExBaseAttributeCancelResult` — always result 1, the item and the element.
pub fn ex_base_attribute_cancel_result(object_id: i32, element: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BASE_ATTRIBUTE_CANCEL_RESULT);
    w.write_i32(1);
    w.write_i32(object_id);
    w.write_i32(element);
    w.into_bytes()
}

/// `ExChangeAttributeItemList` — the window type, the crystal and the
/// weapons it may change, each as `writeItem`.
pub fn ex_change_attribute_item_list(
    kind: u8,
    crystal_id: i32,
    items: &[(ItemInstance, &ItemTemplate, bool)],
    unavailable: &[i32],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHANGE_ATTRIBUTE_ITEM_LIST);
    w.write_u8(kind);
    w.write_i32(crystal_id);
    w.write_i32(items.len() as i32);
    // `writeItem(Item)`: `Item.isAvailable()` on the owner.
    for (item, template, equipped) in items {
        let available = !unavailable.contains(&item.object_id);
        crate::network::enter_world::write_item_row(&mut w, item, template, *equipped, available);
    }
    w.into_bytes()
}

/// `ExChangeAttributeInfo` — the crystal, the mask of elements the weapon
/// may change to (every one but its own), and the weapon.
pub fn ex_change_attribute_info(crystal_id: i32, mask: i32, object_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHANGE_ATTRIBUTE_INFO);
    w.write_i32(crystal_id);
    w.write_i32(mask);
    w.write_i32(object_id);
    w.into_bytes()
}

pub fn ex_change_attribute_ok() -> Vec<u8> {
    ex(opcodes::EX_CHANGE_ATTRIBUTE_OK).into_bytes()
}

pub fn ex_change_attribute_fail() -> Vec<u8> {
    ex(opcodes::EX_CHANGE_ATTRIBUTE_FAIL).into_bytes()
}

//! The attribute cancel and change windows: `ExShowBaseAttributeCancelWindow`,
//! `ExBaseAttributeCancelResult` and `ExChangeAttributeInfo`/`Ok`/`Fail`.

use super::{ex, opcodes};

/// `ExShowBaseAttributeCancelWindow`: each attributed item's object id and
/// its cancel price.
pub fn ex_show_base_attribute_cancel_window(items: &[(i32, i64)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SHOW_BASE_ATTRIBUTE_CANCEL_WINDOW);
    w.write_i32(items.len() as i32);
    for &(object_id, price) in items {
        w.write_i32(object_id);
        w.write_i64(price);
    }
    w.into_bytes()
}

/// `ExBaseAttributeCancelResult`: result 1, the item and the attribute id
/// the request named.
pub fn ex_base_attribute_cancel_result(object_id: i32, attribute: i8) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BASE_ATTRIBUTE_CANCEL_RESULT);
    w.write_i32(1);
    w.write_i32(object_id);
    w.write_i32(i32::from(attribute));
    w.into_bytes()
}

/// `ExChangeAttributeInfo`: the crystal, the mask of elements it may change
/// to, and an item object id Java never sets, so 0.
pub fn ex_change_attribute_info(crystal_item_id: i32, attributes: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHANGE_ATTRIBUTE_INFO);
    w.write_i32(crystal_item_id);
    w.write_i32(attributes);
    w.write_i32(0);
    w.into_bytes()
}

/// `ExChangeAttributeOk`.
pub fn ex_change_attribute_ok() -> Vec<u8> {
    ex(opcodes::EX_CHANGE_ATTRIBUTE_OK).into_bytes()
}

/// `ExChangeAttributeFail`.
pub fn ex_change_attribute_fail() -> Vec<u8> {
    ex(opcodes::EX_CHANGE_ATTRIBUTE_FAIL).into_bytes()
}

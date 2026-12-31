use super::opcodes;
use commons::network::{
    Field::{I32, I64},
    Opcode,
};
use data::model::inventory::ItemInstance;
use data::variation_data::VariationFee;

#[must_use]
pub fn ex_show_variation_make_window() -> Vec<u8> {
    opcodes::EX_SHOW_VARIATION_MAKE_WINDOW.packet(&[])
}

#[must_use]
pub fn ex_show_variation_cancel_window() -> Vec<u8> {
    opcodes::EX_SHOW_VARIATION_CANCEL_WINDOW.packet(&[])
}

#[must_use]
pub fn ex_put_intensive_result_for_variation_make(
    lifestone: &ItemInstance,
    fee: &VariationFee,
) -> Vec<u8> {
    opcodes::EX_PUT_INTENSIVE_RESULT_FOR_VARIATION_MAKE.packet(&[
        I32(lifestone.object_id),
        I32(lifestone.item_id),
        I32(fee.item_id),
        I64(fee.item_count),
        I32(1),
    ])
}

#[must_use]
pub fn ex_variation_result(option1: i32, option2: i32, success: bool) -> Vec<u8> {
    opcodes::EX_VARIATION_RESULT.ints(&[option1, option2, i32::from(success)])
}

#[must_use]
pub fn ex_variation_cancel_result(success: bool) -> Vec<u8> {
    opcodes::EX_VARIATION_CANCEL_RESULT.ints(&[i32::from(success)])
}

#[must_use]
pub fn ex_put_item_result_for_variation_make(item_obj_id: i32, item_id: i32) -> Vec<u8> {
    opcodes::EX_PUT_ITEM_RESULT_FOR_VARIATION_MAKE.ints(&[item_obj_id, item_id, 1])
}

#[must_use]
pub fn ex_put_commission_result_for_variation_make(
    gemstone_obj_id: i32,
    gemstone_item_id: i32,
    gemstone_count: i64,
) -> Vec<u8> {
    opcodes::EX_PUT_COMMISSION_RESULT_FOR_VARIATION_MAKE.packet(&[
        I32(gemstone_obj_id),
        I32(gemstone_item_id),
        I64(gemstone_count),
        I64(0),
        I32(1),
    ])
}

#[must_use]
pub fn ex_put_item_result_for_variation_cancel(item: &ItemInstance, price: i64) -> Vec<u8> {
    opcodes::EX_PUT_ITEM_RESULT_FOR_VARIATION_CANCEL.packet(&[
        I32(item.object_id),
        I32(item.item_id),
        I32(item.augment_option1),
        I32(item.augment_option2),
        I64(price),
        I32(1),
    ])
}

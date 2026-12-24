//! The auction house's server packets (Java `serverpackets/commission`). The
//! flow is in [`crate::game_loop::commerce::commission`].

use super::ex;
use super::opcodes;
use crate::data::item_data::template::ItemTemplate;
use crate::model::inventory::ItemInstance;
use crate::network::enter_world::write_item_entry;

/// Java `CommissionListReplyType`.
pub const COMMISSION_LIST_PLAYER_AUCTIONS_EMPTY: i32 = -2;
pub const COMMISSION_LIST_ITEM_DOES_NOT_EXIST: i32 = -1;
pub const COMMISSION_LIST_PLAYER_AUCTIONS: i32 = 2;
pub const COMMISSION_LIST_AUCTIONS: i32 = 3;

/// One listing as the list and buy-info packets write it.
pub struct CommissionLine<'a> {
    pub commission_id: i64,
    pub price_per_unit: i64,
    pub duration_days: i32,
    pub end_seconds: i32,
    pub item: &'a ItemInstance,
    pub template: &'a ItemTemplate,
}

/// `ExShowCommission`: opens the auction house window.
pub fn ex_show_commission() -> Vec<u8> {
    let mut w = ex(opcodes::EX_SHOW_COMMISSION);
    w.write_i32(1);
    w.into_bytes()
}

/// `ExCloseCommission`: closes it.
pub fn ex_close_commission() -> Vec<u8> {
    ex(opcodes::EX_CLOSE_COMMISSION).into_bytes()
}

/// `ExResponseCommissionItemList`: the items the player could register. Send
/// type 1 is the header with no items, type 2 the list, each row written from
/// the `Item` (`owner` is the player's [`OwnerRows`]).
///
/// [`OwnerRows`]: crate::network::enter_world::OwnerRows
pub fn ex_response_commission_item_list(
    send_type: u8,
    items: &[(&ItemInstance, &ItemTemplate)],
    owner: &crate::network::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_COMMISSION_ITEM_LIST);
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(items.len() as i32);
        w.write_i32(items.len() as i32);
        for (item, template) in items {
            crate::network::enter_world::write_item_row(&mut w, item, template, false, owner);
        }
    } else {
        w.write_i32(0);
        w.write_i32(0);
    }
    w.into_bytes()
}

/// `ExResponseCommissionInfo`: the registration form's preset, `None` for the
/// empty one.
pub fn ex_response_commission_info(preset: Option<(i32, i64, i64, i32)>) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_COMMISSION_INFO);
    let (result, (item_id, price, amount, duration_type)) = match preset {
        Some(p) => (1, p),
        None => (0, (0, 0, 0, -1)),
    };
    w.write_i32(result);
    w.write_i32(item_id);
    w.write_i64(price);
    w.write_i64(amount);
    w.write_i32(duration_type);
    w.into_bytes()
}

/// `ExResponseCommissionRegister`: 1 on success, 0 on failure.
pub fn ex_response_commission_register(result: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_COMMISSION_REGISTER);
    w.write_i32(result);
    w.into_bytes()
}

/// `ExResponseCommissionDelete`: 1 on success, 0 on failure.
pub fn ex_response_commission_delete(result: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_COMMISSION_DELETE);
    w.write_i32(result);
    w.into_bytes()
}

/// `ExResponseCommissionList`: one chunk of listings, from `start` for at most
/// `MAX_CHUNK_SIZE`, or just the reply type for the empty answers.
pub fn ex_response_commission_list(
    reply_type: i32,
    now_seconds: i32,
    chunk_id: i32,
    lines: &[CommissionLine<'_>],
    start: usize,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_COMMISSION_LIST);
    w.write_i32(reply_type);
    if reply_type == COMMISSION_LIST_PLAYER_AUCTIONS || reply_type == COMMISSION_LIST_AUCTIONS {
        w.write_i32(now_seconds);
        w.write_i32(chunk_id);
        let chunk = lines
            .len()
            .saturating_sub(start)
            .min(crate::model::commission::MAX_CHUNK_SIZE);
        w.write_i32(chunk as i32);
        for line in &lines[start..start + chunk] {
            w.write_i64(line.commission_id);
            w.write_i64(line.price_per_unit);
            w.write_i32(0); // CommissionItemType, which the client does not need
            w.write_i32((line.duration_days - 1) / 2);
            w.write_i32(line.end_seconds);
            w.write_string(""); // seller name, never shown
            write_item_entry(&mut w, line.item, line.template, false);
        }
    }
    w.into_bytes()
}

/// `ExResponseCommissionBuyInfo`: the listing about to be bought, `None` for
/// the failure.
pub fn ex_response_commission_buy_info(line: Option<&CommissionLine<'_>>) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_COMMISSION_BUY_INFO);
    w.write_i32(line.is_some() as i32);
    if let Some(line) = line {
        w.write_i64(line.price_per_unit);
        w.write_i64(line.commission_id);
        w.write_i32(0); // CommissionItemType
        write_item_entry(&mut w, line.item, line.template, false);
    }
    w.into_bytes()
}

/// `ExResponseCommissionBuyItem`: the item bought, as `(enchant, item id,
/// count)`, or `None` for the failure.
pub fn ex_response_commission_buy_item(bought: Option<(i32, i32, i64)>) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_COMMISSION_BUY_ITEM);
    w.write_i32(bought.is_some() as i32);
    if let Some((enchant, item_id, count)) = bought {
        w.write_i32(enchant);
        w.write_i32(item_id);
        w.write_i64(count);
    }
    w.into_bytes()
}

//! The auction house's server packets (Java `serverpackets/commission`). The
//! flow is in `game_loop::commerce::commission`.

use super::opcodes;
use crate::enter_world::write_item_entry;
use commons::network::Opcode;
use commons::number::ToNumber;
use data::item_data::template::ItemTemplate;
use data::model::inventory::ItemInstance;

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
    pub item: ItemInstance,
    pub template: &'a ItemTemplate,
}

/// `ExShowCommission`: opens the auction house window.
#[must_use]
pub fn ex_show_commission() -> Vec<u8> {
    opcodes::EX_SHOW_COMMISSION.ints(&[1])
}

/// `ExCloseCommission`: closes it.
#[must_use]
pub fn ex_close_commission() -> Vec<u8> {
    opcodes::EX_CLOSE_COMMISSION.packet(&[])
}

/// `ExResponseCommissionItemList`: the items the player could register. Send
/// type 1 is the header with no items, type 2 the list, each row written from
/// the `Item` (`owner` is the player's [`OwnerRows`]).
///
/// [`OwnerRows`]: crate::enter_world::OwnerRows
#[must_use]
pub fn ex_response_commission_item_list(
    send_type: u8,
    items: &[(&ItemInstance, &ItemTemplate)],
    owner: &crate::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = opcodes::EX_RESPONSE_COMMISSION_ITEM_LIST.writer();
    w.write_u8(send_type);
    if send_type == 2 {
        crate::enter_world::write_counted_rows(&mut w, items, owner);
    } else {
        w.write_i32(0);
        w.write_i32(0);
    }
    w.into_bytes()
}

/// `ExResponseCommissionInfo`: the registration form's preset, `None` for the
/// empty one.
#[must_use]
pub fn ex_response_commission_info(preset: Option<(i32, i64, i64, i32)>) -> Vec<u8> {
    let mut w = opcodes::EX_RESPONSE_COMMISSION_INFO.writer();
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
#[must_use]
pub fn ex_response_commission_register(result: i32) -> Vec<u8> {
    opcodes::EX_RESPONSE_COMMISSION_REGISTER.ints(&[result])
}

/// `ExResponseCommissionDelete`: 1 on success, 0 on failure.
#[must_use]
pub fn ex_response_commission_delete(result: i32) -> Vec<u8> {
    opcodes::EX_RESPONSE_COMMISSION_DELETE.ints(&[result])
}

/// `ExResponseCommissionList`: one chunk of listings, from `start` for at most
/// `MAX_CHUNK_SIZE`, or just the reply type for the empty answers.
#[must_use]
pub fn ex_response_commission_list(
    reply_type: i32,
    now_seconds: i32,
    chunk_id: i32,
    lines: &[CommissionLine<'_>],
    start: usize,
) -> Vec<u8> {
    let mut w = opcodes::EX_RESPONSE_COMMISSION_LIST.writer();
    w.write_i32(reply_type);
    if reply_type == COMMISSION_LIST_PLAYER_AUCTIONS || reply_type == COMMISSION_LIST_AUCTIONS {
        w.write_i32(now_seconds);
        w.write_i32(chunk_id);
        let chunk = lines
            .len()
            .saturating_sub(start)
            .min(data::model::commission::MAX_CHUNK_SIZE);
        w.write_i32(chunk.to_i32());
        for line in &lines[start..start + chunk] {
            w.write_i64(line.commission_id);
            w.write_i64(line.price_per_unit);
            w.write_i32(0); // CommissionItemType, which the client does not need
            w.write_i32((line.duration_days - 1) / 2);
            w.write_i32(line.end_seconds);
            w.write_string(""); // seller name, never shown
            write_item_entry(&mut w, &line.item, line.template, false);
        }
    }
    w.into_bytes()
}

/// `ExResponseCommissionBuyInfo`: the listing about to be bought, `None` for
/// the failure.
#[must_use]
pub fn ex_response_commission_buy_info(line: Option<&CommissionLine<'_>>) -> Vec<u8> {
    let mut w = opcodes::EX_RESPONSE_COMMISSION_BUY_INFO.writer();
    w.write_i32(i32::from(line.is_some()));
    if let Some(line) = line {
        w.write_i64(line.price_per_unit);
        w.write_i64(line.commission_id);
        w.write_i32(0); // CommissionItemType
        write_item_entry(&mut w, &line.item, line.template, false);
    }
    w.into_bytes()
}

/// `ExResponseCommissionBuyItem`: the item bought, as `(enchant, item id,
/// count)`, or `None` for the failure.
#[must_use]
pub fn ex_response_commission_buy_item(bought: Option<(i32, i32, i64)>) -> Vec<u8> {
    let mut w = opcodes::EX_RESPONSE_COMMISSION_BUY_ITEM.writer();
    w.write_i32(i32::from(bought.is_some()));
    if let Some((enchant, item_id, count)) = bought {
        w.write_i32(enchant);
        w.write_i32(item_id);
        w.write_i64(count);
    }
    w.into_bytes()
}

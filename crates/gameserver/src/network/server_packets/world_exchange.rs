//! The world exchange packets (`serverpackets/worldexchange`) and
//! `ExBRVersion`. The flow lives in `game_loop/commerce/world_exchange.rs`.

use commons::network::PacketWriter;

use super::{ex, opcodes};
use crate::data::item_data::ItemData;
use crate::model::world_exchange::Listing;

/// `getItemInfo`, shared by the item and settle lists. Unlike `ItemInfo`,
/// an item with no attack attribute writes type 0, not −2. The visual id is
/// not ported and writes 0.
fn write_listing(w: &mut PacketWriter, l: &Listing, items: &ItemData) {
    let item = &l.item;
    w.write_i64(l.id);
    w.write_i64(l.price);
    w.write_i32((l.end_time / 1000) as i32);
    w.write_i32(item.item_id);
    w.write_i64(item.count);
    w.write_i32(item.enchant_level.max(0));
    for option in item.augment_options() {
        w.write_i32(option);
    }
    w.write_i32(-1); // IntensiveItemClassID
    let mut attributes = items
        .get(item.item_id)
        .map_or([0; 8], |t| item.attribute_block(t));
    if attributes[0] == -2 {
        attributes[0] = 0;
    }
    for value in attributes {
        w.write_i16(value);
    }
    w.write_i32(0); // visual id
    // `ItemInfo`'s soul crystal lists hold the filled slots only, in order.
    let mut souls = item.ensoul_options.iter().filter(|&&o| o != 0);
    w.write_i32(souls.next().copied().unwrap_or(0));
    w.write_i32(souls.next().copied().unwrap_or(0));
    w.write_i32(item.ensoul_special_option);
    w.write_i16(i16::from(item.blessed));
}

/// `WorldExchangeItemList`: `None` writes the empty list (category 0) with
/// the page asked for.
pub fn world_exchange_item_list(
    category: i32,
    page: i32,
    listings: Option<&[&Listing]>,
    items: &ItemData,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_WORLD_EXCHANGE_ITEM_LIST);
    let Some(listings) = listings else {
        w.write_i16(0);
        w.write_u8(0);
        w.write_i32(page);
        w.write_i32(0);
        return w.into_bytes();
    };
    w.write_i16(category as i16);
    w.write_u8(0);
    w.write_i32(page);
    w.write_i32(listings.len() as i32);
    for l in listings {
        write_listing(&mut w, l, items);
    }
    w.into_bytes()
}

/// `WorldExchangeSettleList`: the registered, sold and expired listings,
/// then a zero.
pub fn world_exchange_settle_list(bids: &[Vec<&Listing>; 3], items: &ItemData) -> Vec<u8> {
    let mut w = ex(opcodes::EX_WORLD_EXCHANGE_SETTLE_LIST);
    for list in bids {
        w.write_i32(list.len() as i32);
        for l in list {
            write_listing(&mut w, l, items);
        }
    }
    w.write_i32(0);
    w.into_bytes()
}

/// `WorldExchangeRegisterItem`, `WorldExchangeBuyItem` and
/// `WorldExchangeSettleRecvResult` share a layout; each `FAIL` is
/// `(-1, -1, 0)`.
fn result(opcode: i16, item_object_id: i32, amount: i64, success: bool) -> Vec<u8> {
    let mut w = ex(opcode);
    w.write_i32(item_object_id);
    w.write_i64(amount);
    w.write_u8(u8::from(success));
    w.into_bytes()
}

pub fn world_exchange_register_item(item_object_id: i32, amount: i64, success: bool) -> Vec<u8> {
    result(
        opcodes::EX_WORLD_EXCHANGE_REGI_ITEM,
        item_object_id,
        amount,
        success,
    )
}

pub fn world_exchange_buy_item(item_object_id: i32, amount: i64, success: bool) -> Vec<u8> {
    result(
        opcodes::EX_WORLD_EXCHANGE_BUY_ITEM,
        item_object_id,
        amount,
        success,
    )
}

pub fn world_exchange_settle_recv_result(
    item_object_id: i32,
    amount: i64,
    success: bool,
) -> Vec<u8> {
    result(
        opcodes::EX_WORLD_EXCHANGE_SETTLE_RECV_RESULT,
        item_object_id,
        amount,
        success,
    )
}

/// `WorldExchangeSellCompleteAlarm`.
pub fn world_exchange_sell_complete_alarm(item_id: i32, amount: i64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_WORLD_EXCHANGE_SELL_COMPLETE_ALARM);
    w.write_i32(item_id);
    w.write_i64(amount);
    w.into_bytes()
}

/// `WorldExchangeAveragePrice`.
pub fn world_exchange_average_price(item_id: i32, average_price: i64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_WORLD_EXCHANGE_AVERAGE_PRICE);
    w.write_i32(item_id);
    w.write_i64(average_price);
    w.into_bytes()
}

/// `WorldExchangeTotalList`: each id with no price and an amount of 1.
pub fn world_exchange_total_list(item_ids: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_WORLD_EXCHANGE_TOTAL_LIST);
    w.write_i32(item_ids.len() as i32);
    for &id in item_ids {
        w.write_i32(id);
        w.write_i64(0); // MinPricePerPiece
        w.write_i64(0); // Price
        w.write_i64(1); // Amount
    }
    w.into_bytes()
}

/// `ExBRVersion`: `attendance` is `EnableAttendanceRewards`.
pub fn ex_br_version(attendance: bool, server_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BR_VERSION);
    w.write_u8(0); // FromHost
    w.write_u8(u8::from(attendance));
    w.write_i32(server_id);
    w.write_u8(0); // CheckClientInfo
    w.into_bytes()
}

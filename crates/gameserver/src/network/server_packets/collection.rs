//! The collection window: `serverpackets/collection`.

use super::{ex, opcodes};

/// One collection of `ExCollectionInfo`: its id and the registered slots as
/// `(index, item id, enchant level)`.
pub struct CollectionInfoRow {
    pub collection_id: i32,
    pub slots: Vec<(i32, i32, i32)>,
}

/// `ExCollectionInfo` (0xFE:0x291): the player's collections in one category,
/// with every favourite, then the category.
pub fn ex_collection_info(category: i32, rows: &[CollectionInfoRow], favorites: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_INFO);
    w.write_i32(rows.len() as i32);
    for row in rows {
        w.write_i32(row.slots.len() as i32);
        for &(index, item_id, enchant_level) in &row.slots {
            w.write_u8(index as u8);
            w.write_i32(item_id);
            w.write_u8(enchant_level as u8);
            w.write_u8(0); // bless
            w.write_u8(0); // bless condition
            w.write_i32(1); // amount
        }
        w.write_i16(row.collection_id as i16);
    }
    w.write_i32(favorites.len() as i32);
    for &id in favorites {
        w.write_i16(id as i16);
    }
    w.write_i32(0); // rewards
    w.write_u8(category as u8);
    w.write_i16(0);
    w.into_bytes()
}

/// `ExCollectionActiveEvent` (0xFE:0x29C): the ids of the event collections,
/// tab 7.
pub fn ex_collection_active_event(ids: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_ACTIVE_EVENT);
    w.write_i32(ids.len() as i32);
    for &id in ids {
        w.write_i16(id as i16);
    }
    w.into_bytes()
}

/// `ExCollectionOpenUI` (0xFE:0x292).
pub fn ex_collection_open_ui() -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_OPEN_UI);
    w.write_u8(0);
    w.into_bytes()
}

/// `ExCollectionCloseUI` (0xFE:0x293).
pub fn ex_collection_close_ui() -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_CLOSE_UI);
    w.write_u8(0);
    w.into_bytes()
}

/// `ExCollectionList` (0xFE:0x294): Java lists no collection.
pub fn ex_collection_list(category: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_LIST);
    w.write_u8(category as u8);
    w.write_i32(0); // collections
    w.write_i32(0); // remaining time
    w.into_bytes()
}

/// `ExCollectionUpdateFavorite` (0xFE:0x295).
pub fn ex_collection_update_favorite(is_add: i32, collection_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_UPDATE_FAVORITE);
    w.write_u8(is_add as u8);
    w.write_i16(collection_id as i16);
    w.into_bytes()
}

/// `ExCollectionFavoriteList` (0xFE:0x296): Java sends it empty.
pub fn ex_collection_favorite_list() -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_FAVORITE_LIST);
    w.write_i32(0);
    w.into_bytes()
}

/// `ExCollectionSummary` (0xFE:0x297): every collection, none timed.
pub fn ex_collection_summary(ids: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_SUMMARY);
    w.write_i32(ids.len() as i32);
    for &id in ids {
        w.write_i16(id as i16);
        w.write_i32(0); // remaining time
    }
    w.into_bytes()
}

/// `ExCollectionRegister` (0xFE:0x298): the item put into slot `index`.
pub fn ex_collection_register(
    success: bool,
    collection_id: i32,
    index: i32,
    item_id: i32,
    enchant_level: i32,
    count: i64,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_REGISTER);
    w.write_i16(collection_id as i16);
    w.write_u8(u8::from(success));
    w.write_u8(0); // recursive reward
    w.write_i16(249); // 256 - size so far
    w.write_u8(index as u8);
    w.write_i32(item_id);
    w.write_i16(enchant_level as i16);
    w.write_u8(0); // is blessed
    w.write_u8(0); // blessed conditions
    w.write_i32(count as i32);
    w.into_bytes()
}

/// `ExCollectionComplete` (0xFE:0x299).
pub fn ex_collection_complete(collection_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_COMPLETE);
    w.write_i16(collection_id as i16);
    w.write_i32(0); // remaining time
    w.into_bytes()
}

/// `ExCollectionReceiveReward` (0xFE:0x29A).
pub fn ex_collection_receive_reward(collection_id: i32, success: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_COLLECTION_RECEIVE_REWARD);
    w.write_i16(collection_id as i16);
    w.write_u8(u8::from(success));
    w.into_bytes()
}

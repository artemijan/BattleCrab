//! The private store search (Java `serverpackets/storereview`).

use commons::network::PacketWriter;

use super::opcodes;
use crate::data::item_data::template::ItemTemplate;
use crate::db::ItemTransactionRow;
use crate::model::inventory::ItemInstance;
use crate::network::enter_world::write_item_entry;

/// `ExRequestPrivateStoreSearchList.MAX_ITEM_PER_PAGE`.
pub const MAX_ITEM_PER_PAGE: usize = 120;

fn header(op: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(op);
    w
}

/// `AbstractItemPacket.calculatePacketSize`: the item block's size as Java
/// counts it, which gives the three augment options 8 bytes, not the 12 it
/// writes.
fn item_size(item: &ItemInstance) -> i32 {
    let mut size = 45;
    if item.is_augmented() {
        size += 8;
    }
    let regular = item.ensoul_options.iter().filter(|&&o| o != 0).count() as i32;
    let special = i32::from(item.ensoul_special_option != 0);
    if regular > 0 || special > 0 {
        size += 2 + 4 * regular + 4 * special;
    }
    size
}

/// The size, then the item (`writeItem(info, count)`: the count is the
/// instance's).
fn write_sized_item(w: &mut PacketWriter, item: &ItemInstance, template: &ItemTemplate) {
    w.write_i32(item_size(item));
    write_item_entry(w, item, template, false);
}

/// One store line of the search (`ShopItem`).
pub struct SearchItem<'a> {
    pub owner_name: &'a str,
    pub owner_object_id: i32,
    /// 0 sell, 1 buy, 2 package sell.
    pub store_kind: u8,
    pub price: i64,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub item: ItemInstance,
    pub template: &'a ItemTemplate,
}

/// `ExPrivateStoreSearchItem`: the page's lines, read from the whole list.
pub fn ex_private_store_search_item(
    page: usize,
    max_page: usize,
    n_size: usize,
    items: &[SearchItem<'_>],
) -> Vec<u8> {
    let mut w = header(opcodes::EX_PRIVATE_STORE_SEARCH_ITEM);
    w.write_u8(page as u8);
    w.write_u8(max_page as u8);
    w.write_i32(n_size as i32);
    if n_size > 0 {
        let from = (page - 1) * MAX_ITEM_PER_PAGE;
        let to = (page * MAX_ITEM_PER_PAGE).min(items.len());
        for s in items.get(from..to).unwrap_or_default() {
            w.write_sized_string(s.owner_name);
            w.write_i32(s.owner_object_id);
            w.write_u8(s.store_kind);
            w.write_i64(s.price);
            w.write_i32(s.x);
            w.write_i32(s.y);
            w.write_i32(s.z);
            write_sized_item(&mut w, &s.item, s.template);
        }
    }
    w.into_bytes()
}

/// `ExPrivateStoreSearchHistory`: each sale's item, store kind, enchant,
/// unit price and count.
pub fn ex_private_store_search_history(
    page: usize,
    max_page: usize,
    history: &[ItemTransactionRow],
) -> Vec<u8> {
    let mut w = header(opcodes::EX_PRIVATE_STORE_SEARCH_HISTORY);
    w.write_u8(page as u8);
    w.write_u8(max_page as u8);
    w.write_i32(history.len() as i32);
    for t in history {
        w.write_i32(t.item_id);
        w.write_u8(u8::from(t.transaction_type != 0));
        w.write_u8(t.enchant_level as u8);
        w.write_i64(t.price.checked_div(t.count).unwrap_or(0));
        w.write_i64(t.count);
    }
    w.into_bytes()
}

/// One statistics line: the count or the price, the item.
pub struct StatLine<'a> {
    pub value: i64,
    pub item: ItemInstance,
    pub template: &'a ItemTemplate,
}

/// `RequestPrivateStoreSearchStatistics` (a server packet, despite its
/// name): the five most sold items by count, then the five dearest sales.
pub fn ex_private_store_search_statistics(
    most: &[StatLine<'_>],
    highest: &[StatLine<'_>],
) -> Vec<u8> {
    let mut w = header(opcodes::EX_PRIVATE_STORE_SEARCH_STATISTICS);
    let most = &most[..most.len().min(5)];
    w.write_i32(most.len() as i32);
    for s in most {
        w.write_i32(s.value as i32);
        write_sized_item(&mut w, &s.item, s.template);
    }
    let highest = &highest[..highest.len().min(5)];
    w.write_i32(highest.len() as i32);
    for s in highest {
        w.write_i64(s.value);
        write_sized_item(&mut w, &s.item, s.template);
    }
    w.into_bytes()
}

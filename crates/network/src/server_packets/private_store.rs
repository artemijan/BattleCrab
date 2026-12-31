use super::opcodes;
use commons::network::{
    Field::{I32, I64, Str},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

use crate::enter_world::write_item_entry;
use data::item_data::template::ItemTemplate;
use data::model::inventory::ItemInstance;

pub struct StoreLine<'a> {
    pub item: ItemInstance,
    pub template: &'a ItemTemplate,
    pub price: i64,
}

impl StoreLine<'_> {
    fn suggested_price(&self) -> i64 {
        self.template.price * 2
    }

    fn write_entry(&self, w: &mut PacketWriter) {
        write_item_entry(
            w,
            &super::player_trade::as_trade_item(&self.item),
            self.template,
            false,
        );
    }

    fn write_inventory_entry(&self, w: &mut PacketWriter, owner: &crate::enter_world::OwnerRows) {
        crate::enter_world::write_item_row(w, &self.item, self.template, false, owner);
    }

    fn write_prices(&self, w: &mut PacketWriter) {
        w.write_i64(self.price);
        w.write_i64(self.suggested_price());
    }
}

/// Sent twice. Phase 2 carries the sellable items under a doubled count; phase
/// 1 is the header, with both list counts fixed at 0.
#[must_use]
pub fn manage_list_sell(
    send_type: u8,
    owner_object_id: i32,
    owner_adena: i64,
    sellable: &[StoreLine],
    in_store: &[StoreLine],
    packaged: bool,
) -> Vec<u8> {
    let mut w = opcodes::PRIVATE_STORE_MANAGE_LIST.writer();
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(sellable.len().to_i32());
        w.write_i32(sellable.len().to_i32());
        for line in sellable {
            line.write_entry(&mut w);
            w.write_i64(line.suggested_price());
        }
    } else {
        w.write_i32(owner_object_id);
        w.write_i32(i32::from(packaged));
        w.write_i64(owner_adena);
        w.write_i32(0);
        for line in sellable {
            line.write_entry(&mut w);
            w.write_i64(line.suggested_price());
        }
        w.write_i32(0);
        for line in in_store {
            line.write_entry(&mut w);
            line.write_prices(&mut w);
        }
    }
    w.into_bytes()
}

#[must_use]
pub fn list_sell(
    seller_object_id: i32,
    buyer_adena: i64,
    items: &[StoreLine],
    packaged: bool,
) -> Vec<u8> {
    let mut w = opcodes::PRIVATE_STORE_LIST.writer();
    w.write_i32(seller_object_id);
    w.write_i32(i32::from(packaged));
    w.write_i64(buyer_adena);
    w.write_i32(0);
    w.write_i32(items.len().to_i32());
    for line in items {
        line.write_entry(&mut w);
        line.write_prices(&mut w);
    }
    w.into_bytes()
}

#[must_use]
pub fn msg_sell(owner_object_id: i32, title: &str) -> Vec<u8> {
    opcodes::PRIVATE_STORE_MSG.packet(&[I32(owner_object_id), Str(title)])
}

#[must_use]
pub fn manage_list_buy(
    send_type: u8,
    owner_object_id: i32,
    owner_adena: i64,
    inventory: &[StoreLine],
    wanted: &[StoreLine],
    owner: &crate::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = opcodes::PRIVATE_STORE_BUY_MANAGE_LIST.writer();
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(inventory.len().to_i32());
        w.write_i32(inventory.len().to_i32());
        for line in inventory {
            line.write_inventory_entry(&mut w, owner);
            w.write_i64(line.suggested_price());
        }
    } else {
        w.write_i32(owner_object_id);
        w.write_i64(owner_adena);
        w.write_i32(0);
        for line in inventory {
            line.write_inventory_entry(&mut w, owner);
            w.write_i64(line.suggested_price());
        }
        w.write_i32(0);
        for line in wanted {
            line.write_entry(&mut w);
            line.write_prices(&mut w);
            w.write_i64(line.item.count);
        }
    }
    w.into_bytes()
}

/// Every wanted line is sent, as the viewer's own item: its object id and
/// enchant, the count capped to what the viewer holds (0 if none), then the
/// line's 1-based slot, the prices and the wanted count.
#[must_use]
pub fn list_buy(owner_object_id: i32, viewer_adena: i64, items: &[(StoreLine, i64)]) -> Vec<u8> {
    let mut w = opcodes::PRIVATE_STORE_BUY_LIST.writer();
    w.write_i32(owner_object_id);
    w.write_i64(viewer_adena);
    w.write_i32(0);
    w.write_i32(items.len().to_i32());
    for (idx, (line, store_count)) in items.iter().enumerate() {
        line.write_entry(&mut w);
        w.write_i32(idx.to_i32() + 1);
        line.write_prices(&mut w);
        w.write_i64(*store_count);
    }
    w.into_bytes()
}

#[must_use]
pub fn msg_buy(owner_object_id: i32, title: &str) -> Vec<u8> {
    opcodes::PRIVATE_STORE_BUY_MSG.packet(&[I32(owner_object_id), Str(title)])
}

#[must_use]
pub fn ex_private_store_whole_msg(owner_object_id: i32, title: &str) -> Vec<u8> {
    opcodes::EX_PRIVATE_STORE_WHOLE_MSG.packet(&[I32(owner_object_id), Str(title)])
}

#[must_use]
pub fn ex_private_store_selling_result(object_id: i32, count: i64, buyer: &str) -> Vec<u8> {
    opcodes::EX_PRIVATE_STORE_SELLING_RESULT.packet(&[I32(object_id), I64(count), Str(buyer)])
}

/// `object_id` is the slot the customer sent.
#[must_use]
pub fn ex_private_store_buying_result(object_id: i32, count: i64, seller: &str) -> Vec<u8> {
    opcodes::EX_PRIVATE_STORE_BUYING_RESULT.packet(&[I32(object_id), I64(count), Str(seller)])
}

//! `BuyList` and `ExBuySellList` share one extended opcode; the leading int
//! tells them apart (0 buy tab, 1 sell tab).

use commons::network::Opcode;
use commons::number::ToNumber;

use data::GameData;
use data::buy_list_data::{BuyList, Product};
use data::model::inventory::{Inventory, ItemInstance};

pub const EX_BUY_SELL_LIST: i16 = 0xB8;

/// `castle_tax_rate` is added to the product's base tax (0 for an untaxed
/// window); `stock` gives the remaining count, 0 for unlimited. The entry count
/// must be of the products left after sold-out ones are dropped.
pub fn buy_list(
    list: &BuyList,
    inventory: &Inventory,
    data: &GameData,
    castle_tax_rate: f64,
    siege_guards_price_rate: f64,
    stock: impl Fn(&Product) -> i64,
) -> Vec<u8> {
    let mut w = EX_BUY_SELL_LIST.writer();
    w.write_i32(0);
    w.write_i64(inventory.adena());
    w.write_i32(list.list_id);
    w.write_i32(inventory.non_quest_size(&data.item_data).to_i32());
    let products: Vec<_> = list
        .products
        .iter()
        .map(|p| (p, stock(p)))
        .filter(|&(p, left)| left > 0 || !p.has_limited_stock())
        .filter_map(|(p, left)| data.item_data.get(p.item_id).map(|t| (p, t, left)))
        .collect();
    w.write_i16(products.len().to_i16());
    for (p, t, left) in products {
        w.write_u8(0);
        w.write_i32(0);
        w.write_i32(p.item_id);
        w.write_u8(if t.is_quest_item { 0xFF } else { 0 });
        w.write_i64(left);
        w.write_byte(t.type2);
        w.write_byte(t.type1);
        w.write_i16(0);
        w.write_i64(t.body_part);
        w.write_u8(0);
        w.write_byte(t.type2);
        w.write_i32(-1);
        w.write_i32(-9999);
        w.write_u8(1);
        w.write_i16(0);
        w.write_i64(
            (p.price_at(t, siege_guards_price_rate).to_f64()
                * (1.0 + castle_tax_rate + f64::from(p.base_tax) / 100.0))
                .to_i64(),
        );
    }
    w.into_bytes()
}

/// Lists equipable products up to `expertise_level`. Those with `type1` 4
/// (quest items, adena) write a 0 body part.
#[must_use]
pub fn shop_preview_list(
    list: &BuyList,
    data: &GameData,
    money: i64,
    expertise_level: i32,
    wear_price: i64,
) -> Vec<u8> {
    use data::item_data::TYPE1_ITEM_QUESTITEM_ADENA;
    let wearable: Vec<_> = list
        .products
        .iter()
        .filter_map(|p| data.item_data.get(p.item_id))
        .filter(|t| t.crystal_type.level() <= expertise_level && t.is_equipable())
        .collect();
    let mut w = crate::server_packets::opcodes::SHOP_PREVIEW_LIST.writer();
    w.write_i32(5056);
    w.write_i64(money);
    w.write_i32(list.list_id);
    w.write_i16(wearable.len().to_i16());
    for t in wearable {
        w.write_i32(t.item_id);
        w.write_short(t.type2);
        w.write_i64(if t.type1 == TYPE1_ITEM_QUESTITEM_ADENA {
            0
        } else {
            t.body_part
        });
        w.write_i64(wear_price);
    }
    w.into_bytes()
}

/// `active_pet_collar` is the object id (not item id) of the summoned pet's
/// collar. Hiding it here is display only: the sell handler does not check it.
/// `refund` entries are addressed by list position.
#[must_use]
pub fn ex_buy_sell_list_sell(
    inventory: &Inventory,
    refund: &[ItemInstance],
    data: &GameData,
    done: bool,
    active_pet_collar: Option<i32>,
    owner: &crate::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = EX_BUY_SELL_LIST.writer();
    w.write_i32(1);
    w.write_i32(inventory.non_quest_size(&data.item_data).to_i32());
    let sellable: Vec<_> = inventory
        .items()
        .iter()
        .filter(|i| inventory.paperdoll_slot_of(i.object_id).is_none() && !i.is_augmented())
        .filter(|i| Some(i.object_id) != active_pet_collar)
        .filter_map(|i| data.item_data.get(i.item_id).map(|t| (i, t)))
        .filter(|(_, t)| t.is_sellable && !t.is_quest_item)
        .collect();
    w.write_i16(sellable.len().to_i16());
    for (item, t) in sellable {
        super::enter_world::write_item_row(&mut w, item, t, false, owner);
        w.write_i64(t.sell_price());
    }
    // The index must be the position in the refund container, unshifted by the
    // filter: the client asks for a refund by it.
    let refundable: Vec<_> = refund
        .iter()
        .enumerate()
        .filter_map(|(idx, i)| data.item_data.get(i.item_id).map(|t| (idx, i, t)))
        .collect();
    w.write_i16(refundable.len().to_i16());
    for (idx, item, t) in refundable {
        super::enter_world::write_item_row(&mut w, item, t, false, owner);
        w.write_i32(idx.to_i32());
        w.write_i64(t.sell_price() * item.count);
    }
    w.write_u8(u8::from(done));
    w.into_bytes()
}

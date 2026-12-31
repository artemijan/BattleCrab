use super::opcodes;
use commons::network::{
    Field::{I32, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

use crate::enter_world::{item_elementals, write_ensoul_options};
use data::item_data::ItemData;
use data::model::components::commerce::PreparedRow;
use data::model::inventory::ItemInstance;
use data::multisell_data::{MultisellList, PAGE_SIZE};

/// The elemental block of an item with no attributes: attack type -2 (none),
/// then power and six defences at 0. The client echoes it back.
pub const NO_ATTRIBUTES: [i16; 8] = [-2, 0, 0, 0, 0, 0, 0, 0];

/// Flag bits: 1 show ensoul, 2 keep ensoul, 4 keep enchant, 8 shape shift, 16
/// variation item, 32 show all (always sent).
const FLAG_SHOW_ALL: i32 = 32;

/// `index` is the first row of the page (0, 40, 80, …); `infos` runs parallel
/// to `rows`. `tax_rate` (0 from the community board) raises the adena
/// ingredient of lists that apply taxes, so the price shown is the price
/// charged.
#[must_use]
pub fn multi_sell_list(
    list: &MultisellList,
    rows: &[PreparedRow],
    infos: &[Option<ItemInstance>],
    index: usize,
    items: &ItemData,
    tax_rate: f64,
) -> Vec<u8> {
    let total = rows.len();
    let remaining = total.saturating_sub(index);
    let size = remaining.min(PAGE_SIZE);
    let finished = remaining <= PAGE_SIZE;

    let mut w = opcodes::MULTI_SELL_LIST.writer();
    w.write_u8(0);
    w.write_i32(list.list_id);
    w.write_u8(0);
    w.write_i32(1 + (index / PAGE_SIZE).to_i32());
    w.write_i32(i32::from(finished));
    w.write_i32(PAGE_SIZE.to_i32());
    w.write_i32(size.to_i32());
    w.write_u8(0);
    w.write_u8(u8::from(list.is_chance_multisell));
    w.write_i32(FLAG_SHOW_ALL);

    for i in 0..size {
        let row_index = index + i;
        let row = &rows[row_index];
        let Some(entry) = list.entries.get(row.entry_index) else {
            continue;
        };
        let info = infos.get(row_index).copied().flatten();
        let info_kind = info.and_then(|i| items.get(i.item_id)).map(|t| t.kind);
        let same_kind = |id: i32| info_kind.is_some() && items.get(id).map(|t| t.kind) == info_kind;
        w.write_i32(row_index.to_i32() + 1);
        w.write_u8(u8::from(entry.stackable));
        w.write_short(info.map_or(0, |i| i.enchant_level));
        write_item_info(&mut w, info.as_ref(), items);
        w.write_i16(entry.products.len().to_i16());
        w.write_i16(entry.ingredients.len().to_i16());

        for product in &entry.products {
            if let Some(t) = items.get(product.id) {
                w.write_i32(product.id);
                w.write_i64(t.body_part);
                w.write_short(t.type2);
            } else {
                w.write_i32(product.id);
                w.write_i64(0);
                w.write_i16(65535u16.cast_signed());
            }
            let display = info.filter(|_| list.maintain_enchantment && same_kind(product.id));
            w.write_i64(list.product_count(product));
            w.write_i16(display_enchant(product.enchant_level, display.as_ref()));
            w.write_i32(product.chance.map_or(0, |c| c.ceil().to_i32()));
            write_item_info(&mut w, display.as_ref(), items);
        }

        for ingredient in &entry.ingredients {
            if let Some(t) = items.get(ingredient.id) {
                w.write_i32(ingredient.id);
                w.write_short(t.type2);
            } else {
                w.write_i32(ingredient.id);
                w.write_i16(65535u16.cast_signed());
            }
            let display = info.filter(|_| same_kind(ingredient.id));
            w.write_i64(list.ingredient_count_taxed(ingredient, tax_rate));
            w.write_i16(display_enchant(ingredient.enchant_level, display.as_ref()));
            write_item_info(&mut w, display.as_ref(), items);
        }
    }
    w.into_bytes()
}

fn display_enchant(own: i16, display: Option<&ItemInstance>) -> i16 {
    if own > 0 {
        own
    } else {
        display.map_or(0, |i| i.enchant_level.to_i16())
    }
}

fn write_item_info(w: &mut PacketWriter, info: Option<&ItemInstance>, items: &ItemData) {
    let Some(item) = info else {
        w.write_i32(0);
        w.write_i32(0);
        for _ in 0..8 {
            w.write_i16(0);
        }
        w.write_u8(0);
        w.write_u8(0);
        return;
    };
    w.write_i32(item.augment_option1);
    w.write_i32(item.augment_option2);
    let attributes = items
        .get(item.item_id)
        .map_or(NO_ATTRIBUTES, |t| item_elementals(item, t));
    for value in attributes {
        w.write_i16(value);
    }
    write_ensoul_options(w, item);
}

#[must_use]
pub fn ex_multi_sell_result(success: bool, ty: i32, count: i32) -> Vec<u8> {
    opcodes::EX_MULTISELL_RESULT.packet(&[U8(u8::from(success)), I32(ty), I32(count)])
}

//! Merchant trade packets (G12's Buy slice): `BuyList` and `ExBuySellList`
//! — Java writes both under the same extended opcode (FE:0xB8), typed by the
//! leading int (0 = the buy tab, 1 = the sell tab).

use commons::network::PacketWriter;

use crate::data::GameData;
use crate::data::buy_list_data::{BuyList, Product};
use crate::model::inventory::{Inventory, ItemInstance};

const EX: u8 = 0xFE;
pub const EX_BUY_SELL_LIST: i16 = 0xBB;

/// `ExBuySellList.CASTLES`: the residences the tax tab reports (Giran,
/// Goddard, Aden), in Java's order.
pub const TAX_CASTLES: [i32; 3] = [3, 7, 5];

/// `ExBuySellList()`, type 3 (`BUY_SELL_LIST_TAX`): each castle of
/// [`TAX_CASTLES`] with its buy-tax percent (`percent`, 0 for a castle that
/// doesn't exist, where Java catches the `NullPointerException`).
pub fn ex_buy_sell_list_tax(percent: impl Fn(i32) -> i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(EX_BUY_SELL_LIST);
    w.write_i32(3);
    w.write_i32(TAX_CASTLES.len() as i32);
    for id in TAX_CASTLES {
        w.write_i32(id);
        w.write_i32(percent(id));
    }
    w.into_bytes()
}

/// Port of `serverpackets/BuyList` — the buy tab. Product entries reuse the
/// `AbstractItemPacket.writeItem` layout with `ItemInfo(Product)`'s fixed
/// fields (object id 0, count 0 = unlimited, nothing enchanted/equipped).
///
/// `castle_tax_rate` is the merchant's castle buy-tax fraction (Java
/// `Merchant.showBuyWindow` passes `getCastleTaxRate(BUY)`, or 0 when the caller
/// asks for an untaxed window — the mercenary manager's lists do). It is added
/// to the product's own `baseTax` before the price is written.
/// `stock` answers `Product.getCount()` for each product — 0 for an unlimited
/// one, the remaining count otherwise. Taken as a closure so the packet does
/// not need the whole `World` (the counts live there, the templates in `data`).
///
/// Java writes `_list.size()` for the entry count and *then* skips every
/// sold-out product, so its own packet claims more items than it carries.
/// Counting after the filter, as here, is the only way the client parses it.
pub fn buy_list(
    list: &BuyList,
    inventory: &Inventory,
    data: &GameData,
    castle_tax_rate: f64,
    siege_guards_price_rate: f64,
    stock: impl Fn(&Product) -> i64,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(EX_BUY_SELL_LIST);
    w.write_i32(0); // type BUY
    w.write_i64(inventory.adena());
    w.write_i32(list.list_id);
    w.write_i32(inventory.non_quest_size(&data.item_data) as i32);
    let products: Vec<_> = list
        .products
        .iter()
        .map(|p| (p, stock(p)))
        // `if ((product.getCount() > 0) || !product.hasLimitedStock())` — a
        // sold-out line leaves the window entirely until it restocks.
        .filter(|&(p, left)| left > 0 || !p.has_limited_stock())
        .filter_map(|(p, left)| data.item_data.get(p.item_id).map(|t| (p, t, left)))
        .collect();
    w.write_i16(products.len() as i16);
    for (p, t, left) in products {
        // `writeItem(Product)` (Essence): a stock line is an `ItemInfo` with no
        // object, enchant, mana (-1, written as 0) or time (-9999).
        w.write_i16(0); // mask
        w.write_i32(0); // object id
        w.write_i32(p.item_id);
        w.write_u8(if t.is_quest_item { 0xFF } else { 0 }); // T1
        w.write_i64(left); // `Product.getCount()` — 0 when unlimited
        w.write_u8(t.type2 as u8);
        w.write_u8(0); // custom type 1
        w.write_i16(0); // equipped
        w.write_i64(t.body_part);
        w.write_i16(0); // enchant
        w.write_i32(0); // mana
        w.write_u8(0); // protocol 270
        w.write_i32(-9999); // time
        w.write_u8(1); // available
        w.write_i16(0); // locked
        w.write_i64(
            (p.price_at(t, siege_guards_price_rate) as f64
                * (1.0 + castle_tax_rate + f64::from(p.base_tax) / 100.0)) as i64,
        );
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExBuySellList` — the sell tab that accompanies
/// every buy window (and the `done = true` refresh after a purchase).
/// Sellable = unequipped + `is_sellable` + unaugmented (Java `Item.isSellable`
/// is `!isAugmented() && template.isSellable()`; the template flag alone
/// already excludes adena and quest items on this dist — the extra quest gate
/// stays as a belt-and-braces guard).
///
/// `active_pet_collar` is the object id of the collar that summoned the player's
/// currently-out pet, if any — Java's `(pet == null) || (item.getObjectId() !=
/// pet.getControlObjectId())`, which keeps you from selling the collar out from
/// under a summoned pet. It is the **object** id, not the item id: a second
/// collar of the same kind in the bag stays sellable.
///
/// Note this exclusion is presentational. Java's `RequestSellItem` re-checks
/// only `isSellable()`, so a hand-built packet can still sell the collar there;
/// the port matches that rather than "fixing" it, since diverging on the
/// handler would change what a client can do, not just what it can see.
///
/// `refund` is the buy-back tab: the player's `Refund` container, addressed
/// by list position in `RequestRefundItem`.
pub fn ex_buy_sell_list_sell(
    inventory: &Inventory,
    refund: &[ItemInstance],
    data: &GameData,
    done: bool,
    active_pet_collar: Option<i32>,
    transmog: bool,
    zero_sell_price: bool,
) -> Vec<u8> {
    // `MerchantZeroSellPrice` writes every price as 0.
    let price = |unit: i64| if zero_sell_price { 0 } else { unit };
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(EX_BUY_SELL_LIST);
    w.write_i32(1); // type SELL
    w.write_i32(inventory.non_quest_size(&data.item_data) as i32);
    let sellable: Vec<_> = inventory
        .items()
        .iter()
        .filter(|i| inventory.paperdoll_slot_of(i.object_id).is_none() && !i.is_augmented())
        .filter(|i| Some(i.object_id) != active_pet_collar)
        .filter_map(|i| data.item_data.get(i.item_id).map(|t| (i, t)))
        .filter(|(i, t)| t.is_sellable && !i.transmog_locked(t, transmog) && !t.is_quest_item)
        .collect();
    w.write_i16(sellable.len() as i16);
    for (item, t) in sellable {
        super::enter_world::write_item_entry(&mut w, item, t, false);
        w.write_i64(price(t.sell_price()));
    }
    // The written index is the container position — `RequestRefundItem`
    // addresses the `Refund` vec with it, so it must survive the template
    // filter un-shifted.
    let refundable: Vec<_> = refund
        .iter()
        .enumerate()
        .filter_map(|(idx, i)| data.item_data.get(i.item_id).map(|t| (idx, i, t)))
        .collect();
    w.write_i16(refundable.len() as i16);
    for (idx, item, t) in refundable {
        super::enter_world::write_item_entry(&mut w, item, t, false);
        w.write_i32(idx as i32);
        w.write_i64(price(t.sell_price() * item.count));
    }
    w.write_u8(done as u8);
    w.into_bytes()
}

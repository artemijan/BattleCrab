//! Merchant shop: `Merchant.showBuyWindow` behind the `Buy` bypass,
//! `RequestBuyItem` (0x40) purchasing, and `RequestSellItem` (0x37) selling
//! back at reference-price/2 (G15). Multisell is out of scope.
//!
//! This module also owns the runtime half of `model/buylist/Product` —
//! `getCount`/`decreaseCount`/`restock` and the `BuyListTaskManager` timer
//! behind them. Java keeps the count on the product; the port keeps
//! `world.data` immutable and hangs [`ProductStock`] off the world instead
//! (see [`crate::world::World::buy_list_stock`]). The static half —
//! `count`/`restock_delay` parsing, prices, the grade filter — is in
//! [`crate::data::buy_list_data`].

use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::npc::npc_template;
use tracing::warn;

use crate::data::buy_list_data::Product;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::helpers::send_message;
use crate::model::inventory::Inventory;
use crate::network::client_packets as cp;
use crate::network::server_packets::sm_ids;
use crate::network::trade;
use crate::scheduler::ScheduledTask;
use crate::world::World;

use crate::game_loop::combat::target;
use crate::game_loop::helpers::send_sm_and_action_failed;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::siege::treasury::{handle_tax_payment, npc_tax_rate as merchant_tax_rate};

/// What Java stores in `Product._count` plus what `BuyListTaskManager` holds
/// for it — kept together because they are written together on every sale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductStock {
    /// `Product.getCount()` — remaining, never below 0 in the getter.
    pub count: i64,
    /// The absolute epoch-ms deadline `BuyListTaskManager` holds, and the
    /// `next_restock_time` column. **0 means no timer is armed**, matching
    /// `getRestockDelay`'s `getOrDefault(product, 0L)`.
    pub next_restock_time: i64,
}

/// `Product.getCount()` for a product that may never have been touched.
/// An absent entry is a full shelf, which is why nothing is pre-filled.
pub(crate) fn stock_left(world: &World, list_id: i32, product: &Product) -> i64 {
    if !product.has_limited_stock() {
        // `_count == null` → 0. Not a bug to route around: the BuyList packet
        // writes `getCount()` straight into the quantity field, and 0 is what
        // the client reads as "no limit shown".
        return 0;
    }
    world
        .buy_list_stock
        .get(&(list_id, product.item_id))
        .map_or(product.max_count, |s| s.count.max(0))
}

/// `Product.decreaseCount(value)`: arm the restock timer if one is not already
/// running, then subtract. Java returns whether the result stayed at or above
/// zero and **skips delivery when it did not** — an oversell hands the buyer
/// nothing, having already taken their adena. Reproduced; the validation pass
/// makes it unreachable.
fn decrease_count(world: &mut World, list_id: i32, product: &Product, value: i64) -> bool {
    let key = (list_id, product.item_id);
    let mut stock = world
        .buy_list_stock
        .get(&key)
        .copied()
        .unwrap_or(ProductStock {
            count: product.max_count,
            next_restock_time: 0,
        });
    // `BuyListTaskManager.add` is a no-op when the product already has a
    // deadline, so the clock starts at the *first* sale after a restock and
    // is not pushed back by later ones.
    if stock.next_restock_time == 0 {
        stock.next_restock_time = world.now_millis() + product.restock_delay_ms;
        world.scheduler.schedule(
            restock_sweep_tick(world.tick + restock_ticks(product.restock_delay_ms)),
            ScheduledTask::BuyListRestock {
                list_id,
                item_id: product.item_id,
            },
        );
    }
    stock.count -= value;
    let ok = stock.count >= 0;
    world.buy_list_stock.insert(key, stock);
    save_stock(world, list_id, product.item_id, stock);
    ok
}

/// `Product.restock()` — back to `maxCount`, timer cleared. Dropping the entry
/// says exactly that, since an absent key is a full shelf.
pub(crate) fn handle_restock(world: &mut World, list_id: i32, item_id: i32) {
    let Some(product) = world
        .data
        .buy_lists
        .get(list_id)
        .and_then(|l| l.product(item_id))
    else {
        return;
    };
    let max_count = product.max_count;
    world.buy_list_stock.remove(&(list_id, item_id));
    save_stock(
        world,
        list_id,
        item_id,
        ProductStock {
            count: max_count,
            next_restock_time: 0,
        },
    );
}

/// `Product.restartRestockTask(nextRestockTime)` at boot: resume a deadline
/// that outlived the shutdown, or restock immediately if it has already passed.
pub(crate) fn restart_restock_task(world: &mut World, list_id: i32, item_id: i32, deadline: i64) {
    let remaining = deadline - world.now_millis();
    if remaining > 0 {
        world.scheduler.schedule(
            restock_sweep_tick(world.tick + restock_ticks(remaining)),
            ScheduledTask::BuyListRestock { list_id, item_id },
        );
    } else {
        handle_restock(world, list_id, item_id);
    }
}

/// `BuyListTaskManager`'s product sweep runs at 1 s and then every 60 s from
/// boot (`scheduleAtFixedRate(…, 1000, 60000)`) and restocks a product whose
/// deadline is strictly past, so a restock due at `due` happens at the next
/// beat, up to a minute late.
fn restock_sweep_tick(due: u64) -> u64 {
    crate::scheduler::next_sweep_tick(due, 10, 600)
}

fn restock_ticks(delay_ms: i64) -> u64 {
    (delay_ms.max(0) as u64 * crate::game_loop::time::TICKS_PER_SECOND).div_ceil(1000)
}

fn save_stock(world: &mut World, list_id: i32, item_id: i32, stock: ProductStock) {
    // `Product.save()` — an upsert on every decrease and every restock.
    let _ = world.db.send(crate::db::DbCommand::SaveBuyListStock {
        list_id,
        item_id,
        count: stock.count.max(0),
        next_restock_time: stock.next_restock_time,
    });
}

/// Whether the NPC is a merchant (Java `instanceof Merchant` — `Merchant`
/// and its subclasses `Fisherman`, `PetManager`, `Teleporter`,
/// `FortLogistics` and `FortManager`; the `type` attribute stands in for the
/// class hierarchy, like the VillageMaster check).
pub(crate) fn is_merchant(world: &World, npc_object_id: i32) -> bool {
    npc_template(world, npc_object_id).is_some_and(|t| {
        matches!(
            t.type_name.as_str(),
            "Merchant"
                | "Fisherman"
                | "PetManager"
                | "Teleporter"
                | "FortLogistics"
                | "FortManager"
        )
    })
}

/// `bypasshandlers/Buy.java` → `Merchant.showBuyWindow`: the buy tab +
/// the accompanying sell tab. The caller (bypass router) already verified
/// existence and interaction distance.
pub(crate) fn show_buy_window(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    list_id: i32,
) {
    show_buy_window_taxed(world, client_id, player, npc_oid, list_id, true);
}

/// `Merchant.showBuyWindow(player, listId, applyCastleTax)` — the mercenary
/// manager opens its ticket lists with `applyCastleTax = false` ("baseTax is 20%
/// (done in merchant buylists)"). Note Java only skips the tax in the *window*:
/// `RequestBuyItem` still charges (and pays out) the castle rate, so an untaxed
/// display does not mean an untaxed purchase. Kept as-is.
pub(crate) fn show_buy_window_taxed(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    list_id: i32,
    apply_castle_tax: bool,
) {
    let npc_id = npc_id_of(world, npc_oid).unwrap_or(0);
    let Some(list) = world.data.buy_lists.get(list_id) else {
        warn!("Shop: buylist {list_id} not found.");
        send_action_failed(world, client_id);
        return;
    };
    if !list.is_npc_allowed(npc_id) {
        warn!("Shop: npc {npc_id} not allowed in buylist {list_id}.");
        send_action_failed(world, client_id);
        return;
    }
    let tax_rate = if apply_castle_tax {
        merchant_tax_rate(world, npc_oid)
    } else {
        0.0
    };
    let refund_items = refund_items_of(world, player);
    let Some(inventory) = world.objects.get_component::<Inventory>(&player) else {
        return;
    };
    let packet = trade::buy_list(
        list,
        inventory,
        &world.data,
        tax_rate,
        world.cfg.rates.rate_siege_guards_price,
        |p| stock_left(world, list_id, p),
    );
    helpers::send_to_client(world, client_id, packet);
    helpers::send_to_client(
        world,
        client_id,
        trade::ex_buy_sell_list_sell(
            inventory,
            &refund_items,
            &world.data,
            false,
            crate::game_loop::servitor::active_pet_collar(world, player),
            &crate::game_loop::items::conditions::owner_rows(
                world,
                player,
                inventory.items().iter().chain(refund_items.iter()),
            ),
        ),
    );
    // Java `Merchant.showBuyWindow` calls `setInventoryBlockingStatus(true)`
    // just before these sends. It runs after them here only because `list`
    // borrows `world.data` — and the ordering is unobservable, since the flag
    // gates the client's *next* packet, which cannot arrive until this handler
    // has returned.
    inventory::block_inventory(world, player);
}

/// `bypass/npc/Wear.showWearWindow`: block the inventory and send the try-on
/// list (`ShopPreviewList`) of buy list `list_id` — no merchant or
/// `npcsAllowed` check, as in Java.
pub(crate) fn show_wear_window(world: &mut World, client_id: u32, player: i32, list_id: i32) {
    let Some(list) = world.data.buy_lists.get(list_id) else {
        warn!("BuyList not found! BuyListId:{list_id}");
        send_action_failed(world, client_id);
        return;
    };
    let money = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or(0, |inv| inv.adena());
    let packet = trade::shop_preview_list(
        list,
        &world.data,
        money,
        crate::game_loop::skills::expertise::expertise_level(world, player),
        i64::from(world.cfg.general.wear_price),
    );
    inventory::block_inventory(world, player);
    helpers::send_to_client(world, client_id, packet);
}

/// Java's `CUSTOM_CB_SELL_LIST`: the community board's shop window, which
/// needs no merchant. (Absent from this dist's buy lists, so a request against
/// it ends at the false-list punishment, as in Java.)
const CUSTOM_CB_SELL_LIST: i32 = 423;

/// The prologue `RequestBuyItem`, `RequestSellItem` and `RequestRefundItem`
/// share after their flood, list and karma checks: a non-GM outside the
/// community-board list needs a `Merchant` target within
/// `INTERACTION_DISTANCE` in the same instance; the buy list must exist (or
/// the player is punished) and allow that merchant. `None` means refused
/// (`ActionFailed` already sent); `Some(merchant)` carries the merchant, absent
/// for a GM or the board.
fn shop_merchant(
    world: &mut World,
    client_id: u32,
    player: i32,
    list_id: i32,
) -> Option<Option<i32>> {
    let mut merchant = None;
    if !helpers::is_gm(world, player) && list_id != CUSTOM_CB_SELL_LIST {
        let Some(target) = target::current(world, player).filter(|&t| {
            is_merchant(world, t)
                && crate::game_loop::space::distance::within_3d(
                    world,
                    player,
                    t,
                    target::INTERACTION_DISTANCE,
                )
                && helpers::instance_of(world, player) == helpers::instance_of(world, t)
        }) else {
            send_action_failed(world, client_id);
            return None;
        };
        merchant = Some(target);
    }
    let Some(list) = world.data.buy_lists.get(list_id) else {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player,
            &format!("Player {player} sent a false BuyList list_id {list_id}"),
        );
        return None;
    };
    if let Some(m) = merchant
        && !list.is_npc_allowed(npc_id_of(world, m).unwrap_or(0))
    {
        send_action_failed(world, client_id);
        return None;
    }
    Some(merchant)
}

/// The flood, malformed-list, `MAX_ITEM_IN_PACKET` and karma checks the three
/// merchant packets open with, in Java's order. `flood_text` is the packet's
/// own "too fast" message; `karma_applies` is false for refund, which has no
/// karma check.
fn shop_opening(
    world: &mut World,
    client_id: u32,
    player: i32,
    flood_text: &str,
    lines: Option<usize>,
    karma_applies: bool,
) -> bool {
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::Transaction,
    ) {
        helpers::send_message(world, client_id, flood_text);
        return false;
    }
    if lines.is_none_or(|n| n > world.cfg.character.max_item_in_packet().max(0) as usize) {
        send_action_failed(world, client_id);
        return false;
    }
    // `!ALT_GAME_KARMA_PLAYER_CAN_SHOP && (player.getReputation() < 0)`.
    if karma_applies
        && !world.cfg.character.alt_karma_player_can_shop
        && world
            .objects
            .get_component::<crate::model::Player>(&player)
            .is_some_and(|p| p.reputation < 0)
    {
        send_action_failed(world, client_id);
        return false;
    }
    true
}

/// Port of `clientpackets/RequestBuyItem.runImpl`. Castle tax is applied and
/// paid into the merchant's castle treasury; limited stock is gated here and
/// consumed in the delivery loop, and the weight and slot checks are Java's,
/// quirk included (see below).
pub(crate) fn handle_request_buy_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::RequestBuyItem::read(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if !shop_opening(
        world,
        client_id,
        player,
        "You are buying too fast.",
        pkt.items.as_ref().map(Vec::len),
        true,
    ) {
        return;
    }
    let items = pkt.items.unwrap_or_default();
    let Some(merchant) = shop_merchant(world, client_id, player, pkt.list_id) else {
        return;
    };
    let Some(list) = world.data.buy_lists.get(pkt.list_id) else {
        return;
    };

    // Java `merchant.getCastleTaxRate(TaxType.BUY)`: 0 outside a tax zone.
    let castle_tax_rate = merchant.map_or(0.0, |m| merchant_tax_rate(world, m));

    // Validate every line and total the price (Java's first pass).
    let mut sub_total: i64 = 0;
    for line in &items {
        let Some(product) = list.product(line.item_id) else {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player,
                &format!(
                    "Player {player} sent a false BuyList list_id {} and item_id {}",
                    pkt.list_id, line.item_id
                ),
            );
            return;
        };
        let template = world.data.item_data.get(line.item_id);
        let stackable = template.is_some_and(|t| t.is_stackable);
        // `product.getPrice()` — read once here, as Java does, so the
        // CASTLE_GUARD rate lands on the validation *and* the charge.
        let unit_price = template.map_or(product.price, |t| {
            product.price_at(t, world.cfg.rates.rate_siege_guards_price)
        });
        if !stackable && line.count > 1 {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player,
                &format!(
                    "Player {player} tried to purchase invalid quantity of items at the same time."
                ),
            );
            send_sm_and_action_failed(
                world,
                client_id,
                sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
                &[],
            );
            return;
        }
        if unit_price < 0 {
            warn!(
                "Shop: no price for item {} on buylist {}.",
                line.item_id, pkt.list_id
            );
            send_action_failed(world, client_id);
            return;
        }
        // `Config.ONLY_GM_ITEMS_FREE` (True here). A 0 price survives the
        // loader only on a list with no `<npcs>` block — the GM shop — and no
        // such list can be opened at a merchant, so this is the second lock on
        // a door that is already shut. Java punishes rather than refusing.
        //
        // The key was hard-coded to this dist's `True` behind that comment;
        // reading it is what lets an operator who ships free rows actually get
        // them.
        if world.cfg.general.only_gm_items_free && unit_price == 0 && !helpers::is_gm(world, player)
        {
            send_message(
                world,
                client_id,
                "Ohh Cheat dont work? You have a problem now!",
            );
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player,
                &format!("Player {player} tried buy item for 0 adena."),
            );
            return;
        }
        // "trying to buy more then available" — refused silently, before any
        // adena moves. `stock_left` is the whole shelf for a product nobody
        // has bought from yet.
        if product.has_limited_stock() && line.count > stock_left(world, pkt.list_id, product) {
            send_action_failed(world, client_id);
            return;
        }
        if world.cfg.character.max_adena / line.count < unit_price {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player,
                &format!(
                    "Player {player} tried to purchase over {max_adena} adena worth of goods.",
                    max_adena = world.cfg.character.max_adena
                ),
            );
            return;
        }
        // Java: per-item price with tax first, then multiply by the count.
        let price = (unit_price as f64
            * (1.0 + castle_tax_rate + f64::from(product.base_tax) / 100.0))
            as i64;
        sub_total += line.count * price;
        if sub_total > world.cfg.character.max_adena {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player,
                &format!(
                    "Player {player} tried to purchase over {max_adena} adena worth of goods.",
                    max_adena = world.cfg.character.max_adena
                ),
            );
            return;
        }
    }

    // Java `RequestBuyItem`'s weight and slot gates, in its position: after the
    // price loop, before anything is charged.
    //
    // **The slot rule is Java's, quirk included** — one slot per *product line*
    // the player holds none of (`getItemByItemId(id) == null`), with no
    // stackability test and no multiplication by count. Buying ten
    // non-stackable swords is therefore charged one slot, not ten. Reusing
    // `weight::slots_needed` is the reasonable-looking mistake: it returns
    // `count` for a non-stackable, a different rule serving different callers.
    //
    // Both checks are skipped outright for a GM (`!player.isGM() && …`), which
    // is broader than `validate_weight`'s own diet-mode exemption.
    if !helpers::is_gm(world, player) {
        let (mut weight, mut slots): (i64, i64) = (0, 0);
        for line in &items {
            let unit_weight = world
                .data
                .item_data
                .get(line.item_id)
                .map_or(0, |t| i64::from(t.weight));
            weight = weight.saturating_add(line.count.saturating_mul(unit_weight));
            let holds_none = world
                .objects
                .get_component::<Inventory>(&player)
                .is_none_or(|i| i.count_of(line.item_id) == 0);
            if holds_none {
                slots += 1;
            }
        }
        if weight < 0 || !crate::game_loop::stats::weight::validate_weight(world, player, weight) {
            send_sm_and_action_failed(
                world,
                client_id,
                sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT,
                &[],
            );
            return;
        }
        if !crate::game_loop::stats::weight::validate_capacity(world, player, slots) {
            send_sm_and_action_failed(world, client_id, sm_ids::YOUR_INVENTORY_IS_FULL, &[]);
            return;
        }
    }

    // Charge (Java `reduceAdena`) — refuse without touching anything on a
    // shortfall.
    let adena = world
        .objects
        .get_component::<Inventory>(&player)
        .map(|i| i.adena())
        .unwrap_or(0);
    if adena < sub_total {
        send_sm_and_action_failed(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]);
        return;
    }
    if sub_total > 0 && !inventory::take_items(world, client_id, player, ADENA_ID, sub_total) {
        send_sm_and_action_failed(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]);
        return;
    }

    // Deliver. A limited-stock line is decremented first and handed over only
    // if the decrement stayed at or above zero, which is Java's order.
    let mut added: Vec<crate::model::inventory::ItemChange> = Vec::new();
    for line in &items {
        let Some(product) = world
            .data
            .buy_lists
            .get(pkt.list_id)
            .and_then(|l| l.product(line.item_id))
            .cloned()
        else {
            continue;
        };
        if product.has_limited_stock() && !decrease_count(world, pkt.list_id, &product, line.count)
        {
            continue;
        }
        if let Some(changes) =
            inventory::add_inventory_item_changes(world, player, line.item_id, line.count)
        {
            added.extend(changes);
        }
    }
    // Java `merchant.handleTaxPayment(subTotal * castleTaxRate)` — the castle
    // whose tax zone the merchant stands in takes its cut, after the buyer has
    // already paid the taxed price.
    if let Some(m) = merchant {
        handle_tax_payment(world, m, (sub_total as f64 * castle_tax_rate) as i64);
    }

    let refund_items = refund_items_of(world, player);
    inventory::send_inventory_update(world, player, added);
    if let Some(inventory) = world.objects.get_component::<Inventory>(&player) {
        helpers::send_to_client(
            world,
            client_id,
            trade::ex_buy_sell_list_sell(
                inventory,
                &refund_items,
                &world.data,
                true,
                crate::game_loop::servitor::active_pet_collar(world, player),
                &crate::game_loop::items::conditions::owner_rows(
                    world,
                    player,
                    inventory.items().iter().chain(refund_items.iter()),
                ),
            ),
        );
        helpers::send_to_client(
            world,
            client_id,
            crate::network::enter_world::system_message(sm_ids::THE_TRADE_WAS_SUCCESSFUL),
        );
    }
}

/// Port of `clientpackets/RequestSellItem.runImpl`: sell inventory items to
/// the targeted merchant for half their reference price each. Sold items move
/// to the `Refund` buy-back container (`AllowRefund`, on for this dist), or
/// are destroyed with it off.
pub(crate) fn handle_request_sell_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::RequestSellItem::read(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if !shop_opening(
        world,
        client_id,
        player,
        "You are selling too fast.",
        pkt.items.as_ref().map(Vec::len),
        true,
    ) {
        return;
    }
    let items = pkt.items.unwrap_or_default();
    if shop_merchant(world, client_id, player, pkt.list_id).is_none() {
        return;
    }

    let mut total_price: i64 = 0;
    let mut changes: Vec<crate::model::inventory::ItemChange> = Vec::new();
    let mut sold: Vec<crate::model::inventory::ItemInstance> = Vec::new();
    let mut over_limit = false;
    for (obj_id, _item_id, count) in items {
        // `checkItemManipulation(objectId, count, "sell")` and
        // `Item.isSellable()`. The packet's item id is not consulted.
        let Some(inst) = crate::game_loop::items::item_lock::check_item_manipulation(
            world, player, obj_id, count,
        ) else {
            continue;
        };
        let Some(t) = world.data.item_data.get(inst.item_id) else {
            continue;
        };
        let sellable =
            t.is_sellable && (!inst.is_augmented() || world.cfg.character.alt_allow_augment_trade);
        if !sellable {
            continue;
        }
        let price = t.sell_price();
        total_price = total_price.saturating_add(price.saturating_mul(count));
        if world.cfg.character.max_adena / count < price
            || total_price > world.cfg.character.max_adena
        {
            // Java returns here: what was already sold stays sold, unpaid.
            over_limit = true;
            break;
        }
        if let Some(change) = inventory::remove_inventory_item_change(world, player, obj_id, count)
        {
            // The refund entry is the sold chunk. A full removal keeps the
            // instance's identity; a partial one (stackables) leaves the
            // original in the inventory, so the split gets a fresh object id
            // (Java `transferItem` splits the same way).
            let mut refund_inst = inst;
            refund_inst.count = count;
            match change {
                crate::model::inventory::ItemChange::Removed(_) => sold.push(refund_inst),
                crate::model::inventory::ItemChange::Modified(_) => {
                    if let Some(new_oid) = world.alloc_object_id() {
                        refund_inst.object_id = new_oid;
                        sold.push(refund_inst);
                    }
                }
                // `remove_by_object_id` never produces an `Added`.
                crate::model::inventory::ItemChange::Added(_) => {}
            }
            changes.push(change);
        }
    }

    // `Config.ALLOW_REFUND` picks the destination of the sold stack: Java
    // *transfers* it into the refund container when on, and **destroys** it
    // when off. The port has already removed it from the inventory above, so
    // "destroy" is simply not filing it — the difference is whether the buy-back
    // tab can see it.
    if !sold.is_empty() && world.cfg.general.allow_refund {
        if world
            .objects
            .get_component::<crate::model::inventory::Refund>(&player)
            .is_none()
        {
            world
                .objects
                .add_components(&player, crate::model::inventory::Refund::default());
        }
        if let Some(refund) = world
            .objects
            .get_component_mut::<crate::model::inventory::Refund>(&player)
        {
            for inst in sold {
                // `ItemContainer.addItem`: a stackable merges into the stack
                // the container already holds (so it takes no new one of the
                // 12 places); anything else is a new entry. `Refund` hands
                // out no entry to change in place, so a merge takes the
                // entries out and files them again in the same order.
                let stackable = world
                    .data
                    .item_data
                    .get(inst.item_id)
                    .is_some_and(|t| t.is_stackable);
                let held = refund
                    .items()
                    .iter()
                    .position(|it| stackable && it.item_id == inst.item_id);
                match held {
                    Some(index) => {
                        let mut entries = Vec::new();
                        while let Some(entry) = refund.take(0) {
                            entries.push(entry);
                        }
                        entries[index].count = entries[index].count.saturating_add(inst.count);
                        for entry in entries {
                            refund.push(entry);
                        }
                    }
                    None => refund.push(inst),
                }
            }
        }
    }
    if over_limit {
        if !changes.is_empty() {
            inventory::send_inventory_update(world, player, changes);
        }
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT,
        );
        return;
    }

    // `player.addAdena(SELL, totalPrice)` (the custom
    // `MerchantZeroSellPrice` is off).
    if total_price > 0 {
        inventory::add_inventory_item(world, player, ADENA_ID, total_price);
        // Fold the (grown) adena stack into the same InventoryUpdate.
        if let Some(adena) = world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.first_of_item(ADENA_ID).copied())
        {
            changes.push(crate::model::inventory::ItemChange::Modified(adena));
        }
    }
    // `ExUserInfoInvenWeight` rides the inventory update; then
    // `ExBuySellList(player, true)` and "The trade was successful.".
    send_sell_list_refresh(world, client_id, player, changes);
    helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_TRADE_WAS_SUCCESSFUL);
}

/// The tail every sell-tab mutation ends on: push the inventory delta, then
/// redraw the sell window (`ExBuySellList` in sell mode) so the refund tab and
/// the pet-collar exclusion match the bag the client now holds.
fn send_sell_list_refresh(
    world: &mut World,
    client_id: u32,
    player: i32,
    changes: Vec<crate::model::inventory::ItemChange>,
) {
    let refund_items = refund_items_of(world, player);
    let collar = crate::game_loop::servitor::active_pet_collar(world, player);
    inventory::send_inventory_update(world, player, changes);
    if let Some((cs, inv)) = world
        .clients
        .get(&client_id)
        .zip(world.objects.get_component::<Inventory>(&player))
    {
        cs.send(trade::ex_buy_sell_list_sell(
            inv,
            &refund_items,
            &world.data,
            true,
            collar,
            &crate::game_loop::items::conditions::owner_rows(
                world,
                player,
                inv.items().iter().chain(refund_items.iter()),
            ),
        ));
    }
}

/// Snapshot of the player's refund container (empty when none exists yet).
///
/// Java `Player.hasRefund()` is `(_refund != null) && (_refund.getSize() > 0)
/// && Config.ALLOW_REFUND`, so with the key off the tab is empty even if rows
/// survive from a period when it was on.
pub(crate) fn refund_items_of(
    world: &World,
    player: i32,
) -> Vec<crate::model::inventory::ItemInstance> {
    if !world.cfg.general.allow_refund {
        return Vec::new();
    }
    world
        .objects
        .get_component::<crate::model::inventory::Refund>(&player)
        .map(|r| r.items().to_vec())
        .unwrap_or_default()
}

/// Port of `clientpackets/RequestRefundItem.runImpl` (ex 0x72): buy back items
/// from the refund tab at the same half-reference-price.
pub(crate) fn handle_request_refund_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::RequestRefundItem::read(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if !shop_opening(
        world,
        client_id,
        player,
        "You are using refund too fast.",
        pkt.indexes.as_ref().map(Vec::len),
        false,
    ) {
        return;
    }
    // `!player.hasRefund()`.
    let refund_items = refund_items_of(world, player);
    if refund_items.is_empty() {
        send_action_failed(world, client_id);
        return;
    }
    let indexes = pkt.indexes.unwrap_or_default();
    if shop_merchant(world, client_id, player, pkt.list_id).is_none() {
        return;
    }

    // Java refuses the whole request, with a punishment, on any bad or
    // duplicate index; then totals weight, price and slots.
    let (mut weight, mut adena_cost, mut slots): (i64, i64, i64) = (0, 0, 0);
    for (i, &idx) in indexes.iter().enumerate() {
        if idx < 0 || idx as usize >= refund_items.len() {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player,
                &format!("Player {player} sent invalid refund index"),
            );
            return;
        }
        if indexes[i + 1..].contains(&idx) {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player,
                &format!("Player {player} sent duplicate refund index"),
            );
            return;
        }
        let inst = &refund_items[idx as usize];
        let Some(t) = world.data.item_data.get(inst.item_id) else {
            continue;
        };
        weight = weight.saturating_add(inst.count.saturating_mul(i64::from(t.weight)));
        adena_cost = adena_cost.saturating_add(inst.count.saturating_mul(t.sell_price()));
        if !t.is_stackable {
            slots += inst.count;
        } else if world
            .objects
            .get_component::<Inventory>(&player)
            .is_none_or(|inv| inv.count_of(inst.item_id) == 0)
        {
            slots += 1;
        }
    }
    if weight > i64::from(i32::MAX)
        || weight < 0
        || !crate::game_loop::stats::weight::validate_weight(world, player, weight)
    {
        send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT,
            &[],
        );
        return;
    }
    if slots > i64::from(i32::MAX)
        || !crate::game_loop::stats::weight::validate_capacity(world, player, slots)
    {
        send_sm_and_action_failed(world, client_id, sm_ids::YOUR_INVENTORY_IS_FULL, &[]);
        return;
    }
    // `reduceAdena(FEE, adena)` (the custom `MerchantZeroSellPrice` is off).
    let held_adena = world
        .objects
        .get_component::<Inventory>(&player)
        .map(|i| i.adena())
        .unwrap_or(0);
    if adena_cost < 0
        || held_adena < adena_cost
        || (adena_cost > 0
            && !inventory::take_items(world, client_id, player, ADENA_ID, adena_cost))
    {
        send_sm_and_action_failed(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]);
        return;
    }

    // Move the bought-back items home. Indexes are taken highest-first so the
    // remaining container positions stay valid while removing.
    let mut indexes = indexes;
    indexes.sort_unstable_by(|a, b| b.cmp(a));
    let mut restored: Vec<crate::model::inventory::ItemInstance> = Vec::new();
    for idx in indexes {
        let Some(inst) = world
            .objects
            .get_component_mut::<crate::model::inventory::Refund>(&player)
            .and_then(|r| r.take(idx as usize))
        else {
            continue;
        };
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
            restored.push(inv.restore_instance(&world.data.item_data, inst));
        }
    }

    let changes: Vec<crate::model::inventory::ItemChange> = restored
        .into_iter()
        .map(crate::model::inventory::ItemChange::Modified)
        .collect();
    send_sell_list_refresh(world, client_id, player, changes);
}

/// `RequestPreviewItem` (0xC7) — the merchant window's "try on" button.
///
/// The outfit is **not** equipped: nothing enters the inventory and no stat
/// changes, the client is simply told to draw those items for `WearDelay`
/// seconds. What it costs is real, though — `WearPrice` **per slot**.
pub(crate) fn handle_request_preview_item(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::data::item_data::{
        self,
        kinds::{ArmorType, ItemKind, WeaponType},
    };
    use crate::enums::Race;
    use crate::model::inventory::{PAPERDOLL_TOTAL_SLOTS, PaperdollSlot};
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some([_unk, list_id, count]) = r.read_i32_array::<3>() else {
        return;
    };
    // "prevent too long lists" — Java abandons the *read*, so nothing runs.
    if count > 100 {
        return;
    }
    let count = count.max(0);
    let mut wanted = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let Some(id) = r.read_i32() else { return };
        wanted.push(id);
    }

    // `canPerformTransaction()`, charged here so the refusal has its text.
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::Transaction,
    ) {
        send_message(world, client_id, "You are buying too fast.");
        return;
    }
    // `AltGameKarmaPlayerCanShop` — a criminal may not even window-shop.
    let reputation = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .map_or(0, |p| p.reputation);
    if !world.cfg.character.alt_karma_player_can_shop && reputation < 0 {
        return;
    }
    // `target instanceof Merchant`, then `isInsideRadius2D(target,
    // INTERACTION_DISTANCE)`; a GM skips the range and the type here, but
    // Java's "Null merchant!" return below still wants a merchant targeted.
    let merchant = target::current(world, player).filter(|&t| is_merchant(world, t));
    let in_range = merchant.is_some_and(|m| {
        crate::game_loop::space::distance::within_2d(world, player, m, target::INTERACTION_DISTANCE)
    });
    if !helpers::is_gm(world, player) && !in_range {
        return;
    }
    if count < 1 || list_id >= 4_000_000 {
        send_action_failed(world, client_id);
        return;
    }
    if merchant.is_none() {
        return;
    }
    let Some(list) = world.data.buy_lists.get(list_id) else {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player,
            &format!("Player {player} sent a false BuyList list_id {list_id}"),
        );
        return;
    };

    // Keyed by Java's paperdoll index rather than `PaperdollSlot`: a slotless
    // item lands one past the paperdoll (see below).
    let mut outfit: rustc_hash::FxHashMap<usize, i32> = rustc_hash::FxHashMap::default();
    let race = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .map_or(-1, |p| p.race);
    let mut total_price: i64 = 0;
    let wear_price = i64::from(world.cfg.general.wear_price);
    for &item_id in &wanted {
        if list.product(item_id).is_none() {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player,
                &format!(
                    "Player {player} sent a false BuyList list_id {list_id} and item_id {item_id}"
                ),
            );
            return;
        }
        let Some(template) = world.data.item_data.get(item_id) else {
            continue;
        };
        // `Inventory.getPaperdollIndex(bodyPart)`, which is the body part's own
        // slot with none of the borrowing `equipItem` does: a two-handed
        // weapon, full armour, hair-all piece or paired earring/ring answers
        // -1 and is skipped for free. A slotless item (`none`, a potion) is
        // *not* skipped: Java maps it to `PAPERDOLL_TOTALSLOTS`, so it costs a
        // slot's price and a second one is "at the same time".
        let slot = if template.body_part == item_data::SLOT_NONE {
            PAPERDOLL_TOTAL_SLOTS
        } else {
            match Inventory::body_part_slot(template.body_part) {
                Some(slot) => slot as usize,
                None => continue,
            }
        };
        if race == Race::Kamael as i32 {
            let kamael_skips = match template.kind {
                ItemKind::Weapon => matches!(
                    world.data.item_data.weapon_type(item_id),
                    WeaponType::None
                        | WeaponType::Rapier
                        | WeaponType::Crossbow
                        | WeaponType::AncientSword
                ),
                ItemKind::Armor => matches!(
                    world.data.item_data.armor_type(item_id),
                    ArmorType::Heavy | ArmorType::Magic
                ),
                ItemKind::Etc => false,
            };
            if kamael_skips {
                continue;
            }
        }
        if outfit.contains_key(&slot) {
            helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_CAN_NOT_TRY_THOSE_ITEMS_ON_AT_THE_SAME_TIME,
            );
            return;
        }
        outfit.insert(slot, item_id);
        total_price += wear_price;
        if total_price > world.cfg.character.max_adena {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player,
                &format!(
                    "Player {player} tried to purchase over {max_adena} adena worth of goods.",
                    max_adena = world.cfg.character.max_adena
                ),
            );
            return;
        }
    }

    // "a Try On is not Free": `reduceAdena(FEE, totalPrice, …, true)`, which
    // says "S1 adena disappeared" or, when short, "You do not have enough
    // adena." — and Java then sends that line a second time (kept).
    if !inventory::reduce_adena(world, client_id, player, total_price) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
    if outfit.is_empty() {
        return;
    }
    helpers::send_to_client(
        world,
        client_id,
        crate::network::server_packets::shop_preview_info(
            &outfit
                .iter()
                .filter_map(|(&i, &id)| PaperdollSlot::from_index(i).map(|s| (s, id)))
                .collect(),
        ),
    );
    // `ThreadPool.schedule(new RemoveWearItemsTask(player), WEAR_DELAY * 1000)`.
    let delay =
        (world.cfg.general.wear_delay.max(0) as u64) * crate::game_loop::time::TICKS_PER_SECOND;
    world.scheduler.schedule(
        world.tick + delay,
        ScheduledTask::RemoveWornPreview { player_oid: player },
    );
}

/// `RemoveWearItemsTask` — the try-on wearing off: the message, then
/// `ExUserInfoEquipSlot` to redraw the character from its real paperdoll.
pub(crate) fn handle_remove_worn_preview(world: &mut World, player_oid: i32) {
    if !world
        .objects
        .has_component::<crate::model::Player>(&player_oid)
    {
        return;
    }
    helpers::send_sm_to_player(
        world,
        player_oid,
        sm_ids::YOU_ARE_NO_LONGER_TRYING_ON_EQUIPMENT_2,
        &[],
    );
    crate::game_loop::character::player_info::send_user_info_equip_slot(world, player_oid, None);
}

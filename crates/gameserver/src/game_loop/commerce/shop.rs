use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::npc::npc_template;
use commons::number::ToNumber;
use tracing::warn;

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::helpers::send_message;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::stats::weight::slots_needed;
use crate::game_loop::world::World;
use data::buy_list_data::Product;
use data::item_data::ADENA_ID;
use data::model::inventory::Inventory;
use network::client_packets as cp;
use network::server_packets::sm_ids;
use network::trade;

use crate::game_loop::combat::target;
use crate::game_loop::helpers::send_sm_and_action_failed;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::siege::treasury::{handle_tax_payment, npc_tax_rate as merchant_tax_rate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductStock {
    pub count: i64,
    /// Epoch milliseconds; 0 means no timer is armed.
    pub next_restock_time: i64,
}

/// An absent entry is a full shelf, so nothing is pre-filled.
pub(crate) fn stock_left(world: &World, list_id: i32, product: &Product) -> i64 {
    if !product.has_limited_stock() {
        // 0 is what the client reads as "no limit shown".
        return 0;
    }
    world
        .buy_list_stock
        .get(&(list_id, product.item_id))
        .map_or(product.max_count, |s| s.count.max(0))
}

/// Returns false on an oversell, and the buyer then gets nothing although
/// charged; the validation pass makes it unreachable.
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
    // The clock starts at the first sale after a restock; later sales do not
    // push it back.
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

/// The sweep runs at 1 s after boot and then every 60 s, and restocks only
/// strictly past deadlines.
fn restock_sweep_tick(due: u64) -> u64 {
    crate::game_loop::scheduler::next_sweep_tick(due, 10, 600)
}

fn restock_ticks(delay_ms: i64) -> u64 {
    (delay_ms.to_u64() * crate::game_loop::time::TICKS_PER_SECOND).div_ceil(1000)
}

fn save_stock(world: &mut World, list_id: i32, item_id: i32, stock: ProductStock) {
    let _ = world.db.send(db::DbCommand::SaveBuyListStock {
        list_id,
        item_id,
        count: stock.count.max(0),
        next_restock_time: stock.next_restock_time,
    });
}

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

pub(crate) fn show_buy_window(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    list_id: i32,
) {
    show_buy_window_taxed(world, client_id, player, npc_oid, list_id, true);
}

pub(crate) fn send_buy_window(
    world: &World,
    client_id: u32,
    player: i32,
    list_id: i32,
    tax_rate: f64,
) {
    let Some(list) = world.data.buy_lists.get(list_id) else {
        return;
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
}

/// `apply_castle_tax = false` only hides the tax in the window: the purchase is
/// still charged it.
pub(crate) fn show_buy_window_taxed(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    list_id: i32,
    apply_castle_tax: bool,
) {
    let template_id = npc_id_of(world, npc_oid).unwrap_or(0);
    let Some(list) = world.data.buy_lists.get(list_id) else {
        warn!("Shop: buylist {list_id} not found.");
        send_action_failed(world, client_id);
        return;
    };
    if !list.is_npc_allowed(template_id) {
        warn!("Shop: npc {template_id} not allowed in buylist {list_id}.");
        send_action_failed(world, client_id);
        return;
    }
    let tax_rate = if apply_castle_tax {
        merchant_tax_rate(world, npc_oid)
    } else {
        0.0
    };
    send_buy_window(world, client_id, player, list_id, tax_rate);
    inventory::block_inventory(world, player);
}

pub(crate) fn show_wear_window(world: &mut World, client_id: u32, player: i32, list_id: i32) {
    let Some(list) = world.data.buy_lists.get(list_id) else {
        warn!("BuyList not found! BuyListId:{list_id}");
        send_action_failed(world, client_id);
        return;
    };
    let money = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or(0, data::model::inventory::Inventory::adena);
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

/// The community board's shop list, which needs no merchant.
const CUSTOM_CB_SELL_LIST: i32 = 423;

struct ShopRefused;

fn shop_merchant(
    world: &mut World,
    client_id: u32,
    player: i32,
    list_id: i32,
) -> Result<Option<i32>, ShopRefused> {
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
            return Err(ShopRefused);
        };
        merchant = Some(target);
    }
    let Some(list) = world.data.buy_lists.get(list_id) else {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player,
            &format!("Player {player} sent a false BuyList list_id {list_id}"),
        );
        return Err(ShopRefused);
    };
    if let Some(m) = merchant
        && !list.is_npc_allowed(npc_id_of(world, m).unwrap_or(0))
    {
        send_action_failed(world, client_id);
        return Err(ShopRefused);
    }
    Ok(merchant)
}

fn shop_opening(
    world: &mut World,
    client_id: u32,
    player: i32,
    flood_text: &str,
    lines: Option<usize>,
    karma_applies: bool,
) -> bool {
    if !crate::game_loop::client::flood::allows_transaction(world, client_id, flood_text) {
        return false;
    }
    if lines.is_none_or(|n| n > world.cfg.character.max_item_in_packet().to_usize()) {
        send_action_failed(world, client_id);
        return false;
    }
    if karma_applies
        && !world.cfg.character.alt_karma_player_can_shop
        && world
            .objects
            .get_component::<data::model::Player>(&player)
            .is_some_and(|p| p.reputation < 0)
    {
        send_action_failed(world, client_id);
        return false;
    }
    true
}

fn merchant_lines<T>(
    world: &mut World,
    client_id: u32,
    flood_text: &str,
    lines: Option<Vec<T>>,
    list_id: i32,
) -> Option<(i32, Vec<T>, Option<i32>)> {
    let player = world.player_oid(client_id)?;
    let count = lines.as_ref().map(Vec::len);
    if !shop_opening(world, client_id, player, flood_text, count, true) {
        return None;
    }
    let merchant = shop_merchant(world, client_id, player, list_id).ok()?;
    Some((player, lines.unwrap_or_default(), merchant))
}

fn punish_too_dear(world: &mut World, player: i32) {
    crate::game_loop::moderation::punishment::illegal_action(
        world,
        player,
        &format!(
            "Player {player} tried to purchase over {max_adena} adena worth of goods.",
            max_adena = world.cfg.character.max_adena
        ),
    );
}

pub(crate) fn handle_request_buy_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::RequestBuyItem::read(body) else {
        return;
    };
    let too_fast = "You are buying too fast.";
    let Some((player, items, merchant)) =
        merchant_lines(world, client_id, too_fast, pkt.items, pkt.list_id)
    else {
        return;
    };
    let Some(list) = world.data.buy_lists.get(pkt.list_id) else {
        return;
    };

    let castle_tax_rate = merchant.map_or(0.0, |m| merchant_tax_rate(world, m));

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
        if product.has_limited_stock() && line.count > stock_left(world, pkt.list_id, product) {
            send_action_failed(world, client_id);
            return;
        }
        if world.cfg.character.max_adena / line.count < unit_price {
            punish_too_dear(world, player);
            return;
        }
        // Tax is added per item first, then multiplied by the count.
        let price = (unit_price.to_f64()
            * (1.0 + castle_tax_rate + f64::from(product.base_tax) / 100.0))
            .to_i64();
        sub_total += line.count * price;
        if sub_total > world.cfg.character.max_adena {
            punish_too_dear(world, player);
            return;
        }
    }

    // One slot per product line the player holds none of, whatever the
    // stackability or count: do not use `slots_needed`. GMs skip the weight and
    // slot checks.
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

    let adena = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or(0, data::model::inventory::Inventory::adena);
    if adena < sub_total {
        send_sm_and_action_failed(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]);
        return;
    }
    if sub_total > 0 && !inventory::take_items(world, client_id, player, ADENA_ID, sub_total) {
        send_sm_and_action_failed(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]);
        return;
    }

    let mut added: Vec<data::model::inventory::ItemChange> = Vec::new();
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
    if let Some(m) = merchant {
        handle_tax_payment(world, m, (sub_total.to_f64() * castle_tax_rate).to_i64());
    }

    let refund_items = refund_items_of(world, player);
    inventory::send_inventory_update(world, player, &added);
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
            network::enter_world::system_message(sm_ids::THE_TRADE_WAS_SUCCESSFUL),
        );
    }
}

pub(crate) fn handle_request_sell_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::RequestSellItem::read(body) else {
        return;
    };
    let too_fast = "You are selling too fast.";
    let Some((player, items, _)) =
        merchant_lines(world, client_id, too_fast, pkt.items, pkt.list_id)
    else {
        return;
    };

    let mut total_price: i64 = 0;
    let mut changes: Vec<data::model::inventory::ItemChange> = Vec::new();
    let mut sold: Vec<data::model::inventory::ItemInstance> = Vec::new();
    let mut over_limit = false;
    for (obj_id, _item_id, count) in items {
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
            // What was already sold stays sold, unpaid.
            over_limit = true;
            break;
        }
        if let Some(change) = inventory::remove_inventory_item_change(world, player, obj_id, count)
        {
            let mut refund_inst = inst;
            refund_inst.count = count;
            match change {
                data::model::inventory::ItemChange::Removed(_) => sold.push(refund_inst),
                data::model::inventory::ItemChange::Modified(_) => {
                    if let Some(new_oid) = world.alloc_object_id() {
                        refund_inst.object_id = new_oid;
                        sold.push(refund_inst);
                    }
                }
                data::model::inventory::ItemChange::Added(_) => {}
            }
            changes.push(change);
        }
    }

    if !sold.is_empty() && world.cfg.general.allow_refund {
        if world
            .objects
            .get_component::<data::model::inventory::Refund>(&player)
            .is_none()
        {
            world
                .objects
                .add_components(&player, data::model::inventory::Refund::default());
        }
        if let Some(refund) = world
            .objects
            .get_component_mut::<data::model::inventory::Refund>(&player)
        {
            for inst in sold {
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
            inventory::send_inventory_update(world, player, &changes);
        }
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT,
        );
        return;
    }

    if total_price > 0 {
        inventory::add_inventory_item(world, player, ADENA_ID, total_price);
        if let Some(adena) = world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.first_of_item(ADENA_ID).copied())
        {
            changes.push(data::model::inventory::ItemChange::Modified(adena));
        }
    }
    send_sell_list_refresh(world, client_id, player, &changes);
    helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_TRADE_WAS_SUCCESSFUL);
}

fn send_sell_list_refresh(
    world: &mut World,
    client_id: u32,
    player: i32,
    changes: &[data::model::inventory::ItemChange],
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

pub(crate) fn refund_items_of(
    world: &World,
    player: i32,
) -> Vec<data::model::inventory::ItemInstance> {
    if !world.cfg.general.allow_refund {
        return Vec::new();
    }
    world
        .objects
        .get_component::<data::model::inventory::Refund>(&player)
        .map_or_default(|r| r.items().to_vec())
}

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
    let refund_items = refund_items_of(world, player);
    if refund_items.is_empty() {
        send_action_failed(world, client_id);
        return;
    }
    let indexes = pkt.indexes.unwrap_or_default();
    if shop_merchant(world, client_id, player, pkt.list_id).is_err() {
        return;
    }

    let (mut weight, mut adena_cost, mut slots): (i64, i64, i64) = (0, 0, 0);
    for (i, &idx) in indexes.iter().enumerate() {
        if idx < 0 || idx.to_usize() >= refund_items.len() {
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
        let inst = &refund_items[idx.to_usize()];
        let Some(t) = world.data.item_data.get(inst.item_id) else {
            continue;
        };
        weight = weight.saturating_add(inst.count.saturating_mul(i64::from(t.weight)));
        adena_cost = adena_cost.saturating_add(inst.count.saturating_mul(t.sell_price()));
        slots += slots_needed(world, player, inst.item_id, inst.count);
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
    let held_adena = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or(0, data::model::inventory::Inventory::adena);
    if adena_cost < 0
        || held_adena < adena_cost
        || (adena_cost > 0
            && !inventory::take_items(world, client_id, player, ADENA_ID, adena_cost))
    {
        send_sm_and_action_failed(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]);
        return;
    }

    // Highest first, so the remaining positions stay valid while removing.
    let mut indexes = indexes;
    indexes.sort_unstable_by(|a, b| b.cmp(a));
    let mut restored: Vec<data::model::inventory::ItemInstance> = Vec::new();
    for idx in indexes {
        let Some(inst) = world
            .objects
            .get_component_mut::<data::model::inventory::Refund>(&player)
            .and_then(|r| r.take(idx.to_usize()))
        else {
            continue;
        };
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
            restored.push(inv.restore_instance(&world.data.item_data, inst));
        }
    }

    let changes: Vec<data::model::inventory::ItemChange> = restored
        .into_iter()
        .map(data::model::inventory::ItemChange::Modified)
        .collect();
    send_sell_list_refresh(world, client_id, player, &changes);
}

/// Nothing is equipped: the client is only told to draw the items. The price is
/// charged per slot.
pub(crate) fn handle_request_preview_item(world: &mut World, client_id: u32, body: &[u8]) {
    use data::enums::Race;
    use data::item_data::{
        self,
        kinds::{ArmorType, ItemKind, WeaponType},
    };
    use data::model::inventory::{PAPERDOLL_TOTAL_SLOTS, PaperdollSlot};
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some([_unk, list_id, count]) = r.read_i32_array::<3>() else {
        return;
    };
    if count > 100 {
        return;
    }
    let count = count.max(0);
    let mut wanted = Vec::with_capacity(count.to_usize());
    for _ in 0..count {
        let Some(id) = r.read_i32() else { return };
        wanted.push(id);
    }

    if !crate::game_loop::client::flood::allows_transaction(
        world,
        client_id,
        "You are buying too fast.",
    ) {
        return;
    }
    let reputation = world
        .objects
        .get_component::<data::model::Player>(&player)
        .map_or(0, |p| p.reputation);
    if !world.cfg.character.alt_karma_player_can_shop && reputation < 0 {
        return;
    }
    // A GM skips the range and type checks here but still needs a merchant
    // targeted.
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

    // Keyed by paperdoll index, not `PaperdollSlot`: a slotless item lands one
    // past the paperdoll.
    let mut outfit: rustc_hash::FxHashMap<usize, i32> = rustc_hash::FxHashMap::default();
    let race = world
        .objects
        .get_component::<data::model::Player>(&player)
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
        // Two-handed, full-body and paired items are skipped for free. A
        // slotless item costs a slot's price, and a second one counts as "at
        // the same time".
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
            punish_too_dear(world, player);
            return;
        }
    }

    // The "not enough adena" line is sent twice on purpose.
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
        network::server_packets::shop_preview_info(
            &outfit
                .iter()
                .filter_map(|(&i, &id)| PaperdollSlot::from_index(i).map(|s| (s, id)))
                .collect(),
        ),
    );
    let delay = world.cfg.general.wear_delay.to_u64() * crate::game_loop::time::TICKS_PER_SECOND;
    world.scheduler.schedule(
        world.tick + delay,
        ScheduledTask::RemoveWornPreview { player_oid: player },
    );
}

pub(crate) fn handle_remove_worn_preview(world: &mut World, player_oid: i32) {
    if !world
        .objects
        .has_component::<data::model::Player>(&player_oid)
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

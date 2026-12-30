//! The sell store (and the package sell store): the manage window, the
//! list, and a customer buying from it.

use super::{
    STORE_TYPE_PACKAGE_SELL, STORE_TYPE_SELL, in_no_store_zone, is_alike_dead, is_sell_store,
    offered, refuse_without_transactions, sell_store_limit, send_cannot_open_here,
    send_purchase_messages, set_store_type, store_request_opening, store_sold_out,
    update_sell_items,
};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{player_of, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use data::item_data::ADENA_ID;
use data::model::components::commerce::{PrivateStore, StoreItem};
use data::model::inventory::Inventory;
use network::client_packets as cp;
use network::server_packets::{self as sp, StoreLine};

/// `PrivateStoreManageListSell(1 and 2, player, packaged)`: the owner's
/// available items and the sell list.
pub(super) fn send_manage_sell_window(
    world: &mut World,
    client_id: u32,
    owner: i32,
    packaged: bool,
) {
    // `player.getSellList().updateItems()` comes first.
    update_sell_items(world, owner);
    let packets = {
        let Some(inv) = world.objects.get_component::<Inventory>(&owner) else {
            return;
        };
        let listed: Vec<(i32, i64)> = world
            .objects
            .get_component::<PrivateStore>(&owner)
            .map(|store| store.items.iter().map(|s| (s.item_id, s.count)).collect())
            .unwrap_or_default();
        let sellable: Vec<StoreLine> = inv
            .unequipped_with_templates(&world.data.item_data)
            // Java `getAvailableItems(sellList)`: `Item.isAvailable(owner,
            // false, false)` over the unequipped items, whatever their
            // reference price.
            .filter(|(it, t)| {
                crate::game_loop::items::item_lock::is_available(world, owner, it, t, false, false)
            })
            // `TradeList.adjustAvailableItem`: a stackable already on the
            // sell list shows what is left of the stack, or not at all once
            // the whole stack is listed. A listed non-stackable stays.
            .filter_map(|(it, t)| {
                let mut item = *it;
                if t.is_stackable
                    && let Some(&(_, on_list)) = listed.iter().find(|(id, _)| *id == it.item_id)
                {
                    if it.count <= on_list {
                        return None;
                    }
                    item.count -= on_list;
                }
                // `new TradeItem(item, …)` copies the owner's visual id.
                Some(StoreLine {
                    item: crate::game_loop::items::conditions::with_owner_visual(
                        world, owner, item,
                    ),
                    template: t,
                    price: 0,
                })
            })
            .collect();
        let in_store = store_lines(world, owner);
        let adena = inventory::adena(world, owner);
        [1, 2]
            .map(|phase| sp::manage_list_sell(phase, owner, adena, &sellable, &in_store, packaged))
    };
    for packet in packets {
        send_to_client(world, client_id, packet);
    }
}

/// `RequestPrivateStoreManageSell` (0x30): opens nothing (the user action
/// does); a dead or Olympiad player gets an `ActionFailed`.
pub(crate) fn handle_manage_sell(world: &mut World, client_id: u32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    if is_alike_dead(world, owner) || world.olympiad.is_in_mode(owner) {
        send_to_client(world, client_id, sp::action_failed());
    }
}

/// `SetPrivateStoreListSell` (0x31): open the sell (or package) store.
pub(crate) fn handle_set_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((packaged, lines)) = cp::commerce::PrivateStoreItemList::read_set_list(body) else {
        return;
    };
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let cap = world.cfg.character.max_item_in_packet().max(0) as usize;
    let lines = lines.filter(|l| l.len() <= cap);
    let Some(lines) = lines else {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::INCORRECT_ITEM_COUNT);
        set_store_type(world, owner, 0);
        crate::game_loop::character::player_info::broadcast_user_info(world, owner);
        return;
    };
    if !crate::game_loop::helpers::allows_transaction(world, owner) {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
        );
        return;
    }
    if crate::game_loop::combat::has_attack_stance(world, owner)
        || crate::game_loop::combat::duel::is_in_duel(world, owner)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::WHILE_YOU_ARE_ENGAGED_IN_COMBAT_YOU_CANNOT_OPERATE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
        );
        send_manage_sell_window(world, client_id, owner, packaged);
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    if in_no_store_zone(world, owner) {
        send_manage_sell_window(world, client_id, owner, packaged);
        send_cannot_open_here(world, client_id);
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    if lines.len() as i32 > sell_store_limit(world, owner) {
        send_manage_sell_window(world, client_id, owner, packaged);
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
        );
        return;
    }
    // `tradeList.clear()` and `setPackaged`: the title stays.
    let title = world
        .objects
        .get_component::<PrivateStore>(&owner)
        .map(|s| s.title.clone())
        .unwrap_or_default();
    world.objects.add_components(
        &owner,
        PrivateStore {
            items: Vec::new(),
            title: title.clone(),
            packaged,
            locked: false,
        },
    );
    // `totalCost` starts at the adena held.
    let max_adena = world.cfg.character.max_adena;
    let mut total = inventory::adena(world, owner);
    for (object_id, count, price) in lines {
        if max_adena / count < price {
            send_sm_bare_to_client(
                world,
                client_id,
                sp::sm_ids::YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT,
            );
            return;
        }
        if let Some(line) = sell_list_line(world, owner, object_id, count, price)
            && let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner)
        {
            store.items.push(line);
        }
        total = total.saturating_add(count * price);
        if total > max_adena {
            send_sm_bare_to_client(
                world,
                client_id,
                sp::sm_ids::YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT,
            );
            return;
        }
    }
    crate::game_loop::character::sit_stand::sit_down(world, owner);
    set_store_type(
        world,
        owner,
        if packaged {
            STORE_TYPE_PACKAGE_SELL
        } else {
            STORE_TYPE_SELL
        },
    );
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
    let packet = if packaged {
        sp::ex_private_store_whole_msg(owner, &title)
    } else {
        sp::msg_sell(owner, &title)
    };
    broadcast::broadcast_including_self(world, owner, &packet);
}

/// Java `TradeList.addItem(objectId, count, price)` for the sell list: every
/// refusal is silent. F130: the item must be the owner's and not worn.
fn sell_list_line(
    world: &World,
    owner: i32,
    object_id: i32,
    count: i64,
    price: i64,
) -> Option<StoreItem> {
    let store = world.objects.get_component::<PrivateStore>(&owner)?;
    if store.locked {
        return None;
    }
    let inv = world.objects.get_component::<Inventory>(&owner)?;
    let item = *inv.by_object_id(object_id)?;
    if inv.paperdoll_slot_of(object_id).is_some() {
        return None;
    }
    let t = world.data.item_data.get(item.item_id)?;
    let gm_exempt = world.cfg.general.gm_trade_restricted_items
        && crate::game_loop::helpers::is_gm(world, owner);
    if !(crate::game_loop::items::item_lock::is_tradeable(world, &item, t) || gm_exempt)
        || t.is_quest_item
    {
        return None;
    }
    if !crate::game_loop::items::item_lock::can_manipulate(world, owner, item.item_id) {
        return None;
    }
    if count <= 0
        || count > item.count
        || (!t.is_stackable && count > 1)
        || world.cfg.character.max_adena / count < price
        || store.items.iter().any(|s| s.object_id == object_id)
    {
        return None;
    }
    Some(StoreItem {
        object_id,
        item_id: item.item_id,
        count,
        price,
        enchant: item.enchant_level,
    })
}

/// A customer clicked the store owner (`Action`): show them the store.
pub(crate) fn open_buyer_view(world: &mut World, client_id: u32, buyer: i32, seller: i32) {
    if !world
        .objects
        .get_component::<data::model::Player>(&seller)
        .is_some_and(|p| is_sell_store(p.store_type))
    {
        return;
    }
    let packaged = world
        .objects
        .get_component::<PrivateStore>(&seller)
        .is_some_and(|s| s.packaged);
    let lines = store_lines(world, seller);
    let packet = sp::list_sell(seller, inventory::adena(world, buyer), &lines, packaged);
    send_to_client(world, client_id, packet);
}

/// `RequestPrivateStoreBuy` (0x83): a customer buys from `seller`'s sell
/// store. Ends `setPrivateStoreType(NONE)` + `broadcastUserInfo` once the
/// store is empty.
pub(crate) fn handle_buy(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::PrivateStoreItemList::read_buy(body) else {
        return;
    };
    let Some(buyer) = player_of(world, client_id) else {
        return;
    };
    let seller = pkt.store_player;
    if !store_request_opening(
        world,
        client_id,
        buyer,
        seller,
        pkt.items.as_ref().map(Vec::len),
        "You are buying items too fast.",
    ) || crate::game_loop::items::cursed_weapon::is_cursed(world, buyer)
    {
        return;
    }
    let mut items = pkt.items.unwrap_or_default();
    if !world
        .objects
        .get_component::<data::model::Player>(&seller)
        .is_some_and(|p| is_sell_store(p.store_type))
        || !world.objects.has_component::<PrivateStore>(&seller)
    {
        return;
    }
    if refuse_without_transactions(world, client_id, buyer) {
        return;
    }
    let package_short = world
        .objects
        .get_component::<PrivateStore>(&seller)
        .is_some_and(|s| s.packaged && s.items.len() > items.len());
    if package_short {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            buyer,
            &format!(
                "[RequestPrivateStoreBuy] player {buyer} tried to buy less items than sold by package-sell, ban this player for bot usage!"
            ),
        );
        return;
    }
    let result = private_store_buy(world, buyer, seller, &mut items);
    if result > 0 {
        send_to_client(world, client_id, sp::action_failed());
        if result > 1 {
            crate::game_loop::client::dispatch::report_refused(
                world,
                client_id,
                "private-store",
                &format!(
                    "PrivateStore buy has failed due to invalid list or request. Player: {buyer}, Private store of: {seller}"
                ),
            );
        }
        return;
    }
    crate::game_loop::commerce::offline_trade::on_transaction(world, seller);
    if world
        .objects
        .get_component::<PrivateStore>(&seller)
        .is_none_or(|s| s.items.is_empty())
    {
        store_sold_out(world, seller);
    }
}

fn lock_sell_store(world: &mut World, owner: i32) {
    if let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner) {
        store.locked = true;
    }
}

/// Java `TradeList.privateStoreBuy`: 0 on success, 1 refused, 2 an invalid
/// list or request. Request lines are clamped to the store's count in place.
fn private_store_buy(
    world: &mut World,
    buyer: i32,
    owner: i32,
    items: &mut [(i32, i64, i64)],
) -> u8 {
    let Some(store) = world.objects.get_component::<PrivateStore>(&owner).cloned() else {
        return 1;
    };
    if store.locked {
        return 1;
    }
    // `validate()`: every store line still manipulable and held.
    let valid = store.items.iter().all(|line| {
        crate::game_loop::items::item_lock::check_item_manipulation(
            world,
            owner,
            line.object_id,
            line.count,
        )
        .is_some_and(|it| it.count >= 1)
    });
    if !valid {
        lock_sell_store(world, owner);
        return 1;
    }
    let max_adena = world.cfg.character.max_adena;
    let (mut slots, mut weight, mut total_price): (i64, i64, i64) = (0, 0, 0);
    let mut requested_ids: Vec<i32> = Vec::with_capacity(items.len());
    for (object_id, count, price) in items.iter_mut() {
        // The first store line with this object id; only a matching price
        // counts as found.
        //
        // Java bugs, fixed. A package line bought at less than its count
        // passed (only a larger count is cut down), so a package could be
        // bought in part: here a package line must ask for the whole count.
        // And a request naming one line twice was priced and moved twice
        // (past the listed count, or in place of another package line): the
        // repeat is treated as not found.
        let repeated = requested_ids.contains(object_id);
        requested_ids.push(*object_id);
        let found = match store.items.iter().find(|ti| ti.object_id == *object_id) {
            Some(ti) if ti.price == *price && !repeated => {
                if ti.count < *count {
                    *count = ti.count;
                }
                !store.packaged || ti.count == *count
            }
            _ => false,
        };
        if !found {
            if store.packaged {
                crate::game_loop::moderation::punishment::illegal_action(
                    world,
                    buyer,
                    &format!(
                        "[TradeList.privateStoreBuy()] player {buyer} tried to cheat the package sell and buy only a part of the package! Ban this player for bot usage!"
                    ),
                );
                return 2;
            }
            *count = 0;
            continue;
        }
        if max_adena / *count < *price {
            lock_sell_store(world, owner);
            return 1;
        }
        total_price += *count * *price;
        if max_adena < total_price || total_price < 0 {
            lock_sell_store(world, owner);
            return 1;
        }
        let Some(old) = crate::game_loop::items::item_lock::check_item_manipulation(
            world, owner, *object_id, *count,
        ) else {
            lock_sell_store(world, owner);
            return 2;
        };
        let Some(t) = world.data.item_data.get(old.item_id) else {
            continue;
        };
        if !crate::game_loop::items::item_lock::is_tradeable(world, &old, t) {
            lock_sell_store(world, owner);
            return 2;
        }
        // F129: Java sums the weight and slots into `int`s, which wrap.
        weight = weight.saturating_add(count.saturating_mul(i64::from(t.weight)));
        if !t.is_stackable {
            slots += *count;
        } else if world
            .objects
            .get_component::<Inventory>(&buyer)
            .is_none_or(|inv| inv.count_of(old.item_id) == 0)
        {
            slots += 1;
        }
    }
    if total_price > inventory::adena(world, buyer) {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            buyer,
            sp::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA,
        );
        return 1;
    }
    if !crate::game_loop::stats::weight::validate_weight(world, buyer, weight) {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            buyer,
            sp::sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT,
        );
        return 1;
    }
    if !crate::game_loop::stats::weight::validate_capacity(world, buyer, slots) {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            buyer,
            sp::sm_ids::YOUR_INVENTORY_IS_FULL,
        );
        return 1;
    }
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&buyer) {
        inv.remove_item(ADENA_ID, total_price);
    }
    world.unsaved_moves.link(buyer, owner);
    inventory::add_inventory_item(world, owner, ADENA_ID, total_price);
    let buyer_name = crate::game_loop::helpers::player_name_or_empty(world, buyer);
    let mut ok = true;
    for &(object_id, count, _) in items.iter() {
        if count == 0 {
            continue;
        }
        let Some(src) = crate::game_loop::items::item_lock::check_item_manipulation(
            world, owner, object_id, count,
        ) else {
            lock_sell_store(world, owner);
            ok = false;
            break;
        };
        if inventory::remove_inventory_item_change(world, owner, object_id, count).is_none() {
            ok = false;
            break;
        }
        inventory::give_transferred_item(world, buyer, &src, count);
        // `removeItem(objectId, -1, count)`.
        if let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner)
            && let Some(i) = store.items.iter().position(|s| s.object_id == object_id)
        {
            if store.items[i].count > count {
                store.items[i].count -= count;
            } else {
                store.items.remove(i);
            }
        }
        send_purchase_messages(world, buyer, owner, src.item_id, count);
        crate::game_loop::helpers::send_to_player(
            world,
            owner,
            sp::ex_private_store_selling_result(object_id, count, &buyer_name),
        );
    }
    inventory::send_inventory_item_list(world, owner);
    inventory::send_inventory_item_list(world, buyer);
    if ok { 0 } else { 2 }
}

/// Build the store's item lines (instance + template + price) for a packet.
fn store_lines(world: &World, owner: i32) -> Vec<StoreLine<'_>> {
    world
        .objects
        .get_component::<PrivateStore>(&owner)
        .map(|store| {
            store
                .items
                .iter()
                .filter_map(|s| {
                    let t = world.data.item_data.get(s.item_id)?;
                    Some(StoreLine {
                        item: offered(world, owner, s),
                        template: t,
                        price: s.price,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Whether the object is a sell-store owner (for `Action` routing): Java
/// `Player.doInteract` opens `PrivateStoreListSell` for `SELL` and for
/// `PACKAGE_SELL`.
pub(crate) fn is_store_owner(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<data::model::Player>(&oid)
        .is_some_and(|p| is_sell_store(p.store_type))
}

// ---------------------------------------------------------------------------
// Private BUY stores (`PrivateStoreType.BUY`)
// ---------------------------------------------------------------------------
//
// The mirror image of the sell store: the owner posts what they *want* and
// sits on the adena; a customer walks up and sells into it. The wanted lines
// are keyed by item id (the owner holds nothing yet), and the owner's adena is
// checked when the store opens and again per sale — Java re-checks because the
// owner can spend elsewhere while the store stands.

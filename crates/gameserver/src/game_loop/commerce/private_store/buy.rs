//! The buy store, the mirror image of the sell store: the owner posts what
//! they *want* and sits on the adena; a customer walks up and sells into it. The
//! wanted lines are keyed by item id (the owner holds nothing yet), and the
//! owner's adena is checked when the store opens and again per sale (Java
//! re-checks because the owner can spend elsewhere while the store stands).

use super::{
    buy_store_limit, can_open_private_store, in_no_store_zone, instance, is_alike_dead,
    refuse_without_transactions, send_cannot_open_here, send_purchase_messages, set_store_type,
    store_request_opening, store_sold_out, store_type, update_sell_items,
};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{player_of, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use data::item_data::ADENA_ID;
use data::model::components::commerce::{PrivateBuyStore, WantedItem};
use data::model::inventory::Inventory;
use network::client_packets as cp;
use network::server_packets::{self as sp, StoreLine};

pub(super) const STORE_TYPE_BUY: u8 = 3;
pub(super) const STORE_TYPE_BUY_MANAGE: u8 = 4;

/// `RequestPrivateStoreManageBuy` (0x99): a dead or Olympiad player is
/// ignored; anyone else goes through `Player.tryOpenPrivateBuyStore`.
pub(crate) fn open_manage_buy(world: &mut World, client_id: u32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    if is_alike_dead(world, owner) || world.olympiad.is_in_mode(owner) {
        return;
    }
    if !can_open_private_store(world, client_id, owner) {
        if in_no_store_zone(world, owner) {
            send_cannot_open_here(world, client_id);
        }
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    if matches!(
        store_type(world, owner),
        STORE_TYPE_BUY | STORE_TYPE_BUY_MANAGE
    ) {
        set_store_type(world, owner, 0);
    }
    if store_type(world, owner) == 0 {
        if crate::game_loop::character::sit_stand::is_sitting(world, owner) {
            crate::game_loop::character::sit_stand::stand_up(world, owner);
        }
        set_store_type(world, owner, STORE_TYPE_BUY_MANAGE);
        send_manage_buy_window(world, client_id);
    }
}

/// Re-send `PrivateStoreManageListBuy` **without** touching the store type —
/// what Java does on every `SetPrivateStoreListBuy` refusal (the player is
/// already in BUY_MANAGE from opening the window).
pub(super) fn send_manage_buy_window(world: &mut World, client_id: u32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let packets = {
        let Some(inv) = world.objects.get_component::<Inventory>(&owner) else {
            return;
        };
        // Java `getUniqueItems(false, true, true)`: one line per item id, no
        // adena, and only items `isAvailable(owner, false, false)`.
        let mut seen = rustc_hash::FxHashSet::default();
        let inventory: Vec<StoreLine> = inv
            .unequipped_with_templates(&world.data.item_data)
            .filter(|(it, t)| {
                crate::game_loop::items::item_lock::is_available(world, owner, it, t, false, false)
            })
            // The duplicate check runs on what was kept, so an equipped first
            // copy doesn't hide a spare one.
            .filter(|(it, _)| seen.insert(it.item_id))
            .map(|(it, t)| StoreLine {
                item: *it,
                template: t,
                price: 0,
            })
            .collect();
        let wanted = wanted_lines(world, owner);
        let adena = inventory::adena(world, owner);
        let rows = crate::game_loop::items::conditions::owner_rows(
            world,
            owner,
            inventory.iter().map(|l| &l.item),
        );
        [1, 2].map(|phase| sp::manage_list_buy(phase, owner, adena, &inventory, &wanted, &rows))
    };
    for packet in packets {
        send_to_client(world, client_id, packet);
    }
}

/// `SetPrivateStoreListBuy` (0x9A): open the buy store.
pub(crate) fn handle_set_list_buy(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let lines = cp::commerce::PrivateStoreItemList::read_set_list_buy(body).filter(|l| {
        l.len() <= world.cfg.character.max_item_in_packet().max(0) as usize
            && l.iter()
                .all(|w| world.data.item_data.get(w.item_id).is_some())
    });
    let Some(lines) = lines else {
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
        send_manage_buy_window(world, client_id);
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    if in_no_store_zone(world, owner) {
        send_manage_buy_window(world, client_id);
        send_cannot_open_here(world, client_id);
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    // `tradeList.clear()` comes before the slot check; the title stays.
    let title = world
        .objects
        .get_component::<PrivateBuyStore>(&owner)
        .map(|s| s.title.clone())
        .unwrap_or_default();
    world.objects.add_components(
        &owner,
        PrivateBuyStore {
            items: Vec::new(),
            title: title.clone(),
            locked: false,
        },
    );
    if lines.len() as i32 > buy_store_limit(world, owner) {
        send_manage_buy_window(world, client_id);
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
        );
        return;
    }
    let max_adena = world.cfg.character.max_adena;
    let mut total: i64 = 0;
    for line in &lines {
        if max_adena / line.count < line.price {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                owner,
                &format!(
                    "Player {owner} tried to set price more than {max_adena} adena in Private Store - Buy."
                ),
            );
            return;
        }
        // `addItemByItemId`'s silent refusals; the line counts toward the
        // total either way.
        let accepted = world.data.item_data.get(line.item_id).is_some_and(|t| {
            t.is_tradable() && !t.is_quest_item && (t.is_stackable || line.count <= 1)
        });
        if accepted && let Some(store) = world.objects.get_component_mut::<PrivateBuyStore>(&owner)
        {
            // `new TradeItem(template, count, price)`: the packet's enchant
            // is not kept, a wanted line is always +0.
            store.items.push(WantedItem {
                item_id: line.item_id,
                count: line.count,
                price: line.price,
                enchant: 0,
            });
        }
        total += line.count * line.price;
        if total > max_adena {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                owner,
                &format!(
                    "Player {owner} tried to set total price more than {max_adena} adena in Private Store - Buy."
                ),
            );
            return;
        }
    }
    if total > inventory::adena(world, owner) {
        send_manage_buy_window(world, client_id);
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::THE_PURCHASE_PRICE_IS_HIGHER_THAN_THE_AMOUNT_OF_MONEY_THAT_YOU_HAVE_AND_SO_YOU_CANNOT_OPEN_A_PERSONAL_STORE,
        );
        return;
    }
    crate::game_loop::character::sit_stand::sit_down(world, owner);
    set_store_type(world, owner, STORE_TYPE_BUY);
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
    broadcast::broadcast_including_self(world, owner, &sp::msg_buy(owner, &title));
}

/// A customer clicked a buy-store owner: show them what is wanted — Java
/// `PrivateStoreListBuy(viewer, owner)`. Every wanted line goes out, in list
/// order, so the slot the client sends back indexes the full list;
/// `PlayerInventory.adjustAvailableItem` only fills in the viewer's side of
/// each line.
pub(crate) fn open_seller_view(world: &mut World, client_id: u32, viewer: i32, owner: i32) {
    if world
        .objects
        .get_component::<data::model::Player>(&owner)
        .map(|p| p.store_type)
        != Some(STORE_TYPE_BUY)
    {
        return;
    }
    // "Update SellList for case inventory content has changed": Java
    // refreshes the owner's *sell* list here.
    update_sell_items(world, owner);
    let packet = {
        let viewer_inv = world.objects.get_component::<Inventory>(&viewer);
        let lines: Vec<(StoreLine, i64)> = wanted_lines(world, owner)
            .into_iter()
            .map(|mut line| {
                let wanted = line.item.count;
                let item_id = line.item.item_id;
                // `adjustAvailableItem`: the line is fillable when the viewer
                // holds a copy that is not equipable or not worn. It then
                // takes the object id and enchant of the viewer's first copy
                // (`getItemByItemId`) and no more than that copy's count;
                // otherwise its count is 0.
                let sellable = viewer_inv.is_some_and(|inv| {
                    inv.items().iter().any(|it| {
                        it.item_id == item_id
                            && (!line.template.is_equipable()
                                || inv.paperdoll_slot_of(it.object_id).is_none())
                    })
                });
                match viewer_inv.and_then(|inv| inv.first_of_item(item_id)) {
                    Some(own) if sellable => {
                        line.item = instance(
                            own.object_id,
                            item_id,
                            own.count.min(wanted),
                            own.enchant_level,
                        );
                    }
                    _ => line.item.count = 0,
                }
                (line, wanted)
            })
            .collect();
        sp::list_buy(owner, inventory::adena(world, viewer), &lines)
    };
    send_to_client(world, client_id, packet);
}

/// `RequestPrivateStoreSell` (0x9F): a customer fills `owner`'s buy store —
/// items customer → owner, adena owner → customer. Ends
/// `setPrivateStoreType(NONE)` + `broadcastUserInfo` once every line is
/// filled.
pub(crate) fn handle_store_sell(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::PrivateStoreItemList::read_store_sell(body) else {
        return;
    };
    let Some(seller) = player_of(world, client_id) else {
        return;
    };
    let owner = pkt.store_player;
    if !store_request_opening(
        world,
        client_id,
        seller,
        owner,
        pkt.items.as_ref().map(Vec::len),
        "You are selling items too fast.",
    ) {
        return;
    }
    let items = pkt.items.unwrap_or_default();
    if world
        .objects
        .get_component::<data::model::Player>(&owner)
        .map(|p| p.store_type)
        != Some(STORE_TYPE_BUY)
        || crate::game_loop::items::cursed_weapon::is_cursed(world, seller)
        || !world.objects.has_component::<PrivateBuyStore>(&owner)
    {
        return;
    }
    if refuse_without_transactions(world, client_id, seller) {
        return;
    }
    if !private_store_sell(world, seller, owner, items) {
        send_to_client(world, client_id, sp::action_failed());
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "private-store",
            &format!(
                "PrivateStore sell has failed due to invalid list or request. Player: {seller}, Private store of: {owner}"
            ),
        );
        return;
    }
    crate::game_loop::commerce::offline_trade::on_transaction(world, owner);
    if world
        .objects
        .get_component::<PrivateBuyStore>(&owner)
        .is_none_or(|s| s.items.is_empty())
    {
        store_sold_out(world, owner);
    }
}

fn lock_buy_store(world: &mut World, owner: i32) {
    if let Some(store) = world.objects.get_component_mut::<PrivateBuyStore>(&owner) {
        store.locked = true;
    }
}

/// Java `TradeList.privateStoreSell`: true once at least one line moved.
fn private_store_sell(
    world: &mut World,
    seller: i32,
    owner: i32,
    mut requested: Vec<cp::commerce::StoreSellLine>,
) -> bool {
    // Java's `sellerItems` snapshot: the slots index it, so it keeps its
    // length for the whole request.
    let Some(mut store) = world
        .objects
        .get_component::<PrivateBuyStore>(&owner)
        .cloned()
    else {
        return false;
    };
    if store.locked {
        return false;
    }
    let max_adena = world.cfg.character.max_adena;
    let seller_name = crate::game_loop::helpers::player_name_or_empty(world, seller);
    let mut ok = false;
    let mut total_price: i64 = 0;
    for item in requested.iter_mut() {
        // The first wanted line with this item id; only a matching price
        // with something left to take counts as found.
        //
        // Java bug, fixed: Java clamps every request line against the
        // snapshot's untouched counts, so a request repeating a line sold the
        // store more than it wanted. Each sale below is taken off the
        // snapshot too, and a line already filled is passed over.
        let found = match store
            .items
            .iter()
            .find(|ti| ti.item_id == item.item_id && ti.count > 0)
        {
            Some(ti) if ti.price == item.price => {
                if ti.count < item.count {
                    item.count = ti.count;
                }
                item.count > 0
            }
            _ => false,
        };
        if !found {
            continue;
        }
        if max_adena / item.count < item.price {
            lock_buy_store(world, owner);
            break;
        }
        let next_total = total_price + item.count * item.price;
        if max_adena < next_total || next_total < 0 {
            lock_buy_store(world, owner);
            break;
        }
        if inventory::adena(world, owner) < next_total {
            continue;
        }
        // The packet's object id is the 1-based slot in the wanted list.
        let slot = item.object_id;
        if slot < 1 || slot as usize > store.items.len() {
            continue;
        }
        if store.items[slot as usize - 1].item_id != item.item_id {
            continue;
        }
        // Java tries the wanted line's object id first; a buy list holds item
        // templates, whose object id is 0, so it always falls back to the
        // seller's first instance of the item id.
        let Some(object_id) = world
            .objects
            .get_component::<Inventory>(&seller)
            .and_then(|inv| inv.first_of_item(item.item_id))
            .map(|it| it.object_id)
        else {
            continue;
        };
        let Some(old) = crate::game_loop::items::item_lock::check_item_manipulation(
            world, seller, object_id, item.count,
        ) else {
            continue;
        };
        let Some(t) = world.data.item_data.get(old.item_id) else {
            continue;
        };
        if !crate::game_loop::items::item_lock::is_tradeable(world, &old, t) {
            continue;
        }
        if inventory::remove_inventory_item_change(world, seller, object_id, item.count).is_none() {
            continue;
        }
        world.unsaved_moves.link(seller, owner);
        inventory::give_transferred_item(world, owner, &old, item.count);
        // `removeItem(-1, itemId, count)`.
        if let Some(store) = world.objects.get_component_mut::<PrivateBuyStore>(&owner)
            && let Some(i) = store.items.iter().position(|w| w.item_id == item.item_id)
        {
            if store.items[i].count > item.count {
                store.items[i].count -= item.count;
            } else {
                store.items.remove(i);
            }
        }
        if let Some(ti) = store
            .items
            .iter_mut()
            .find(|ti| ti.item_id == item.item_id && ti.count > 0)
        {
            ti.count -= item.count;
        }
        ok = true;
        total_price = next_total;
        send_purchase_messages(world, owner, seller, item.item_id, item.count);
        crate::game_loop::helpers::send_to_player(
            world,
            owner,
            sp::ex_private_store_buying_result(slot, item.count, &seller_name),
        );
    }
    if total_price > 0 {
        if total_price > inventory::adena(world, owner) {
            return false;
        }
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&owner) {
            inv.remove_item(ADENA_ID, total_price);
        }
        inventory::add_inventory_item(world, seller, ADENA_ID, total_price);
    }
    if ok {
        inventory::send_inventory_item_list(world, owner);
        inventory::send_inventory_item_list(world, seller);
    }
    ok
}

/// Whether the object is a buy-store owner (for `Action` routing).
pub(crate) fn is_buy_store_owner(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<data::model::Player>(&oid)
        .map(|p| p.store_type)
        == Some(STORE_TYPE_BUY)
}

/// The wanted lines as packet rows. The item block wants an instance, so each
/// line is described by a synthetic one (object id 0 — nothing owns it yet).
fn wanted_lines(world: &World, owner: i32) -> Vec<StoreLine<'_>> {
    world
        .objects
        .get_component::<PrivateBuyStore>(&owner)
        .map(|store| {
            store
                .items
                .iter()
                .filter_map(|w| {
                    let t = world.data.item_data.get(w.item_id)?;
                    Some(StoreLine {
                        item: instance(0, w.item_id, w.count, w.enchant),
                        template: t,
                        price: w.price,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

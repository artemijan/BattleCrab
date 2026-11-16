//! Private sell and buy stores: a player opens a manage window, sets a list of
//! items+prices, and sits with a titled store; other players click the owner to
//! see the store and trade with it. Items stay in the owner's inventory until
//! sold.
//!
//! Three of Java's `PrivateStoreType`s live here — `SELL` (1), `BUY` (3) and
//! **`PACKAGE_SELL` (8)**, the `/packagesale` store whose whole list is one lot:
//! the client must buy every line at once, the window carries a "packaged" flag,
//! and its title rides `ExPrivateStoreSetWholeMsg` instead of
//! `PrivateStoreMsgSell`. Manufacture (workshop) stores belong to `crafting`.

use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{player_name_or_empty, send_to_client, send_to_player};
use crate::game_loop::helpers::{player_of, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::model::components::commerce::{PrivateStore, StoreItem};
use crate::model::inventory::{Inventory, ItemInstance};
use crate::network::client_packets as cp;
use crate::network::server_packets::{self as sp, StoreLine};
use crate::world::World;

pub(crate) const STORE_TYPE_SELL: u8 = 1;
/// Java `PrivateStoreType.PACKAGE_SELL` — the whole list sells as one lot.
pub(crate) const STORE_TYPE_PACKAGE_SELL: u8 = 8;

/// Either kind of sell store (the buyer-facing paths accept both, like Java's
/// `RequestPrivateStoreBuy`).
fn is_sell_store(store_type: u8) -> bool {
    store_type == STORE_TYPE_SELL || store_type == STORE_TYPE_PACKAGE_SELL
}

fn instance(object_id: i32, item_id: i32, count: i64, enchant: i32) -> ItemInstance {
    ItemInstance::detached(object_id, item_id, count, enchant)
}

/// `RequestPrivateStoreManageSell` (0x30) / the `PrivateStore` player action:
/// open the setup window — the owner's sellable inventory items plus any
/// already in the store. `packaged` opens it in **package** mode
/// (`/packagesale`, action 61), which the client renders differently and
/// echoes back in `SetPrivateStoreListSell`.
pub(crate) fn open_manage(world: &mut World, client_id: u32) {
    open_manage_kind(world, client_id, false);
}

/// The package-sell manage window (Java `PrivateStoreManageListSell(player,
/// true)`).
pub(crate) fn open_manage_package(world: &mut World, client_id: u32) {
    open_manage_kind(world, client_id, true);
}

fn open_manage_kind(world: &mut World, client_id: u32, packaged: bool) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    if !can_open_private_store(world, client_id, owner) {
        return;
    }
    let Some(inv) = world.objects.get_component::<Inventory>(&owner) else {
        return;
    };
    let sellable: Vec<StoreLine> = inv
        .unequipped_with_templates(&world.data.item_data)
        // Java `TradeList.addItem` (behind `PrivateStoreManageListSell`)
        // refuses untradable items — bound items never reach the window.
        .filter(|(it, t)| {
            !t.is_quest_item
                && t.is_tradable()
                && !it.transmog_locked(t, world.cfg.transmog.enabled)
                && t.price > 0
                && crate::game_loop::helpers::item_available_extras(
                    world,
                    owner,
                    it.object_id,
                    it.item_id,
                    false,
                )
        })
        .map(|(it, t)| StoreLine {
            item: *it,
            template: t,
            price: 0,
        })
        .collect();
    let in_store = store_lines(world, owner);
    let adena = inventory::adena(world, owner);
    let packets = [1, 2]
        .map(|phase| sp::manage_list_sell(phase, owner, adena, &sellable, &in_store, packaged));
    for packet in packets {
        send_to_client(world, client_id, packet);
    }
}

/// `SetPrivateStoreListSell` (0x31): activate the store with the given
/// items+prices (validated against the owner's inventory). An empty list is a
/// no-op; a valid list sits the owner with a titled store visible to others.
/// `Player.getPrivateSellStoreLimit()` / `getPrivateBuyStoreLimit()` — the
/// dwarf/non-dwarf base finalized through `Stat::TradeSell`/`TradeBuy`
/// (Expand Trade), matching `ex_storage_max_count`'s reporting.
fn store_slot_limit(world: &World, owner: i32, sell: bool) -> usize {
    let race = world
        .objects
        .get_component::<crate::model::Player>(&owner)
        .map_or(0, |p| p.race);
    let is_dwarf = race == crate::enums::Race::Dwarf as i32;
    let (stat, base) = if sell {
        (
            crate::model::stats::Stat::TradeSell,
            if is_dwarf { 4 } else { 3 },
        )
    } else {
        (
            crate::model::stats::Stat::TradeBuy,
            if is_dwarf { 5 } else { 4 },
        )
    };
    world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&owner)
        .map_or(base, |m| {
            crate::model::stat_finalize::finalize(m, stat, f64::from(base)) as i32
        })
        .max(0) as usize
}

pub(crate) fn handle_set_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let Some((packaged, pkt)) = cp::commerce::PrivateStoreItemList::read_set_list(body) else {
        // A malformed list: "Incorrect item count." and the store type NONE.
        send_sm_bare_to_client(world, client_id, sp::sm_ids::INCORRECT_ITEM_COUNT);
        close_store(world, owner);
        return;
    };
    if !crate::game_loop::helpers::allow_transaction(world, owner) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            owner,
            sp::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
            &[],
        );
        return;
    }
    // `hasAttackStanceTask || isInDuel`: no store in a fight, and both manage
    // windows are put back.
    if crate::game_loop::combat::has_attack_stance(world, owner)
        || crate::game_loop::combat::duel::is_in_duel(world, owner)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::WHILE_YOU_ARE_ENGAGED_IN_COMBAT_YOU_CANNOT_OPERATE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
        );
        if packaged {
            open_manage_package(world, client_id);
        } else {
            open_manage(world, client_id);
        }
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    if in_no_store_zone(world, owner) {
        if packaged {
            open_manage_package(world, client_id);
        } else {
            open_manage(world, client_id);
        }
        send_cannot_open_here(world, client_id);
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    // "Check maximum number of allowed slots for pvt shops" — the raw list
    // length against `getPrivateSellStoreLimit()`, refused with SM 1036
    // before any validation, as in Java.
    if pkt.items.len() > store_slot_limit(world, owner, true) {
        send_to_client(
            world,
            client_id,
            sp::system_message_with(
                sp::sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
                &[],
            ),
        );
        return;
    }
    // Java `Item.addToTradeList`'s `(MAX_ADENA / count) < price` per-line
    // guard, then the running total seeded with the seller's held adena
    // (`totalCost = player.getAdena()` — Java counts the coins already in the
    // pocket toward the cap). Either overflow punishes.
    let mut total: i64 = world
        .objects
        .get_component::<Inventory>(&owner)
        .map(|inv| inv.count_of(ADENA_ID))
        .unwrap_or(0);
    for (_, count, price) in &pkt.items {
        if (*count > 0 && (MAX_ADENA / count) < *price) || {
            total = total.saturating_add(count.saturating_mul(*price));
            total > MAX_ADENA
        } {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                owner,
                &format!(
                    "Player {owner} tried to set price more than {MAX_ADENA} adena in Private Store - Sell."
                ),
            );
            return;
        }
    }
    let mut items = Vec::new();
    for (obj_id, count, price) in pkt.items {
        let Some(inv) = world.objects.get_component::<Inventory>(&owner) else {
            return;
        };
        let Some(inst) = inv.by_object_id(obj_id) else {
            continue;
        };
        // Can't sell equipped/quest/untradable items, or more than held.
        // `TradeList.addItem` also skips an item the inventory block pins.
        if inv.paperdoll_slot_of(obj_id).is_some()
            || !inv.can_manipulate_with_item_id(inst.item_id)
            || world.data.item_data.get(inst.item_id).is_some_and(|t| {
                t.is_quest_item
                    || !t.is_tradable()
                    || inst.transmog_locked(t, world.cfg.transmog.enabled)
            })
        {
            continue;
        }
        let count = count.min(inst.count);
        items.push(StoreItem {
            object_id: obj_id,
            item_id: inst.item_id,
            count,
            price,
            enchant: inst.enchant_level,
        });
    }
    if items.is_empty() {
        return;
    }
    let title = world
        .objects
        .get_component::<PrivateStore>(&owner)
        .map(|s| s.title.clone())
        .unwrap_or_default();
    world.objects.add_components(
        &owner,
        PrivateStore {
            items,
            title: title.clone(),
            packaged,
        },
    );
    // `player.sitDown()` comes before the store type is set.
    crate::game_loop::character::sit_stand::sit_down(world, owner);
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&owner)
    {
        p.store_type = if packaged {
            STORE_TYPE_PACKAGE_SELL
        } else {
            STORE_TYPE_SELL
        };
    }
    // Java broadcasts `ExPrivateStoreSetWholeMsg` for a package store and
    // `PrivateStoreMsgSell` for a normal one — the two title packets the client
    // renders above the seller's head.
    broadcast_store(world, owner, &title, packaged);
}

/// `RequestPrivateStoreQuitSell` (0x96): close the store.
pub(crate) fn handle_quit(world: &mut World, client_id: u32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    close_store(world, owner);
    // `setPrivateStoreType(NONE)` then `standUp()`.
    crate::game_loop::character::sit_stand::stand_up(world, owner);
}

/// A customer clicked the store owner (`Action`): show them the store.
pub(crate) fn open_buyer_view(world: &mut World, client_id: u32, buyer: i32, seller: i32) {
    if !world
        .objects
        .get_component::<crate::model::Player>(&seller)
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

/// `RequestPrivateStoreBuy` (0x83): a customer buys items from `seller`'s store —
/// items move seller→buyer, adena buyer→seller. The store closes when emptied.
pub(crate) fn handle_buy(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(buyer) = player_of(world, client_id) else {
        return;
    };
    let Some(pkt) = cp::commerce::PrivateStoreItemList::read_buy(body) else {
        // `_items == null`.
        send_to_client(world, client_id, sp::action_failed());
        return;
    };
    // Java `RequestPrivateStoreBuy`: a cursed wielder can't buy from a store.
    if crate::game_loop::items::cursed_weapon::is_cursed(world, buyer) {
        return;
    }
    let seller = pkt.target_object_id;
    // Within interaction distance (3D) and the same instance, else silence.
    if seller != buyer
        && world.objects.has_component::<crate::model::Player>(&seller)
        && (!crate::geo::distance::inside_radius_3d(
            world,
            buyer,
            seller,
            crate::game_loop::combat::target::INTERACTION_DISTANCE,
        ) || crate::game_loop::helpers::instance_of(world, buyer)
            != crate::game_loop::helpers::instance_of(world, seller))
    {
        return;
    }
    if seller == buyer
        || !world
            .objects
            .get_component::<crate::model::Player>(&seller)
            .is_some_and(|p| is_sell_store(p.store_type))
    {
        return;
    }
    if !crate::game_loop::helpers::allow_transaction(world, buyer) {
        crate::game_loop::helpers::send_message_to_player(
            world,
            buyer,
            "Transactions are disabled for your Access Level.",
        );
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    let packaged = world
        .objects
        .get_component::<PrivateStore>(&seller)
        .is_some_and(|s| s.packaged);
    // Java: a package store is all-or-nothing — asking for fewer lines than it
    // holds is treated as a bot signature and punished.
    let package_short = world
        .objects
        .get_component::<PrivateStore>(&seller)
        .is_some_and(|s| s.packaged && s.items.len() > pkt.items.len());
    if package_short {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            buyer,
            &format!(
                "[RequestPrivateStoreBuy] player {buyer} tried to buy less items than sold by package-sell, ban this player for bot usage!"
            ),
        );
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    // Match each requested line against the live store + verify the seller still
    // holds the item, and total the price.
    let mut buys: Vec<(i32, i32, i64, i32, i64)> = Vec::new(); // (obj_id, item_id, count, enchant, price)
    let mut total: i64 = 0;
    for (obj_id, count, price) in &pkt.items {
        let Some(store) = world.objects.get_component::<PrivateStore>(&seller) else {
            return;
        };
        let Some(line) = store
            .items
            .iter()
            .find(|s| s.object_id == *obj_id && s.price == *price)
        else {
            // A line that is not in the store: the whole package refuses and
            // the buyer is punished for cheating it; an ordinary store just
            // skips the line.
            if packaged {
                crate::game_loop::moderation::punishment::illegal_action(
                    world,
                    buyer,
                    &format!(
                        "[TradeList.privateStoreBuy()] player {buyer} tried to cheat the package sell and buy only a part of the package! Ban this player for bot usage!"
                    ),
                );
                send_to_client(world, client_id, sp::action_failed());
                return;
            }
            continue;
        };
        let held = world
            .objects
            .get_component::<Inventory>(&seller)
            .and_then(|inv| {
                inv.items()
                    .iter()
                    .find(|it| it.object_id == *obj_id)
                    .map(|it| it.count)
            })
            .unwrap_or(0);
        let n = (*count).min(line.count);
        if n <= 0 {
            continue;
        }
        // The seller no longer holds what the store lists (or the line would
        // overflow the price): Java locks the store and refuses the purchase.
        if held < n
            || MAX_ADENA / n < line.price
            || total.saturating_add(line.price * n) > MAX_ADENA
        {
            send_to_client(world, client_id, sp::action_failed());
            return;
        }
        total = total.saturating_add(line.price * n);
        buys.push((*obj_id, line.item_id, n, line.enchant, line.price));
    }
    if buys.is_empty() || inventory::adena(world, buyer) < total {
        send_to_client(
            world,
            client_id,
            sp::system_message_with(sp::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]),
        );
        return;
    }
    // The buyer's room: weight, then slots (a slot per piece of a
    // non-stackable and one for a stackable not yet held).
    {
        let (mut weight, mut slots) = (0i64, 0i64);
        for &(_, item_id, n, _, _) in &buys {
            let Some(t) = world.data.item_data.get(item_id) else {
                continue;
            };
            weight += n * i64::from(t.weight);
            if !t.is_stackable {
                slots += n;
            } else if !world
                .objects
                .get_component::<Inventory>(&buyer)
                .is_some_and(|inv| inv.items().iter().any(|i| i.item_id == item_id))
            {
                slots += 1;
            }
        }
        if !crate::game_loop::stats::weight::validate_weight(world, buyer, weight) {
            crate::game_loop::helpers::send_sm_to_player(
                world,
                buyer,
                sp::sm_ids::WEIGHT_LIMIT_IS_EXCEEDED,
                &[],
            );
            send_to_client(world, client_id, sp::action_failed());
            return;
        }
        if !crate::game_loop::stats::weight::validate_capacity(world, buyer, slots) {
            crate::game_loop::helpers::send_sm_to_player(
                world,
                buyer,
                sp::sm_ids::YOUR_INVENTORY_IS_FULL,
                &[],
            );
            send_to_client(world, client_id, sp::action_failed());
            return;
        }
    }
    // Move the items seller → buyer.
    let mut seller_changes = Vec::new();
    for &(obj_id, item_id, n, enchant, price) in &buys {
        let taken = inventory::remove_inventory_item_change(world, seller, obj_id, n);
        inventory::give_transferred_item(world, buyer, taken.as_ref(), item_id, n, enchant);
        if let Some(change) = taken {
            seller_changes.push(change);
        }
        send_trade_messages(world, seller, buyer, item_id, n, false);
        send_to_player(
            world,
            seller,
            sp::ex_private_store_result(false, obj_id, n, &player_name_or_empty(world, buyer)),
        );
        // Java `TradeList.privateStoreBuy`: a package sale too counts as SELL.
        super::store_review::register_transaction(
            world,
            super::store_review::TRANSACTION_SELL,
            item_id,
            enchant,
            n,
            n * price,
        );
        // Reduce the store line.
        if let Some(store) = world.objects.get_component_mut::<PrivateStore>(&seller) {
            if let Some(line) = store.items.iter_mut().find(|s| s.object_id == obj_id) {
                line.count -= n;
            }
            store.items.retain(|s| s.count > 0);
        }
    }
    // Adena buyer → seller.
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&buyer) {
        inv.remove_item(ADENA_ID, total);
    }
    inventory::add_inventory_item(world, seller, ADENA_ID, total);

    // Refresh both inventories.
    inventory::send_inventory_item_list(world, buyer);
    inventory::send_inventory_item_list(world, seller);
    let _ = seller_changes;

    // Close the store if empty, else re-show the buyer view.
    let empty = world
        .objects
        .get_component::<PrivateStore>(&seller)
        .is_none_or(|s| s.items.is_empty());
    if empty {
        close_store(world, seller);
    } else {
        open_buyer_view(world, client_id, buyer, seller);
    }
    // Java `RequestPrivateStoreBuy`: `onTransaction(storePlayer, itemCount == 0,
    // false)` — an unattended shop's rows follow every sale.
    super::offline_trade::on_transaction(world, seller);
}

// --- helpers ---

/// `TradeList.privateStoreBuy/Sell`'s messages to both sides of one line:
/// "$c1 purchased" to the side that sold, "you have purchased from $c1" to
/// the side that bought, with the count for a stackable item.
///
/// Kept from Java: a buy store's owner (`owner_buys`) and a sell store's
/// customer are the buyers, so the two messages swap between the paths, and
/// each names the *other* party.
fn send_trade_messages(
    world: &World,
    owner: i32,
    customer: i32,
    item_id: i32,
    count: i64,
    owner_buys: bool,
) {
    use sp::{SmParam, sm_ids};
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    let (sold, bought) = if stackable {
        (
            sm_ids::C1_PURCHASED_S3_S2_S,
            sm_ids::YOU_HAVE_PURCHASED_S3_S2_S_FROM_C1,
        )
    } else {
        (
            sm_ids::C1_PURCHASED_S2,
            sm_ids::YOU_HAVE_PURCHASED_S2_FROM_C1,
        )
    };
    let (owner_msg, customer_msg) = if owner_buys {
        (bought, sold)
    } else {
        (sold, bought)
    };
    let params = |name: String| {
        let mut p = vec![SmParam::Text(name), SmParam::ItemName(item_id)];
        if stackable {
            p.push(SmParam::Long(count));
        }
        p
    };
    send_to_player(
        world,
        owner,
        sp::system_message_with(owner_msg, &params(player_name_or_empty(world, customer))),
    );
    send_to_player(
        world,
        customer,
        sp::system_message_with(customer_msg, &params(player_name_or_empty(world, owner))),
    );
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
                        item: instance(s.object_id, s.item_id, s.count, s.enchant),
                        template: t,
                        price: s.price,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Activate the store visually: the store title to self + nearby, and a CharInfo
/// re-send so the store byte / sitting shows on other clients.
fn broadcast_store(world: &mut World, owner: i32, title: &str, packaged: bool) {
    let packet = if packaged {
        sp::ex_private_store_whole_msg(owner, title)
    } else {
        sp::msg_sell(owner, title)
    };
    broadcast::broadcast_including_self(world, owner, &packet);
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
}

/// Clear the store, drop the store byte, and re-broadcast.
/// `setPrivateStoreType(NONE)` from outside the store handlers — the seated
/// shopkeeper who just took a hit (Java `PlayerStatus.reduceHp`). Routes to
/// whichever store kind is actually open so the right close packet goes out.
pub(crate) fn close_any_store(world: &mut World, owner: i32) {
    if is_buy_store_owner(world, owner)
        || world
            .objects
            .get_component::<crate::model::Player>(&owner)
            .is_some_and(|p| p.store_type == STORE_TYPE_BUY_MANAGE)
    {
        close_buy_store(world, owner);
    } else {
        close_store(world, owner);
    }
}

fn close_store(world: &mut World, owner: i32) {
    world.objects.remove_component::<PrivateStore>(&owner);
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&owner)
    {
        p.store_type = 0;
    }
    broadcast::broadcast_including_self(world, owner, &sp::msg_sell(owner, ""));
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
    // Java `Player.setPrivateStoreType(NONE)` → `OFFLINE_DISCONNECT_FINISHED`:
    // an unattended shop that sold out leaves the world.
    super::offline_trade::on_store_type_cleared(world, owner);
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

use crate::game_loop::space::position::region_cell_of;
use crate::model::components::commerce::{PrivateBuyStore, WantedItem};

pub(crate) const STORE_TYPE_BUY: u8 = 3;
const STORE_TYPE_BUY_MANAGE: u8 = 4;
/// `Inventory.MAX_ADENA`.
const MAX_ADENA: i64 = 99_900_000_000;

/// `RequestPrivateStoreManageBuy` (0x99) → `Player.tryOpenPrivateBuyStore`:
/// open the setup window (the owner's inventory as a price reference, plus
/// whatever is already on the wanted list) and flag them BUY_MANAGE.
pub(crate) fn open_manage_buy(world: &mut World, client_id: u32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    // Java: an already-open buy store is torn down first (`setPrivateStoreType
    // (NONE)`), so re-opening the manage window closes the live store.
    if world
        .objects
        .get_component::<crate::model::Player>(&owner)
        .map(|p| p.store_type)
        == Some(STORE_TYPE_BUY)
    {
        close_buy_store(world, owner);
    }
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&owner)
    {
        p.store_type = STORE_TYPE_BUY_MANAGE;
    }
    send_manage_buy_window(world, client_id);
}

/// Re-send `PrivateStoreManageListBuy` **without** touching the store type —
/// what Java does on every `SetPrivateStoreListBuy` refusal (the player is
/// already in BUY_MANAGE from opening the window).
fn send_manage_buy_window(world: &mut World, client_id: u32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let collar = crate::game_loop::servitor::active_pet_collar(world, owner);
    let packets = {
        let Some(inv) = world.objects.get_component::<Inventory>(&owner) else {
            return;
        };
        // Java `getUniqueItems(false, true, true)`: one line per item id, no
        // adena, and only items `isAvailable(owner, false, false)` — not
        // equipped, not a quest item, tradable, not the summoned pet's collar.
        let mut seen = std::collections::HashSet::new();
        let inventory: Vec<StoreLine> = inv
            .unequipped_with_templates(&world.data.item_data)
            .filter(|(it, t)| {
                it.item_id != crate::data::item_data::ADENA_ID
                    && !t.is_quest_item
                    && t.is_tradable()
                    && !it.transmog_locked(t, world.cfg.transmog.enabled)
                    && collar != Some(it.object_id)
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
        [1, 2].map(|phase| sp::manage_list_buy(phase, owner, adena, &inventory, &wanted))
    };
    for packet in packets {
        send_to_client(world, client_id, packet);
    }
}

/// `SetPrivateStoreListBuy` (0x9A): open the store for business. Java's gates,
/// in order — combat/duel, the store limit, per-line and total price overflow,
/// and "can you actually afford everything you just asked for".
pub(crate) fn handle_set_list_buy(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    // Java's `readImpl` nulls the list for a bad count, an unknown item id or a
    // bad line; `runImpl` then drops the store type to NONE before anything else.
    let lines = cp::commerce::PrivateStoreItemList::read_set_list_buy(body).filter(|l| {
        l.iter()
            .all(|l| world.data.item_data.get(l.item_id).is_some())
    });
    let Some(lines) = lines else {
        close_buy_store(world, owner);
        return;
    };
    if !crate::game_loop::helpers::allow_transaction(world, owner) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            owner,
            sp::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
            &[],
        );
        return;
    }
    // `AttackStanceTaskManager.hasAttackStanceTask(player) || player.isInDuel()`.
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
    let limit = private_store_limit(world, owner);
    if lines.len() as i32 > limit {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
        );
        send_manage_buy_window(world, client_id);
        return;
    }

    let mut items = Vec::with_capacity(lines.len());
    let mut total: i64 = 0;
    for line in &lines {
        if world.data.item_data.get(line.item_id).is_none() {
            continue;
        }
        // `(MAX_ADENA / count) < price` — the per-line overflow guard; either
        // overflow punishes (Java `handleIllegalPlayerAction`).
        if line.count > 0 && (MAX_ADENA / line.count) < line.price {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                owner,
                &format!(
                    "Player {owner} tried to set price more than {MAX_ADENA} adena in Private Store - Buy."
                ),
            );
            return;
        }
        total = total.saturating_add(line.count.saturating_mul(line.price));
        if total > MAX_ADENA {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                owner,
                &format!(
                    "Player {owner} tried to set total price more than {MAX_ADENA} adena in Private Store - Buy."
                ),
            );
            return;
        }
        // `TradeList.addItemByItemId` answers null — the line is silently left
        // out, but the sum above still counts it — for an untradeable or quest
        // item and for a count above 1 on a non-stackable one.
        let Some(tpl) = world.data.item_data.get(line.item_id) else {
            continue;
        };
        if tpl.trade_flags.tradable && !tpl.is_quest_item && (tpl.is_stackable || line.count <= 1) {
            items.push(WantedItem {
                item_id: line.item_id,
                count: line.count,
                price: line.price,
                enchant: line.enchant,
            });
        }
    }
    // "The purchase price is higher than the amount of money that you have."
    if total > inventory::adena(world, owner) {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::THE_PURCHASE_PRICE_IS_HIGHER_THAN_YOUR_MONEY,
        );
        send_manage_buy_window(world, client_id);
        return;
    }

    let title = world
        .objects
        .get_component::<PrivateBuyStore>(&owner)
        .map(|s| s.title.clone())
        .unwrap_or_default();
    world.objects.add_components(
        &owner,
        PrivateBuyStore {
            items,
            title: title.clone(),
        },
    );
    // `player.sitDown()` comes before the store type is set.
    crate::game_loop::character::sit_stand::sit_down(world, owner);
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&owner)
    {
        p.store_type = STORE_TYPE_BUY;
    }
    // Java `sitDown()` then broadcasts the type + the title.
    broadcast::broadcast_including_self(world, owner, &sp::msg_buy(owner, &title));
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
}

/// `RequestPrivateStoreQuitBuy` (0x9C).
pub(crate) fn handle_quit_buy(world: &mut World, client_id: u32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    close_buy_store(world, owner);
    crate::game_loop::character::sit_stand::stand_up(world, owner);
}

/// `SetPrivateStoreMsgBuy` (0x9D) / `SetPrivateStoreMsgSell` (0x97): name the
/// store. The title is kept on the component and re-broadcast.
pub(crate) fn handle_set_msg(world: &mut World, client_id: u32, body: &[u8], buy: bool) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let title = commons::network::PacketReader::new(body)
        .read_string()
        .unwrap_or_default();
    // Java `MAX_MSG_LENGTH = 29` — an over-long title punishes.
    if title.chars().count() > 29 {
        let store = if buy { "buy" } else { "sell" };
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            owner,
            &format!("Player {owner} tried to overflow private store {store} message"),
        );
        return;
    }
    if buy {
        if let Some(store) = world.objects.get_component_mut::<PrivateBuyStore>(&owner) {
            store.title = title.clone();
        }
        // `player.sendPacket(PrivateStoreMsgBuy)`: the owner's client only.
        send_to_client(world, client_id, sp::msg_buy(owner, &title));
    } else {
        if let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner) {
            store.title = title.clone();
        }
        send_to_client(world, client_id, sp::msg_sell(owner, &title));
    }
}

/// `SetPrivateStoreWholeMsg` (ex 0x47): the **package** store's title. Java
/// stores it on the sell list and echoes `ExPrivateStoreSetWholeMsg` to the
/// owner only (the broadcast to bystanders happens when the store opens).
pub(crate) fn handle_set_whole_msg(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let title = commons::network::PacketReader::new(body)
        .read_string()
        .unwrap_or_default();
    // Java's `MAX_MSG_LENGTH` overflow check punishes.
    if title.chars().count() > 29 {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            owner,
            &format!("Player {owner} tried to overflow private store whole message"),
        );
        return;
    }
    if let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner) {
        store.title = title.clone();
    } else {
        world.objects.add_components(
            &owner,
            PrivateStore {
                title: title.clone(),
                ..Default::default()
            },
        );
    }
    send_to_client(
        world,
        client_id,
        sp::ex_private_store_whole_msg(owner, &title),
    );
}

/// A customer clicked a buy-store owner: show them what is wanted. Java sends
/// only the lines the viewer can fill (`getAvailableItems(inventory)`).
pub(crate) fn open_seller_view(world: &mut World, client_id: u32, viewer: i32, owner: i32) {
    if world
        .objects
        .get_component::<crate::model::Player>(&owner)
        .map(|p| p.store_type)
        != Some(STORE_TYPE_BUY)
    {
        return;
    }
    let lines = wanted_lines(world, owner)
        .into_iter()
        .filter(|line| {
            world
                .objects
                .get_component::<Inventory>(&viewer)
                .is_some_and(|inv| {
                    inv.items().iter().any(|it| {
                        it.item_id == line.item.item_id
                            && inv.paperdoll_slot_of(it.object_id).is_none()
                    })
                })
        })
        .collect::<Vec<_>>();
    let packet = sp::list_buy(owner, inventory::adena(world, viewer), &lines);
    send_to_client(world, client_id, packet);
}

/// `RequestPrivateStoreSell` (0x9F): the customer hands items over and takes
/// the owner's adena. Items customer → owner, adena owner → customer; the
/// store closes once every line is filled.
pub(crate) fn handle_store_sell(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(seller) = player_of(world, client_id) else {
        return;
    };
    let Some(pkt) = cp::commerce::PrivateStoreItemList::read_store_sell(body) else {
        // `_items == null`.
        send_to_client(world, client_id, sp::action_failed());
        return;
    };
    // Java `RequestPrivateStoreSell`: nor sell into a buy-store.
    if crate::game_loop::items::cursed_weapon::is_cursed(world, seller) {
        return;
    }
    let owner = pkt.store_player;
    if owner == seller
        || world
            .objects
            .get_component::<crate::model::Player>(&owner)
            .map(|p| p.store_type)
            != Some(STORE_TYPE_BUY)
    {
        return;
    }
    // Java `isInsideRadius3D(storePlayer, INTERACTION_DISTANCE)`.
    if !crate::geo::distance::inside_radius_3d(
        world,
        seller,
        owner,
        crate::game_loop::combat::target::INTERACTION_DISTANCE,
    ) || crate::game_loop::helpers::instance_of(world, seller)
        != crate::game_loop::helpers::instance_of(world, owner)
    {
        return;
    }

    if !crate::game_loop::helpers::allow_transaction(world, seller) {
        crate::game_loop::helpers::send_message_to_player(
            world,
            seller,
            "Transactions are disabled for your Access Level.",
        );
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    // Match each offered line against a live wanted line + the seller's actual
    // holdings, and total what the owner owes.
    let mut sales: Vec<(i32, i32, i64, i64)> = Vec::new(); // (obj, item, count, price)
    let mut total: i64 = 0;
    for line in &pkt.items {
        let Some(store) = world.objects.get_component::<PrivateBuyStore>(&owner) else {
            return;
        };
        let Some(wanted) = store
            .items
            .iter()
            .find(|w| w.item_id == line.item_id && w.price == line.price)
        else {
            continue;
        };
        // Java `TradeList.privateStoreSell`: `if (!oldItem.isTradeable())
        // return null` — an untradable item can't be sold into a buy store
        // either, whatever the store advertises.
        if world
            .data
            .item_data
            .get(line.item_id)
            .is_some_and(|t| !t.is_tradable())
        {
            continue;
        }
        let held = world
            .objects
            .get_component::<Inventory>(&seller)
            .and_then(|inv| {
                inv.items()
                    .iter()
                    .find(|it| it.object_id == line.object_id && it.item_id == line.item_id)
                    .filter(|it| inv.paperdoll_slot_of(it.object_id).is_none())
                    // `isTradeable`'s transmog leg, per instance.
                    .filter(|it| {
                        world
                            .data
                            .item_data
                            .get(it.item_id)
                            .is_none_or(|t| !it.transmog_locked(t, world.cfg.transmog.enabled))
                    })
                    .map(|it| it.count)
            })
            .unwrap_or(0);
        let n = line.count.min(wanted.count).min(held);
        if n <= 0 {
            continue;
        }
        total = total.saturating_add(wanted.price * n);
        sales.push((line.object_id, line.item_id, n, wanted.price));
    }
    if sales.is_empty() {
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    // The owner may have spent their adena elsewhere since opening the store.
    if inventory::adena(world, owner) < total {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }

    for &(obj_id, item_id, n, price) in &sales {
        let Some(taken) = inventory::remove_inventory_item_change(world, seller, obj_id, n) else {
            continue;
        };
        let enchant = world
            .objects
            .get_component::<PrivateBuyStore>(&owner)
            .and_then(|s| s.items.iter().find(|w| w.item_id == item_id))
            .map(|w| w.enchant)
            .unwrap_or(0);
        inventory::give_transferred_item(world, owner, Some(&taken), item_id, n, enchant);
        send_trade_messages(world, owner, seller, item_id, n, true);
        send_to_player(
            world,
            owner,
            sp::ex_private_store_result(true, obj_id, n, &player_name_or_empty(world, seller)),
        );
        super::store_review::register_transaction(
            world,
            super::store_review::TRANSACTION_BUY,
            item_id,
            enchant,
            n,
            n * price,
        );
        if let Some(store) = world.objects.get_component_mut::<PrivateBuyStore>(&owner) {
            if let Some(w) = store.items.iter_mut().find(|w| w.item_id == item_id) {
                w.count -= n;
            }
            store.items.retain(|w| w.count > 0);
        }
    }
    // Adena owner → seller.
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&owner) {
        inv.remove_item(ADENA_ID, total);
    }
    inventory::add_inventory_item(world, seller, ADENA_ID, total);

    inventory::send_inventory_item_list(world, seller);
    inventory::send_inventory_item_list(world, owner);

    let empty = world
        .objects
        .get_component::<PrivateBuyStore>(&owner)
        .is_none_or(|s| s.items.is_empty());
    if empty {
        close_buy_store(world, owner);
    } else {
        open_seller_view(world, client_id, seller, owner);
    }
    // `RequestPrivateStoreSell`'s `onTransaction(storePlayer, …)`.
    super::offline_trade::on_transaction(world, owner);
}

/// Whether the object is a buy-store owner.
fn is_buy_store_owner(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::Player>(&oid)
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

/// `Player.getPrivateBuyStoreLimit()` — 5 lines for a Dwarf, 4 for everyone
/// else on this dist.
fn private_store_limit(world: &World, owner: i32) -> i32 {
    let dwarf = crate::game_loop::helpers::player_race(world, owner)
        .is_some_and(|r| r == crate::enums::Race::Dwarf);
    if dwarf {
        world.cfg.character.max_pvtstore_buy_slots_dwarf
    } else {
        world.cfg.character.max_pvtstore_buy_slots_other
    }
}

fn close_buy_store(world: &mut World, owner: i32) {
    world.objects.remove_component::<PrivateBuyStore>(&owner);
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&owner)
    {
        p.store_type = 0;
    }
    broadcast::broadcast_including_self(world, owner, &sp::msg_buy(owner, ""));
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
    super::offline_trade::on_store_type_cleared(world, owner);
}

/// Java `Player.canOpenPrivateStore` — the shared gate on every
/// `tryOpenPrivateXStore`. Its first half is the `Custom/PrivateStoreRange.ini`
/// spacing rule: nothing within 1000 units may have a **minimum shop distance**
/// that the owner is standing inside. Java gets that number from
/// `getMinShopDistance()`, which is `ShopMinRangeFromNpc` for any NPC and
/// `ShopMinRangeFromPlayer` for a player **only while seated** — i.e. one who
/// already has a store up — so the rule spaces shops apart rather than blocking
/// on any passer-by.
///
/// The second half is the state check, `isInsideZone(NO_STORE)` included: 18
/// zones on this dist forbid a shop outright, and Java answers that leg with
/// its own message before the generic refusal.
pub(crate) fn can_open_private_store(world: &World, client_id: u32, owner: i32) -> bool {
    // Java `!_isSellingBuffs` — a buff shop and an ordinary store are mutually
    // exclusive, and both ride the same `PACKAGE_SELL` store type.
    if super::sell_buffs::is_selling(world, owner) {
        return false;
    }
    let cfg = &world.cfg.custom_misc;
    if cfg.shop_min_range_from_npc > 0 || cfg.shop_min_range_from_player > 0 {
        let Some(pos) = maybe_position(world, owner) else {
            return false;
        };
        let too_close = |other: i32, min_distance: i32| {
            if min_distance <= 0 {
                return false;
            }
            crate::geo::distance::within_3d_xyz(
                world,
                other,
                pos.x,
                pos.y,
                pos.z,
                f64::from(min_distance),
            )
        };
        // Java sweeps `getVisibleObjectsInRange(this, Creature.class, 1000)`;
        // the port's equivalent neighbourhood is the 3×3×3 region block, the same
        // sweep the NPC AI uses for its own range queries.
        let Some(region) = region_cell_of(world, owner) else {
            return false;
        };
        let nearby_npcs = world.npcs_visible_from(region);
        for npc in nearby_npcs {
            if too_close(npc, cfg.shop_min_range_from_npc) {
                send_cannot_open_here(world, client_id);
                return false;
            }
        }
        for cs in world.clients.values() {
            let crate::session::ClientSession::InGame(s) = cs else {
                continue;
            };
            let other = s.player_object_id();
            // `Player.getMinShopDistance()` is non-zero only while seated.
            let seated = world
                .objects
                .get_component::<crate::model::Player>(&other)
                .is_some_and(|p| p.sitting);
            if other != owner && seated && too_close(other, cfg.shop_min_range_from_player) {
                send_cannot_open_here(world, client_id);
                return false;
            }
        }
    }
    // `isInsideZone(ZoneId.NO_STORE)`. Java's callers re-test the zone after a
    // refusal purely to pick the message; testing it here and sending the
    // message on the spot is the same behaviour with one lookup.
    if in_no_store_zone(world, owner) {
        send_cannot_open_here(world, client_id);
        return false;
    }
    world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&owner)
        .is_some_and(|v| !v.dead)
        && !world
            .objects
            .get_component::<crate::model::Player>(&owner)
            .is_some_and(crate::model::Player::is_mounted)
        && !crate::game_loop::olympiad::in_match(world, owner)
        && !world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&owner)
}

/// Java `isInsideZone(ZoneId.NO_STORE)` for a player, by position.
pub(crate) fn in_no_store_zone(world: &World, owner: i32) -> bool {
    maybe_position(world, owner)
        .is_some_and(|pos| world.data.zone_data.in_no_store_zone(pos.x, pos.y, pos.z))
}

fn send_cannot_open_here(world: &World, client_id: u32) {
    send_to_client(
        world,
        client_id,
        sp::system_message_with(sp::sm_ids::YOU_CANNOT_OPEN_A_PRIVATE_STORE_HERE, &[]),
    );
}

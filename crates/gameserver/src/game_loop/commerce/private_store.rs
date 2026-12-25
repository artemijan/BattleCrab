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
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{player_of, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::model::components::commerce::{PrivateStore, StoreItem};
use crate::model::inventory::{Inventory, ItemInstance};
use crate::network::client_packets as cp;
use crate::network::server_packets::{self as sp, StoreLine};
use crate::world::World;

const STORE_TYPE_SELL: u8 = 1;
/// Java `PrivateStoreType.SELL_MANAGE`: the sell manage window is open.
const STORE_TYPE_SELL_MANAGE: u8 = 2;
/// Java `PrivateStoreType.PACKAGE_SELL` — the whole list sells as one lot.
const STORE_TYPE_PACKAGE_SELL: u8 = 8;

/// Either kind of sell store (the buyer-facing paths accept both, like Java's
/// `RequestPrivateStoreBuy`).
fn is_sell_store(store_type: u8) -> bool {
    store_type == STORE_TYPE_SELL || store_type == STORE_TYPE_PACKAGE_SELL
}

fn instance(object_id: i32, item_id: i32, count: i64, enchant: i32) -> ItemInstance {
    ItemInstance::detached(object_id, item_id, count, enchant)
}

/// A sell row as Java's `TradeItem(Item)` shows it: the seller's instance,
/// attributes and all, at the row's count.
/// The store line's `TradeItem`: the live item at the listed count and
/// enchant, carrying the visual id the owner answers.
fn offered(world: &World, owner: i32, s: &StoreItem) -> ItemInstance {
    let item = world
        .objects
        .get_component::<Inventory>(&owner)
        .and_then(|inv| inv.by_object_id(s.object_id))
        .map_or_else(
            || instance(s.object_id, s.item_id, s.count, s.enchant),
            |live| ItemInstance {
                count: s.count,
                enchant_level: s.enchant,
                ..*live
            },
        );
    crate::game_loop::items::conditions::with_owner_visual(world, owner, item)
}

/// Java `Player.isInStoreMode()`: a private store (sell, buy, package sell or
/// manufacture) is open.
pub(crate) fn in_store_mode(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_some_and(|p| p.store_type != 0)
}

fn store_type(world: &World, owner: i32) -> u8 {
    world
        .objects
        .get_component::<crate::model::Player>(&owner)
        .map_or(0, |p| p.store_type)
}

/// Java `Player.setPrivateStoreType`: clearing it also ends an unattended
/// shop under `OfflineDisconnectFinished`.
fn set_store_type(world: &mut World, owner: i32, store_type: u8) {
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&owner)
    {
        p.store_type = store_type;
    }
    if store_type == 0 {
        super::offline_trade::on_store_type_cleared(world, owner);
    }
}

fn is_alike_dead(world: &World, owner: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&owner)
        .is_none_or(|v| v.dead)
}

/// `PrivateStoreManageListSell(1 and 2, player, packaged)`: the owner's
/// available items and the sell list.
fn send_manage_sell_window(world: &mut World, client_id: u32, owner: i32, packaged: bool) {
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

/// Java `TradeList.updateItems()` on the sell list: a line whose item left the
/// owner's inventory (or whose count fell under 1) is dropped, and a line
/// counting more than the item now holds is cut down to it. `removeItem`
/// refuses on a locked list, so there only the cut applies.
fn update_sell_items(world: &mut World, owner: i32) {
    let held: Vec<Option<i64>> = {
        let Some(store) = world.objects.get_component::<PrivateStore>(&owner) else {
            return;
        };
        let inv = world.objects.get_component::<Inventory>(&owner);
        store
            .items
            .iter()
            .map(|s| {
                inv.and_then(|inv| inv.by_object_id(s.object_id))
                    .map(|it| it.count)
            })
            .collect()
    };
    let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner) else {
        return;
    };
    let locked = store.locked;
    let mut held = held.into_iter();
    store.items.retain_mut(|s| match held.next().flatten() {
        Some(count) if s.count >= 1 => {
            if count < s.count {
                s.count = count;
            }
            true
        }
        _ => locked,
    });
}

/// The `PrivateStore` user action (`PrivateStoreType.findById(optionId)`):
/// a store of the same kind closes (a sell list is cleared), the owner
/// stands, and the matching manage window opens.
pub(crate) fn handle_store_action(world: &mut World, client_id: u32, option: i32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    if !matches!(option, 0..=5 | 8 | 9) {
        tracing::warn!("Incorrect private store type: {option}");
        return;
    }
    if !can_open_private_store(world, client_id, owner) {
        if in_no_store_zone(world, owner) {
            send_cannot_open_here(world, client_id);
        }
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    let current = store_type(world, owner);
    match option {
        1 | 2 | 8 if matches!(current, 1 | 2 | 8) => {
            set_store_type(world, owner, 0);
            if let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner) {
                store.items.clear();
                store.locked = false;
            }
        }
        3 | 4 if matches!(current, 3 | 4) => set_store_type(world, owner, 0),
        5 => {
            set_store_type(world, owner, 0);
            crate::game_loop::character::player_info::broadcast_user_info(world, owner);
        }
        _ => {}
    }
    if store_type(world, owner) != 0 {
        return;
    }
    if crate::game_loop::character::sit_stand::is_sitting(world, owner) {
        crate::game_loop::character::sit_stand::stand_up(world, owner);
    }
    match option {
        1 | 2 | 8 => {
            set_store_type(world, owner, STORE_TYPE_SELL_MANAGE);
            send_manage_sell_window(world, client_id, owner, option == 8);
        }
        3 | 4 => {
            set_store_type(world, owner, STORE_TYPE_BUY_MANAGE);
            send_manage_buy_window(world, client_id);
        }
        5 => super::crafting::send_manage_list(world, client_id, owner, true),
        _ => {}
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

/// `Player.getPrivateSellStoreLimit()`: `MaxPvtStoreSellSlots*` plus the
/// `TRADE_SELL` stat (Expand Trade).
pub(crate) fn sell_store_limit(world: &World, owner: i32) -> i32 {
    store_limit(world, owner, true)
}

/// `Player.getPrivateBuyStoreLimit()`: `MaxPvtStoreBuySlots*` plus the
/// `TRADE_BUY` stat.
pub(crate) fn buy_store_limit(world: &World, owner: i32) -> i32 {
    store_limit(world, owner, false)
}

fn store_limit(world: &World, owner: i32, sell: bool) -> i32 {
    let dwarf = crate::game_loop::helpers::player_race(world, owner)
        .is_some_and(|r| r == crate::enums::Race::Dwarf);
    let cfg = &world.cfg.character;
    let (stat, base) = match (sell, dwarf) {
        (true, true) => (
            crate::model::stats::Stat::TradeSell,
            cfg.max_pvtstore_sell_slots_dwarf,
        ),
        (true, false) => (
            crate::model::stats::Stat::TradeSell,
            cfg.max_pvtstore_sell_slots_other,
        ),
        (false, true) => (
            crate::model::stats::Stat::TradeBuy,
            cfg.max_pvtstore_buy_slots_dwarf,
        ),
        (false, false) => (
            crate::model::stats::Stat::TradeBuy,
            cfg.max_pvtstore_buy_slots_other,
        ),
    };
    let bonus = world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&owner)
        .map_or(0, |m| {
            crate::model::stat_finalize::finalize(m, stat, 0.0) as i32
        });
    base + bonus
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

/// Java's store close (`RequestPrivateStoreQuitSell` / `QuitBuy`, a hit
/// taken in store mode): no store type, stand up, `broadcastUserInfo`. The
/// lists stay, as Java's `TradeList`s do.
pub(crate) fn quit_store(world: &mut World, owner: i32) {
    set_store_type(world, owner, 0);
    crate::game_loop::character::sit_stand::stand_up(world, owner);
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
}

/// `RequestPrivateStoreQuitSell` (0x96).
pub(crate) fn handle_quit(world: &mut World, client_id: u32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    quit_store(world, owner);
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

/// The opening `RequestPrivateStoreBuy` and `RequestPrivateStoreSell` share:
/// the malformed list, the event registration, the flood message, then the
/// store owner in `INTERACTION_DISTANCE` and the same instance. `None` means
/// refused.
fn store_request_opening(
    world: &mut World,
    client_id: u32,
    customer: i32,
    store_player: i32,
    lines: Option<usize>,
    flood_text: &str,
) -> bool {
    if lines.is_none_or(|n| n > world.cfg.character.max_item_in_packet().max(0) as usize) {
        send_to_client(world, client_id, sp::action_failed());
        return false;
    }
    if world
        .objects
        .get_component::<crate::model::Player>(&customer)
        .is_some_and(|p| p.is_registered_on_event())
    {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "You cannot open a private store while participating in an event.",
        );
        return false;
    }
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::Transaction,
    ) {
        crate::game_loop::helpers::send_message(world, client_id, flood_text);
        return false;
    }
    world
        .objects
        .has_component::<crate::model::Player>(&store_player)
        && crate::game_loop::space::distance::within_3d(
            world,
            customer,
            store_player,
            crate::game_loop::combat::target::INTERACTION_DISTANCE,
        )
        && crate::game_loop::helpers::instance_of(world, customer)
            == crate::game_loop::helpers::instance_of(world, store_player)
}

/// The access-level refusal both store requests end their checks with.
fn refuse_without_transactions(world: &mut World, client_id: u32, customer: i32) -> bool {
    if crate::game_loop::helpers::allows_transaction(world, customer) {
        return false;
    }
    crate::game_loop::helpers::send_message(
        world,
        client_id,
        "Transactions are disabled for your Access Level.",
    );
    send_to_client(world, client_id, sp::action_failed());
    true
}

/// The store-purchase messages (`TradeList.privateStoreBuy` /
/// `privateStoreSell`): "C1 purchased" to `seller_side`, "You have purchased
/// from C1" to `buyer_side`, with the count for a stackable item.
fn send_purchase_messages(
    world: &World,
    buyer_side: i32,
    seller_side: i32,
    item_id: i32,
    count: i64,
) {
    let buyer_name = crate::game_loop::helpers::player_name_or_empty(world, buyer_side);
    let seller_name = crate::game_loop::helpers::player_name_or_empty(world, seller_side);
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    let (to_seller, to_buyer) = if stackable {
        (
            sp::system_message_with(
                sp::sm_ids::C1_PURCHASED_S3_S2_S,
                &[
                    sp::SmParam::Text(buyer_name),
                    sp::SmParam::ItemName(item_id),
                    sp::SmParam::Long(count),
                ],
            ),
            sp::system_message_with(
                sp::sm_ids::YOU_HAVE_PURCHASED_S3_S2_S_FROM_C1,
                &[
                    sp::SmParam::Text(seller_name),
                    sp::SmParam::ItemName(item_id),
                    sp::SmParam::Long(count),
                ],
            ),
        )
    } else {
        (
            sp::system_message_with(
                sp::sm_ids::C1_PURCHASED_S2,
                &[
                    sp::SmParam::Text(buyer_name),
                    sp::SmParam::ItemName(item_id),
                ],
            ),
            sp::system_message_with(
                sp::sm_ids::YOU_HAVE_PURCHASED_S2_FROM_C1,
                &[
                    sp::SmParam::Text(seller_name),
                    sp::SmParam::ItemName(item_id),
                ],
            ),
        )
    };
    crate::game_loop::helpers::send_to_player(world, seller_side, to_seller);
    crate::game_loop::helpers::send_to_player(world, buyer_side, to_buyer);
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
        .get_component::<crate::model::Player>(&seller)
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
    super::offline_trade::on_transaction(world, seller);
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

/// What both store requests do once a store's list is empty: Java
/// `setPrivateStoreType(NONE)` (which also ends an unattended shop under
/// `OfflineDisconnectFinished`) and `broadcastUserInfo`.
fn store_sold_out(world: &mut World, owner: i32) {
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&owner)
    {
        p.store_type = 0;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
    super::offline_trade::on_store_type_cleared(world, owner);
}

// --- helpers ---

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
        .get_component::<crate::model::Player>(&oid)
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

use crate::game_loop::space::position::region_cell_of;
use crate::model::components::commerce::{PrivateBuyStore, WantedItem};

const STORE_TYPE_BUY: u8 = 3;
const STORE_TYPE_BUY_MANAGE: u8 = 4;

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
fn send_manage_buy_window(world: &mut World, client_id: u32) {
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

/// `SetPrivateStoreMsgBuy` (0x9D) / `SetPrivateStoreMsgSell` (0x97): name the
/// store. Java's `TradeList.setTitle` always stores — the client sends the
/// title before the first list of a session — and `PrivateStoreMsgSell`/`Buy`
/// is echoed to the owner only (bystanders get it when the store opens).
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
        } else {
            world.objects.add_components(
                &owner,
                PrivateBuyStore {
                    title: title.clone(),
                    ..Default::default()
                },
            );
        }
        send_to_client(world, client_id, sp::msg_buy(owner, &title));
    } else {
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
        send_to_client(world, client_id, sp::msg_sell(owner, &title));
    }
}

/// `Player.sendInfo`'s store half: the title of `owner`'s open store, as the
/// packet a player who has just come into view gets after its `CharInfo`
/// (`PrivateStoreMsgSell`, `ExPrivateStoreSetWholeMsg`, `PrivateStoreMsgBuy`
/// or `RecipeShopMsg` by store type). `None` without an open store.
pub(crate) fn store_msg_for_viewer(world: &World, owner: i32) -> Option<Vec<u8>> {
    use crate::model::components::commerce::ManufactureStore;
    let store_type = world
        .objects
        .get_component::<crate::model::Player>(&owner)?
        .store_type;
    let title = |store: Option<&PrivateStore>| store.map(|s| s.title.clone()).unwrap_or_default();
    match store_type {
        STORE_TYPE_SELL => Some(sp::msg_sell(
            owner,
            &title(world.objects.get_component::<PrivateStore>(&owner)),
        )),
        STORE_TYPE_PACKAGE_SELL => Some(sp::ex_private_store_whole_msg(
            owner,
            &title(world.objects.get_component::<PrivateStore>(&owner)),
        )),
        STORE_TYPE_BUY => Some(sp::msg_buy(
            owner,
            &world
                .objects
                .get_component::<PrivateBuyStore>(&owner)
                .map(|s| s.title.clone())
                .unwrap_or_default(),
        )),
        crate::game_loop::commerce::crafting::STORE_TYPE_MANUFACTURE => Some(sp::recipe_shop_msg(
            owner,
            &world
                .objects
                .get_component::<ManufactureStore>(&owner)
                .map(|s| s.title.clone())
                .unwrap_or_default(),
        )),
        _ => None,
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

/// A customer clicked a buy-store owner: show them what is wanted — Java
/// `PrivateStoreListBuy(viewer, owner)`. Every wanted line goes out, in list
/// order, so the slot the client sends back indexes the full list;
/// `PlayerInventory.adjustAvailableItem` only fills in the viewer's side of
/// each line.
pub(crate) fn open_seller_view(world: &mut World, client_id: u32, viewer: i32, owner: i32) {
    if world
        .objects
        .get_component::<crate::model::Player>(&owner)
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
        .get_component::<crate::model::Player>(&owner)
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
    super::offline_trade::on_transaction(world, owner);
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
/// zones on this dist forbid a shop outright. The callers answer that leg
/// with its own message before the `ActionFailed`.
pub(crate) fn can_open_private_store(world: &World, client_id: u32, owner: i32) -> bool {
    // Java `!_isSellingBuffs` — a buff shop and an ordinary store are mutually
    // exclusive, and both ride the same `PACKAGE_SELL` store type.
    if super::sell_buffs::is_selling(world, owner) {
        return false;
    }
    let cfg = &world.cfg.custom_misc;
    if cfg.shop_min_range_from_npc > 0 || cfg.shop_min_range_from_player > 0 {
        if maybe_position(world, owner).is_none() {
            return false;
        }
        // `LocationUtil.checkIfInRange(minShopDistance, this, creature,
        // true)`: the same instance, and the 3D distance within the range
        // widened by both collision radii.
        let owner_instance = crate::game_loop::helpers::instance_of(world, owner);
        let too_close = |other: i32, min_distance: i32| {
            if min_distance <= 0 {
                return false;
            }
            crate::game_loop::helpers::instance_of(world, other) == owner_instance
                && crate::game_loop::space::distance::within_3d_collision(
                    world,
                    owner,
                    other,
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
    // `isInsideZone(ZoneId.NO_STORE)`: the callers send its message.
    !in_no_store_zone(world, owner)
        && !is_alike_dead(world, owner)
        && !world
            .objects
            .get_component::<crate::model::Player>(&owner)
            .is_some_and(crate::model::Player::is_mounted)
        && !world.olympiad.in_mode.contains(&owner)
        && !world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&owner)
}

/// Java `isInsideZone(ZoneId.NO_STORE)` for a player, by position — a
/// `JailZone` hands it out too while `JailDisableTransaction` is on. A
/// `PeaceZone` with `allowStore = false` (the six Seven Signs peace zones)
/// gives it in `onEnter`, which under `PeaceZoneMode = 1` returns first for
/// a siege participant: they may open a shop there.
pub(crate) fn in_no_store_zone(world: &World, owner: i32) -> bool {
    use crate::data::zone_data::ZoneKind;
    maybe_position(world, owner).is_some_and(|pos| {
        let zones = &world.data.zone_data;
        let peace_exempt = world.cfg.general.peace_zone_mode == 1
            && crate::game_loop::combat::pvp::has_siege_state(world, owner);
        zones.zones_at(pos.x, pos.y, pos.z).any(|zn| {
            zn.kind == ZoneKind::NoStore
                || (zn.kind == ZoneKind::Peace && zn.rules.no_store && !peace_exempt)
        }) || (world.cfg.general.jail_disable_transaction
            && zones.in_jail_zone(pos.x, pos.y, pos.z))
    })
}

fn send_cannot_open_here(world: &World, client_id: u32) {
    send_to_client(
        world,
        client_id,
        sp::system_message_with(sp::sm_ids::YOU_CANNOT_OPEN_A_PRIVATE_STORE_HERE, &[]),
    );
}

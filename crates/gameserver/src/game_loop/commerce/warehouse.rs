//! Warehouse windows (`PrivateWarehouse`/`ClanWarehouse` bypass +
//! `SendWareHouse*List`): open the deposit/withdraw windows and move items
//! between the player's [`Inventory`] and the active [`Warehouse`].
//!
//! Two warehouses share this code, distinguished by the player's
//! [`ActiveWarehouse`] (set by the bypass, since the client packets carry no
//! type): the personal warehouse is a `Warehouse` component on the player; the
//! clan warehouse lives on [`Clan`](data::model::clan::Clan) in `world.clans`
//! and is shared by every online member. Both persist — the personal one via
//! `net::build_save_data`, the clan one via [`persist_clan_warehouse`] on every
//! change.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{player_of, send_sm_bare_to_client};
use crate::game_loop::items::delivery::{self, Container};
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::components::commerce::ActiveWarehouse;
use data::model::inventory::{
    Freight, FreightPreview, Inventory, ItemInstance, PendingFreightSend, Warehouse,
};
use network::client_packets as cp;
use network::server_packets as sp;

// Java `SystemMessageId`s the warehouse bypasses answer with. `sm_ids` does
// not carry them yet, so they are kept here under Java's names and ids.
use network::server_packets::sm_ids::ONLY_CLANS_OF_CLAN_LEVEL_1_OR_ABOVE_CAN_USE_A_CLAN_WAREHOUSE;
use network::server_packets::sm_ids::YOU_DO_NOT_HAVE_THE_RIGHT_TO_USE_THE_CLAN_WAREHOUSE;
use network::server_packets::sm_ids::YOU_HAVE_NOT_DEPOSITED_ANY_ITEMS_IN_YOUR_WAREHOUSE;

/// The container the player's [`ActiveWarehouse`] currently points at — the
/// personal warehouse (a player component), the shared clan warehouse (in
/// `world.clans`), or the freight (another player component).
#[derive(Clone, Copy, PartialEq, Eq)]
enum WhTarget {
    Private,
    Clan(i32),
    Freight,
}

/// Resolve the active-warehouse target. A `Clan` selection with no (valid) clan
/// falls back to the personal warehouse.
fn target(world: &World, player_oid: i32) -> WhTarget {
    match world
        .objects
        .get_component::<ActiveWarehouse>(&player_oid)
        .copied()
        .unwrap_or_default()
    {
        ActiveWarehouse::Private => WhTarget::Private,
        ActiveWarehouse::Freight => WhTarget::Freight,
        ActiveWarehouse::Clan => world
            .objects
            .get_component::<Player>(&player_oid)
            .map(|p| p.clan_id)
            .filter(|&c| c != 0 && world.clans.contains_key(&c))
            .map(WhTarget::Clan)
            .unwrap_or(WhTarget::Private),
    }
}

/// Read-only view of the target container's inner item list.
fn container_ref(world: &World, player_oid: i32, target: WhTarget) -> Option<&Inventory> {
    match target {
        WhTarget::Private => world
            .objects
            .get_component::<Warehouse>(&player_oid)
            .map(|w| &w.0),
        WhTarget::Clan(clan_id) => world.clans.get(&clan_id).map(|c| &c.warehouse.0),
        WhTarget::Freight => world
            .objects
            .get_component::<Freight>(&player_oid)
            .map(|f| &f.0),
    }
}

/// `whType` in the list packets (Java: `PRIVATE=1`, `CLAN=2`, `FREIGHT=1`).
fn wh_type(target: WhTarget) -> i16 {
    match target {
        WhTarget::Clan(_) => sp::WH_TYPE_CLAN,
        WhTarget::Private | WhTarget::Freight => sp::WH_TYPE_PRIVATE,
    }
}

/// Mark the player's active warehouse (the bypass sets this before opening a
/// window; the deposit/withdraw handlers read it).
pub(crate) fn set_active(world: &mut World, player_oid: i32, active: ActiveWarehouse) {
    world.objects.add_components(&player_oid, active);
}

/// `ClanWarehouse` bypass (`depositc`/`withdrawc`): gate on clan membership
/// and clan level ≥ 1, each refusal with its message, then set the active
/// warehouse to the clan one and open the window. `player_oid` doubles as the
/// char id (persistent object ids).
///
/// Opening the withdraw window asks only for `ACCESS_WAREHOUSE`
/// (`player.hasAccess`, which the leader always passes): a member holding it
/// may **view** the clan warehouse. Who may actually take items out is
/// `SendWareHouseWithDrawList`'s question ([`handle_withdraw`]): with
/// `AltMembersCanWithdrawFromClanWH` **on** the same privilege, with it
/// **off** — which is what this dist ships — only the clan leader.
pub(crate) fn open_clan(world: &mut World, client_id: u32, player_oid: i32, withdraw: bool) {
    let Some(player) = world.objects.get_component::<Player>(&player_oid) else {
        return;
    };
    let clan_id = player.clan_id;
    let privs = player.clan_privs;
    let Some(clan) = world.clans.get(&clan_id).filter(|_| clan_id != 0) else {
        // `clan == null`.
        send_sm_bare_to_client(
            world,
            client_id,
            YOU_DO_NOT_HAVE_THE_RIGHT_TO_USE_THE_CLAN_WAREHOUSE,
        );
        return;
    };
    if clan.level == 0 {
        send_sm_bare_to_client(
            world,
            client_id,
            ONLY_CLANS_OF_CLAN_LEVEL_1_OR_ABOVE_CAN_USE_A_CLAN_WAREHOUSE,
        );
        return;
    }
    if withdraw && !clan.has_privilege(player_oid, privs, data::model::clan::CL_VIEW_WAREHOUSE) {
        send_sm_bare_to_client(
            world,
            client_id,
            YOU_DO_NOT_HAVE_THE_RIGHT_TO_USE_THE_CLAN_WAREHOUSE,
        );
        return;
    }
    set_active(world, player_oid, ActiveWarehouse::Clan);
    if withdraw {
        open_withdraw_window(world, client_id);
    } else {
        open_deposit_window(world, client_id);
    }
}

/// `DepositP`/`DepositC` — show the deposit window (the inventory items that
/// can go in).
pub(crate) fn open_deposit_window(world: &mut World, client_id: u32) {
    // Java's warehouse bypass handlers call `setInventoryBlockingStatus(true)`
    // before showing the window, same reason as the merchant list.
    if let Some(oid) = world.player_oid(client_id) {
        inventory::block_inventory(world, oid);
    }
    let Some(player_oid) = player_of(world, client_id) else {
        return;
    };
    let tgt = target(world, player_oid);
    let Some(inv) = world.objects.get_component::<Inventory>(&player_oid) else {
        return;
    };
    // Java `getAvailableItems(true, isPrivate, false)` (`Item.isAvailable`
    // over the unequipped items), then `isDepositable(isPrivate)`.
    let private = tgt == WhTarget::Private;
    let items: Vec<(&ItemInstance, &data::item_data::template::ItemTemplate)> = inv
        .unequipped_with_templates(&world.data.item_data)
        .filter(|(it, t)| {
            crate::game_loop::items::item_lock::in_available_items(
                world, player_oid, it, t, true, private,
            ) && t.is_depositable(private)
        })
        .collect();
    let adena = inventory::adena(world, player_oid);
    let unavailable = crate::game_loop::items::conditions::owner_rows(
        world,
        player_oid,
        items.iter().map(|(it, _)| *it),
    );
    let packets = [1, 2].map(|send_type| {
        sp::warehouse_deposit_list(send_type, wh_type(tgt), adena, &items, &unavailable)
    });
    for packet in packets {
        send_to_client(world, client_id, packet);
    }
}

/// `WithdrawP`/`WithdrawC`/`package_withdraw` — show the withdraw window (the
/// active container's contents).
pub(crate) fn open_withdraw_window(world: &mut World, client_id: u32) {
    // `if (player.getActiveWarehouse().getSize() == 0)`: all three bypasses
    // (`PrivateWarehouse`, `ClanWarehouse`, `Freight`) answer an empty
    // container with the message and open nothing.
    if let Some(oid) = world.player_oid(client_id) {
        let tgt = target(world, oid);
        if container_ref(world, oid, tgt).is_none_or(|c| c.items().is_empty()) {
            send_sm_bare_to_client(
                world,
                client_id,
                YOU_HAVE_NOT_DEPOSITED_ANY_ITEMS_IN_YOUR_WAREHOUSE,
            );
            return;
        }
    }
    // Java's warehouse bypass handlers call `setInventoryBlockingStatus(true)`
    // before showing the window, same reason as the merchant list.
    if let Some(oid) = world.player_oid(client_id) {
        inventory::block_inventory(world, oid);
    }
    let Some(player_oid) = player_of(world, client_id) else {
        return;
    };
    let tgt = target(world, player_oid);
    let inv_size = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map(|i| i.items().len())
        .unwrap_or(0) as i32;
    let Some(container) = container_ref(world, player_oid, tgt) else {
        return;
    };
    let items: Vec<(&ItemInstance, &data::item_data::template::ItemTemplate)> = container
        .items()
        .iter()
        .filter_map(|it| world.data.item_data.get(it.item_id).map(|t| (it, t)))
        .collect();
    let adena = inventory::adena(world, player_oid);
    // `writeItem(Item)` asks the item's owner (`asPlayer()`): the player for
    // their own warehouse and freight, nobody for a clan's (its owner id is
    // the clan's).
    let rows = match tgt {
        WhTarget::Clan(_) => network::enter_world::OwnerRows::default(),
        WhTarget::Private | WhTarget::Freight => crate::game_loop::items::conditions::owner_rows(
            world,
            player_oid,
            items.iter().map(|(it, _)| *it),
        ),
    };
    let packets = [1, 2].map(|send_type| {
        sp::warehouse_withdrawal_list(send_type, wh_type(tgt), adena, inv_size, &items, &rows)
    });
    for packet in packets {
        send_to_client(world, client_id, packet);
    }
}

/// `Freight` bypass (`package_withdraw`): set the active warehouse to the
/// player's freight and open the withdraw window (Java `Freight.useBypass`,
/// the withdraw half). The send half — `package_deposit` → `PackageToList` →
/// `RequestPackageSend`, which needs the account's character list and writes to
/// a possibly-offline recipient's freight — is not yet wired.
pub(crate) fn open_freight_withdraw(world: &mut World, client_id: u32) {
    let Some(player_oid) = player_of(world, client_id) else {
        return;
    };
    set_active(world, player_oid, ActiveWarehouse::Freight);
    open_withdraw_window(world, client_id);
}

/// The opening every warehouse transfer shares, in Java's order: the
/// `Transaction` flood protector (charged here, since a refusal answers with
/// `flood_text`), an active warehouse, the warehouse keeper (the last folk
/// NPC, a warehouse within reach, unless GM), and the access level for any
/// warehouse but the private one. Returns the target and whether it is the
/// private warehouse (Java `warehouse instanceof PlayerWarehouse`).
fn warehouse_opening(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    flood_text: &str,
) -> Option<(WhTarget, bool)> {
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        data::config::flood_protector::FloodAction::Transaction,
    ) {
        crate::game_loop::helpers::send_message(world, client_id, flood_text);
        return None;
    }
    if !world.objects.has_component::<ActiveWarehouse>(&player_oid) {
        return None;
    }
    // `((manager == null) || !manager.isWarehouse() ||
    // !manager.canInteract(player)) && !player.isGM()`.
    let manager_ok = world
        .objects
        .get_component::<data::model::components::player::LastFolkNpc>(&player_oid)
        .is_some_and(|&data::model::components::player::LastFolkNpc(npc)| {
            crate::game_loop::npc::npc_template(world, npc)
                .is_some_and(|t| t.type_name == "Warehouse" || t.type_name == "FortManager")
                && crate::game_loop::combat::target::attackable::can_interact(
                    world, player_oid, npc,
                )
        });
    if !manager_ok && !crate::game_loop::helpers::is_gm(world, player_oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_FAILED_AT_SENDING_THE_PACKAGE_BECAUSE_YOU_ARE_TOO_FAR_FROM_THE_WAREHOUSE,
        );
        return None;
    }
    let tgt = target(world, player_oid);
    let private = tgt == WhTarget::Private;
    if !private && !crate::game_loop::helpers::allows_transaction(world, player_oid) {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "Transactions are disabled for your Access Level.",
        );
        return None;
    }
    Some((tgt, private))
}

/// `!ALT_GAME_KARMA_PLAYER_CAN_USE_WAREHOUSE && (player.getReputation() < 0)`.
fn karma_refused(world: &World, player_oid: i32) -> bool {
    !world.cfg.character.alt_karma_player_can_use_warehouse
        && world
            .objects
            .get_component::<Player>(&player_oid)
            .is_some_and(|p| p.reputation < 0)
}

/// Java `Item.isDepositable(isPrivateWareHouse)`: the template allows it, it
/// is not worn, and outside the private warehouse it must be tradeable and
/// not a shadow item (`_mana >= 0`).
fn is_depositable(world: &World, player_oid: i32, item: &ItemInstance, private: bool) -> bool {
    let Some(t) = world.data.item_data.get(item.item_id) else {
        return false;
    };
    let equipped = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .is_some_and(|inv| inv.paperdoll_slot_of(item.object_id).is_some());
    t.trade_flags.depositable
        && !equipped
        && (private
            || (crate::game_loop::items::item_lock::is_tradeable(world, item, t)
                && item.mana_left < 0))
}

/// `SendWareHouseDepositList` (0x3B): move the named items inventory → warehouse.
pub(crate) fn handle_deposit(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::WarehouseItemList::read(body) else {
        return;
    };
    // The rest of `readImpl`: `size > MAX_ITEM_IN_PACKET`, or a line with a
    // count below 1, leaves `_items` null.
    if pkt.items.len() > world.cfg.character.max_item_in_packet().max(0) as usize
        || pkt.items.iter().any(|&(_, count)| count < 1)
    {
        return;
    }
    let Some(player_oid) = player_of(world, client_id) else {
        return;
    };
    let Some((tgt, private)) = warehouse_opening(
        world,
        client_id,
        player_oid,
        "You are depositing items too fast.",
    ) else {
        return;
    };
    // `player.hasItemRequest()` — depositing while an enchant, attribute or
    // appearance window is open is the classic scroll-duplication exploit
    // and punishes.
    if crate::game_loop::helpers::has_item_request(world, player_oid) {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player_oid,
            &format!("Player {player_oid} tried to use enchant Exploit!"),
        );
        return;
    }
    if karma_refused(world, player_oid) {
        return;
    }
    // The fee: 30 adena per line ("Freight price from config or normal price
    // per item slot (30)"), payable from adena that is not being deposited.
    let fee = pkt.items.len() as i64 * 30;
    let mut current_adena = inventory::adena(world, player_oid);
    // Java's "Item Max Limit Check": count the slots this deposit needs — one
    // per unit for a non-stackable, one for a stackable the warehouse doesn't
    // hold yet — against the active container's cap, refusing the whole list
    // with SM 1036.
    let mut slots: i64 = 0;
    for &(obj_id, count) in &pkt.items {
        // `checkItemManipulation(objectId, count, "deposit")`: one bad line
        // drops the whole list.
        let Some(item) = crate::game_loop::items::item_lock::check_item_manipulation(
            world, player_oid, obj_id, count,
        ) else {
            return;
        };
        if item.item_id == ADENA_ID {
            current_adena -= count;
        }
        let stackable = world
            .data
            .item_data
            .get(item.item_id)
            .is_some_and(|t| t.is_stackable);
        if !stackable {
            slots += count;
        } else if container_ref(world, player_oid, tgt)
            .is_none_or(|c| !c.items().iter().any(|i| i.item_id == item.item_id))
        {
            slots += 1;
        }
    }
    let limit = warehouse_limit(world, player_oid, tgt);
    let used = container_ref(world, player_oid, tgt).map_or(0, |c| c.items().len()) as i64;
    if used + slots > i64::from(limit) {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
        );
        return;
    }
    if current_adena < fee {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
    // `player.getActiveTradeList() != null` returns. Java asks only after
    // taking the fee, keeping it for nothing (F128); the port asks first.
    if world
        .objects
        .has_component::<data::model::components::commerce::Trade>(&player_oid)
    {
        return;
    }
    // Java bug, fixed: Java takes the whole fee here and then skips the
    // lines that are not depositable or not available, keeping their 30
    // adena each. The fee is taken after the loop, for the lines that moved;
    // the check above has already kept that much adena out of the deposit.
    let mut moved_lines: i64 = 0;
    for (obj_id, count) in pkt.items {
        let Some(item) = crate::game_loop::items::item_lock::check_item_manipulation(
            world, player_oid, obj_id, count,
        ) else {
            break;
        };
        let available = world.data.item_data.get(item.item_id).is_some_and(|t| {
            crate::game_loop::items::item_lock::is_available(
                world, player_oid, &item, t, true, private,
            )
        });
        if !is_depositable(world, player_oid, &item, private) || !available {
            continue;
        }
        if transfer(world, player_oid, obj_id, count, true) {
            moved_lines += 1;
        }
    }
    if moved_lines > 0 {
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player_oid) {
            inv.remove_item(ADENA_ID, moved_lines * 30);
        }
        persist_target(world, player_oid, true);
    }
    inventory::send_inventory_item_list(world, player_oid);
}

/// The active container's slot cap: the private warehouse finalizes the
/// dwarf/non-dwarf base through `Stat::StoragePrivate` (Expand Warehouse);
/// clan warehouse and freight carry their config/Java constants (matching
/// `ex_storage_max_count`'s reporting).
fn warehouse_limit(world: &World, player_oid: i32, tgt: WhTarget) -> i32 {
    match tgt {
        WhTarget::Clan(_) => world.cfg.character.warehouse_slots_clan,
        WhTarget::Freight => 200,
        WhTarget::Private => {
            let (race, mods) = (
                world
                    .objects
                    .get_component::<Player>(&player_oid)
                    .map_or(0, |p| p.race),
                world
                    .objects
                    .get_component::<data::model::components::stats::StatModifiers>(&player_oid),
            );
            let base = if race == data::enums::Race::Dwarf as i32 {
                world.cfg.character.warehouse_slots_dwarf
            } else {
                world.cfg.character.warehouse_slots_no_dwarf
            };
            mods.map_or(base, |m| {
                data::model::stat_finalize::finalize(
                    m,
                    data::model::stats::Stat::StoragePrivate,
                    f64::from(base),
                ) as i32
            })
        }
    }
}

/// `SendWareHouseWithDrawList` (0x3C): move the named items warehouse → inventory.
pub(crate) fn handle_withdraw(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::WarehouseItemList::read(body) else {
        return;
    };
    if pkt.items.len() > world.cfg.character.max_item_in_packet().max(0) as usize {
        return;
    }
    let Some(player_oid) = player_of(world, client_id) else {
        return;
    };
    let Some((tgt, _private)) = warehouse_opening(
        world,
        client_id,
        player_oid,
        "You are withdrawing items too fast.",
    ) else {
        return;
    };
    if karma_refused(world, player_oid) {
        return;
    }
    // The clan warehouse: with `AltMembersCanWithdrawFromClanWH` the
    // warehouse privilege (a silent refusal), else the leader only.
    if let WhTarget::Clan(clan_id) = tgt {
        let privs = world
            .objects
            .get_component::<Player>(&player_oid)
            .map_or(0, |p| p.clan_privs);
        let Some(clan) = world.clans.get(&clan_id) else {
            return;
        };
        if world.cfg.character.alt_members_can_withdraw_from_clan_wh {
            if !clan.has_privilege(player_oid, privs, data::model::clan::CL_VIEW_WAREHOUSE) {
                return;
            }
        } else if clan.leader_id != player_oid {
            send_sm_bare_to_client(
                world,
                client_id,
                sp::sm_ids::ITEMS_LEFT_AT_THE_CLAN_HALL_WAREHOUSE_CAN_ONLY_BE_RETRIEVED_BY_THE_CLAN_LEADER_DO_YOU_WANT_TO_CONTINUE,
            );
            return;
        }
    }
    // Java's first pass: every requested line must exist in the warehouse with
    // enough count — a miss punishes and drops the whole batch — while the
    // weight and the slots it needs add up.
    let mut weight: i64 = 0;
    let mut slots: i64 = 0;
    for &(obj_id, count) in &pkt.items {
        let Some(item) = container_ref(world, player_oid, tgt)
            .and_then(|c| c.by_object_id(obj_id))
            .filter(|it| it.count >= count)
            .copied()
        else {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player_oid,
                &format!("Player {player_oid} tried to withdraw non-existent item from warehouse."),
            );
            return;
        };
        weight += count
            * world
                .data
                .item_data
                .get(item.item_id)
                .map_or(0, |t| i64::from(t.weight));
        slots +=
            crate::game_loop::stats::weight::slots_needed(world, player_oid, item.item_id, count);
    }
    if !crate::game_loop::stats::weight::validate_capacity(world, player_oid, slots) {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::YOUR_INVENTORY_IS_FULL);
        return;
    }
    if !crate::game_loop::stats::weight::validate_weight(world, player_oid, weight) {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT,
        );
        return;
    }
    let mut moved = false;
    for (obj_id, count) in pkt.items {
        moved |= transfer(world, player_oid, obj_id, count, false);
    }
    if moved {
        persist_target(world, player_oid, false);
    }
    inventory::send_inventory_item_list(world, player_oid);
}

/// Move `count` of the instance `obj_id` between the inventory and the active
/// warehouse. `deposit` = inventory → warehouse, else warehouse → inventory.
/// The item moves whole; the handlers have already checked it may. Returns
/// whether anything moved.
fn transfer(world: &mut World, player_oid: i32, obj_id: i32, count: i64, deposit: bool) -> bool {
    if count <= 0 {
        return false;
    }
    let tgt = target(world, player_oid);

    // Read the source instance's facts from whichever container it's in.
    let src_facts = {
        let src: Option<&Inventory> = if deposit {
            world.objects.get_component::<Inventory>(&player_oid)
        } else {
            container_ref(world, player_oid, tgt)
        };
        src.and_then(|c| c.by_object_id(obj_id).map(|it| (it.item_id, it.count)))
    };
    let Some((item_id, held)) = src_facts else {
        return false;
    };
    let move_count = count.min(held);
    // Does the destination already hold a stack to merge into? (stackables only)
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    let dst_has_stack = {
        let has = |c: &Inventory| c.items().iter().any(|it| it.item_id == item_id);
        if deposit {
            container_ref(world, player_oid, tgt).is_some_and(has)
        } else {
            world
                .objects
                .get_component::<Inventory>(&player_oid)
                .is_some_and(has)
        }
    };
    // A new destination stack/instance needs a fresh object id (the source may
    // keep a partial stack, so its id can't be reused).
    let dst_oid = if stackable && dst_has_stack {
        0 // merged — id unused
    } else {
        let Some(id) = world.alloc_object_id() else {
            return false;
        };
        id
    };

    // Apply: remove from source, insert into destination. The clan warehouse
    // lives in `world.clans` (a different field from `world.objects`), so its
    // borrow splits cleanly from the inventory's; the personal warehouse and
    // freight are components on the same object, needing `get_many_mut`.
    match tgt {
        WhTarget::Clan(clan_id) => {
            let World {
                objects,
                clans,
                data,
                ..
            } = world;
            let (Some(inv), Some(clan)) = (
                objects.get_component_mut::<Inventory>(&player_oid),
                clans.get_mut(&clan_id),
            ) else {
                return false;
            };
            apply_move(
                inv,
                &mut clan.warehouse.0,
                &data.item_data,
                obj_id,
                move_count,
                dst_oid,
                deposit,
            );
        }
        WhTarget::Private => {
            let catalog = &world.data.item_data;
            let Some((mut inv, mut wh)) = world
                .objects
                .get_many_mut::<(&mut Inventory, &mut Warehouse)>(&player_oid)
            else {
                return false;
            };
            apply_move(
                &mut inv, &mut wh.0, catalog, obj_id, move_count, dst_oid, deposit,
            );
        }
        WhTarget::Freight => {
            let catalog = &world.data.item_data;
            let Some((mut inv, mut fr)) = world
                .objects
                .get_many_mut::<(&mut Inventory, &mut Freight)>(&player_oid)
            else {
                return false;
            };
            apply_move(
                &mut inv, &mut fr.0, catalog, obj_id, move_count, dst_oid, deposit,
            );
        }
    }
    true
}

/// Remove `move_count` of `obj_id` from the source container and insert it into
/// the destination (Java `transferItem`: the item moves with everything on
/// it), directed by `deposit`. `container` is the warehouse/freight side; the
/// inventory is always the other side.
fn apply_move(
    inv: &mut Inventory,
    container: &mut Inventory,
    catalog: &data::item_data::ItemData,
    obj_id: i32,
    move_count: i64,
    dst_oid: i32,
    deposit: bool,
) {
    let (from, to) = if deposit {
        (inv, container)
    } else {
        (container, inv)
    };
    let Some(src) = from.by_object_id(obj_id).copied() else {
        return;
    };
    from.remove_by_object_id(obj_id, move_count);
    to.insert_moved(catalog, dst_oid, &src, move_count);
}

/// Flush the active container after a change. The clan warehouse persists on
/// its own DB path (a shared, possibly-offline owner); the personal warehouse
/// and freight ride the player's memory-first autosave, so they need no
/// immediate flush here.
///
/// The player is saved along with the clan warehouse, the side the items left
/// first (see `net::store_player_now`).
fn persist_target(world: &mut World, player_oid: i32, deposit: bool) {
    let WhTarget::Clan(clan_id) = target(world, player_oid) else {
        return;
    };
    if deposit {
        crate::game_loop::net::store_player_now(world, player_oid);
        persist_clan_warehouse(world, clan_id);
    } else {
        persist_clan_warehouse(world, clan_id);
        crate::game_loop::net::store_player_now(world, player_oid);
    }
}

/// Emit a `StoreClanWarehouse` DB command for `clan_id`'s current contents
/// (fire-and-forget delete-then-reinsert, mirroring the player item save).
pub(crate) fn persist_clan_warehouse(world: &World, clan_id: i32) {
    if let Some(clan) = world.clans.get(&clan_id) {
        let items = clan.warehouse.to_rows_clan();
        let _ = world
            .db
            .send(db::DbCommand::StoreClanWarehouse { clan_id, items });
    }
}

// ---------------------------------------------------------------------------
// Freight send — `package_deposit` → `PackageToList` → `RequestPackageSendable
// ItemList` → `RequestPackageSend` (Java `bypasshandlers/Freight` + the two
// `RequestPackage*` packets).
// ---------------------------------------------------------------------------

/// `bypasshandlers/Freight`'s `package_deposit`: offer the account's other
/// characters as freight recipients. Java refuses when the account has none.
pub(crate) fn open_freight_send(world: &mut World, client_id: u32) {
    let chars = account_chars(world, client_id);
    let packet = if chars.is_empty() {
        sp::system_message_with(sp::sm_ids::THAT_CHARACTER_DOES_NOT_EXIST, &[])
    } else {
        sp::package_to_list(&chars)
    };
    send_to_client(world, client_id, packet);
}

/// `RequestPackageSendableItemList` (0xA7): the sender's freightable items, for
/// the recipient they picked. Java sends the window for any object id; the
/// recipient is validated when the send actually arrives.
pub(crate) fn handle_package_sendable_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(recipient) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(player_oid) = player_of(world, client_id) else {
        return;
    };
    // The send's `new PlayerFreight(objectId)` reads the recipient's stored
    // freight; an offline one's rows are read ahead here, so the send can
    // refuse a full freight before anything moves.
    world
        .objects
        .remove_component::<FreightPreview>(&player_oid);
    if recipient != player_oid
        && freight_of(world, recipient).is_none()
        && account_chars(world, client_id)
            .iter()
            .any(|(id, _)| *id == recipient)
    {
        let _ = world.db.send(db::DbCommand::LoadFreightPreview {
            client_id,
            char_id: recipient,
        });
    }
    let Some(inv) = world.objects.get_component::<Inventory>(&player_oid) else {
        return;
    };
    let items: Vec<(&ItemInstance, &data::item_data::template::ItemTemplate)> = inv
        .unequipped_with_templates(&world.data.item_data)
        // `getAvailableItems(true, true, true)`: `isAvailable` with adena and
        // untradeables allowed, then freightable.
        .filter(|(it, t)| {
            crate::game_loop::items::item_lock::in_available_items(
                world, player_oid, it, t, true, true,
            ) && t.is_freightable
        })
        .collect();
    let rows = crate::game_loop::items::conditions::owner_rows(
        world,
        player_oid,
        items.iter().map(|(it, _)| *it),
    );
    let packets = [1, 2].map(|send_type| {
        sp::package_sendable_list(send_type, recipient, inv.adena(), &items, &rows)
    });
    for packet in packets {
        send_to_client(world, client_id, packet);
    }
}

/// `RequestPackageSend` (0xA8): freight the listed items to another character
/// on the account. Java's gate ladder, in order — the recipient must be one of
/// the account's characters, the freight NPC must be in range, a negative
/// reputation is refused (`AltKarmaPlayerCanUseWarehouse`), the destination
/// freight must have room, and the `FreightPrice`-per-slot fee must be paid
/// *before* anything moves.
///
/// The recipient is usually **offline**, so the items are written straight to
/// their `items` rows (`loc = FREIGHT`) through the DB thread. When they are in
/// the world, their live `Freight` component is updated instead — writing
/// both would double the delivery, since a component flushes on its own. An
/// unattended shop or a disconnect waiting out its combat time is in the world
/// too: rows written past it went with its next save.
///
/// An offline recipient's rows are only on disk. Opening the send window for
/// them reads the rows ahead ([`FreightPreview`]), so a full freight is
/// refused here before anything moves, as Java's `new PlayerFreight(id)`
/// does. A send that beats the preview is held ([`PendingFreightSend`]) and
/// runs again when the preview lands. The DB thread still merges into the
/// stacks already there and checks the cap again; a full freight the preview
/// missed (another sender in between) is refused there, and
/// [`on_freight_refused`] puts the items and the fee back.
pub(crate) fn handle_package_send(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((recipient, lines)) = read_package_send(body) else {
        return;
    };
    let Some(player_oid) = player_of(world, client_id) else {
        return;
    };
    if !account_chars(world, client_id)
        .iter()
        .any(|(id, _)| *id == recipient)
    {
        return;
    }
    // `canPerformTransaction()`, after the stranger-id return.
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        data::config::flood_protector::FloodAction::Transaction,
    ) {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "You are sending freight packages too fast.",
        );
        return;
    }
    // Java: the freight manager must be the last folk NPC and in talk range.
    let manager_in_range = world
        .objects
        .get_component::<data::model::components::player::LastFolkNpc>(&player_oid)
        .is_some_and(|&data::model::components::player::LastFolkNpc(npc)| {
            crate::game_loop::combat::target::attackable::can_interact(world, player_oid, npc)
        });
    if !manager_in_range {
        return;
    }
    // Java `player.hasItemRequest()` — freighting while an item window is
    // open punishes (the same scroll-duplication exploit as the deposit).
    if crate::game_loop::helpers::has_item_request(world, player_oid) {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player_oid,
            &format!("Player {player_oid} tried to use enchant exploit!"),
        );
        return;
    }
    // `player.getActiveTradeList() != null`.
    if world
        .objects
        .has_component::<data::model::components::commerce::Trade>(&player_oid)
    {
        return;
    }
    if !world.cfg.character.alt_karma_player_can_use_warehouse
        && world
            .objects
            .get_component::<Player>(&player_oid)
            .is_some_and(|p| p.reputation < 0)
    {
        return;
    }

    // Java bug, fixed: Java checks each line against the stack as it was, so
    // a request naming one stack twice (N-1, then N) credited the recipient
    // with 2N-1. A repeat drops the whole send, before the fee.
    if crate::game_loop::items::item_lock::names_an_item_twice(lines.iter().map(|&(id, _)| id)) {
        return;
    }
    // `checkItemManipulation(objectId, count, "freight")`: one bad line
    // drops the whole send.
    if lines.iter().any(|&(object_id, count)| {
        crate::game_loop::items::item_lock::check_item_manipulation(
            world, player_oid, object_id, count,
        )
        .is_none()
    }) {
        return;
    }
    // Resolve each line against the inventory: freightable, not equipped, held.
    let mut moving: Vec<(i32, i32, i64, i32)> = Vec::new(); // (obj, item, count, enchant)
    {
        let Some(inv) = world.objects.get_component::<Inventory>(&player_oid) else {
            return;
        };
        for (object_id, count) in &lines {
            let Some(item) = inv.items().iter().find(|it| it.object_id == *object_id) else {
                return; // Java aborts the whole send on an invalid line
            };
            let freightable = world
                .data
                .item_data
                .get(item.item_id)
                .is_some_and(|t| t.is_freightable);
            if !freightable || inv.paperdoll_slot_of(*object_id).is_some() || *count > item.count {
                return;
            }
            moving.push((*object_id, item.item_id, *count, item.enchant_level));
        }
    }
    if moving.is_empty() {
        return;
    }

    let preview = world
        .objects
        .get_component::<FreightPreview>(&player_oid)
        .filter(|p| p.recipient == recipient)
        .map(|p| p.item_ids.clone());
    // An offline recipient whose stored rows have not been read yet: read
    // them, and hold the send until they are here, so the capacity check runs
    // before anything moves.
    if preview.is_none() && recipient != player_oid && freight_of(world, recipient).is_none() {
        world.objects.add_components(
            &player_oid,
            PendingFreightSend {
                recipient,
                body: body.to_vec(),
            },
        );
        let _ = world.db.send(db::DbCommand::LoadFreightPreview {
            client_id,
            char_id: recipient,
        });
        return;
    }

    // Slot check against the destination freight, then the fee.
    // `PlayerFreight.validateCapacity`: `getSize() + slots <=
    // ALT_FREIGHT_SLOTS` — what the freight already holds counts. Only a
    // recipient who is here has it in memory; for an offline one this is the
    // preview of their rows, and `AddFreightItems` checks again with the rows.
    let slots = destination_slots(world, recipient, preview.as_deref(), &moving);
    let held = freight_of(world, recipient)
        .map(|f| f.items().len() as i32)
        .or(preview.as_ref().map(|ids| ids.len() as i32))
        .unwrap_or(0);
    if held + slots > world.cfg.character.freight_slots {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
        );
        return;
    }
    let fee = i64::from(world.cfg.character.freight_price) * moving.len() as i64;
    let adena_after_send: i64 = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map_or(0, |inv| inv.adena())
        - moving
            .iter()
            .filter(|(_, item_id, _, _)| *item_id == ADENA_ID)
            .map(|(_, _, count, _)| *count)
            .sum::<i64>();
    if adena_after_send < fee {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
    // The ids the items arrive under, before anything leaves the sender.
    let Some(new_oids) = moving
        .iter()
        .map(|_| world.alloc_object_id())
        .collect::<Option<Vec<i32>>>()
    else {
        return;
    };
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player_oid) {
        inv.remove_item(ADENA_ID, fee);
    }

    // Move the items out of the sender…
    let mut parcel = Inventory::new();
    for (&(object_id, _, count, _), new_oid) in moving.iter().zip(new_oids) {
        let Some(src) = world
            .objects
            .get_component::<Inventory>(&player_oid)
            .and_then(|inv| inv.by_object_id(object_id).copied())
        else {
            continue;
        };
        if inventory::remove_inventory_item_change(world, player_oid, object_id, count).is_none() {
            continue;
        }
        // The item moves whole (Java `transferItem`).
        parcel.insert_moved(&world.data.item_data, new_oid, &src, count);
    }
    // …and into the recipient's freight: live if they are in the world, with a
    // client or without; into the character waiting for its `EnterWorld`; else
    // on disk.
    if delivery::put_live(world, recipient, Container::Freight, &parcel) {
        world.unsaved_moves.link(player_oid, recipient);
    } else if delivery::entering(world, recipient).is_some() {
        // The rows are stored at once, so the sender is first.
        crate::game_loop::net::store_player_now(world, player_oid);
        delivery::store_absent(world, recipient, Container::Freight, &parcel);
    } else {
        let items = parcel.to_rows();
        let stackable: Vec<i32> = items
            .iter()
            .map(|r| r.item_id)
            .filter(|id| {
                world
                    .data
                    .item_data
                    .get(*id)
                    .is_some_and(|t| t.is_stackable)
            })
            .collect();
        // The preview now holds what this send stored, for a next send.
        if let Some(p) = world
            .objects
            .get_component_mut::<FreightPreview>(&player_oid)
            .filter(|p| p.recipient == recipient)
        {
            for row in &items {
                if !stackable.contains(&row.item_id) || !p.item_ids.contains(&row.item_id) {
                    p.item_ids.push(row.item_id);
                }
            }
        }
        // The rows are stored at once, so the sender is first.
        crate::game_loop::net::store_player_now(world, player_oid);
        let _ = world.db.send(db::DbCommand::AddFreightItems {
            owner_id: recipient,
            items,
            stackable,
            max_slots: world.cfg.character.freight_slots,
            sender_id: player_oid,
            fee,
        });
        delivery::outdate_select(world, recipient);
    }
    inventory::send_inventory_item_list(world, player_oid);
}

/// `DbEvent::FreightPreviewLoaded`: keep the offline recipient's stored
/// freight on the sender, if they are still in game.
pub(crate) fn on_freight_preview(
    world: &mut World,
    client_id: u32,
    recipient: i32,
    item_ids: Vec<i32>,
) {
    let Some(player_oid) = player_of(world, client_id) else {
        return;
    };
    world.objects.add_components(
        &player_oid,
        FreightPreview {
            recipient,
            item_ids,
        },
    );
    // A send that arrived before the preview runs now.
    let held = world
        .objects
        .get_component::<PendingFreightSend>(&player_oid)
        .is_some_and(|p| p.recipient == recipient);
    if held
        && let Some(pending) = world
            .objects
            .remove_component::<PendingFreightSend>(&player_oid)
    {
        handle_package_send(world, client_id, &pending.body);
    }
}

/// `DbEvent::FreightRefused`: an offline recipient's freight had no room for
/// a send (`PlayerFreight.validateCapacity` against their stored rows). Java
/// refuses before anything moves; here the items and the fee had already left
/// the sender, so they go back, with Java's line.
pub(crate) fn on_freight_refused(
    world: &mut World,
    sender_id: i32,
    items: Vec<data::model::char_data::ItemRow>,
    fee: i64,
) {
    let mut parcel = Inventory::from_rows(&items);
    if fee > 0
        && let Some(oid) = world.alloc_object_id()
    {
        parcel.insert_instance(&world.data.item_data, oid, ADENA_ID, fee, 0, -1);
    }
    // The send saved the sender without them, and they are stored nowhere
    // else. The sender may have left meanwhile, or be on the way back in.
    delivery::hand_over(world, sender_id, Container::Bag, &parcel);
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, sender_id) {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
        );
        inventory::send_inventory_item_list(world, sender_id);
    }
}

/// The freight of a character that is in memory: in the world, or read and
/// waiting for its `EnterWorld`.
fn freight_of(world: &World, owner: i32) -> Option<&Inventory> {
    world
        .objects
        .get_component::<Freight>(&owner)
        .map(|f| &f.0)
        .or_else(|| delivery::entering(world, owner).map(|c| &c.freight.0))
}

/// `RequestPackageSend`'s body: the recipient's object id, then `(objectId,
/// count)` pairs.
fn read_package_send(body: &[u8]) -> Option<(i32, Vec<(i32, i64)>)> {
    let mut r = commons::network::PacketReader::new(body);
    let recipient = r.read_i32()?;
    let count = r.read_i32()?;
    if !(1..=500).contains(&count) {
        return None;
    }
    let lines = network::client_packets::items::read_item_lines(&mut r, count)?;
    Some((recipient, lines))
}

/// The account's other characters (Java `Player.getAccountChars()`), snapshotted
/// on the session at character select.
fn account_chars(world: &World, client_id: u32) -> Vec<(i32, String)> {
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => s.account_chars().to_vec(),
        _ => Vec::new(),
    }
}

/// Java's slot math against the destination container: a non-stackable line
/// costs one slot per unit, a stackable one costs a slot only when the freight
/// doesn't already hold that item, and adena costs none.
fn destination_slots(
    world: &World,
    recipient: i32,
    preview: Option<&[i32]>,
    moving: &[(i32, i32, i64, i32)],
) -> i32 {
    let existing = freight_of(world, recipient);
    // `warehouse.getItemByItemId(id) == null`, against the live freight or
    // the offline one's stored rows.
    let holds = |item_id: i32| match existing {
        Some(f) => f.count_of(item_id) > 0,
        None => preview.is_some_and(|ids| ids.contains(&item_id)),
    };
    let mut slots = 0;
    for &(_, item_id, count, _) in moving {
        if item_id == ADENA_ID {
            continue;
        }
        let stackable = world
            .data
            .item_data
            .get(item_id)
            .is_some_and(|t| t.is_stackable);
        if !stackable {
            slots += count as i32;
        } else if !holds(item_id) {
            slots += 1;
        }
    }
    slots
}

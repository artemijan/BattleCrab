use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{player_and_fields, player_of, send_sm_bare_to_client};
use crate::game_loop::items::delivery::{self, Container};
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::components::commerce::ActiveWarehouse;
use data::model::inventory::{
    Freight, FreightPreview, Inventory, ItemInstance, PendingFreightSend, Warehouse,
};
use network::client_packets as cp;
use network::server_packets as sp;

use network::server_packets::sm_ids::ONLY_CLANS_OF_CLAN_LEVEL_1_OR_ABOVE_CAN_USE_A_CLAN_WAREHOUSE;
use network::server_packets::sm_ids::YOU_DO_NOT_HAVE_THE_RIGHT_TO_USE_THE_CLAN_WAREHOUSE;
use network::server_packets::sm_ids::YOU_HAVE_NOT_DEPOSITED_ANY_ITEMS_IN_YOUR_WAREHOUSE;

#[derive(Clone, Copy, PartialEq, Eq)]
enum WhTarget {
    Private,
    Clan(i32),
    Freight,
}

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
            .map_or(WhTarget::Private, WhTarget::Clan),
    }
}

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

fn wh_type(target: WhTarget) -> i16 {
    match target {
        WhTarget::Clan(_) => sp::WH_TYPE_CLAN,
        WhTarget::Private | WhTarget::Freight => sp::WH_TYPE_PRIVATE,
    }
}

pub(crate) fn set_active(world: &mut World, player_oid: i32, active: ActiveWarehouse) {
    world.objects.add_components(&player_oid, active);
}

/// Viewing the clan warehouse needs only `ACCESS_WAREHOUSE`; who may take items
/// out is decided in [`handle_withdraw`].
pub(crate) fn open_clan(world: &mut World, client_id: u32, player_oid: i32, withdraw: bool) {
    let Some(player) = world.objects.get_component::<Player>(&player_oid) else {
        return;
    };
    let clan_id = player.clan_id;
    let privs = player.clan_privs;
    let Some(clan) = world.clans.get(&clan_id).filter(|_| clan_id != 0) else {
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

fn opening_window(world: &mut World, client_id: u32) -> Option<(i32, WhTarget)> {
    let player_oid = player_of(world, client_id)?;
    inventory::block_inventory(world, player_oid);
    Some((player_oid, target(world, player_oid)))
}

pub(crate) fn open_deposit_window(world: &mut World, client_id: u32) {
    let Some((player_oid, tgt)) = opening_window(world, client_id) else {
        return;
    };
    let Some(inv) = world.objects.get_component::<Inventory>(&player_oid) else {
        return;
    };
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

pub(crate) fn open_withdraw_window(world: &mut World, client_id: u32) {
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
    let Some((player_oid, tgt)) = opening_window(world, client_id) else {
        return;
    };
    let inv_size = (world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map_or(0, |i| i.items().len()))
    .to_i32();
    let Some(container) = container_ref(world, player_oid, tgt) else {
        return;
    };
    let items: Vec<(&ItemInstance, &data::item_data::template::ItemTemplate)> = container
        .items()
        .iter()
        .filter_map(|it| world.data.item_data.get(it.item_id).map(|t| (it, t)))
        .collect();
    let adena = inventory::adena(world, player_oid);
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

pub(crate) fn open_freight_withdraw(world: &mut World, client_id: u32) {
    let Some(player_oid) = player_of(world, client_id) else {
        return;
    };
    set_active(world, player_oid, ActiveWarehouse::Freight);
    open_withdraw_window(world, client_id);
}

fn warehouse_opening(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    flood_text: &str,
) -> Option<(WhTarget, bool)> {
    if !crate::game_loop::client::flood::allows_transaction(world, client_id, flood_text) {
        return None;
    }
    if !world.objects.has_component::<ActiveWarehouse>(&player_oid) {
        return None;
    }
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

fn karma_refused(world: &World, player_oid: i32) -> bool {
    !world.cfg.character.alt_karma_player_can_use_warehouse
        && world.comp_is::<Player>(player_oid, |p| p.reputation < 0)
}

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

pub(crate) fn handle_deposit(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::WarehouseItemList::read(body) else {
        return;
    };
    if pkt.items.len() > world.cfg.character.max_item_in_packet().to_usize()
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
    // Depositing while an item window is open is the scroll-duplication
    // exploit, so it punishes.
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
    // 30 adena per line, paid from adena that is not being deposited.
    let fee = pkt.items.len().to_i64() * 30;
    let mut current_adena = inventory::adena(world, player_oid);
    let mut slots: i64 = 0;
    for &(obj_id, count) in &pkt.items {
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
    let used = container_ref(world, player_oid, tgt)
        .map_or(0, |c| c.items().len())
        .to_i64();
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
    // Checked before the fee is taken, so it is never kept for nothing.
    if world
        .objects
        .has_component::<data::model::components::commerce::Trade>(&player_oid)
    {
        return;
    }
    // The fee is taken after the loop, only for the lines that moved.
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
                )
                .to_i32()
            })
        }
    }
}

pub(crate) fn handle_withdraw(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::WarehouseItemList::read(body) else {
        return;
    };
    if pkt.items.len() > world.cfg.character.max_item_in_packet().to_usize() {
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
        let unit_weight = world
            .data
            .item_data
            .get(item.item_id)
            .map_or(0, |t| i64::from(t.weight));
        weight = weight.saturating_add(count.saturating_mul(unit_weight));
        slots = slots.saturating_add(crate::game_loop::stats::weight::slots_needed(
            world,
            player_oid,
            item.item_id,
            count,
        ));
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

fn transfer(world: &mut World, player_oid: i32, obj_id: i32, count: i64, deposit: bool) -> bool {
    if count <= 0 {
        return false;
    }
    let tgt = target(world, player_oid);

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
    let dst_oid = if stackable && dst_has_stack {
        0
    } else {
        let Some(id) = world.alloc_object_id() else {
            return false;
        };
        id
    };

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

/// The player is saved along with the clan warehouse, the side the items left
/// first, or a crash duplicates them.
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

pub(crate) fn persist_clan_warehouse(world: &World, clan_id: i32) {
    if let Some(clan) = world.clans.get(&clan_id) {
        let items = clan.warehouse.to_rows_clan();
        let _ = world
            .db
            .send(db::DbCommand::StoreClanWarehouse { clan_id, items });
    }
}

pub(crate) fn open_freight_send(world: &mut World, client_id: u32) {
    let chars = account_chars(world, client_id);
    let packet = if chars.is_empty() {
        sp::system_message_with(sp::sm_ids::THAT_CHARACTER_DOES_NOT_EXIST, &[])
    } else {
        sp::package_to_list(&chars)
    };
    send_to_client(world, client_id, packet);
}

/// The window is sent for any object id; the recipient is validated when the
/// send arrives.
pub(crate) fn handle_package_sendable_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player_oid, recipient)) = player_and_fields::<i32>(world, client_id, body) else {
        return;
    };
    // An offline recipient's freight is read ahead, so a full one refuses the
    // send before anything moves.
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

/// The fee is paid before anything moves. A recipient in the world gets the
/// items in their live freight, never in rows (their next save would lose or
/// double them); an offline one gets `items` rows. A send that beats the
/// preview is held until it lands.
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
    if !crate::game_loop::client::flood::allows_transaction(
        world,
        client_id,
        "You are sending freight packages too fast.",
    ) {
        return;
    }
    let manager_in_range =
        crate::game_loop::combat::target::attackable::near_last_folk(world, player_oid);
    if !manager_in_range {
        return;
    }
    if crate::game_loop::helpers::has_item_request(world, player_oid) {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player_oid,
            &format!("Player {player_oid} tried to use enchant exploit!"),
        );
        return;
    }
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

    // A request naming one stack twice would credit more than it holds: drop
    // the whole send before the fee.
    if crate::game_loop::items::item_lock::names_an_item_twice(lines.iter().map(|&(id, _)| id)) {
        return;
    }
    if lines.iter().any(|&(object_id, count)| {
        crate::game_loop::items::item_lock::check_item_manipulation(
            world, player_oid, object_id, count,
        )
        .is_none()
    }) {
        return;
    }
    let mut moving: Vec<(i32, i32, i64, i32)> = Vec::new();
    {
        let Some(inv) = world.objects.get_component::<Inventory>(&player_oid) else {
            return;
        };
        for (object_id, count) in &lines {
            let Some(item) = inv.items().iter().find(|it| it.object_id == *object_id) else {
                return;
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

    let slots = destination_slots(world, recipient, preview.as_deref(), &moving);
    let held = freight_of(world, recipient)
        .map(|f| f.items().len().to_i32())
        .or(preview.as_ref().map(|ids| ids.len().to_i32()))
        .unwrap_or(0);
    if held + slots > world.cfg.character.freight_slots {
        send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
        );
        return;
    }
    let fee = i64::from(world.cfg.character.freight_price) * moving.len().to_i64();
    let adena_after_send: i64 = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map_or(0, data::model::inventory::Inventory::adena)
        - moving
            .iter()
            .filter(|(_, item_id, _, _)| *item_id == ADENA_ID)
            .map(|(_, _, count, _)| *count)
            .sum::<i64>();
    if adena_after_send < fee {
        send_sm_bare_to_client(world, client_id, sp::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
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
        parcel.insert_moved(&world.data.item_data, new_oid, &src, count);
    }
    if delivery::put_live(world, recipient, Container::Freight, &parcel) {
        world.unsaved_moves.link(player_oid, recipient);
    } else if delivery::entering(world, recipient).is_some() {
        // The rows are stored at once, so the sender is saved first.
        crate::game_loop::net::store_player_now(world, player_oid);
        delivery::store_absent(world, recipient, Container::Freight, &parcel);
    } else {
        let items = parcel.to_rows();
        let stackable: Vec<i32> = items
            .iter()
            .map(|r| r.item_id)
            .filter(|id| world.item_is(*id, |t| t.is_stackable))
            .collect();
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
        // The rows are stored at once, so the sender is saved first.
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

pub(crate) fn on_freight_refused(
    world: &mut World,
    sender_id: i32,
    items: &[data::model::char_data::ItemRow],
    fee: i64,
) {
    let mut parcel = Inventory::from_rows(items);
    if fee > 0
        && let Some(oid) = world.alloc_object_id()
    {
        parcel.insert_instance(&world.data.item_data, oid, ADENA_ID, fee, 0, -1);
    }
    // The sender was saved without these and they are stored nowhere else; the
    // sender may have left meanwhile.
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

fn freight_of(world: &World, owner: i32) -> Option<&Inventory> {
    world
        .objects
        .get_component::<Freight>(&owner)
        .map(|f| &f.0)
        .or_else(|| delivery::entering(world, owner).map(|c| &c.freight.0))
}

/// A count below 1 drops the send: a line of 0 would leave an empty copy of the
/// item, enchant and all, in the freight.
fn read_package_send(body: &[u8]) -> Option<(i32, Vec<(i32, i64)>)> {
    let mut r = commons::network::PacketReader::new(body);
    let recipient = r.read_i32()?;
    let count = r.read_i32()?;
    if !(1..=500).contains(&count) {
        return None;
    }
    let lines = network::client_packets::items::read_item_lines(&mut r, count)?;
    let all_counted = lines.iter().all(|&(_, count)| count > 0);
    all_counted.then_some((recipient, lines))
}

fn account_chars(world: &World, client_id: u32) -> Vec<(i32, String)> {
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => s.account_chars().to_vec(),
        _ => Vec::new(),
    }
}

fn destination_slots(
    world: &World,
    recipient: i32,
    preview: Option<&[i32]>,
    moving: &[(i32, i32, i64, i32)],
) -> i32 {
    let existing = freight_of(world, recipient);
    let holds = |item_id: i32| match existing {
        Some(f) => f.count_of(item_id) > 0,
        None => preview.is_some_and(|ids| ids.contains(&item_id)),
    };
    let mut slots = 0i32;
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
            slots = slots.saturating_add(count.to_i32());
        } else if !holds(item_id) {
            slots = slots.saturating_add(1);
        }
    }
    slots
}

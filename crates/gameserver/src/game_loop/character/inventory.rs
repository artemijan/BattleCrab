use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::items;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::model;
use data::model::inventory::Inventory;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
use tracing::warn;

pub(crate) fn send_inventory_item_list(world: &World, player: i32) {
    let max_load = crate::game_loop::stats::weight::max_load(world, player);
    if let Some(inv) = world.objects.get_component::<Inventory>(&player) {
        let unavailable = items::conditions::owner_rows(world, player, inv.items());
        for pkt in network::enter_world::item_lists(inv, &world.data, &unavailable) {
            send_to_player(world, player, pkt);
        }
        send_to_player(
            world,
            player,
            network::enter_world::ex_adena_inven_count(inv),
        );
        send_to_player(
            world,
            player,
            network::enter_world::ex_user_info_inven_weight(player, inv, &world.data, max_load),
        );
    }
}

pub(crate) fn for_each_equipped(
    world: &mut World,
    player_oid: i32,
    apply: fn(&mut World, i32, i32),
) {
    let worn = world.comp_or(player_oid, Vec::new(), Inventory::equipped_object_ids);
    for item_oid in worn {
        apply(world, player_oid, item_oid);
    }
}

pub(crate) fn get_inventory_items_oids(world: &World, player_oid: i32) -> Vec<i32> {
    world.comp_or(player_oid, Vec::new(), |inv: &Inventory| {
        inv.items().iter().map(|it| it.object_id).collect()
    })
}

pub(crate) fn count_of(world: &World, player_oid: i32, item_id: i32) -> i64 {
    world.comp_or(player_oid, 0, |inv: &Inventory| inv.count_of(item_id))
}
pub(crate) fn item_copy(
    world: &World,
    player: i32,
    object_id: i32,
) -> Option<data::model::inventory::ItemInstance> {
    world
        .comp_opt::<Inventory>(player)
        .and_then(|inv| inv.by_object_id(object_id))
        .copied()
}

pub(crate) fn item_and_template(
    world: &World,
    player: i32,
    object_id: i32,
) -> Option<(
    data::model::inventory::ItemInstance,
    &data::item_data::template::ItemTemplate,
)> {
    let item = item_copy(world, player, object_id)?;
    let template = world.data.item_data.get(item.item_id)?;
    Some((item, template))
}

pub(crate) fn worn_item(
    world: &World,
    player: i32,
    object_id: i32,
) -> Option<&data::model::inventory::ItemInstance> {
    let inv = world.comp_opt::<Inventory>(player)?;
    inv.paperdoll_slot_of(object_id)?;
    inv.by_object_id(object_id)
}

pub(crate) fn adena(world: &World, object_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&object_id)
        .map_or(0, data::model::inventory::Inventory::adena)
}

/// A stack spent down to zero stays in the bag until the next flush and does
/// not count.
pub(crate) fn carried_item(world: &World, player_oid: i32, item_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| {
            inv.items()
                .iter()
                .find(|i| i.item_id == item_id && i.count > 0)
                .map(|i| i.object_id)
        })
}

pub(crate) fn item_id_of(world: &World, owner_object_id: i32, item_object_id: i32) -> Option<i32> {
    world
        .comp_opt::<Inventory>(owner_object_id)
        .and_then(|inv| inv.by_object_id(item_object_id).map(|it| it.item_id))
}

/// An `InventoryUpdate` must be followed by the adena counter and the weight
/// bar, or the client shows them stale.
pub(crate) fn send_inventory_update(
    world: &World,
    player_id: i32,
    changes: &[model::inventory::ItemChange],
) {
    let Some(client_id) = client_for_player(world, player_id) else {
        return;
    };
    let max_load = crate::game_loop::stats::weight::max_load(world, player_id);
    let inventory = world.objects.get_component::<Inventory>(&player_id);
    let unavailable = items::conditions::owner_rows(
        world,
        player_id,
        changes
            .iter()
            .filter(|c| !matches!(c, model::inventory::ItemChange::Removed(_)))
            .map(model::inventory::ItemChange::instance),
    );
    let iu = network::enter_world::inventory_update_changes(
        &world.data,
        inventory,
        changes,
        &unavailable,
    );
    let extras = inventory.map(|inv| {
        (
            network::enter_world::ex_adena_inven_count(inv),
            network::enter_world::ex_user_info_inven_weight(player_id, inv, &world.data, max_load),
        )
    });
    if let Some(cs) = world.clients.get(&client_id) {
        cs.send(iu);
        if let Some((adena, weight)) = extras {
            cs.send(adena);
            cs.send(weight);
        }
    }
}

pub(crate) fn modified_changes(
    world: &World,
    owner: i32,
    object_ids: &[i32],
) -> Vec<model::inventory::ItemChange> {
    let Some(inv) = world.objects.get_component::<Inventory>(&owner) else {
        return Vec::new();
    };
    object_ids
        .iter()
        .filter_map(|oid| inv.by_object_id(*oid))
        .map(|item| model::inventory::ItemChange::Modified(*item))
        .collect()
}

/// Call after any post-add stamping (enchant level), so that the packet carries
/// the final state.
pub(crate) fn added_changes(
    world: &World,
    owner: i32,
    added: &[(i32, bool)],
) -> Vec<model::inventory::ItemChange> {
    let Some(inv) = world.objects.get_component::<Inventory>(&owner) else {
        return Vec::new();
    };
    added
        .iter()
        .filter_map(|&(oid, is_new)| {
            inv.by_object_id(oid).map(|item| {
                if is_new {
                    model::inventory::ItemChange::Added(*item)
                } else {
                    model::inventory::ItemChange::Modified(*item)
                }
            })
        })
        .collect()
}

pub(crate) fn add_inventory_item_changes(
    world: &mut World,
    owner: i32,
    item_id: i32,
    count: i64,
) -> Option<Vec<model::inventory::ItemChange>> {
    let added = add_inventory_item_tracked(world, owner, item_id, count)?;
    Some(added_changes(world, owner, &added))
}

pub(crate) fn add_item_dropping_overflow(world: &mut World, player: i32, item_id: i32, count: i64) {
    let Some(added) = add_inventory_item_tracked(world, player, item_id, count) else {
        return;
    };
    let changes = added_changes(world, player, &added);
    send_inventory_update(world, player, &changes);
    let Some(&(oid, is_new)) = added.last() else {
        return;
    };
    let gm = world
        .objects
        .get_component::<model::Player>(&player)
        .is_some_and(|p| p.is_gm(&world.data));
    if gm || crate::game_loop::stats::weight::validate_capacity(world, player, 0) {
        return;
    }
    let Some((item, template)) = item_and_template(world, player, oid) else {
        return;
    };
    if template.is_quest_item
        || !items::item_lock::is_dropable(world, player, &item, template)
        || (template.is_stackable && !is_new)
    {
        return;
    }
    let Some(removed) = remove_inventory_item_change(world, player, oid, item.count) else {
        return;
    };
    let _ = items::ground_items::drop_item_from_player(
        world,
        player,
        item.item_id,
        item.count,
        item.enchant_level,
        items::ground_items::DropSource::Player,
        Some(item),
    );
    send_inventory_update(world, player, &[removed]);
    crate::game_loop::helpers::send_sm_to_player(
        world,
        player,
        sm_ids::YOU_HAVE_DROPPED_S1,
        &[SmParam::ItemName(item.item_id)],
    );
}

pub(crate) fn remove_inventory_item_change(
    world: &mut World,
    owner: i32,
    item_object_id: i32,
    count: i64,
) -> Option<model::inventory::ItemChange> {
    world
        .objects
        .get_component_mut::<Inventory>(&owner)
        .filter(|inv| {
            inv.by_object_id(item_object_id)
                .is_some_and(|item| item.count >= count)
        })
        .and_then(|inv| inv.remove_by_object_id(item_object_id, count))
}

/// The item moves whole (enchant, augmentation, crystals, appearance,
/// attributes) under a new object id, never the sender's. A no-op when object
/// ids run out.
pub(crate) fn give_transferred_item(
    world: &mut World,
    receiver: i32,
    src: &data::model::inventory::ItemInstance,
    count: i64,
) {
    let stackable = world
        .data
        .item_data
        .get(src.item_id)
        .is_some_and(|t| t.is_stackable);
    if let Some(new_oid) = world.alloc_object_id()
        && let Some(inv) = world.objects.get_component_mut::<Inventory>(&receiver)
    {
        let merged = stackable && inv.first_of_item(src.item_id).is_some();
        inv.insert_moved(&world.data.item_data, new_oid, src, count);
        record_item_change(world, receiver, src.item_id, count, "transfer");
        if !merged && world.quests.has_item_listener(src.item_id) {
            world
                .pending_item_events
                .push((receiver, src.item_id, stackable));
        }
    }
}

/// Non-stackables get one instance per unit; with `MultipleItemDrop` off only
/// one unit is created and the rest is lost. `None` only when object ids run
/// out, keeping what was already created.
pub(crate) fn add_inventory_item(
    world: &mut World,
    player_oid: i32,
    item_id: i32,
    count: i64,
) -> Option<Vec<i32>> {
    add_inventory_item_tracked(world, player_oid, item_id, count)
        .map(|added| added.into_iter().map(|(oid, _)| oid).collect())
}

/// The flag is true for a newly created instance and false for a stack that
/// only grew.
pub(crate) fn add_inventory_item_tracked(
    world: &mut World,
    player_oid: i32,
    item_id: i32,
    count: i64,
) -> Option<Vec<(i32, bool)>> {
    let added = add_inventory_item_inner(world, player_oid, item_id, count);
    // The audit is recorded here, not in the callers, so that no item source
    // escapes it.
    if let Some(added) = &added {
        record_item_change(world, player_oid, item_id, count, "add");
        if world.quests.has_item_listener(item_id) {
            let created = added.iter().any(|&(_, new)| new);
            world
                .pending_item_events
                .push((player_oid, item_id, created));
        }
    }
    added
}

fn add_inventory_item_inner(
    world: &mut World,
    player_oid: i32,
    item_id: i32,
    count: i64,
) -> Option<Vec<(i32, bool)>> {
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    if stackable {
        let existing_stack = world
            .objects
            .get_component::<Inventory>(&player_oid)
            .and_then(|inv| inv.first_of_item(item_id).map(|i| i.object_id));

        if let Some(stack_oid) = existing_stack {
            // Every adena gain comes through here, so the `MaxAdena` cap is
            // kept here.
            let count = if item_id == ADENA_ID {
                let held = adena(world, player_oid);
                let room = (world.cfg.character.max_adena - held).max(0);
                if room == 0 {
                    return Some(vec![(stack_oid, false)]);
                }
                count.min(room)
            } else {
                count
            };
            let inv = world
                .objects
                .get_component_mut::<Inventory>(&player_oid)
                .expect("checked");
            inv.add_item(&world.data.item_data, stack_oid, item_id, count);
            return Some(vec![(stack_oid, false)]);
        }
        let count = if item_id == ADENA_ID {
            count.min(world.cfg.character.max_adena)
        } else {
            count
        };
        let new_oid = world.alloc_object_id()?;
        let inv = world.objects.get_component_mut::<Inventory>(&player_oid)?;
        inv.add_item(&world.data.item_data, new_oid, item_id, count);
        return Some(vec![(new_oid, true)]);
    }

    let units = if world.cfg.general.multiple_item_drop {
        count.max(1)
    } else {
        1
    };
    let mut created = Vec::new();
    for _ in 0..units {
        let new_oid = world.alloc_object_id()?;
        let inv = world.objects.get_component_mut::<Inventory>(&player_oid)?;
        inv.add_item(&world.data.item_data, new_oid, item_id, 1);
        created.push((new_oid, true));
    }
    Some(created)
}

/// `count` is positive for a gain and negative for a loss.
pub(crate) fn record_item_change(
    world: &World,
    player_oid: i32,
    item_id: i32,
    count: i64,
    process: &str,
) {
    if world.cfg.general.gm_audit && crate::game_loop::helpers::is_gm(world, player_oid) {
        let gm = world
            .objects
            .get_component::<data::model::Player>(&player_oid)
            .map(|p| p.name.clone());
        commons::audit::record(
            commons::audit::Category::GmAudit,
            serde_json::json!({
                "gm": gm,
                "gm_oid": player_oid,
                "command": process,
                "item_id": item_id,
                "item_name": world.data.item_data.get(item_id).map(|t| t.name.clone()),
                "count": count,
            }),
        );
    }
    let equipable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(data::item_data::template::ItemTemplate::is_equipable);
    if !world.cfg.general.should_log_item(item_id, equipable) {
        return;
    }
    let (char_name, account) = match world
        .objects
        .get_component::<data::model::Player>(&player_oid)
    {
        Some(p) => (Some(p.name.clone()), None::<String>),
        None => (None, None),
    };
    commons::audit::record(
        commons::audit::Category::Item,
        serde_json::json!({
            "process": process,
            "char_name": char_name,
            "account": account,
            "oid": player_oid,
            "item_id": item_id,
            "item_name": world.data.item_data.get(item_id).map(|t| t.name.clone()),
            "count": count,
        }),
    );
}

/// Removal methods only note what left, because their callers hold `&mut
/// Inventory`; this turns the notes into audit records once per tick.
pub(crate) fn drain_item_audit(world: &mut World) {
    let owners: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| {
            world.comp_is::<Inventory>(*oid, data::model::inventory::Inventory::has_pending_audit)
        })
        .collect();

    for oid in owners {
        let Some(pending) = world
            .objects
            .get_component_mut::<Inventory>(&oid)
            .map(data::model::inventory::Inventory::take_pending_audit)
        else {
            continue;
        };
        for (item_id, count) in pending {
            record_item_change(world, oid, item_id, -count, "consume");
        }
    }
}

/// No `ExQuestItemList` here: the client appends it to the list it has, so
/// sending it without a full `ItemList` duplicates the whole quest tab.
pub(crate) fn give_item_with_earned_message(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_id: i32,
    count: i64,
) {
    let src = data::model::inventory::ItemInstance::detached(0, item_id, count, 0);
    give_item_with_earned_message_carrying(world, client_id, player, item_id, count, &src);
}

/// What `src` carries is stamped on the new instance before the
/// `InventoryUpdate` is built, or the client sees a +0 item.
pub(crate) fn give_item_with_earned_message_carrying(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_id: i32,
    count: i64,
    src: &data::model::inventory::ItemInstance,
) {
    if item_id == ADENA_ID {
        let room = (world.cfg.character.max_adena - adena(world, player)).max(0);
        let earned = count.min(room);
        if earned == 0 && count > 0 {
            crate::game_loop::helpers::send_sm_to_client(
                world,
                client_id,
                sm_ids::YOU_HAVE_FAILED_TO_EARN_S1_ADENA,
                &[SmParam::Long(count)],
            );
        } else {
            let sm = server_packets::system_message_with(
                sm_ids::YOU_HAVE_EARNED_S1_ADENA,
                &[SmParam::Long(earned)],
            );
            if earned > 0 {
                give_item_carrying(world, client_id, player, item_id, earned, src, sm);
            } else {
                send_to_client(world, client_id, sm);
            }
        }
        if adena(world, player) == world.cfg.character.max_adena {
            crate::game_loop::helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT,
            );
        }
        return;
    }
    let sm = earned_line(item_id, count);
    give_item_carrying(world, client_id, player, item_id, count, src, sm);
}

pub(crate) fn earned_line(item_id: i32, count: i64) -> Vec<u8> {
    if count > 1 {
        server_packets::system_message_with(
            sm_ids::YOU_HAVE_EARNED_S2_S1_S,
            &[SmParam::ItemName(item_id), SmParam::Long(count)],
        )
    } else {
        server_packets::system_message_with(
            sm_ids::YOU_HAVE_EARNED_S1,
            &[SmParam::ItemName(item_id)],
        )
    }
}

pub(crate) fn give_item_carrying(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_id: i32,
    count: i64,
    src: &data::model::inventory::ItemInstance,
    sm: Vec<u8>,
) {
    let Some(added) = add_inventory_item_tracked(world, player, item_id, count) else {
        warn!("quest give_items: object-id pool exhausted, dropping {item_id}×{count}");
        return;
    };
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        for &(oid, _) in &added {
            inv.carry_extras(oid, src);
        }
    }
    let changes = added_changes(world, player, &added);
    send_to_client(world, client_id, sm);
    send_inventory_update(world, player, &changes);
}

pub(crate) fn reduce_adena(world: &mut World, client_id: u32, player: i32, count: i64) -> bool {
    if count > adena(world, player) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA,
        );
        return false;
    }
    if count > 0 {
        if !take_items(world, client_id, player, ADENA_ID, count) {
            return false;
        }
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_ADENA_DISAPPEARED,
            &[SmParam::Long(count)],
        );
    }
    true
}

pub(crate) fn take_items(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_id: i32,
    count: i64,
) -> bool {
    let (changes, unequipped) = {
        let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) else {
            return false;
        };
        // `remove_item` clears the paperdoll silently, so note which worn
        // instances it took: a quest item can be a weapon in hand.
        let equipped_before = inv.equipped_object_ids();
        let changes = inv.remove_item(item_id, count);
        let unequipped = items::unequipped_by_removal(&equipped_before, &changes);
        (changes, unequipped)
    };
    if changes.is_empty() {
        return false;
    }
    // Unequip before the `InventoryUpdate` goes out, or the client keeps
    // rendering the destroyed item.
    items::finish_equipped_item_destroyed(world, client_id, player, &unequipped);
    send_inventory_update(world, player, &changes);
    true
}

pub(crate) fn send_disappeared(world: &World, client_id: u32, item_id: i32, count: i64) {
    if count > 1 {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S2_S1_S_DISAPPEARED,
            &[SmParam::ItemName(item_id), SmParam::Long(count)],
        );
    } else {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_DISAPPEARED,
            &[SmParam::ItemName(item_id)],
        );
    }
}

/// A negative `count` takes all there is. Several of a non-stackable are taken
/// only from unworn copies, all or nothing.
pub(crate) fn destroy_item_by_item_id(
    world: &mut World,
    player: i32,
    item_id: i32,
    count: i64,
) -> bool {
    let client_id = client_for_player(world, player).unwrap_or(0);
    if item_id == ADENA_ID {
        return reduce_adena(world, client_id, player, count);
    }
    let count = if count < 0 {
        count_of(world, player, item_id)
    } else {
        count
    };
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    let unworn_short = !stackable
        && count > 1
        && world
            .objects
            .get_component::<Inventory>(&player)
            .map_or(0, |inv| {
                inv.items()
                    .iter()
                    .filter(|it| {
                        it.item_id == item_id && inv.paperdoll_slot_of(it.object_id).is_none()
                    })
                    .count()
                    .to_i64()
            })
            < count;
    if count <= 0
        || unworn_short
        || count_of(world, player, item_id) < count
        || !take_items(world, client_id, player, item_id, count)
    {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::INCORRECT_ITEM_COUNT_2,
        );
        return false;
    }
    send_disappeared(world, client_id, item_id, count);
    true
}

/// Suppresses this player's inventory refreshes for 1500 ms.
pub(crate) fn block_inventory(world: &mut World, object_id: i32) {
    world.inventory_blocked.insert(object_id);
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(1500),
        crate::game_loop::scheduler::ScheduledTask::InventoryEnable { object_id },
    );
}

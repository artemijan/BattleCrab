use super::PetInfoKind;
use super::SIN_EATER_DISPLAY_ID;
use super::broadcast_summon_info;
use super::is_uncontrollable;
use super::recalculate_pet_stats;
use super::send_pet_info;
use super::send_pet_item_list;
use super::set_pet_link;
use super::start_feed;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::helpers::player_and_fields;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;

use crate::game_loop::world::World;
use data::model::components::stats::Vitals;
use data::model::components::summons::{PetOf, ServitorOf};
use network::server_packets;
pub(crate) fn active_pet_collar(world: &World, owner_oid: i32) -> Option<i32> {
    let pet = pet_of(world, owner_oid)?;
    world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&pet)
        .map(|p| p.collar_object_id)
}

pub(crate) fn pet_of(world: &World, owner_oid: i32) -> Option<i32> {
    let oid = world
        .objects
        .get_component::<data::model::components::summons::SummonRef>(&owner_oid)?
        .pet?;
    world
        .objects
        .get_component::<data::model::npc::Npc>(&oid)
        .map(|_| oid)
}
/// `None` until the pet is named.
pub(crate) fn pet_name(world: &World, owner_oid: i32, collar_object_id: i32) -> Option<String> {
    world
        .objects
        .get_component::<data::model::components::summons::PlayerPets>(&owner_oid)
        .and_then(|p| p.0.get(&collar_object_id))
        .and_then(|r| r.name.clone())
}

pub(crate) fn summon_pet_name(world: &World, summon_oid: i32) -> Option<String> {
    let pet = world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&summon_oid)?;
    let owner = world
        .objects
        .get_component::<data::model::components::summons::ServitorOf>(&summon_oid)?
        .owner_object_id;
    pet_name(world, owner, pet.collar_object_id)
}

pub(crate) fn summon_display_name(world: &World, summon_oid: i32, template_name: &str) -> String {
    let is_pet = world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&summon_oid);
    summon_pet_name(world, summon_oid).unwrap_or_else(|| {
        if is_pet {
            String::new()
        } else {
            template_name.to_string()
        }
    })
}

pub(crate) fn sync_pet_row(world: &mut World, owner_oid: i32) {
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        return;
    };
    let Some(pet) = world.comp_opt::<PetOf>(pet_oid).copied() else {
        return;
    };
    let (cur_hp, cur_mana) = world
        .objects
        .get_component::<Vitals>(&pet_oid)
        .map_or((0.0, 0.0), |v| (v.cur_hp, v.cur_mp));
    let name = pet_name(world, owner_oid, pet.collar_object_id);
    let row = data::model::rows::PetRow {
        collar_object_id: pet.collar_object_id,
        name,
        level: pet.level,
        cur_hp,
        cur_mp: cur_mana,
        exp: pet.exp,
        sp: pet.sp,
        fed: pet.fed,
        // Only the owner leaving the world sets this; a pet stored mid-session
        // stays in its collar at the next login.
        restore: false,
    };
    if let Some(pets) = world
        .objects
        .get_component_mut::<data::model::components::summons::PlayerPets>(&owner_oid)
    {
        pets.0.insert(row.collar_object_id, row);
    }
}

/// Must run after [`sync_pet_row`], which stores the flag as false.
pub(crate) fn mark_pet_for_restore(world: &mut World, owner_oid: i32) {
    let Some(collar) = active_pet_collar(world, owner_oid) else {
        return;
    };
    let restore = world.cfg.character.restore_pet_on_reconnect;
    if let Some(row) = world
        .objects
        .get_component_mut::<data::model::components::summons::PlayerPets>(&owner_oid)
        .and_then(|pets| pets.0.get_mut(&collar))
    {
        row.restore = restore;
    }
}

/// The pending collar is taken, so a stale one can never summon a second pet.
/// The collar's object id is the pet's identity.
pub(crate) fn summon_pet(world: &mut World, owner_oid: i32) -> Option<i32> {
    use network::server_packets::sm_ids;

    world
        .objects
        .get_component::<data::model::Player>(&owner_oid)?;
    if pet_of(world, owner_oid).is_some()
        || world
            .objects
            .get_component::<data::model::Player>(&owner_oid)
            .is_some_and(data::model::Player::is_mounted)
    {
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::YOU_ALREADY_HAVE_A_PET);
        return None;
    }
    let collar_object_id = world
        .objects
        .get_component_mut::<data::model::Player>(&owner_oid)
        .and_then(|p| p.pending_pet_collar.take())?;

    let collar_item_id = inventory::item_id_of(world, owner_oid, collar_object_id)?;

    let npc_id = world.data.pet_data.by_item_id(collar_item_id)?.npc_id;

    let saved = world
        .objects
        .get_component::<data::model::components::summons::PlayerPets>(&owner_oid)
        .and_then(|p| p.0.get(&collar_object_id).cloned());

    let owner_level = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map_or(1, |p| p.level);
    let (template_level, display_id) = world
        .data
        .npc_data
        .get(npc_id)
        .map_or((1, npc_id), |t| (t.level, t.display_id));

    let level = match &saved {
        Some(row) => row.level,
        None if display_id == SIN_EATER_DISPLAY_ID => owner_level,
        None => template_level,
    };
    let mut synced = false;
    let (level, max_fed, exp_floor) = {
        let t = world.data.pet_data.by_item_id(collar_item_id)?;
        let level = level.max(t.min_level());
        let level = if t.sync_level && level != owner_level {
            synced = true;
            t.synced_level(owner_level)
        } else {
            level
        };
        (level, t.max_meal(level), t.exp_for_level(level))
    };

    let pos = maybe_position(world, owner_oid)?;
    let pet_oid = crate::game_loop::npc::spawn::spawn_npc_at(
        world,
        npc_id,
        pos.x + 50,
        pos.y + 100,
        pos.z,
        pos.heading,
    )?;

    world.set_summon_owner(
        pet_oid,
        ServitorOf {
            owner_object_id: owner_oid,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: true,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
    world.objects.add_components(
        &pet_oid,
        PetOf {
            collar_object_id,
            fed: saved.as_ref().map_or(max_fed, |r| r.fed.min(max_fed)),
            max_fed,
            level,
            // A stored exp below the level's floor is raised to it, so a
            // retuned exp curve can't demote a pet.
            exp: saved
                .as_ref()
                .filter(|_| !synced)
                .map_or(exp_floor, |r| r.exp.max(exp_floor)),
            sp: saved.as_ref().map_or(0, |r| r.sp),
            exp_before_death: 0,
        },
    );

    // Stats first: they set the max HP/MP the vitals below are measured
    // against.
    recalculate_pet_stats(world, pet_oid);

    if let Some(v) = world.objects.get_component_mut::<Vitals>(&pet_oid) {
        if let Some(row) = &saved {
            v.cur_hp = row.cur_hp.min(f64::from(v.max_hp));
            v.cur_mp = row.cur_mp.min(f64::from(v.max_mp));
        } else {
            v.cur_hp = f64::from(v.max_hp);
            v.cur_mp = f64::from(v.max_mp);
        }
    }
    // A pet stored with less than 1 HP comes back dead.
    if saved.as_ref().is_some_and(|r| r.cur_hp < 1.0)
        && let Some(v) = world.objects.get_component_mut::<Vitals>(&pet_oid)
    {
        v.dead = true;
        v.cur_hp = 0.0;
    }
    set_pet_link(world, owner_oid, Some(pet_oid));
    super::sync_collar_enchant(world, owner_oid, pet_oid);
    // Must run after the owner link above, or the conditions don't see the pet
    // as a summon.
    unequip_items_this_pet_cannot_wear(world, owner_oid, pet_oid);
    crate::game_loop::stats::weight::refresh_pet_weight_penalty(world, pet_oid);
    super::restore::restore_effects(world, pet_oid);
    start_feed(world, pet_oid);
    if let Some(row) = &saved {
        crate::game_loop::servitor::pet_name::sync_collar_flag(
            world,
            owner_oid,
            collar_object_id,
            row.name.is_some(),
        );
    }
    send_pet_info(world, owner_oid, pet_oid, PetInfoKind::Summoned);
    broadcast_summon_info(world, pet_oid, true);
    send_pet_item_list(world, owner_oid);
    (world.script_hooks.on_pet_summoned)(world, pet_oid);
    if let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, pet_oid) {
        crate::game_loop::quests::dispatch::notify_summon_spawn(world, owner_oid, pet_oid, npc_id);
    }
    Some(pet_oid)
}

/// Using a worn item takes it off.
pub(crate) fn equip_pet_item(world: &mut World, owner_oid: i32, pet_oid: i32, object_id: i32) {
    let World { data, objects, .. } = world;
    let Some(pi) = objects.get_component_mut::<data::model::inventory::PetInventory>(&owner_oid)
    else {
        return;
    };
    let worn = pi.0.paperdoll_slot_of(object_id).is_some();
    if worn {
        pi.0.unequip_item(object_id);
    } else {
        pi.0.equip_item(
            &data.item_data,
            object_id,
            data::model::inventory::OpenSlots::NONE,
        );
    }
    // Pet gear grants the owner no item skills: the paperdoll events are
    // dropped.
    pi.0.take_paperdoll_events();
    recalculate_pet_stats(world, pet_oid);
    send_pet_item_list(world, owner_oid);
    send_pet_info(world, owner_oid, pet_oid, PetInfoKind::Default);
    broadcast_summon_info(world, pet_oid, false);
}

const PET_PICKUP_RANGE: f64 = 36.0;

pub(crate) fn handle_request_pet_get_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((owner_oid, item_oid)) = player_and_fields::<i32>(world, client_id, body) else {
        return;
    };
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    };
    let Some(ground) = world
        .objects
        .get_component::<data::model::components::commerce::GroundItem>(&item_oid)
        .cloned()
    else {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    };
    let on_castle_ticket = crate::game_loop::siege::doors::castle_grounds_at(world, item_oid)
        .is_some_and(|castle_id| {
            world
                .data
                .castle_siege_guards
                .by_item(castle_id, ground.item_id)
                .is_some()
        });
    if on_castle_ticket || ground.item_id == data::model::fort::COMBAT_FLAG {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    if helpers::is_dead(world, pet_oid)
        || crate::game_loop::skills::abnormal::is_control_blocked(world, pet_oid)
    {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    if is_uncontrollable(world, pet_oid) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::WHEN_YOUR_PET_S_HUNGER_GAUGE_IS_AT_0_YOU_CANNOT_USE_YOUR_PET,
        );
        return;
    }

    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&pet_oid) {
        l.following = false;
    }
    world.objects.add_components(
        &pet_oid,
        data::model::components::summons::SummonPickup {
            item_object_id: item_oid,
        },
    );
    pet_pickup_think(world, pet_oid);
}

/// Returns `true` while the errand is running, so the caller skips the follow
/// tick.
pub(crate) fn pet_pickup_think(world: &mut World, pet_oid: i32) -> bool {
    let Some(order) = world
        .objects
        .get_component::<data::model::components::summons::SummonPickup>(&pet_oid)
        .copied()
    else {
        return false;
    };
    let item_oid = order.item_object_id;
    let gone = !world
        .objects
        .has_component::<data::model::components::commerce::GroundItem>(&item_oid);
    if gone || helpers::is_dead(world, pet_oid) {
        end_pickup(world, pet_oid);
        return false;
    }
    let Some((item_pos, pet_pos)) = position::positions_of(world, item_oid, pet_oid) else {
        end_pickup(world, pet_oid);
        return false;
    };
    if item_pos.distance_2d(&pet_pos) > PET_PICKUP_RANGE {
        crate::game_loop::ai::move_npc_to(world, pet_oid, item_pos.x, item_pos.y, item_pos.z);
        return true;
    }
    end_pickup(world, pet_oid);
    pet_pickup_item(world, pet_oid, item_oid);
    false
}

fn end_pickup(world: &mut World, pet_oid: i32) {
    world
        .objects
        .remove_component::<data::model::components::summons::SummonPickup>(&pet_oid);
    let hold = world
        .objects
        .has_component::<data::model::components::summons::SummonHold>(&pet_oid);
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&pet_oid) {
        l.following = !hold;
    }
}

pub(super) fn put_in_pet_bag(
    world: &mut World,
    owner_oid: i32,
    item_oid: i32,
    item: &data::model::inventory::ItemInstance,
    count: i64,
) {
    let World { data, objects, .. } = world;
    if let Some(pi) = objects.get_component_mut::<data::model::inventory::PetInventory>(&owner_oid)
    {
        pi.0.insert_moved(&data.item_data, item_oid, item, count);
    }
}

/// Loot protection and party distribution are judged by the owner, not the pet.
fn pet_pickup_item(world: &mut World, pet_oid: i32, item_oid: i32) {
    use data::model::components::commerce::GroundItem;
    use network::server_packets::{SmParam, sm_ids};
    let Some(owner_oid) = super::owner_of(world, pet_oid) else {
        return;
    };
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, owner_oid) else {
        return;
    };
    let Some(g) = world
        .objects
        .get_component::<GroundItem>(&item_oid)
        .cloned()
    else {
        return;
    };
    if crate::game_loop::items::cursed_weapon::is_cursed_item(world, g.item_id) {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
            &[SmParam::ItemName(g.item_id)],
        );
        return;
    }
    if g.item_id == data::model::fort::COMBAT_FLAG {
        return;
    }
    if !crate::game_loop::items::ground_items::drop_protection_allows(world, &g, owner_oid) {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
            &[SmParam::ItemName(g.item_id)],
        );
        return;
    }
    let sharing_party = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&owner_oid)
        .map(|r| r.0)
        .filter(|id| {
            world.parties.get(id).is_some_and(|p| {
                !matches!(p.distribution, data::model::party::LootRule::FindersKeepers)
            })
        });
    if sharing_party.is_none() && !pet_inventory_has_room(world, owner_oid, g.item_id) {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_PET_CANNOT_CARRY_ANY_MORE_ITEMS,
        );
        return;
    }
    if g.owner_id != 0
        && world.tick < g.owner_until_tick
        && g.owner_id != owner_oid
        && !crate::game_loop::party::command_channel::is_in_looter_party(
            world, owner_oid, g.owner_id,
        )
    {
        let (id, params) = if g.item_id == data::item_data::ADENA_ID {
            (
                sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1_ADENA,
                vec![SmParam::Long(g.count)],
            )
        } else if g.count > 1 {
            (
                sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S2_S1_S,
                vec![SmParam::ItemName(g.item_id), SmParam::Long(g.count)],
            )
        } else {
            (
                sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
                vec![SmParam::ItemName(g.item_id)],
            )
        };
        crate::game_loop::helpers::send_action_failed(world, client_id);
        crate::game_loop::helpers::send_sm_to_client(world, client_id, id, &params);
        return;
    }
    let Some(region) = position::region_cell_of(world, item_oid) else {
        return;
    };
    if let Some(at) = maybe_position(world, item_oid) {
        crate::game_loop::net::broadcast::broadcast_near_region_in(
            world,
            region,
            crate::game_loop::helpers::instance_of(world, item_oid),
            &server_packets::get_item(pet_oid, item_oid, at.x, at.y, at.z),
        );
    }
    crate::game_loop::items::ground_items::link_pickup(world, item_oid, owner_oid);
    crate::game_loop::items::ground_items::despawn_ground_item(world, item_oid, region);
    let src = g.carried.unwrap_or_else(|| {
        data::model::inventory::ItemInstance::detached(0, g.item_id, g.count, g.enchant)
    });

    // A herb is destroyed whatever its handler answers.
    let herb_handler = world
        .data
        .item_data
        .get(g.item_id)
        .filter(|t| t.ex_immediate_effect)
        .map(|t| t.handler);
    if let Some(handler) = herb_handler {
        put_in_pet_bag(world, owner_oid, item_oid, &src, g.count);
        super::pet_items::use_item(world, owner_oid, pet_oid, item_oid, handler);
        if let Some(pi) = world
            .objects
            .get_component_mut::<data::model::inventory::PetInventory>(&owner_oid)
        {
            pi.0.remove_by_object_id(item_oid, g.count);
        }
        send_pet_info(world, owner_oid, pet_oid, PetInfoKind::Default);
        return;
    }

    let (id, params) = if g.item_id == data::item_data::ADENA_ID {
        (
            sm_ids::YOUR_PET_PICKED_UP_S1_ADENA,
            vec![SmParam::Long(g.count)],
        )
    } else if src.enchant_level > 0 {
        (
            sm_ids::YOUR_PET_PICKED_UP_S1_S2,
            vec![
                SmParam::Int(src.enchant_level),
                SmParam::ItemName(g.item_id),
            ],
        )
    } else if g.count > 1 {
        (
            sm_ids::YOUR_PET_PICKED_UP_S2_S1_S,
            vec![SmParam::Long(g.count), SmParam::ItemName(g.item_id)],
        )
    } else {
        (
            sm_ids::YOUR_PET_PICKED_UP_S1,
            vec![SmParam::ItemName(g.item_id)],
        )
    };
    crate::game_loop::helpers::send_sm_to_client(world, client_id, id, &params);

    let owner_at = maybe_position(world, owner_oid).map(|p| (p.x, p.y));
    if let (Some(party_id), Some(owner_at)) = (sharing_party, owner_at) {
        if g.item_id == data::item_data::ADENA_ID {
            crate::game_loop::party::distribute_item(
                world, party_id, owner_oid, g.item_id, g.count, owner_at,
            );
            return;
        }
        let (looter, looter_client) = crate::game_loop::items::ground_items::party_looter(
            world, owner_oid, client_id, g.item_id, owner_at,
        );
        inventory::give_item_with_earned_message_carrying(
            world,
            looter_client,
            looter,
            g.item_id,
            g.count,
            &src,
        );
        crate::game_loop::items::ground_items::announce_party_loot(
            world, party_id, looter, g.item_id, g.count,
        );
        return;
    }

    put_in_pet_bag(world, owner_oid, item_oid, &src, g.count);
    send_pet_item_list(world, owner_oid);
    crate::game_loop::stats::weight::refresh_pet_weight_penalty(world, pet_oid);
}

pub(crate) fn pet_inventory_has_room(world: &World, owner_oid: i32, item_id: i32) -> bool {
    let Some(pi) = world
        .objects
        .get_component::<data::model::inventory::PetInventory>(&owner_oid)
    else {
        return false;
    };
    let (stackable, herb) = world
        .data
        .item_data
        .get(item_id)
        .map_or((false, false), |t| (t.is_stackable, t.ex_immediate_effect));
    let slots = usize::from(!(herb || stackable && pi.0.count_of(item_id) > 0));
    pi.0.items().len() + slots <= world.cfg.npc.inventory_maximum_pet
}

fn unequip_items_this_pet_cannot_wear(world: &mut World, owner_oid: i32, pet_oid: i32) {
    let worn: Vec<(i32, i32)> = world
        .objects
        .get_component::<data::model::inventory::PetInventory>(&owner_oid)
        .map_or_default(|pi| {
            pi.0.equipped_items()
                .iter()
                .map(|i| (i.object_id, i.item_id))
                .collect()
        });
    let failing: Vec<i32> = worn
        .into_iter()
        .filter(|&(_, item_id)| {
            world.data.item_data.get(item_id).is_some_and(|t| {
                !crate::game_loop::items::check_condition(world, pet_oid, t, false)
            })
        })
        .map(|(object_id, _)| object_id)
        .collect();
    if failing.is_empty() {
        return;
    }
    if let Some(pi) = world
        .objects
        .get_component_mut::<data::model::inventory::PetInventory>(&owner_oid)
    {
        for object_id in failing {
            pi.0.unequip_item(object_id);
        }
        // Pet gear grants the owner no item skills: the paperdoll events are
        // dropped.
        pi.0.take_paperdoll_events();
    }
    recalculate_pet_stats(world, pet_oid);
}

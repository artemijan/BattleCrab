//! Servitor visibility and lifetime: the `SummonInfo` broadcast, the 5 s
//! life tick with its consume cost, and owner-logout cleanup.

use super::LEASH_DISTANCE;
use super::LIFE_TICK_SECS;
use super::sync_pet_row;
use super::sync_summon_row;
use super::unsummon_servitor;
use crate::game_loop::character::inventory;
use crate::game_loop::space::position;
use crate::game_loop::{helpers, npc};
use crate::model::components;

use crate::game_loop::time::TICKS_PER_SECOND;

use crate::network::server_packets;
use crate::world::World;
/// The summon as another player sees it: `ExPetInfo` for a pet, `SummonInfo`
/// for a servitor. `value` is the header byte (0 teleported, 1 default,
/// 2 summoned); `show_animation` is `isShowSummonAnimation()`.
pub(crate) fn summon_npc_info(
    world: &World,
    summon_oid: i32,
    value: u8,
    show_animation: bool,
) -> Option<Vec<u8>> {
    let owner = super::owner_of(world, summon_oid)
        .or_else(|| super::extra_servitor_owner(world, summon_oid))?;
    let npc = world
        .objects
        .get_component::<crate::model::npc::Npc>(&summon_oid)?;
    let t = npc.template(world)?;
    let pos = world
        .objects
        .get_component::<components::space::Position>(&summon_oid)?;
    let vitals = world
        .objects
        .get_component::<components::stats::Vitals>(&summon_oid)?;
    let speeds = world
        .objects
        .get_component::<components::stats::Speeds>(&summon_oid)?;
    let combat = world
        .objects
        .get_component::<components::stats::CombatStats>(&summon_oid)?;
    let owner_name = world
        .objects
        .get_component::<crate::model::Player>(&owner)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    // `Summon.isBetrayed()`.
    let betrayed = crate::game_loop::abnormal::flags_of(world, summon_oid)
        & crate::model::skill::effect_flag::BETRAYED
        != 0;
    Some(server_packets::summon_info(
        summon_oid,
        t,
        pos,
        vitals,
        speeds,
        combat,
        &owner_name,
        0, // relation — the per-viewer PvP relation isn't resolved here yet
        value,
        show_animation,
        betrayed,
        super::summon_type(world, summon_oid) == 2,
    ))
}

/// Java `Summon.broadcastNpcInfo(value)`: [`summon_npc_info`] to every nearby
/// player except the owner (who has the `PetSummonInfo` view).
pub(crate) fn broadcast_summon_info(
    world: &mut World,
    summon_oid: i32,
    value: u8,
    show_animation: bool,
) {
    use crate::model::components::space::RegionCell;
    let Some(owner) = super::owner_of(world, summon_oid)
        .or_else(|| super::extra_servitor_owner(world, summon_oid))
    else {
        return;
    };
    let Some(region) = position::region_cell_of(world, summon_oid) else {
        return;
    };
    let Some(pkt) = summon_npc_info(world, summon_oid, value, show_animation) else {
        return;
    };
    for cs in world.clients.values() {
        let crate::session::ClientSession::InGame(session) = cs else {
            continue;
        };
        let viewer = session.player_object_id();
        if viewer == owner {
            continue; // the owner has the PetInfo view
        }
        let Some(vr) = world.objects.get_component::<RegionCell>(&viewer) else {
            continue;
        };
        if crate::world::regions_adjacent(region, vr.0) {
            cs.send(pkt.clone());
        }
    }
}

/// Java `Summon.updateAndBroadcastStatus(value)`: `PetSummonInfo` and
/// `PetStatusUpdate` to the owner, [`broadcast_summon_info`] to everyone
/// else, and `ExPartyPetWindowUpdate` to the owner's party mates.
pub(crate) fn update_and_broadcast_status(world: &mut World, summon_oid: i32, value: u8) {
    let Some(owner) = super::owner_of(world, summon_oid) else {
        return;
    };
    let kind = match value {
        0 => super::PetInfoKind::Teleported,
        2 => super::PetInfoKind::Summoned,
        _ => super::PetInfoKind::Default,
    };
    super::send_pet_info(world, owner, summon_oid, kind);
    if let Some(pkt) = pet_status_update(world, owner, summon_oid) {
        helpers::send_to_player(world, owner, pkt);
    }
    broadcast_summon_info(world, summon_oid, value, false);
    broadcast_party_pet_window(world, owner, summon_oid, true);
}

/// The head of `Summon.onSpawn`. `AddVisibleObject` first shows the summon with
/// its spawn animation (`sendInfo`: the owner's `PetSummonInfo`, everyone
/// else's `SummonInfo`), then `onSpawn` runs `updateAndBroadcastStatus(0)` and
/// sends the `RelationChanged` rows. The caller adds the pet's extra packets
/// and then [`broadcast_party_pet_window`]'s Add.
pub(crate) fn on_summon_spawn(world: &mut World, owner: i32, summon_oid: i32) {
    super::send_pet_info(world, owner, summon_oid, super::PetInfoKind::Summoned);
    broadcast_summon_info(world, summon_oid, 0, true);
    update_and_broadcast_status(world, summon_oid, 0);
    send_summon_relation(world, owner, summon_oid);
}

/// `Summon.onSpawn`'s `RelationChanged` rows: the summon as its owner sees it,
/// then as every player in range sees it (`isAutoAttackable` for them).
fn send_summon_relation(world: &World, owner: i32, summon_oid: i32) {
    use crate::game_loop::character::player_info::relation_to;
    use crate::model::components::space::RegionCell;
    let (_, flag) = crate::game_loop::combat::pvp::relation_parts(world, owner);
    helpers::send_to_player(
        world,
        owner,
        server_packets::relation_changed(
            summon_oid,
            relation_to(world, owner, owner),
            false,
            0,
            flag,
        ),
    );
    let Some(region) = position::region_cell_of(world, summon_oid) else {
        return;
    };
    for cs in world.clients.values() {
        let crate::session::ClientSession::InGame(session) = cs else {
            continue;
        };
        let viewer = session.player_object_id();
        if viewer == owner {
            continue;
        }
        let Some(vr) = world.objects.get_component::<RegionCell>(&viewer) else {
            continue;
        };
        if crate::world::regions_adjacent(region, vr.0) {
            cs.send(server_packets::relation_changed(
                summon_oid,
                relation_to(world, owner, viewer),
                crate::game_loop::combat::pvp::is_player_auto_attackable(world, viewer, owner),
                0,
                flag,
            ));
        }
    }
}

/// Java `Summon.broadcastStatusUpdate`: a summon's HP/MP change also runs
/// `updateAndBroadcastStatus(1)`. No-op for anything that is not a summon.
pub(crate) fn on_status_update(world: &mut World, oid: i32) {
    if super::owner_of(world, oid).is_some() {
        update_and_broadcast_status(world, oid, 1);
    }
}

/// `new PetStatusUpdate(summon)`.
fn pet_status_update(world: &World, owner: i32, summon_oid: i32) -> Option<Vec<u8>> {
    let pos = world
        .objects
        .get_component::<components::space::Position>(&summon_oid)?;
    let vitals = world
        .objects
        .get_component::<components::stats::Vitals>(&summon_oid)?;
    let template = npc::npc_template(world, summon_oid)?;
    let link = world
        .objects
        .get_component::<components::summons::ServitorOf>(&summon_oid)?;
    let pet = world
        .objects
        .get_component::<components::summons::PetOf>(&summon_oid);
    // `getTitle()`: the owner's name, set when the pet or servitor is made.
    let title = world
        .objects
        .get_component::<crate::model::Player>(&owner)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let max_pet_level = i32::from(world.data.experience.max_pet_level);
    let (fed, level, exp, this_level, next_level) = match pet {
        // `Pet.getCurrentFed`/`getMaxFed`, `PetStat`'s level, exp and the
        // species' per-level exp.
        Some(p) => {
            let species = world.data.pet_data.get(template.id);
            let at = |level: i32| species.map_or(0, |s| s.exp_for_level(level));
            (
                (p.fed, p.max_fed),
                p.level,
                p.exp,
                if p.level >= max_pet_level {
                    0
                } else {
                    at(p.level)
                },
                if p.level >= max_pet_level - 1 {
                    0
                } else {
                    at(p.level + 1)
                },
            )
        }
        // `getLifeTimeRemaining`/`getLifeTime` in the fed pair; the template
        // level; `ExperienceData`'s curve.
        None => {
            let total = if link.life_time_secs > 0 {
                link.life_time_secs.saturating_mul(1000)
            } else {
                i32::MAX
            };
            let level = template.level;
            let at = |level: i32| world.data.experience.exp_for_level(level);
            (
                (link.life_remaining_ms, total),
                level,
                0,
                if level >= max_pet_level { 0 } else { at(level) },
                if level >= max_pet_level - 1 {
                    0
                } else {
                    at(level + 1)
                },
            )
        }
    };
    Some(server_packets::pet_status_update(
        super::summon_type(world, summon_oid),
        summon_oid,
        pos,
        &title,
        fed,
        vitals,
        level,
        (exp, this_level, next_level),
    ))
}

/// `party.broadcastToPartyMembers(owner, new ExPartyPetWindowAdd/Update(this))`.
pub(crate) fn broadcast_party_pet_window(world: &World, owner: i32, summon_oid: i32, update: bool) {
    let Some(members) = crate::game_loop::party::party_members(world, owner) else {
        return;
    };
    let Some(pkt) = party_pet_window(world, owner, summon_oid, update) else {
        return;
    };
    for member in members.into_iter().filter(|&m| m != owner) {
        helpers::send_to_player(world, member, pkt.clone());
    }
}

/// `new ExPartyPetWindowAdd(summon)` / `new ExPartyPetWindowUpdate(summon)`.
pub(crate) fn party_pet_window(
    world: &World,
    owner: i32,
    summon_oid: i32,
    update: bool,
) -> Option<Vec<u8>> {
    let template = npc::npc_template(world, summon_oid)?;
    let vitals = world
        .objects
        .get_component::<components::stats::Vitals>(&summon_oid)?;
    Some(server_packets::ex_party_pet_window(
        update,
        summon_oid,
        template.display_id,
        super::summon_type(world, summon_oid),
        owner,
        vitals,
    ))
}

/// `Summon.deleteMe` / `unSummon`: `PetDelete` to the owner and
/// `ExPartyPetWindowDelete` to the party mates. Run from the NPC despawn, so
/// every way a summon leaves the world sends it.
pub(crate) fn on_summon_despawn(world: &World, summon_oid: i32) {
    let Some(owner) = super::owner_of(world, summon_oid)
        .or_else(|| super::extra_servitor_owner(world, summon_oid))
    else {
        return;
    };
    let summon_type = super::summon_type(world, summon_oid);
    helpers::send_to_player(
        world,
        owner,
        server_packets::pet_delete(summon_type, summon_oid),
    );
    if let Some(members) = crate::game_loop::party::party_members(world, owner) {
        let pkt = server_packets::ex_party_pet_window_delete(summon_oid, summon_type, owner);
        for member in members.into_iter().filter(|&m| m != owner) {
            helpers::send_to_player(world, member, pkt.clone());
        }
    }
}

/// Java `Servitor.run()` — the 5-second upkeep tick.
///
/// In order: lifetime countdown (expiry → "Your servitor passed away" +
/// unsummon), the periodic upkeep item (missing → "not enough items" +
/// unsummon), the remain-time bar, and the far-from-owner leash. Reschedules
/// itself while the servitor lives, which is Java's `_summonLifeTask` cancelled
/// on death/despawn.
pub(crate) fn handle_life_tick(world: &mut World, servitor_oid: i32) {
    use crate::network::server_packets::{SmParam, sm_ids};
    let Some(link) = world
        .objects
        .get_component::<components::summons::ServitorOf>(&servitor_oid)
        .copied()
    else {
        return;
    };
    // Dead or already gone → the chain ends (Java cancels the task).
    if helpers::is_dead(world, servitor_oid) {
        return;
    }
    let owner = link.owner_object_id;

    // 1. Lifetime. The run takes its 5 s off first (`_lifeTimeRemaining -=
    // usedtime`), and the servitor is gone once that goes below zero.
    let remaining_ms = link.life_remaining_ms.saturating_sub(5000);
    if let Some(l) = world
        .objects
        .get_component_mut::<components::summons::ServitorOf>(&servitor_oid)
    {
        l.life_remaining_ms = remaining_ms;
    }
    if link.life_time_secs > 0 && remaining_ms < 0 {
        notify_owner(world, owner, sm_ids::YOUR_SERVITOR_PASSED_AWAY, &[]);
        unsummon_servitor(world, owner);
        return;
    }

    // 2. Upkeep item. The period is the template's, not a constant: a siege
    // weapon pays every 60 s where every other servitor pays every 240 s.
    let interval =
        super::consume_interval_secs(world, npc::npc_id_of(world, servitor_oid).unwrap_or(0));
    if link.consume_item_id > 0 && world.tick >= link.next_consume_tick {
        // `destroyItemByItemId` — take the upkeep item, or fail.
        use crate::model::inventory::Inventory;
        let have = world
            .objects
            .get_component::<Inventory>(&owner)
            .map(|inv| inv.count_of(link.consume_item_id))
            .unwrap_or(0);
        let taken = have >= link.consume_item_count;
        if taken {
            let changes = world
                .objects
                .get_component_mut::<Inventory>(&owner)
                .map(|inv| inv.remove_item(link.consume_item_id, link.consume_item_count))
                .unwrap_or_default();
            inventory::send_inventory_update(world, owner, changes);
            notify_owner(
                world,
                owner,
                sm_ids::A_SUMMONED_MONSTER_USES_S1,
                &[SmParam::ItemName(link.consume_item_id)],
            );
            if let Some(l) = world
                .objects
                .get_component_mut::<components::summons::ServitorOf>(&servitor_oid)
            {
                l.next_consume_tick = world.tick + interval * TICKS_PER_SECOND;
            }
        } else {
            notify_owner(
                world,
                owner,
                sm_ids::NOT_ENOUGH_ITEMS_TO_MAINTAIN_SERVITOR,
                &[],
            );
            unsummon_servitor(world, owner);
            return;
        }
    }

    // 3. The remaining-time bar. `lifeTime <= 0` is `Integer.MAX_VALUE`, which
    // still counts as a lifetime, so the bar goes out for every servitor. The
    // times are milliseconds.
    let total = if link.life_time_secs > 0 {
        link.life_time_secs.saturating_mul(1000)
    } else {
        i32::MAX
    };
    helpers::send_to_player(
        world,
        owner,
        server_packets::set_summon_remain_time(total, remaining_ms),
    );

    // 4. The leash — "using same task to check if owner is in visible range".
    // A servitor left too far behind is dragged back into follow whatever it
    // was doing, so an ordered attack can't strand it across the map.
    if crate::geo::distance::distance_3d(world, servitor_oid, owner)
        .is_some_and(|d| d > LEASH_DISTANCE)
    {
        if let Some(l) = world
            .objects
            .get_component_mut::<components::summons::ServitorOf>(&servitor_oid)
        {
            l.following = true;
        }
        crate::game_loop::npc::ai::set_active_intention(world, servitor_oid);
    }

    world.scheduler.schedule(
        world.tick + LIFE_TICK_SECS * TICKS_PER_SECOND,
        crate::scheduler::ScheduledTask::ServitorLifeTick { servitor_oid },
    );
}

pub(super) fn notify_owner(
    world: &World,
    owner_oid: i32,
    sm: i16,
    params: &[server_packets::SmParam],
) {
    helpers::send_sm_to_player(world, owner_oid, sm, params);
}

/// The owner left the world (logout/disconnect) — their servitor goes with
/// them. Java stores it in `CharSummonTable` for `RestoreServitorOnReconnect`;
/// persistence is a later slice, so this just removes it.
pub(crate) fn on_owner_leave_world(world: &mut World, owner_oid: i32) {
    // Capture the summon's state before the entity goes away — after
    // `unsummon_servitor` there is nothing left to read it from.
    sync_pet_row(world, owner_oid);
    sync_summon_row(world, owner_oid);
    unsummon_servitor(world, owner_oid);
}

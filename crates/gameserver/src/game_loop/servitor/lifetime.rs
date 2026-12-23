//! Servitor visibility and lifetime: the `SummonInfo` broadcast, the 5 s
//! life tick with its consume cost, and owner-logout cleanup.

use super::LEASH_DISTANCE;
use super::LIFE_TICK_SECS;
use super::sync_pet_row;
use super::sync_summon_row;
use super::unsummon;
use crate::game_loop::character::inventory;
use crate::game_loop::space::position;
use crate::game_loop::{helpers, npc};
use crate::model::components;

use crate::game_loop::time::TICKS_PER_SECOND;

use crate::network::server_packets;
use crate::world::World;
/// `SummonInfo` (a pet: `ExPetInfo`) to every nearby player except the owner
/// (who has the `PetInfo` view) — Java's `Summon.broadcastNpcInfo`. Used when
/// the servitor first appears.
pub(crate) fn broadcast_summon_info(world: &mut World, servitor_oid: i32, summoned: bool) {
    use crate::model::components::space::RegionCell;
    let Some(link) = world
        .objects
        .get_component::<components::summons::ServitorOf>(&servitor_oid)
        .copied()
    else {
        return;
    };
    let Some(region) = position::region_cell_of(world, servitor_oid) else {
        return;
    };
    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&servitor_oid)
    else {
        return;
    };
    let Some(t) = npc.template(world) else { return };
    let (Some(pos), Some(vitals), Some(speeds), Some(combat)) = (
        world
            .objects
            .get_component::<components::space::Position>(&servitor_oid),
        world
            .objects
            .get_component::<components::stats::Vitals>(&servitor_oid),
        world
            .objects
            .get_component::<components::stats::Speeds>(&servitor_oid),
        world
            .objects
            .get_component::<components::stats::CombatStats>(&servitor_oid),
    ) else {
        return;
    };
    let owner_name = world
        .objects
        .get_component::<crate::model::Player>(&link.owner_object_id)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    // `Summon.isBetrayed()` — read before the borrow, since the packet build
    // holds references into `world.objects`.
    let betrayed = crate::game_loop::abnormal::flags_of(world, servitor_oid)
        & crate::model::skill::effect_flag::BETRAYED
        != 0;
    let is_pet = world
        .objects
        .has_component::<crate::model::components::summons::PetOf>(&servitor_oid);
    let summon_name = crate::game_loop::servitor::pet::summon_pet_name(world, servitor_oid)
        .unwrap_or_else(|| {
            if is_pet {
                String::new()
            } else {
                t.name.clone()
            }
        });
    let pkt = server_packets::summon_info(
        servitor_oid,
        t,
        pos,
        vitals,
        speeds,
        combat,
        &owner_name,
        &summon_name,
        0,
        summoned,
        betrayed,
        is_pet,
    );
    for cs in world.clients.values() {
        let crate::session::ClientSession::InGame(session) = cs else {
            continue;
        };
        let viewer = session.player_object_id();
        if viewer == link.owner_object_id {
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

    // 1. Lifetime.
    if world.tick >= link.expires_at_tick {
        notify_owner(world, owner, sm_ids::YOUR_SERVITOR_PASSED_AWAY, &[]);
        unsummon(world, servitor_oid);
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
                sm_ids::SINCE_YOU_DO_NOT_HAVE_ENOUGH_ITEMS_TO_MAINTAIN_THE_SERVITOR_S_STAY_THE_SERVITOR_HAS_DISAPPEARED,
                &[],
            );
            unsummon(world, servitor_oid);
            return;
        }
    }

    // 3. The remaining-time bar — `new SetSummonRemainTime(_lifeTime,
    // _lifeTimeRemaining)`, both in milliseconds. Java's counter has already
    // had this run's 5 s taken off (`_lifeTimeRemaining -= usedtime` heads
    // `run()`), so the bar reads one tick less than the time actually left.
    if link.life_time_secs > 0 {
        let counter = super::remaining_life_ms(world, &link) - (LIFE_TICK_SECS as i32) * 1000;
        helpers::send_to_player(
            world,
            owner,
            server_packets::set_summon_remain_time(
                link.life_time_secs.saturating_mul(1000),
                counter.max(0),
            ),
        );
    }

    // 4. The leash — "using same task to check if owner is in visible range".
    // A servitor left too far behind is dragged back into follow whatever it
    // was doing, so an ordered attack can't strand it across the map.
    //
    // `getAI().setIntention(Intention.FOLLOW, getOwner())`: the intention
    // only. The Hold toggle (`_startFollow`, [`SummonHold`]) is not touched,
    // so a servitor on Hold trails its owner from here until Hold is pressed
    // again, exactly as it does in Java.
    //
    // [`SummonHold`]: components::summons::SummonHold
    if crate::geo::distance::distance_3d(world, servitor_oid, owner)
        .is_some_and(|d| d > LEASH_DISTANCE)
    {
        super::ai::set_follow_intention(world, servitor_oid);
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
    // `unsummon` there is nothing left to read it from.
    sync_pet_row(world, owner_oid);
    // `Player.deleteMe`: `pet.setRestoreSummon(true)`.
    super::pet::mark_pet_for_restore(world, owner_oid);
    sync_summon_row(world, owner_oid);
    for summon in super::pet_of(world, owner_oid)
        .into_iter()
        .chain(super::servitors_of(world, owner_oid))
    {
        unsummon(world, summon);
    }
}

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
use data::model::components;

use crate::game_loop::time::TICKS_PER_SECOND;

use crate::game_loop::world::World;
use network::server_packets;
/// `SummonInfo` (a pet: `ExPetInfo`) to every nearby player except the owner
/// (who has the `PetInfo` view) — Java's `Summon.broadcastNpcInfo`, one packet
/// per viewer. `summoned` is the spawn broadcast (`onSpawn`'s
/// `updateAndBroadcastStatus(0)` with the summon animation still on); any
/// other call is a status update (`value` 1).
pub(crate) fn broadcast_summon_info(world: &mut World, servitor_oid: i32, summoned: bool) {
    use data::model::components::space::RegionCell;
    let world: &World = world;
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
    let value = if summoned { 0 } else { 1 };
    for cs in world.clients.values() {
        let crate::game_loop::session::ClientSession::InGame(session) = cs else {
            continue;
        };
        let viewer = session.player_object_id();
        if viewer == link.owner_object_id {
            continue; // the owner has the PetInfo view
        }
        let Some(vr) = world.objects.get_component::<RegionCell>(&viewer) else {
            continue;
        };
        if data::model::region::regions_adjacent(region, vr.0)
            && !crate::game_loop::space::visibility::hidden_from(world, servitor_oid, viewer)
            && let Some(pkt) = summon_info_packet(world, servitor_oid, viewer, value, summoned)
        {
            cs.send(pkt);
        }
    }
}

/// `new SummonInfo(summon, viewer, value)` (a pet: `ExPetInfo`): the summon
/// as `viewer` sees it — attackability and the relation are the viewer's, the
/// reputation, pvp flag, team and pledge the owner's. `None` for a summon
/// whose components are gone.
pub(crate) fn summon_info_packet(
    world: &World,
    servitor_oid: i32,
    viewer: i32,
    value: u8,
    show_summon_animation: bool,
) -> Option<Vec<u8>> {
    let link = world
        .objects
        .get_component::<components::summons::ServitorOf>(&servitor_oid)
        .copied()?;
    let owner_oid = link.owner_object_id;
    let t = world
        .objects
        .get_component::<data::model::npc::Npc>(&servitor_oid)?
        .template(&world.data)?;
    let pos = world
        .objects
        .get_component::<components::space::Position>(&servitor_oid)?;
    let vitals = world
        .objects
        .get_component::<components::stats::Vitals>(&servitor_oid)?;
    let speeds = world
        .objects
        .get_component::<components::stats::Speeds>(&servitor_oid)?;
    let combat = world
        .objects
        .get_component::<components::stats::CombatStats>(&servitor_oid)?;
    let owner = world
        .objects
        .get_component::<data::model::Player>(&owner_oid);
    let is_pet = world
        .objects
        .has_component::<components::summons::PetOf>(&servitor_oid);
    // `Pet.getWeapon()` / `getArmor()`: the pet's worn right hand and chest.
    let (weapon, armor) = if is_pet {
        world
            .objects
            .get_component::<data::model::inventory::PetInventory>(&owner_oid)
            .map_or((0, 0), |inv| {
                use data::model::inventory::PaperdollSlot;
                (
                    inv.0.paperdoll_item_id(PaperdollSlot::RHand),
                    inv.0.paperdoll_item_id(PaperdollSlot::Chest),
                )
            })
    } else {
        (0, 0)
    };
    // `getOwner().getAppearance().getVisible*()`, gated on the owner having
    // a clan at all.
    let clan = owner.filter(|p| p.clan_id != 0).map(|p| {
        let large = if p.hides_clan() {
            0
        } else {
            crate::game_loop::character::player_info::clan_crest_large_id(world, p.clan_id)
        };
        [
            p.visible_clan_id(),
            p.visible_clan_crest_id(),
            large,
            p.visible_ally_id(),
            p.visible_ally_crest_id(),
        ]
    });
    let owner_name = owner.map(|p| p.name.clone()).unwrap_or_default();
    let name = crate::game_loop::servitor::pet::summon_display_name(world, servitor_oid, &t.name);
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, servitor_oid);
    Some(server_packets::summon_info(
        &server_packets::SummonInfoView {
            object_id: servitor_oid,
            t,
            pos,
            vitals,
            speeds,
            combat,
            owner_name: &owner_name,
            name: &name,
            value,
            show_summon_animation,
            auto_attackable: crate::game_loop::combat::pvp::is_player_auto_attackable(
                world, viewer, owner_oid,
            ),
            relation: crate::game_loop::combat::pvp::full_relation(world, owner_oid, viewer),
            in_combat: crate::game_loop::combat::has_attack_stance(world, servitor_oid),
            in_water: crate::game_loop::space::visibility::in_water_zone(world, servitor_oid),
            transformation_display_id: world
                .objects
                .get_component::<components::summons::SummonTransform>(&servitor_oid)
                .map_or(0, |t| t.display_id),
            pvp_flag: crate::game_loop::combat::pvp::flag_of(world, owner_oid),
            reputation: owner.map_or(0, |p| p.reputation),
            team: owner.map_or(0, |p| p.team),
            clan,
            weapon,
            armor,
            abnormal_visuals: &visuals,
            pet: is_pet,
        },
    ))
}

/// Java `Servitor.run()` — the 5-second upkeep tick.
///
/// In order: lifetime countdown (expiry → "Your servitor passed away" +
/// unsummon), the periodic upkeep item (missing → "not enough items" +
/// unsummon), the remain-time bar, and the far-from-owner leash. Reschedules
/// itself while the servitor lives, which is Java's `_summonLifeTask` cancelled
/// on death/despawn.
pub(crate) fn handle_life_tick(world: &mut World, servitor_oid: i32) {
    use network::server_packets::{SmParam, sm_ids};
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
        use data::model::inventory::Inventory;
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
    if crate::game_loop::space::distance::distance_3d(world, servitor_oid, owner)
        .is_some_and(|d| d > LEASH_DISTANCE)
    {
        super::ai::set_follow_intention(world, servitor_oid);
    }

    world.scheduler.schedule(
        world.tick + LIFE_TICK_SECS * TICKS_PER_SECOND,
        crate::game_loop::scheduler::ScheduledTask::ServitorLifeTick { servitor_oid },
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

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::stats::Vitals;

pub const QUEEN: i32 = 29001;
pub const LARVA: i32 = 29002;
pub const NURSE: i32 = 29003;

const LARVA_X: i32 = -21600;
const LARVA_Y: i32 = 179_482;
const LARVA_Z: i32 = -5846;

pub(crate) const QUEEN_HOME: (i32, i32, i32) = (-21610, 181_594, -5734);
pub(crate) const NEST_ZONE: i32 = 12012;
const NEST_EXITS: [(i32, i32, i32); 3] = [
    (-19480, 187_344, -5600),
    (-17928, 180_912, -5520),
    (-23808, 182_368, -5600),
];
const ROYAL: i32 = 29005;
const GUARD: i32 = 29004;
const ROYAL_RESPAWN_BASE_MS: i32 = 280_000;
const ROYAL_RESPAWN_SPREAD_SECS: i32 = 40;
const NURSE_RESPAWN_MS: i32 = 10_000;
const ACTION_TICKS: u64 = 100;
const LEASH_RANGE: f64 = 2000.0;
const DISTANCE_TICK_TICKS: u64 = 50;

const HEAL1: i32 = 4020;
const HEAL2: i32 = 4024;

const HEAL_TICK_TICKS: u64 = 10;

pub(crate) fn on_queen_spawned(world: &mut World, queen_oid: i32) {
    let exit = if world.roll(100) < 33 {
        NEST_EXITS[0]
    } else if world.roll(100) < 50 {
        NEST_EXITS[1]
    } else {
        NEST_EXITS[2]
    };
    for player in crate::game_loop::space::zones::players_in_zone(world, NEST_ZONE) {
        crate::game_loop::death::teleport_player(world, player, exit.0, exit.1, exit.2);
    }
    // The grand-boss spawn path skips a leader's `<minions>` escort, so it must
    // be spawned here.
    crate::game_loop::npc::minions::spawn_minions(world, queen_oid);

    let heading = world.roll(360);
    if let Some(larva) =
        crate::game_loop::npc::spawn::spawn_npc_at(world, LARVA, LARVA_X, LARVA_Y, LARVA_Z, heading)
    {
        world
            .objects
            .add_components(&larva, data::model::components::combat::Immobilized);
    }
    world.scheduler.schedule(
        world.tick + HEAL_TICK_TICKS,
        ScheduledTask::QueenAntHeal { queen_oid },
    );
    world.scheduler.schedule(
        world.tick + DISTANCE_TICK_TICKS,
        ScheduledTask::QueenAntDistanceCheck { queen_oid },
    );
    world.scheduler.schedule(
        world.tick + ACTION_TICKS,
        ScheduledTask::QueenAntAction { queen_oid },
    );
}

pub(crate) fn handle_action(world: &mut World, queen_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, queen_oid)
        || !world.objects.has_component::<Vitals>(&queen_oid)
    {
        return;
    }
    if world.roll(3) == 0 {
        let action = if world.roll(2) == 0 { 3 } else { 4 };
        let pkt = network::server_packets::social_action(queen_oid, action);
        crate::game_loop::net::broadcast::broadcast_from(world, queen_oid, &pkt);
    }
    world.scheduler.schedule(
        world.tick + ACTION_TICKS,
        ScheduledTask::QueenAntAction { queen_oid },
    );
}

/// Besides the raid default the death already armed; the earlier one brings the
/// minion back. `None` for any other minion.
pub(crate) fn minion_respawn_ms(world: &World, master_oid: i32, minion_npc_id: i32) -> Option<i32> {
    if crate::game_loop::npc::npc_id_of(world, master_oid) != Some(QUEEN) {
        return None;
    }
    match minion_npc_id {
        ROYAL => Some(ROYAL_RESPAWN_BASE_MS + world.roll(ROYAL_RESPAWN_SPREAD_SECS) * 1000),
        NURSE => Some(NURSE_RESPAWN_MS),
        _ => None,
    }
}

const RAID_CURSE_CAST_MS: i32 = 300;

/// A player more than 8 levels above is cursed one time in four, and loses the
/// NPC's hate whether or not the curse lands.
pub(crate) fn on_aggro_range_enter(
    world: &mut World,
    npc_oid: i32,
    template_id: i32,
    player_oid: i32,
) {
    use crate::game_loop::npc::bosses::raid_curse::{LEVEL_GAP, RAID_CURSE, RAID_CURSE2};
    if !matches!(template_id, QUEEN | LARVA | NURSE | GUARD | ROYAL)
        || world.cfg.npc.disable_raid_curse
    {
        return;
    }
    let Some((level, mage)) = world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .map(|p| (p.level, data::model::class_names::is_mage(p.class_id)))
    else {
        return;
    };
    let npc_level = crate::game_loop::npc::lvl_of_npc(world, npc_oid).unwrap_or(0);
    if level - npc_level <= LEVEL_GAP {
        return;
    }
    let skill_id = if mage { RAID_CURSE } else { RAID_CURSE2 };
    let abnormal = crate::game_loop::skills::skill_by_id(world, skill_id, 1)
        .map_or_default(|s| s.abnormal_type);
    if !crate::game_loop::skills::abnormal::has_abnormal_type(world, player_oid, &abnormal)
        && world.roll(4) == 0
    {
        if let Some((n, p)) =
            crate::game_loop::space::position::positions_of(world, npc_oid, player_oid)
        {
            let pkt = network::server_packets::magic_skill_use_raw(
                (npc_oid, n.x, n.y, n.z),
                (player_oid, p.x, p.y, p.z),
                skill_id,
                1,
                RAID_CURSE_CAST_MS,
                0,
                None,
            );
            crate::game_loop::net::broadcast::broadcast_from(world, npc_oid, &pkt);
        }
        crate::game_loop::npc::bosses::raid_curse::apply_curse(
            world, npc_oid, player_oid, skill_id,
        );
    }
    crate::game_loop::npc::ai::hate::stop_hating(world, npc_oid, player_oid);
}

pub(crate) fn on_queen_killed(world: &mut World) {
    if let Some(larva) = crate::game_loop::npc::bosses::grand_boss::find_alive(world, LARVA) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, larva);
    }
}

pub(crate) fn handle_distance_check(world: &mut World, queen_oid: i32) {
    if !crate::game_loop::npc::bosses::grand_boss::leash_to_home(
        world,
        queen_oid,
        QUEEN_HOME,
        LEASH_RANGE,
    ) {
        return;
    }
    world.scheduler.schedule(
        world.tick + DISTANCE_TICK_TICKS,
        ScheduledTask::QueenAntDistanceCheck { queen_oid },
    );
}

/// The larva is healed before the Queen.
pub(crate) fn handle_heal_tick(world: &mut World, queen_oid: i32) {
    let queen_alive = world
        .objects
        .get_component::<Vitals>(&queen_oid)
        .is_some_and(|v| !v.dead);
    if !queen_alive {
        return;
    }

    let larva = crate::game_loop::npc::bosses::grand_boss::find_alive(world, LARVA);
    let larva_needs = larva.is_some_and(|oid| wounded(world, oid));
    let queen_needs = wounded(world, queen_oid);

    if larva_needs || queen_needs {
        let nurses = nurses_of(world, queen_oid);
        for nurse in nurses {
            let (target, skill_id) = if larva_needs {
                let heal = if world.roll(2) == 0 { HEAL1 } else { HEAL2 };
                (larva.unwrap(), heal)
            } else {
                (queen_oid, HEAL1)
            };
            cast_heal(world, nurse, target, skill_id);
        }
    }

    world.scheduler.schedule(
        world.tick + HEAL_TICK_TICKS,
        ScheduledTask::QueenAntHeal { queen_oid },
    );
}

fn wounded(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Vitals>(&oid)
        .is_some_and(|v| !v.dead && v.cur_hp < f64::from(v.max_hp))
}

fn nurses_of(world: &World, queen_oid: i32) -> Vec<i32> {
    world
        .npcs_with_id(NURSE)
        .iter()
        .copied()
        .filter(|oid| {
            world
                .objects
                .get_component::<Vitals>(oid)
                .is_some_and(|v| !v.dead)
                && world
                    .objects
                    .get_component::<crate::game_loop::npc::minions::MinionOf>(oid)
                    .is_some_and(|m| m.0 == queen_oid)
        })
        .collect()
}

fn cast_heal(world: &mut World, nurse_oid: i32, target_oid: i32, skill_id: i32) {
    crate::game_loop::npc::cast::cast_skill(world, nurse_oid, target_oid, skill_id, 1);
}

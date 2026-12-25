//! Queen Ant (`ai/bosses/QueenAnt`) — the first grand-boss script.
//!
//! The respawn lifecycle is shared (`grand_boss`); what is hers is the **larva
//! and the nurses**: a separate creature spawned beside her, and six healer
//! minions that keep both of them up. Killing the Queen through a working nurse
//! rotation is the actual fight.

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::stats::Vitals;

pub const QUEEN: i32 = 29001;
/// Queen Ant Larva — spawned by the script, not by the minion table.
pub const LARVA: i32 = 29002;
/// The healer minions. Declared as the Queen's minions in the NPC data, so
/// they spawn with her; this module only drives their healing.
pub const NURSE: i32 = 29003;

/// `_larva = addSpawn(LARVA, -21600, 179482, -5846, …)`.
const LARVA_X: i32 = -21600;
const LARVA_Y: i32 = 179482;
const LARVA_Z: i32 = -5846;

/// The Queen's home (`QUEEN_X/Y/Z`) — the anchor the leash check pulls her back
/// to, and where she comes back after death.
pub(crate) const QUEEN_HOME: (i32, i32, i32) = (-21610, 181594, -5734);
/// Her nest (`_queenNestZone`, zone 12012).
pub(crate) const NEST_ZONE: i32 = 12012;
/// `TELEPORT_LOCATION_ONE/TWO/THREE`: where `spawnBoss` sends whoever stands
/// in the nest when she appears.
const NEST_EXITS: [(i32, i32, i32); 3] = [
    (-19480, 187344, -5600),
    (-17928, 180912, -5520),
    (-23808, 182368, -5600),
];
/// The royal guards and the nurses come back sooner than the raid-minion
/// default: `onKill` hands their leader `(280 + rnd(40)) s` and 10 s.
const ROYAL: i32 = 29005;
/// The Queen's guards (`GUARD_ID`), also watched by `onAggroRangeEnter`.
const GUARD: i32 = 29004;
const ROYAL_RESPAWN_BASE_MS: i32 = 280_000;
const ROYAL_RESPAWN_SPREAD_SECS: i32 = 40;
const NURSE_RESPAWN_MS: i32 = 10_000;
/// The 10 s `action` beat: one time in three she rears up (social 3 or 4).
const ACTION_TICKS: u64 = 100;
/// Java `DISTANCE_CHECK`: dragged more than this from home, she resets.
const LEASH_RANGE: f64 = 2000.0;
/// The 5 s leash-check beat.
const DISTANCE_TICK_TICKS: u64 = 50;

/// `HEAL1`/`HEAL2` — both "Recovery". The larva gets either at random, the
/// Queen only ever gets `HEAL1`.
const HEAL1: i32 = 4020;
const HEAL2: i32 = 4024;

/// `startQuestTimer("heal", 1000, …, true)` — a 1 s beat.
const HEAL_TICK_TICKS: u64 = 10;

/// Called when the Queen is placed in the world: bring out the larva and start
/// the heal beat.
pub(crate) fn on_queen_spawned(world: &mut World, queen_oid: i32) {
    // `spawnBoss`: whoever is in the nest is sent out, a third of the time to
    // the first point, else evenly to the second or the third.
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
    // Java `onSpawn(QUEEN)`: `getMinionList().spawnMinions("Privates")` — the
    // six nurses and eight royal guards. The grand-boss spawn path
    // (`spawn_npc_at`) deliberately skips a leader's `<minions>` escort, so
    // without this the Queen stands alone: no healers, no guards, no fight.
    crate::game_loop::npc::minions::spawn_minions(world, queen_oid);

    let heading = world.roll(360);
    if let Some(larva) =
        crate::game_loop::npc::spawn::spawn_npc_at(world, LARVA, LARVA_X, LARVA_Y, LARVA_Z, heading)
    {
        // Java `onSpawn(LARVA)`: `setImmobilized(true)`, `setUndying(false)` —
        // the larva cannot move, and it can be killed.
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

/// The `action` timer: `getRandom(3) == 0` → social 3 or 4 at even odds.
pub(crate) fn handle_action(world: &mut World, queen_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, queen_oid)
        || !world.objects.has_component::<Vitals>(&queen_oid)
    {
        return; // `cancelQuestTimer("action")` on death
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

/// `onKill` for a royal guard or a nurse of a living Queen: the leader's
/// minion list gets its own delay, `(280 + rnd(40)) s` or 10 s, besides the
/// raid default the death already armed; the earlier one brings it back.
/// `None` for any other minion.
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

/// `RAID_CURSE_CAST_TIME_MILLIS`: the curse's `MagicSkillUse` hit time.
const RAID_CURSE_CAST_MS: i32 = 300;

/// Java `onAggroRangeEnter` for the Queen, her larva, nurses and guards: a
/// player more than 8 levels above the NPC who walks into its aggro range is,
/// one time in four, cursed — silenced (4215) if a mage, petrified (4515)
/// otherwise, unless already carrying that curse's abnormal — and the NPC stops
/// hating them whether or not the curse landed.
///
/// Java also handles the summon case (`isSummon`, curse the servitor or pet);
/// the port's aggro scan only seeds players, so that branch has no caller.
pub(crate) fn on_aggro_range_enter(world: &mut World, npc_oid: i32, npc_id: i32, player_oid: i32) {
    use crate::game_loop::npc::bosses::raid_curse::{LEVEL_GAP, RAID_CURSE, RAID_CURSE2};
    if !matches!(npc_id, QUEEN | LARVA | NURSE | GUARD | ROYAL) || world.cfg.npc.disable_raid_curse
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
        .map(|s| s.abnormal_type)
        .unwrap_or_default();
    if !crate::game_loop::skills::abnormal::has_abnormal_type(world, player_oid, &abnormal)
        && world.roll(4) == 0
    {
        use crate::game_loop::space::position::maybe_position;
        if let (Some(n), Some(p)) = (
            maybe_position(world, npc_oid),
            maybe_position(world, player_oid),
        ) {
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
    // `stopHating(attacker)`: the hate drops to nothing.
    if let Some(aggro) = world
        .objects
        .get_component_mut::<data::model::npc::AggroList>(&npc_oid)
        && let Some(entry) = aggro.0.get_mut(&player_oid)
    {
        entry.hate = 0.0;
    }
}

/// Java `onKill(QUEEN)` tail: the immortal larva is finally removed with its
/// mistress (the shared respawn timer is armed by `grand_boss`).
pub(crate) fn on_queen_killed(world: &mut World) {
    if let Some(larva) = crate::game_loop::npc::bosses::grand_boss::find_alive(world, LARVA) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, larva);
    }
}

/// Java `DISTANCE_CHECK`: dragged more than `LEASH_RANGE` from home, the Queen
/// drops her hate and walks back — the anti-drag rule.
pub(crate) fn handle_distance_check(world: &mut World, queen_oid: i32) {
    if !crate::game_loop::npc::bosses::grand_boss::leash_to_home(
        world,
        queen_oid,
        QUEEN_HOME,
        LEASH_RANGE,
    ) {
        return; // Java cancels the timer on death
    }
    world.scheduler.schedule(
        world.tick + DISTANCE_TICK_TICKS,
        ScheduledTask::QueenAntDistanceCheck { queen_oid },
    );
}

/// The `"heal"` timer — the nurse rotation.
///
/// Priority is **larva first, Queen second**, and that ordering is the fight:
/// a party that leaves the larva alive is fighting a Queen whose healers are
/// busy elsewhere.
///
/// Java also skips a nurse whose leader is the larva when healing the Queen —
/// on this dist the larva declares **no minions**, so no nurse can have it as a
/// leader and that branch is unreachable. Left out rather than written as dead
/// code, and recorded here so its absence is deliberate.
pub(crate) fn handle_heal_tick(world: &mut World, queen_oid: i32) {
    // Queen gone (killed, or the world moved on) → the beat stops.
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
        // The Queen's nurses, alive and not already casting.
        let nurses = nurses_of(world, queen_oid);
        for nurse in nurses {
            let (target, skill_id) = if larva_needs {
                // `getRandomBoolean() ? HEAL1 : HEAL2`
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
        .is_some_and(|v| !v.dead && v.cur_hp < v.max_hp as f64)
}

/// Living nurse minions of this Queen.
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

/// `nurse.setTarget(x); nurse.useMagic(heal)` — routed through the ordinary NPC
/// cast path, so a nurse's heal obeys the same MP cost and cooldown as any
/// other NPC skill rather than being a privileged script effect.
fn cast_heal(world: &mut World, nurse_oid: i32, target_oid: i32, skill_id: i32) {
    crate::game_loop::npc::cast::cast_skill(world, nurse_oid, target_oid, skill_id, 1);
}

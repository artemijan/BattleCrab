//! Scarlet van Halisha's daemon-skill AI (Java `ScarletVanHalisha`).

use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, skills};
use commons::number::ToNumber;

use super::{SCARLET1, instance_members, var_oid};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::ticks::ms_to_ticks;

const DAEMON_ATTACK: i32 = 5014;
const DAEMON_CHARGE: i32 = 5015;
const YOKE_OF_SCARLET: i32 = 5016;
const DAEMON_MORPH: i32 = 5018;
const DAEMON_FIELD: i32 = 5019;
/// Java `RANGED_SKILL_MIN_COOLTIME` (1 min) between the field/morph casts.
const RANGED_COOLDOWN_TICKS: u64 = 600;
/// Java's `ATTACK` timer: `getSkillAI` every 500 ms.
const SCARLET_TICK_MS: u64 = 500;
/// Java's `RANDOM_TARGET` timer, every 5 s. With no skill to measure by,
/// `getRandomTarget(npc, null)` finds no one, so all it does is drop the
/// target she holds; the next `getSkillAI` picks a fresh one.
const RETARGET_MS: u64 = 5_000;

/// Arm the skill AI once (idempotent — repeated hits don't stack timers).
pub(super) fn arm_scarlet_ai(world: &mut World, instance_id: i32) {
    if world.instances.get_var(instance_id, "scarletAi") == 1 {
        return;
    }
    world.instances.set_var(instance_id, "scarletAi", 1);
    let retarget = world.tick + ms_to_ticks(RETARGET_MS);
    world
        .instances
        .set_var(instance_id, "scarletRetargetAt", retarget.to_i64());
    schedule_scarlet(world, instance_id);
}

fn schedule_scarlet(world: &mut World, instance_id: i32) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(SCARLET_TICK_MS).max(1),
        ScheduledTask::ScarletSkill { instance_id },
    );
}

/// The `ATTACK` and `RANDOM_TARGET` timers: while she stands and the fight
/// lasts, `getSkillAI`, then re-arm.
pub(crate) fn handle_scarlet_skill(world: &mut World, instance_id: i32) {
    if world.instances.get_var(instance_id, "scarletAi") == 0
        || world.instances.get_var(instance_id, "fightActive") == 0
    {
        return; // the fight ended — stop ticking
    }
    let scarlet = var_oid(world, instance_id, "activeScarlet");
    if scarlet == 0 || helpers::is_dead(world, scarlet) {
        world.instances.set_var(instance_id, "scarletAi", 0);
        return;
    }
    if world.tick.to_i64() >= world.instances.get_var(instance_id, "scarletRetargetAt") {
        world.instances.set_var(instance_id, "scarletTarget", 0);
        let next = world.tick + ms_to_ticks(RETARGET_MS);
        world
            .instances
            .set_var(instance_id, "scarletRetargetAt", next.to_i64());
    }
    scarlet_skill_ai(world, instance_id, scarlet);
    schedule_scarlet(world, instance_id);
}

/// `onSpellFinished`: the next `getSkillAI` does not wait for the timer.
pub(crate) fn on_scarlet_spell_finished(world: &mut World, scarlet: i32) {
    let instance_id = helpers::instance_of(world, scarlet);
    if instance_id != 0 && var_oid(world, instance_id, "activeScarlet") == scarlet {
        scarlet_skill_ai(world, instance_id, scarlet);
    }
}

/// Java `getSkillAI`. One time in three (or with no living target) she
/// picks a new skill and a target in that skill's reach, else keeps both;
/// within the skill's cast range she stops and casts it (and lets the target
/// go), otherwise she goes after the target.
fn scarlet_skill_ai(world: &mut World, instance_id: i32, scarlet: i32) {
    let invul = world.admin_flags(scarlet).invul;
    let casting = world
        .objects
        .has_component::<data::model::components::combat::Casting>(&scarlet);
    if invul || casting {
        return;
    }
    let npc_id = crate::game_loop::npc::npc_id_of(world, scarlet).unwrap_or(0);
    let mut target = var_oid(world, instance_id, "scarletTarget");
    if world.roll(100) < 30 || target == 0 || helpers::is_dead(world, target) {
        let (id, level) = pick_daemon_skill(world, instance_id, npc_id);
        world.instances.set_var(
            instance_id,
            "scarletSkill",
            i64::from(id) * 100 + i64::from(level),
        );
        target = pick_target(world, instance_id, scarlet, skill_range(id)).unwrap_or(0);
        world
            .instances
            .set_var(instance_id, "scarletTarget", i64::from(target));
    }
    let kept = world.instances.get_var(instance_id, "scarletSkill");
    let (id, level) = if kept != 0 {
        ((kept / 100).to_i32(), (kept % 100).to_i32())
    } else {
        pick_daemon_skill(world, instance_id, npc_id)
    };
    if crate::game_loop::skills::abnormal::is_physical_muted(world, scarlet)
        || target == 0
        || helpers::is_dead(world, target)
    {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, id, level) else {
        return;
    };
    if crate::game_loop::space::distance::within_3d_collision(
        world,
        scarlet,
        target,
        f64::from(skill.cast_range),
    ) {
        crate::game_loop::ai::stop_npc(world, scarlet);
        world.instances.set_var(instance_id, "scarletTarget", 0);
        crate::game_loop::npc::cast::start_cast(world, scarlet, target, &skill);
    } else {
        crate::game_loop::ai::force_attack_target(world, scarlet, target);
    }
}

/// Java `getRndSkills` — the per-form probability table.
#[expect(
    clippy::same_functions_in_if_condition,
    reason = "every test is a fresh roll"
)]
pub(crate) fn pick_daemon_skill(world: &mut World, instance_id: i32, npc_id: i32) -> (i32, i32) {
    if npc_id == SCARLET1 {
        if world.roll(100) < 10 {
            (DAEMON_CHARGE, 2)
        } else if world.roll(100) < 10 {
            (DAEMON_CHARGE, 5)
        } else if world.roll(100) < 2 {
            (YOKE_OF_SCARLET, 1)
        } else {
            (DAEMON_ATTACK, 2)
        }
    } else {
        // SCARLET2 — richer table, with the two ranged skills gated by cooldown.
        let ranged_ready = {
            let last = world
                .instances
                .get_var(instance_id, "scarletRanged")
                .to_u64();
            world.tick.saturating_sub(last) >= RANGED_COOLDOWN_TICKS
        };
        if world.roll(100) < 10 {
            (DAEMON_CHARGE, 3)
        } else if world.roll(100) < 10 {
            (DAEMON_CHARGE, 6)
        } else if world.roll(100) < 10 {
            (DAEMON_CHARGE, 2)
        } else if ranged_ready && world.roll(100) < 10 {
            world
                .instances
                .set_var(instance_id, "scarletRanged", world.tick.to_i64());
            (DAEMON_FIELD, 1)
        } else if ranged_ready && world.roll(100) < 10 {
            world
                .instances
                .set_var(instance_id, "scarletRanged", world.tick.to_i64());
            (DAEMON_MORPH, 1)
        } else if world.roll(100) < 2 {
            (YOKE_OF_SCARLET, 1)
        } else {
            (DAEMON_ATTACK, 3)
        }
    }
}

/// Java `getRandomTarget`'s per-skill range.
fn skill_range(skill_id: i32) -> f64 {
    match skill_id {
        DAEMON_CHARGE => 400.0,
        YOKE_OF_SCARLET => 200.0,
        DAEMON_MORPH | DAEMON_FIELD => 550.0,
        _ => 150.0, // DAEMON_ATTACK
    }
}

/// Java `getRandomTarget(npc, skill)`: a random instance member who is not
/// hidden, alive, in sight and within the skill's reach (3D, both collision
/// radii added). Java also means to skip anyone more than 100 above or below
/// her, but writes the test with `&&` so it never holds; the port skips them.
fn pick_target(world: &mut World, instance_id: i32, scarlet: i32, range: f64) -> Option<i32> {
    let origin = maybe_position(world, scarlet)?;
    let candidates: Vec<i32> = instance_members(world, instance_id)
        .into_iter()
        .filter(|&m| {
            let Some(p) = maybe_position(world, m) else {
                return false;
            };
            !world.admin_flags(m).hidden
                && (p.z - origin.z).abs() <= 100
                && world
                    .geo_of(scarlet)
                    .can_see_target(p.x, p.y, p.z, origin.x, origin.y, origin.z)
                && crate::game_loop::space::distance::within_3d_collision(world, scarlet, m, range)
                && !helpers::is_dead(world, m)
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    Some(*world.pick(&candidates))
}

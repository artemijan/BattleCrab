//! Souls — the Kamael resource (`Player._souls`), a light and a shadow pool
//! (`SoulType`): absorbed by `SoulEating` from exp gains, granted by
//! `FocusSouls`, spent by a cast's `light/shadowSoulMaxConsume` and read by
//! `SoulBlow`, `SoulSaved` and `OpSoulMax`. A Kamael who reaches 100 of one
//! type with the matching master passive turns into its transformation.

use crate::game_loop::World;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::skill::SoulType;
use crate::model::skill::effects::SkillEffect;
use crate::model::stats::Stat;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::scheduler::ScheduledTask;

/// `(int) getStat().getValue(Stat.MAX_SOULS, 0)` — base 0, raised only by
/// `SoulEating`'s pump.
pub(crate) fn max_souls(world: &World, player_oid: i32) -> i32 {
    world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&player_oid)
        .map_or(0.0, |m| {
            crate::model::stat_finalize::finalize(m, Stat::MaxSouls, 0.0)
        }) as i32
}

/// The Light / Shadow Master passives and the transformations they unlock
/// at 100 souls (`Player.KAMAEL_*`).
const KAMAEL_LIGHT_MASTER: i32 = 45178;
const KAMAEL_SHADOW_MASTER: i32 = 45179;
const KAMAEL_LIGHT_TRANSFORMATION: i32 = 397;
const KAMAEL_SHADOW_TRANSFORMATION: i32 = 398;

/// `Player.getChargedSouls(type)`.
pub(crate) fn charged_souls(world: &World, player_oid: i32, kind: SoulType) -> i32 {
    world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or(0, |p| match kind {
            SoulType::Light => p.light_souls,
            SoulType::Shadow => p.shadow_souls,
        })
}

fn set_souls(world: &mut World, player_oid: i32, kind: SoulType, souls: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        match kind {
            SoulType::Light => p.light_souls = souls,
            SoulType::Shadow => p.shadow_souls = souls,
        }
    }
}

fn send_etc_status_update(world: &World, player_oid: i32) {
    if let Some(client_id) = helpers::client_for_player(world, player_oid) {
        helpers::send_etc_status_update(world, client_id, player_oid);
    }
}

/// `restartSoulTask` / `stopSoulTask`: the bump invalidates the pending
/// `ResetSoulsTask`; a new one is armed only when `restart`.
fn arm_soul_decay(world: &mut World, player_oid: i32, restart: bool) {
    /// `ThreadPool.schedule(new ResetSoulsTask(this), 600000)`.
    const SOUL_DECAY_TICKS: u64 = 6_000;

    let Some(seq) = world
        .objects
        .get_component_mut::<Player>(&player_oid)
        .map(|p| {
            p.souls_seq = p.souls_seq.wrapping_add(1);
            p.souls_seq
        })
    else {
        return;
    };
    if restart {
        world.scheduler.schedule(
            world.tick + SOUL_DECAY_TICKS,
            ScheduledTask::ResetSouls { player_oid, seq },
        );
    }
}

/// `Player.increaseSouls`: nothing while transformed (or under a
/// `KAMAEL_TRANSFORM` abnormal). A Kamael reaching 100 of a type with that
/// type's master passive aborts the cast, pays 100 and transforms at the
/// passive's level.
pub(crate) fn increase_souls(world: &mut World, player_oid: i32, count: i32, kind: SoulType) {
    let transformed = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.transform_id != 0);
    if transformed
        || super::damage::has_any_abnormal(world, player_oid, &["KAMAEL_TRANSFORM".to_string()])
    {
        return;
    }
    let souls = charged_souls(world, player_oid, kind) + count;
    set_souls(world, player_oid, kind, souls);
    if let Some(client_id) = helpers::client_for_player(world, player_oid) {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::YOUR_SOUL_COUNT_HAS_INCREASED_BY_S1_IT_IS_NOW_AT_S2,
            &[SmParam::Int(count), SmParam::Int(souls)],
        );
    }
    arm_soul_decay(world, player_oid, true);
    send_etc_status_update(world, player_oid);

    let kamael = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.race == crate::enums::Race::Kamael as i32);
    if !kamael || souls < 100 {
        return;
    }
    let (master, transformation) = match kind {
        SoulType::Light => (KAMAEL_LIGHT_MASTER, KAMAEL_LIGHT_TRANSFORMATION),
        SoulType::Shadow => (KAMAEL_SHADOW_MASTER, KAMAEL_SHADOW_TRANSFORMATION),
    };
    let level =
        crate::game_loop::skills::cast::known_skill_level(world, player_oid, master).unwrap_or(0);
    if level > 0 {
        crate::game_loop::skills::cast::abort_cast(world, player_oid);
        decrease_souls(world, player_oid, 100, kind);
        if let Some(skill) = crate::game_loop::skills::skill_by_id(world, transformation, level) {
            super::apply_skill_effects(world, player_oid, player_oid, &skill);
        }
    }
}

/// `Player.decreaseSouls` — floors at 0 and, unlike `decreaseCharges`, never
/// refuses.
pub(crate) fn decrease_souls(world: &mut World, player_oid: i32, count: i32, kind: SoulType) {
    let souls = (charged_souls(world, player_oid, kind) - count).max(0);
    set_souls(world, player_oid, kind, souls);
    arm_soul_decay(world, player_oid, souls != 0);
    send_etc_status_update(world, player_oid);
}

/// `Player.clearSouls` — both types.
pub(crate) fn clear_souls(world: &mut World, player_oid: i32) {
    set_souls(world, player_oid, SoulType::Light, 0);
    set_souls(world, player_oid, SoulType::Shadow, 0);
    arm_soul_decay(world, player_oid, false);
    send_etc_status_update(world, player_oid);
}

/// `ResetSoulsTask.run` → `clearSouls`, unless a later change replaced it.
pub(crate) fn reset_souls(world: &mut World, player_oid: i32, seq: u64) {
    let stale = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_none_or(|p| p.souls_seq != seq);
    if !stale {
        clear_souls(world, player_oid);
    }
}

/// `FocusSouls.instant`: `charge` more souls of `kind`, up to `MAX_SOULS`.
pub(crate) fn focus_souls(world: &mut World, target_oid: i32, charge: i32, kind: SoulType) {
    if !world.objects.has_component::<Player>(&target_oid)
        || helpers::is_alike_dead(world, target_oid)
    {
        return;
    }
    let max = max_souls(world, target_oid);
    if max <= 0 {
        return;
    }
    let current = charged_souls(world, target_oid, kind);
    if current < max {
        let count = if current + charge <= max {
            charge
        } else {
            max - current
        };
        increase_souls(world, target_oid, count, kind);
    } else if let Some(client_id) = helpers::client_for_player(world, target_oid) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::SOUL_CANNOT_BE_INCREASED_ANYMORE);
    }
}

/// `SoulEating.onExperienceReceived` — Java's `ON_PLAYABLE_EXP_CHANGED`
/// listener, one per `SoulEating` effect in force, each for its own soul
/// type. `exp` is the gain `PlayableStat.addExp` reports
/// (`newExp - oldExp`).
pub(crate) fn on_exp_gained(world: &mut World, player_oid: i32, exp: i64) {
    for (exp_needed, kind) in soul_eating_listeners(world, player_oid) {
        if exp < exp_needed {
            continue;
        }
        if charged_souls(world, player_oid, kind) >= max_souls(world, player_oid) {
            if let Some(client_id) = helpers::client_for_player(world, player_oid) {
                helpers::send_sm_bare_to_client(
                    world,
                    client_id,
                    sm_ids::SOUL_CANNOT_BE_ABSORBED_ANYMORE,
                );
            }
            continue;
        }
        increase_souls(world, player_oid, 1, kind);
        if let Some(npc_oid) = crate::game_loop::combat::target::current(world, player_oid)
            .filter(|&t| helpers::is_npc(world, t))
        {
            crate::game_loop::net::broadcast::broadcast_including_self(
                world,
                player_oid,
                &server_packets::ex_spawn_emitter(npc_oid, player_oid),
            );
        }
    }
}

/// `(expNeeded, type)` of every learned `SoulEating` passive.
fn soul_eating_listeners(world: &World, player_oid: i32) -> Vec<(i64, SoulType)> {
    let Some(book) = world
        .objects
        .get_component::<crate::model::components::skills::SkillBook>(&player_oid)
    else {
        return Vec::new();
    };
    book.0
        .iter()
        .filter_map(|(&id, &level)| world.data.skill_data.get(id, level))
        .flat_map(|skill| {
            skill.effects.iter().filter_map(|e| match e {
                SkillEffect::SoulEating { exp_needed, kind } => Some((*exp_needed, *kind)),
                _ => None,
            })
        })
        .collect()
}

//! Buff removal: `DispelBySlot`, `DispelBySlotProbability` and `TargetCancel`.

use super::CastCtx;
use crate::game_loop::skills::effects;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use data::model::components::skills::Buffs;
use data::model::skill::Skill;

/// The `(skill_id, skill_level)` of every active buff up on a target — Java's
/// `_actives`, which is all `stopEffects(filter, …)` walks; passives live in
/// their own list (round 7: they were walked too, and now that
/// `DispelBySlotProbability` rolls for every candidate they would each have
/// spent a roll).
///
/// Snapshotted into a Vec because both dispel paths re-enter `world.data` to
/// decide what to strip, which they cannot do while the `Buffs` borrow is live.
fn buffs_on(world: &World, target_oid: i32) -> Vec<(i32, i32)> {
    crate::game_loop::skills::effects::buffs_snapshot(world, target_oid, |b| {
        (!b.passive).then_some((b.skill_id, b.skill_level))
    })
}

pub(in crate::game_loop::skills) fn dispel_by_slot(
    world: &mut World,
    ctx: &CastCtx,
    _skill: &Skill,
    dispel: &[(String, i32)],
) {
    let CastCtx { target_oid, .. } = *ctx;
    // `effected.isRaid()` refuses the whole dispel (round 7).
    if npc::is_raid_npc(world, target_oid) {
        return;
    }
    // Java `DispelBySlot.instant`: stop each active effect whose
    // originating skill's `<abnormalType>` is in the dispel set and
    // whose `abnormalLevel` is at or below the listed level (a
    // negative level dispels every level). We look each active buff's
    // source skill back up in `skill_data` for its type/level, then
    // route removals through `handle_buff_expire` — which drops the
    // buff, reverts its stats, and rebroadcasts the abnormal icons
    // for both player and NPC targets; the DoT tick chain (e.g.
    // Poison) self-terminates once its buff is gone. Buff snapshot is
    // collected first to avoid overlapping borrows of `world`.
    let candidates = buffs_on(world, target_oid);
    let to_dispel: Vec<i32> = candidates
        .into_iter()
        .filter(|&(sid, slvl)| {
            world.data.skill_data.get(sid, slvl).is_some_and(|bs| {
                dispel.iter().any(|(ty, lvl)| {
                    bs.abnormal_type == *ty && (*lvl < 0 || *lvl >= bs.abnormal_level)
                })
            })
        })
        .map(|(sid, _)| sid)
        .collect();
    for skill_id in to_dispel {
        effects::handle_buff_expire(world, target_oid, skill_id);
    }
    // Java `DispelBySlot.instant` also dispels a *non-buff*
    // transformation ("Dispel transformations (buff and by GM)"):
    // a TRANSFORM entry matching the current transform id (or the
    // catch-all negative level, e.g. Dismount 839's `TRANSFORM,-1`)
    // calls `stopTransformation(true)`. That's the only revert path
    // for `//transform`/`//ride_bike`, which set the transform
    // directly with no backing buff. Buff-backed transforms are
    // already reverted by the `handle_buff_expire` sweep above, so
    // only act if still transformed. (Java guards the whole method
    // with `hasAbnormalType(...)`, which would make this branch
    // unreachable for GM transforms — an upstream quirk we don't
    // reproduce; the dist skill data's intent is that Dismount
    // always ends the ride.)
    let transform_id = world
        .objects
        .get_component::<data::model::Player>(&target_oid)
        .map_or(0, |p| p.transform_id);
    if transform_id != 0
        && dispel
            .iter()
            .any(|(ty, lvl)| ty == "TRANSFORM" && (*lvl < 0 || *lvl == transform_id))
    {
        crate::game_loop::admin::transforms::remove_transform(world, target_oid);
    }
}

pub(in crate::game_loop::skills) fn dispel_by_slot_probability(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    dispel: &[String],
    rate: i32,
) {
    /// The Giants Particle Dissolver (item 47129), made only to break Helios'
    /// Pranarach shield (`INVINCIBILITY_SPECIAL`).
    const GIANTS_PARTICLE_DISSOLVER: i32 = 16626;
    let CastCtx { target_oid, .. } = *ctx;
    // `effected.isRaid()` refuses the whole dispel (round 7). Java bug, not
    // copied: Helios is a raid, so in Java the dissolver never works.
    if npc::is_raid_npc(world, target_oid) && skill.id != GIANTS_PARTICLE_DISSOLVER {
        return;
    }
    // Java `DispelBySlotProbability.instant`: the same cleanse as
    // `DispelBySlot`, except the `rate`% roll is evaluated **per
    // buff** inside the predicate — so a 40% Mass Warrior Bane
    // strips roughly two of five matching buffs rather than all or
    // nothing. The spec carries no per-type level, so every level
    // of a listed abnormal type is a candidate.
    //
    // Java also skips `isIrreplaceableBuff()` effects, which the port
    // folds into `stay_after_death` (as `effects::dispel` reads it).
    //
    // Note this path deliberately does *not* consult the target's
    // `ResistDispelBuff`: Java reads that stat only in
    // `Formulas.calcCancelSuccess`, which `dispel_by_category` runs for the
    // `DispelByCategory` family — never in the Bane handler.
    let candidates = buffs_on(world, target_oid);
    let mut to_dispel: Vec<(i32, i32)> = Vec::new();
    for (sid, slvl) in candidates {
        let Some((replaceable, listed)) = world
            .data
            .skill_data
            .get(sid, slvl)
            .map(|bs| (!bs.stay_after_death, dispel.contains(&bs.abnormal_type)))
        else {
            continue;
        };
        // Java's predicate is `!irreplaceable && Rnd.get(100) < rate &&
        // listed`: the roll comes *before* the type test, so every
        // replaceable effect spends one, listed or not (round 7: the port
        // rolled only for listed ones).
        if replaceable && world.roll(100) < rate && listed {
            to_dispel.push((sid, slvl));
        }
    }
    // The Banes and Blocks suppress; what they strip that is no buff (Elemental
    // Burst's spent debuffs) goes for good, as does Helios' shield, whose fight
    // is built on it breaking.
    let cancels = effects::suppress::is_cancel(skill) && skill.id != GIANTS_PARTICLE_DISSOLVER;
    let (held, gone): (Vec<_>, Vec<_>) = to_dispel.into_iter().partition(|&(sid, slvl)| {
        cancels
            && world
                .data
                .skill_data
                .get(sid, slvl)
                .is_some_and(|bs| !bs.is_debuff)
    });
    for (skill_id, _) in gone {
        effects::handle_buff_expire(world, target_oid, skill_id);
    }
    let held: Vec<i32> = held.into_iter().map(|(sid, _)| sid).collect();
    effects::suppress::suppress(world, target_oid, &held);
}

/// The NPC half of `TargetCancel`'s `setTarget(null)` + `setIntention(IDLE)`.
///
/// An attackable runs `Attackable.setTarget(null)`
/// ([`crate::game_loop::npc::ai::hate::clear_target`]): alive, it strikes its
/// AI target off the aggro list; a list left empty sends it into the −25
/// calm window (walking, list cleared); either way the AI goes `ACTIVE`,
/// which is where the following `IDLE` request lands an attackable with
/// players about. A summon drops its target and stands idle
/// (`SummonAI.onIntentionIdle`).
fn target_cancel_npc(world: &mut World, target_oid: i32) {
    if crate::game_loop::servitor::owner_of(world, target_oid).is_some() {
        crate::game_loop::servitor::summon_idle(world, target_oid);
        return;
    }
    if !crate::game_loop::npc::npc_template(world, target_oid)
        .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
    {
        return;
    }
    crate::game_loop::npc::ai::hate::clear_target(world, target_oid);
}

pub(in crate::game_loop::skills) fn target_cancel(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    chance: i32,
) {
    /// The abnormal types of a target that is never shaken off its mark.
    const INVINCIBLE: [&str; 3] = [
        "ABNORMAL_INVINCIBILITY",
        "INVINCIBILITY_SPECIAL",
        "INVINCIBILITY",
    ];
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    // `calcSuccess`: an invincible target is never shaken off its
    // mark. Java names the three abnormal types directly rather
    // than going through an effect flag, so this reads the live
    // buffs' `abnormalType` the same way.
    if world
        .objects
        .get_component::<Buffs>(&target_oid)
        .is_some_and(|b| {
            b.0.iter()
                .any(|x| INVINCIBLE.contains(&x.abnormal_type.as_str()))
        })
    {
        return;
    }
    // Java gates this on `Formulas.calcProbability`, not on the raw
    // percentage — so the victim's **level** counts, and Shield
    // Bash slides off a target well above the skill's magic level.
    if !effects::confuse_chance_passes(world, caster_oid, target_oid, skill, chance) {
        return;
    }
    // `if (effected.isRaid()) return;` — a raid boss is never shaken off.
    if crate::game_loop::npc::is_raid_npc(world, target_oid) {
        return;
    }
    // `setTarget(null)` — the Player override broadcasts
    // `TargetUnselected` with includeSelf, which is what clears the
    // client's selection ring.
    if let Some(client_id) = helpers::client_for_player(world, target_oid) {
        crate::game_loop::combat::target::set_target(world, client_id, target_oid, None);
    } else {
        // NPC: no client to notify.
        crate::game_loop::combat::target::set_ref(world, target_oid, None);
        target_cancel_npc(world, target_oid);
    }
    // `abortAttack()` / `abortCast()`.
    world
        .objects
        .remove_component::<data::model::components::combat::Intent>(&target_oid);
    if world
        .objects
        .has_component::<data::model::components::combat::Casting>(&target_oid)
    {
        crate::game_loop::skills::cast::stop_casting(world, target_oid);
    }
}

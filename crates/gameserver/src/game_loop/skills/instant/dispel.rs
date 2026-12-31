use super::CastCtx;
use crate::game_loop::skills::effects;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use data::model::components::skills::Buffs;
use data::model::skill::Skill;

/// Passives are left out, or each would spend a dispel roll.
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
    if npc::is_raid_npc(world, target_oid) {
        return;
    }
    // A listed level removes buffs at or below it; a negative level removes
    // every level.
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
    // A GM or admin transform has no backing buff, so it has to be reverted
    // here.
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
    const GIANTS_PARTICLE_DISSOLVER: i32 = 16626;
    let CastCtx { target_oid, .. } = *ctx;
    // The dissolver passes the raid refusal: Helios is a raid, and this item
    // exists to break its shield.
    if npc::is_raid_npc(world, target_oid) && skill.id != GIANTS_PARTICLE_DISSOLVER {
        return;
    }
    // The `rate` roll is made per buff, over every level of a listed type.
    // `ResistDispelBuff` is not consulted here.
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
        if replaceable && world.roll(100) < rate && listed {
            to_dispel.push((sid, slvl));
        }
    }
    // The Banes and Blocks only suppress; what they strip that is no buff, and
    // Helios' shield, goes for good.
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
    if !effects::confuse_chance_passes(world, caster_oid, target_oid, skill, chance) {
        return;
    }
    if crate::game_loop::npc::is_raid_npc(world, target_oid) {
        return;
    }
    if let Some(client_id) = helpers::client_for_player(world, target_oid) {
        crate::game_loop::combat::target::set_target(world, client_id, target_oid, None);
    } else {
        crate::game_loop::combat::target::set_ref(world, target_oid, None);
        target_cancel_npc(world, target_oid);
    }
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

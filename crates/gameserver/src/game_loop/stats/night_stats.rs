use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::world::World;
use data::model::skill::effects::SkillEffect;
use network::server_packets::{SmParam, sm_ids};

const SHADOW_SENSE: i32 = 294;

pub(crate) fn refresh_one(world: &mut World, object_id: i32, night: bool) -> bool {
    let wanted: Vec<(i32, Vec<data::model::skill::effects::StatModifierEffect>)> = {
        let Some(buffs) = world
            .objects
            .get_component::<data::model::components::skills::Buffs>(&object_id)
        else {
            return false;
        };
        buffs
            .0
            .iter()
            // Passive grants belong to the passive pump; rewriting them here
            // would be undone by the next recompute.
            .filter(|b| !b.passive)
            .filter_map(|b| {
                let skill = world.data.skill_data.get(b.skill_id, b.skill_level)?;
                let grants: Vec<_> = if night {
                    skill.night_stat_effects().collect()
                } else {
                    Vec::new()
                };
                skill
                    .effects
                    .iter()
                    .any(|e| matches!(e, SkillEffect::NightStatModify { .. }))
                    .then_some((b.skill_id, grants))
            })
            .collect()
    };
    if wanted.is_empty() {
        return false;
    }

    let mut changed = false;
    if let Some(buffs) = world
        .objects
        .get_component_mut::<data::model::components::skills::Buffs>(&object_id)
    {
        for (skill_id, grants) in wanted {
            for b in buffs.0.iter_mut().filter(|b| b.skill_id == skill_id) {
                if b.effects.len() != grants.len() {
                    b.effects.clone_from(&grants);
                    changed = true;
                }
            }
        }
    }
    if !changed {
        return false;
    }

    crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| {
        ctx.rebuild();
    });
    true
}

/// Only those who know Shadow Sense get the message; a bearer from another
/// source gets the stat silently.
pub(crate) fn on_day_night_change(world: &mut World, night: bool) {
    let players: Vec<i32> = world.in_game_player_oids().collect();
    let sm = if night {
        sm_ids::IT_IS_NOW_MIDNIGHT_AND_THE_EFFECT_OF_S1_CAN_BE_FELT
    } else {
        sm_ids::IT_IS_DAWN_AND_THE_EFFECT_OF_S1_WILL_NOW_DISAPPEAR
    };
    for oid in players {
        let before = crate::game_loop::character::player_info::stat_snapshot(world, oid);
        let buff_moved = refresh_one(world, oid, night);
        let passive_moved =
            crate::game_loop::stats::passive_skills::holds_passive_where(world, oid, |s| {
                s.has_effect(|e| matches!(e, SkillEffect::NightStatModify { .. }))
            }) && crate::game_loop::stats::passive_skills::recompute_conditioned_passives(
                world, oid,
            );
        if !buff_moved && !passive_moved {
            continue;
        }
        crate::game_loop::character::player_info::broadcast_modified_stats(world, oid, before);
        let knows = world
            .objects
            .get_component::<data::model::components::skills::SkillBook>(&oid)
            .is_some_and(|b| b.0.contains_key(&SHADOW_SENSE));
        if !knows {
            continue;
        }
        send_sm_to_player(
            world,
            oid,
            sm,
            &[SmParam::SkillName {
                id: SHADOW_SENSE,
                level: 1,
                sub_level: 0,
            }],
        );
    }
}

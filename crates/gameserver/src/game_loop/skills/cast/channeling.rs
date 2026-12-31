use super::abort_cast;
use super::in_cast_range;
use super::live_cast_skill;
use super::resolve_cast_target;
use super::target_state;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::skills::effects::apply_skill_effects;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::stats::Vitals;
use data::model::skill::Skill;
use data::model::ticks::ms_to_ticks;
use network::server_packets;

pub(crate) fn handle_channeling_tick(world: &mut World, player_object_id: i32, cast_seq: u64) {
    use server_packets::sm_ids;

    let Some((cast, skill)) = live_cast_skill(world, player_object_id, cast_seq) else {
        return;
    };
    let client_id = client_for_player(world, player_object_id);

    if skill.mp_per_channeling > 0 {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&player_object_id) else {
            return;
        };
        if vitals.cur_mp < f64::from(skill.mp_per_channeling) {
            send_sm_bare_to_player(
                world,
                player_object_id,
                sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP,
            );
            abort_cast(world, player_object_id);
            return;
        }
        vitals.cur_mp -= f64::from(skill.mp_per_channeling);
        let mp = vitals.cur_mp.to_i32();
        if let Some(cid) = client_id {
            send_to_client(
                world,
                cid,
                server_packets::status_update(
                    player_object_id,
                    true,
                    0,
                    &[(server_packets::status_update_type::CUR_MP, mp)],
                ),
            );
        }
        crate::game_loop::party::notify_party_vitals(world, player_object_id);
    }

    // Re-schedule first: an empty tick keeps the series going; only the MP
    // abort or a stale cast ends it.
    world.scheduler.schedule(
        world.tick + ms_to_ticks(skill.channeling_tick_ms),
        ScheduledTask::ChannelingTick {
            player_object_id,
            cast_seq,
        },
    );

    let target_oid = {
        let Some(player) = world.objects.get_component::<Player>(&player_object_id) else {
            return;
        };
        let Some(pos) = maybe_position(world, player_object_id) else {
            return;
        };
        match resolve_cast_target(
            world,
            player,
            &pos,
            Some(cast.target_object_id),
            &skill,
            false,
            false,
        ) {
            Ok(oid) => oid,
            Err(_) => return,
        }
    };
    let affected = crate::game_loop::skills::affect::targets_affected(
        world,
        player_object_id,
        target_oid,
        &skill,
    );
    // A skill with `channeling_skill_id` has no channeling effects, so the
    // emptiness check must not gate it.
    let channels_a_skill = skill.channeling_skill_id > 0;
    if affected.is_empty() || (skill.channeling_effects.is_empty() && !channels_a_skill) {
        return;
    }
    // Every affected target is registered, before the range and line-of-sight
    // filter, which only gates application.
    if channels_a_skill {
        for &target in &affected {
            if target == player_object_id {
                continue;
            }
            world
                .channelized
                .entry(target)
                .or_default()
                .entry(skill.channeling_skill_id)
                .or_default()
                .insert(player_object_id);
        }
    }
    let Some(caster_pos) = maybe_position(world, player_object_id) else {
        return;
    };
    let scoped = Skill {
        self_continuous: false,
        effects: skill.channeling_effects.clone(),
        ..skill.clone()
    };
    for target in affected {
        if target == player_object_id {
            continue;
        }
        if target_state(world, target).is_none() {
            continue;
        }
        let Some(pos) = maybe_position(world, target) else {
            continue;
        };
        if skill.effect_range > 0
            && !in_cast_range(
                world,
                player_object_id,
                &caster_pos,
                target,
                skill.effect_range,
                true,
            )
        {
            continue;
        }
        if !crate::game_loop::space::position::can_see_object(
            world,
            player_object_id,
            &caster_pos,
            target,
            &pos,
        ) {
            continue;
        }
        if channels_a_skill {
            apply_channeled_skill(world, player_object_id, target, &skill);
            // Sent on every tick, whether or not the buff was re-applied.
            broadcast::broadcast_including_self(
                world,
                player_object_id,
                &server_packets::magic_skill_launched(
                    player_object_id,
                    skill.id,
                    skill.level,
                    &[target],
                ),
            );
            continue;
        }
        apply_skill_effects(world, player_object_id, target, &scoped);
    }

    // One shot per tick.
    crate::game_loop::skills::effects::shots::uncharge_cast_shot(world, player_object_id, &skill);
    crate::game_loop::skills::effects::shots::recharge_cast_shots(world, player_object_id, &skill);
}

/// The channeled skill's level is the number of distinct casters channeling it
/// on the target, capped at its max level.
fn apply_channeled_skill(world: &mut World, channelizer: i32, target: i32, skill: &Skill) {
    let channeled_id = skill.channeling_skill_id;
    let count = world
        .channelized
        .get(&target)
        .and_then(|m| m.get(&channeled_id))
        .map_or(0, std::collections::HashSet::len)
        .to_i32();
    let level = count.min(world.data.skill_data.max_level(channeled_id));
    if level <= 0 {
        return;
    }
    let current = crate::game_loop::skills::effects::maybe_buff_level(world, target, channeled_id);
    if current.is_some_and(|lvl| lvl >= level) {
        return;
    }
    let Some(channeled) = skill_by_id(world, channeled_id, level) else {
        tracing::warn!(
            "Channeling: skill {} names a non-existent channeling skill {channeled_id}.",
            skill.id
        );
        abort_cast(world, channelizer);
        return;
    };
    if world.objects.has_component::<Player>(&target) {
        crate::game_loop::combat::pvp::update_pvp_status_target(world, channelizer, target);
    }
    apply_skill_effects(world, channelizer, target, &channeled);
}

pub(crate) fn stop_channelizing(world: &mut World, channelizer: i32) {
    world.channelized.retain(|_, per_skill| {
        per_skill.retain(|_, set| {
            set.remove(&channelizer);
            !set.is_empty()
        });
        !per_skill.is_empty()
    });
}

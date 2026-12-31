use bevy_ecs::component::Component;

use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::combat::TargetRef;
use network::server_packets;

#[derive(Component, Debug, Clone, Copy)]
pub struct AlterSkillActive;

const ERTHEIA: i32 = 6;

pub(crate) fn knock_back_chain_skill(class_id: i32) -> Option<i32> {
    air_bind_chain_skill(class_id).map(|air_bind| air_bind + 1)
}

/// 174 is the Feoh Earth Lord here, not the Iss Dominator.
pub(crate) fn air_bind_chain_skill(class_id: i32) -> Option<i32> {
    Some(match class_id {
        148..=151 => 10249,
        152..=157 => 10499,
        158..=161 => 10749,
        162..=165 => 10999,
        166..=170 | 174 => 11249,
        171..=175 => 11749,
        176..=178 => 11499,
        179..=181 => 11999,
        _ => return None,
    })
}

/// The cooldown is checked at the player's own learned level of the chain
/// skill.
pub(crate) fn offer_chain_skill(
    world: &mut World,
    effected: i32,
    chain_of: fn(i32) -> Option<i32>,
    alter_time: i32,
) {
    if crate::game_loop::space::position::maybe_position(world, effected).is_none() {
        return;
    }
    let mut offers: Vec<(i32, i32)> = Vec::new();
    for oid in crate::game_loop::space::visibility::visible_creatures(world, effected) {
        let Some(p) = world.objects.get_component::<Player>(&oid) else {
            continue;
        };
        let in_range = crate::game_loop::space::distance::within_3d(world, effected, oid, 1200.0);
        let targets_it = world
            .objects
            .get_component::<TargetRef>(&oid)
            .is_some_and(|t| t.0 == Some(effected));
        if !in_range
            || p.race == ERTHEIA
            || !targets_it
            || !world
                .data
                .categories
                .contains("SIXTH_CLASS_GROUP", p.class_id)
            || world.objects.has_component::<AlterSkillActive>(&oid)
        {
            continue;
        }
        let Some(chain) = chain_of(p.class_id) else {
            continue;
        };
        let on_cooldown = crate::game_loop::skills::cast::known_skill_level(world, oid, chain)
            .and_then(|level| world.data.skill_data.get(chain, level))
            .is_some_and(|skill| {
                crate::game_loop::skills::cast::has_skill_reuse(world, oid, skill)
            });
        if !on_cooldown {
            offers.push((oid, chain));
        }
    }
    for (oid, chain) in offers {
        send_request(world, oid, chain, chain, alter_time);
    }
}

/// With alter skills off the packet writes nothing.
pub(crate) fn send_request(
    world: &mut World,
    player: i32,
    current_skill: i32,
    next_skill: i32,
    alter_time: i32,
) {
    if !world.cfg.character.enable_alter_skills {
        return;
    }
    helpers::send_to_player(
        world,
        player,
        server_packets::ex_alter_skill_request(current_skill, next_skill, alter_time),
    );
    if alter_time > 0 {
        world.objects.add_components(&player, AlterSkillActive);
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks(alter_time * 1000),
            ScheduledTask::AlterSkillReset { player },
        );
    }
}

/// Sends its packet even when stale.
pub(crate) fn reset(world: &mut World, player: i32) {
    if !world.objects.has_component::<Player>(&player) {
        return;
    }
    send_request(world, player, -1, -1, -1);
    world.objects.remove_component::<AlterSkillActive>(&player);
}

pub(crate) fn clear_on_use(world: &mut World, player: i32) {
    if world.objects.has_component::<AlterSkillActive>(&player) {
        send_request(world, player, -1, -1, -1);
        world.objects.remove_component::<AlterSkillActive>(&player);
    }
}

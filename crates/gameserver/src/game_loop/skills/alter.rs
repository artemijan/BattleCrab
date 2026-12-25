//! Alter (chain) skills — `ExAlterSkillRequest` and `Player._alterSkillActive`.
//!
//! When a `KnockBack` or `AirBind` lands, each nearby Awakened player who
//! targets the victim is offered their class's chain skill on the shortcut
//! bar for a few seconds. The packet arms the player's alter flag and a
//! reset that withdraws the offer; using any skill withdraws it at once
//! (`Player.useMagic`).

use bevy_ecs::component::Component;

use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::combat::TargetRef;
use network::server_packets;

/// `Player._alterSkillActive`: an offer is on the bar.
#[derive(Component, Debug, Clone, Copy)]
pub struct AlterSkillActive;

/// `Race.ERTHEIA`'s id.
const ERTHEIA: i32 = 6;

/// `KnockBack.KNOCKBACK_SKILLS`: the Awakened class's knock-back chain skill.
pub(crate) fn knock_back_chain_skill(class_id: i32) -> Option<i32> {
    Some(match class_id {
        148..=151 => 10250,
        152..=157 => 10500,
        158..=161 => 10750,
        162..=165 => 11000,
        166..=170 => 11250,
        171..=175 => 11750,
        176..=178 => 11500,
        179..=181 => 12000,
        _ => return None,
    })
}

/// `AirBind.AIRBIND_SKILLS`: the Awakened class's air-bind chain skill
/// (Heavy Hit).
pub(crate) fn air_bind_chain_skill(class_id: i32) -> Option<i32> {
    Some(match class_id {
        148..=151 => 10249,
        152..=157 => 10499,
        158..=161 => 10749,
        162..=165 => 10999,
        166..=170 => 11249,
        171..=175 => 11749,
        176..=178 => 11499,
        179..=181 => 11999,
        _ => return None,
    })
}

/// The `forEachVisibleObjectInRange(effected, Player.class, 1200, …)` block
/// both handlers share: every non-Ertheia Awakened player within 1200 who
/// targets `effected`, has no offer up, and whose chain skill is off
/// cooldown is offered it for `alter_time` seconds.
///
/// F25: Java asks `getSkillRemainingReuseTime(chainSkill)` with the bare
/// skill id where a reuse hash (`id × 2³² + level`) belongs, so the lookup
/// never matches and the offer ignores the cooldown. The port checks the
/// chain skill at the player's own learned level.
pub(crate) fn offer_chain_skill(
    world: &mut World,
    effected: i32,
    chain_of: fn(i32) -> Option<i32>,
    alter_time: i32,
) {
    let Some(origin) = crate::game_loop::space::position::maybe_position(world, effected) else {
        return;
    };
    let mut offers: Vec<(i32, i32)> = Vec::new();
    for oid in crate::game_loop::space::visibility::visible_creatures(world, effected) {
        let Some(p) = world.objects.get_component::<Player>(&oid) else {
            continue;
        };
        let in_range =
            crate::game_loop::space::position::maybe_position(world, oid).is_some_and(|at| {
                let (dx, dy, dz) = (
                    f64::from(at.x - origin.x),
                    f64::from(at.y - origin.y),
                    f64::from(at.z - origin.z),
                );
                (dx * dx + dy * dy + dz * dz).sqrt() <= 1200.0
            });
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

/// `new ExAlterSkillRequest(player, current, next, time)` sent to `player`.
/// With alter skills off the packet writes nothing. A positive time arms the
/// alter flag and schedules the withdrawal.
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

/// The scheduled withdrawal: `(-1, -1, -1)` and the flag down. Java's task
/// runs whatever happened since, so a stale one still sends its packet.
pub(crate) fn reset(world: &mut World, player: i32) {
    if !world.objects.has_component::<Player>(&player) {
        return;
    }
    send_request(world, player, -1, -1, -1);
    world.objects.remove_component::<AlterSkillActive>(&player);
}

/// `Player.useMagic`: casting anything withdraws a live offer.
pub(crate) fn clear_on_use(world: &mut World, player: i32) {
    if world.objects.has_component::<AlterSkillActive>(&player) {
        send_request(world, player, -1, -1, -1);
        world.objects.remove_component::<AlterSkillActive>(&player);
    }
}

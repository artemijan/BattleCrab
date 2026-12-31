use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::skill::effect_flag;
use data::model::stats::Stat;
use data::zone_data::ZoneKind;
use network::server_packets::{self, SmParam, sm_ids};

pub(crate) const SHILENS_BREATH: i32 = 14571;

pub(crate) fn level(world: &World, player_oid: i32) -> i32 {
    world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&player_oid)
        .and_then(|b| b.0.iter().find(|e| e.skill_id == SHILENS_BREATH))
        .map_or(0, |e| e.skill_level)
}

/// Must run just before the death lands, because a dead player takes no buff.
pub(crate) fn on_death(world: &mut World, player_oid: i32, killer_oid: i32) {
    if killer_oid == 0 {
        return;
    }
    let Some(reputation) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.reputation)
    else {
        return;
    };
    let flags = crate::game_loop::skills::abnormal::flags_of(world, player_oid);
    let exempt = flags & (effect_flag::RESURRECTION_SPECIAL | effect_flag::PROTECT_DEATH_PENALTY)
        != 0
        || super::is_lucky(world, player_oid)
        || crate::game_loop::events::tvt::is_on_event(world, player_oid)
        || crate::game_loop::space::zones::has_zone_flag(world, player_oid, ZoneKind::Pvp)
        || crate::game_loop::combat::pvp::active_siege_residence(world, player_oid).is_some()
        || helpers::is_gm(world, player_oid);
    if exempt {
        return;
    }
    let template = crate::game_loop::npc::npc_template(world, killer_oid);
    let killer_playable = helpers::is_playable(world, killer_oid);
    let reduce = if template.is_some_and(data::npc_data::NpcTemplate::is_raid) {
        Some(Stat::ReduceDeathPenaltyByRaid)
    } else if template.is_some_and(data::npc_data::NpcTemplate::is_monster) {
        Some(Stat::ReduceDeathPenaltyByMob)
    } else if killer_playable {
        Some(Stat::ReduceDeathPenaltyByPvp)
    } else {
        None
    };
    let percent = reduce.map_or(1.0, |stat| {
        crate::game_loop::helpers::stat_value(world, player_oid, stat, 1.0)
    });
    let always = template.is_some_and(|t| t.death_penalty);
    let chance = f64::from(world.cfg.character.death_penalty_chance) * percent;
    let rolled = always || f64::from(world.roll(100) + 1) <= chance;
    if rolled && (!killer_playable || reputation < 0) {
        increase(world, player_oid);
    }
}

pub(crate) fn increase(world: &mut World, player_oid: i32) {
    let next = (level(world, player_oid) + 1).min(5);
    afflict(world, player_oid, next);
}

/// The current level is removed first: the debuff is irreplaceable, so a lower
/// level applied on top would stay hidden. Its END scope applies the level
/// below.
pub(crate) fn decrease(world: &mut World, player_oid: i32) {
    let current = level(world, player_oid);
    if current > 0 {
        crate::game_loop::skills::effects::handle_buff_expire(world, player_oid, SHILENS_BREATH);
    }
    let next = current - 1;
    if next > 0 {
        afflict(world, player_oid, next);
    } else {
        helpers::send_to_player(
            world,
            player_oid,
            server_packets::system_message_with(sm_ids::SHILEN_S_BREATH_HAS_BEEN_PURIFIED, &[]),
        );
    }
}

/// Higher levels are removed first, or they would stay in force over the lower
/// one.
pub(crate) fn set_level(world: &mut World, player_oid: i32, target: i32) {
    if target <= 0 {
        return;
    }
    loop {
        let current = level(world, player_oid);
        if current <= target {
            break;
        }
        crate::game_loop::skills::effects::handle_buff_expire(world, player_oid, SHILENS_BREATH);
        if level(world, player_oid) >= current {
            break;
        }
    }
    afflict(world, player_oid, target);
}

fn afflict(world: &mut World, player_oid: i32, level: i32) {
    let Some(skill) = world.data.skill_data.get(SHILENS_BREATH, level).cloned() else {
        return;
    };
    crate::game_loop::skills::effects::apply_skill_effects(world, player_oid, player_oid, &skill);
    helpers::send_to_player(
        world,
        player_oid,
        server_packets::system_message_with(
            sm_ids::YOU_VE_BEEN_AFFLICTED_BY_SHILEN_S_BREATH_LEVEL_S1,
            &[SmParam::Int(level)],
        ),
    );
}

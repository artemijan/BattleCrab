//! Shilen's Breath (14571), Salvation's death penalty: a debuff of up to five
//! levels that a death may lay on, that wears down one level at a time (each
//! level's END scope calls the one below) and that Scroll: Recovery lowers.
//!
//! Java: `Player.calculateShilensBreathDebuffLevel`, `increaseShilensBreathDebuff`,
//! `decreaseShilensBreathDebuff` and `setShilensBreathDebuffLevel` (the
//! Adventurers' Guide and Black Judge "weaken" service).

use crate::data::zone_data::ZoneKind;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::stats::StatModifiers;
use crate::model::skill::effect_flag;
use crate::model::stats::Stat;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

/// `CommonSkill.SHILENS_BREATH`.
pub(crate) const SHILENS_BREATH: i32 = 14571;

/// `getShilensBreathDebuffLevel`: the level of the buff, 0 without it.
pub(crate) fn level(world: &World, player_oid: i32) -> i32 {
    world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&player_oid)
        .and_then(|b| b.0.iter().find(|e| e.skill_id == SHILENS_BREATH))
        .map_or(0, |e| e.skill_level)
}

/// `calculateShilensBreathDebuffLevel(killer)`, run just before the death
/// lands because a dead player takes no buff.
///
/// No roll for a player under Salvation/Phoenix (`RESURRECTION_SPECIAL`), a
/// lucky newbie, one on an event or under `PROTECT_DEATH_PENALTY`, one in a
/// PvP zone or a running siege, or a GM; none at all without a killer. Otherwise an `isDeathPenalty` NPC always
/// afflicts, and anything else does on `DeathPenaltyChance` percent scaled by
/// the matching `REDUCE_DEATH_PENALTY_BY_*`; a playable killer only when the
/// victim's reputation is negative.
pub(crate) fn on_death(world: &mut World, player_oid: i32, killer_oid: i32) {
    // `if (killer == null) return;` — a death with no killer (id 0) never
    // afflicts.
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
        // `isInsideZone(ZoneId.SIEGE)`: `SiegeZone.onEnter` sets it only while
        // the siege runs, so this is the active-siege lookup and not the
        // geometric `ZoneKind::Siege` flag.
        || crate::game_loop::combat::pvp::active_siege_residence(world, player_oid).is_some()
        || helpers::is_gm(world, player_oid);
    if exempt {
        return;
    }
    let template = crate::game_loop::npc::npc_template(world, killer_oid);
    let killer_playable = helpers::is_playable(world, killer_oid);
    let reduce = if template.is_some_and(|t| t.is_raid()) {
        Some(Stat::ReduceDeathPenaltyByRaid)
    } else if template.is_some_and(|t| t.is_monster()) {
        Some(Stat::ReduceDeathPenaltyByMob)
    } else if killer_playable {
        Some(Stat::ReduceDeathPenaltyByPvp)
    } else {
        None
    };
    let percent = reduce.map_or(1.0, |stat| {
        world
            .objects
            .get_component::<StatModifiers>(&player_oid)
            .map_or(1.0, |m| crate::model::stat_finalize::finalize(m, stat, 1.0))
    });
    let always = template.is_some_and(|t| t.death_penalty);
    let chance = f64::from(world.cfg.character.death_penalty_chance) * percent;
    let rolled = always || f64::from(world.roll(100) + 1) <= chance;
    if rolled && (!killer_playable || reputation < 0) {
        increase(world, player_oid);
    }
}

/// `increaseShilensBreathDebuff`: one level up, capped at 5.
pub(crate) fn increase(world: &mut World, player_oid: i32) {
    let next = (level(world, player_oid) + 1).min(5);
    afflict(world, player_oid, next);
}

/// `decreaseShilensBreathDebuff`: one level down, or purified from level 1.
///
/// F38: Java applies the lower level on top of the higher one. The debuff is
/// an `irreplaceableBuff`, so `EffectList` parks the lower level hidden behind
/// the higher, which stays in force; from level 1 Java says "purified" and
/// removes nothing. Scroll: Recovery therefore never lowered the breath. The
/// port takes the current level off first. Its END scope calls the level
/// below, which the re-apply then refreshes; from level 1 the debuff is gone.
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

/// `setShilensBreathDebuffLevel(level)`: the breath at `level`, with the
/// "afflicted" line; 0 does nothing.
///
/// F96: Java only applies `level` on top, and the breath is an
/// `irreplaceableBuff`, so a higher level stays in force and the "weakened"
/// page lies (the F38 bug again). The port takes the levels above off first;
/// each one's END scope steps it down.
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

/// `skill.applyEffects(this, this)` and the "afflicted, level N" line.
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

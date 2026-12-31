use crate::game_loop::world::World;

pub(crate) const ANTI_STRIDER: i32 = 4258;
const MOUNT_STRIDER: u8 = 1;

/// Last tick a valid attacker struck the boss, and the skill AI's sticky victim
/// (`0` = none; only Valakas reads it).
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct BossCombat {
    pub last_attack_tick: u64,
    pub actual_victim: i32,
}

pub(crate) fn touch(world: &mut World, boss_oid: i32) {
    let now = world.tick;
    world.comp_edit(boss_oid, |c: &mut BossCombat| c.last_attack_tick = now);
}

/// `0` for a boss with no combat clock, so an idle comparison never fires for
/// it.
pub(crate) fn idle_ticks(world: &World, boss_oid: i32) -> u64 {
    world
        .objects
        .get_component::<BossCombat>(&boss_oid)
        .map_or(0, |c| world.tick.saturating_sub(c.last_attack_tick))
}

/// 0 (75% or more) to 3 (below 25%).
pub(crate) fn hp_quarter(cur: f64, max: f64) -> usize {
    if cur < max * 0.25 {
        3
    } else if cur < max * 0.5 {
        2
    } else {
        usize::from(cur < max * 0.75)
    }
}

pub(crate) fn strider_needs_debuff(world: &World, attacker_oid: i32) -> bool {
    let on_strider = world
        .objects
        .get_component::<data::model::Player>(&attacker_oid)
        .is_some_and(|p| p.mount_type == MOUNT_STRIDER);
    on_strider && !crate::game_loop::skills::abnormal::has_buff(world, attacker_oid, ANTI_STRIDER)
}

pub(crate) fn anti_strider(world: &mut World, boss_oid: i32, attacker_oid: i32) {
    if strider_needs_debuff(world, attacker_oid) {
        crate::game_loop::npc::cast::cast_skill(world, boss_oid, attacker_oid, ANTI_STRIDER, 1);
    }
}

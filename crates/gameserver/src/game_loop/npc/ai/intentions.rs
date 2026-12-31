use super::move_npc_to;
use crate::game_loop::combat::ATTACK_TIMEOUT_TICKS;
use crate::game_loop::world::World;
use data::model::npc::AggroList;
use data::model::npc::NpcAi;
use data::model::npc::NpcIntention;
pub(crate) fn max_hate(world: &World, victim_oid: i32) -> f64 {
    world
        .objects
        .get_component::<AggroList>(&victim_oid)
        .map_or(0.0, |a| {
            a.0.values().map(|i| i.hate).fold(0.0_f64, f64::max)
        })
}
/// Always re-arms the attack timeout; the caller decides whether an NPC already
/// attacking should have it re-armed.
pub(crate) fn set_attack_intention(world: &mut World, npc_oid: i32) {
    let deadline = world.tick + ATTACK_TIMEOUT_TICKS;
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.intention = NpcIntention::Attack;
        ai.attack_timeout_tick = deadline;
    }
}

pub(crate) fn set_active_intention(world: &mut World, npc_oid: i32) {
    super::follow::stop_follow(world, npc_oid);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.intention = NpcIntention::Active;
    }
    crate::game_loop::combat::npc_client_stop_auto_attack(world, npc_oid);
}

/// The intention is set before the move and stays even if the walk never
/// starts; it keeps `think` from re-issuing a chase during the walk.
pub(crate) fn set_move_to_intention(world: &mut World, npc_oid: i32, x: i32, y: i32, z: i32) {
    super::follow::stop_follow(world, npc_oid);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.intention = NpcIntention::MoveTo;
    }
    crate::game_loop::combat::npc_client_stop_auto_attack(world, npc_oid);
    move_npc_to(world, npc_oid, x, y, z);
}

/// Sets (does not add to) the target's hate at one above the current most
/// hated, so the taunt stays breakable. `false` when the NPC has no aggro list.
pub(crate) fn set_top_hate(world: &mut World, npc_oid: i32, target_oid: i32) -> bool {
    let top = max_hate(world, npc_oid);
    let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) else {
        return false;
    };
    aggro.0.entry(target_oid).or_default().hate = top + 1.0;
    true
}

pub(crate) fn force_attack_target(world: &mut World, npc_oid: i32, target_oid: i32) {
    if set_top_hate(world, npc_oid, target_oid) {
        set_attack_intention(world, npc_oid);
    }
}

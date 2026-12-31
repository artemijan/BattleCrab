//! Spawn protection is not invulnerability: monsters only ignore the player
//! (the pet really is invulnerable). Teleport protection is real
//! invulnerability; both end at the first deliberate action.

use crate::game_loop::helpers::send_sm_bare_to_client;
use crate::game_loop::space::zones::in_peace_zone;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use network::server_packets::sm_ids;

pub(crate) fn arm(world: &mut World, player_oid: i32) {
    let secs = world.cfg.character.player_spawn_protection;
    if secs <= 0 {
        return;
    }
    let until = world.tick + secs.to_u64() * crate::game_loop::time::TICKS_PER_SECOND;
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.spawn_protect_end_tick = until;
    }
}

pub(crate) fn arm_teleport(world: &mut World, player_oid: i32) {
    let secs = world.cfg.character.player_teleport_protection;
    if secs <= 0 || world.olympiad.is_in_mode(player_oid) {
        return;
    }
    let until = world.tick + secs.to_u64() * crate::game_loop::time::TICKS_PER_SECOND;
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.teleport_protect_end_tick = until;
    }
}

pub(crate) fn is_teleport_protected(world: &World, object_id: i32) -> bool {
    world.comp_is::<Player>(object_id, |p| p.teleport_protect_end_tick > world.tick)
}

pub(crate) fn is_protected(world: &World, object_id: i32) -> bool {
    world.comp_is::<Player>(object_id, |p| p.spawn_protect_end_tick > world.tick)
}

pub(crate) fn on_action_request(world: &mut World, client_id: u32, player_oid: i32) {
    end_spawn_protection(world, client_id, player_oid);
    restore_summons(world, player_oid);
    if is_teleport_protected(world, player_oid) {
        if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
            p.teleport_protect_end_tick = 0;
        }
        if !in_peace_zone(world, player_oid) {
            crate::game_loop::helpers::send_message(
                world,
                client_id,
                "Teleport spawn protection ended.",
            );
        }
    }
}

/// Summons return at the first action, not at `EnterWorld`; the pending rows
/// mark "not yet done". Decide "nothing out yet" once, or an owner of both
/// loses the pet.
fn restore_summons(world: &mut World, player_oid: i32) {
    let pending_servitor = world
        .objects
        .get_component::<data::model::components::summons::PlayerSummons>(&player_oid)
        .is_some_and(|s| !s.0.is_empty());
    let pending_pet = world
        .objects
        .get_component::<data::model::components::summons::PlayerPets>(&player_oid)
        .is_some_and(|p| p.0.values().any(|r| r.restore));
    if !pending_servitor && !pending_pet {
        return;
    }
    let has_summon = crate::game_loop::servitor::pet_of(world, player_oid).is_some()
        || !crate::game_loop::servitor::servitors_of(world, player_oid).is_empty();
    if has_summon {
        return;
    }
    if pending_servitor {
        crate::game_loop::servitor::restore_servitor_on_login(world, player_oid);
    }
    if pending_pet {
        crate::game_loop::servitor::restore_pet_on_login(world, player_oid);
    }
}

fn end_spawn_protection(world: &mut World, client_id: u32, player_oid: i32) {
    if !is_protected(world, player_oid) {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.spawn_protect_end_tick = 0;
    }
    if !in_peace_zone(world, player_oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_ARE_NO_LONGER_PROTECTED_FROM_AGGRESSIVE_MONSTERS,
        );
    }
}

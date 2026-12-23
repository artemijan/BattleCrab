//! `Player._spawnProtectEndTime` and `Player.onActionRequest` — the grace
//! period a character gets against aggressive monsters on entering the world.
//!
//! **This is not invulnerability.** Java's `isSpawnProtected()` has exactly
//! four readers, and only two of them matter here:
//!
//! * `Attackable.getHating` drops a protected player out of the aggro list, so
//!   monsters neither aggro nor keep hating them;
//! * `Summon.isInvul()` is `super.isInvul() || _owner.isSpawnProtected()`, so
//!   the *pet* really is invulnerable while its owner is protected — an
//!   asymmetry with the owner, who is not.
//!
//! The window is `Player.ini`'s `PlayerSpawnProtection` (600 s here), but it
//! ends at the player's first deliberate action, which is what
//! `Player.onActionRequest` does. Java calls that from five client packets —
//! `Action`, `AttackRequest`, `MoveToLocation`, `RequestMagicSkillUse`
//! and `UseItem` — and from `AutoPlayTaskManager.startAutoPlay`, so 600 is a
//! ceiling on an AFK login, not ten minutes of safety.
//!
//! The sibling key `PlayerTeleportProtection` is a different rule despite the
//! matching name: it *is* real invulnerability (`Player.isInvul()` ORs it in).
//! A teleport arms it ([`arm_teleport`]) and the same first action ends it.
//! It ships at **0**.

use crate::game_loop::helpers::send_sm_bare_to_client;
use crate::model::Player;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// `EnterWorld`: `if (Config.PLAYER_SPAWN_PROTECTION > 0) setSpawnProtection(true)`.
pub(crate) fn arm(world: &mut World, player_oid: i32) {
    let secs = world.cfg.character.player_spawn_protection;
    if secs <= 0 {
        return;
    }
    let until = world.tick + secs as u64 * crate::game_loop::time::TICKS_PER_SECOND;
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.spawn_protect_end_tick = until;
    }
}

/// `Player.onTeleported`: `if ((PLAYER_TELEPORT_PROTECTION > 0) &&
/// !_inOlympiadMode) setTeleportProtection(true)`.
pub(crate) fn arm_teleport(world: &mut World, player_oid: i32) {
    let secs = world.cfg.character.player_teleport_protection;
    if secs <= 0 || world.olympiad.is_in_mode(player_oid) {
        return;
    }
    let until = world.tick + secs as u64 * crate::game_loop::time::TICKS_PER_SECOND;
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.teleport_protect_end_tick = until;
    }
}

/// `Player.isTeleportProtected()` — set, and not yet expired.
pub(crate) fn is_teleport_protected(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.teleport_protect_end_tick > world.tick)
}

/// `Player.isSpawnProtected()` — set, and not yet expired.
pub(crate) fn is_protected(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.spawn_protect_end_tick > world.tick)
}

/// `Player.onActionRequest()` — the first deliberate action ends both
/// windows, and brings back the summons that were out at logout.
pub(crate) fn on_action_request(world: &mut World, client_id: u32, player_oid: i32) {
    end_spawn_protection(world, client_id, player_oid);
    restore_summons(world, player_oid);
    if is_teleport_protected(world, player_oid) {
        if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
            p.teleport_protect_end_tick = 0;
        }
        if !in_peace(world, player_oid) {
            crate::game_loop::helpers::send_message(
                world,
                client_id,
                "Teleport spawn protection ended.",
            );
        }
    }
}

/// `RESTORE_SERVITOR_ON_RECONNECT` / `RESTORE_PET_ON_RECONNECT`: the summons
/// that were out at logout come back with the first deliberate action, not at
/// `EnterWorld`, so the owner is in control when they appear.
///
/// Two Java bugs are not kept. Java only restores while the spawn protection
/// is still up, so a zero `PlayerSpawnProtection` (or a player idle past it)
/// never gets the summons back; here a pending restore waits for the first
/// action however long it takes — the pending rows themselves are the "not yet
/// done" mark, and both restores consume them. And Java tests `!hasSummon()`
/// again before the pet, after the servitor it just restored, so an owner who
/// logged out with both loses the pet; here "nothing out yet" is decided once
/// for both.
fn restore_summons(world: &mut World, player_oid: i32) {
    let pending_servitor = world
        .objects
        .get_component::<crate::model::components::summons::PlayerSummons>(&player_oid)
        .is_some_and(|s| !s.0.is_empty());
    let pending_pet = world
        .objects
        .get_component::<crate::model::components::summons::PlayerPets>(&player_oid)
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

fn in_peace(world: &World, player_oid: i32) -> bool {
    crate::game_loop::space::zones::has_zone_flag(
        world,
        player_oid,
        crate::data::zone_data::ZoneKind::Peace,
    )
}

fn end_spawn_protection(world: &mut World, client_id: u32, player_oid: i32) {
    if !is_protected(world, player_oid) {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.spawn_protect_end_tick = 0;
    }
    // `if (!isInsideZone(ZoneId.PEACE))` — no point telling someone standing
    // in town that the monsters can see them again.
    if !in_peace(world, player_oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_ARE_NO_LONGER_PROTECTED_FROM_AGGRESSIVE_MONSTERS,
        );
    }
}

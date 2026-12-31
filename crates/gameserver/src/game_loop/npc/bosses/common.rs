use crate::game_loop::helpers::{in_zone, instance_of, is_dead, send_sm_bare_to_player};
use crate::game_loop::world::World;
use data::model::components::space::Position;
use network::server_packets::sm_ids;
pub(crate) fn maybe_distance_too_far(world: &World, player_object_id: i32) {
    send_sm_bare_to_player(
        world,
        player_object_id,
        sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
    );
}

/// Object ids of the online players standing in the lair zone.
pub fn players_in_lair_oids(world: &World, zone: i32) -> Vec<i32> {
    crate::game_loop::space::zones::players_in_zone(world, zone)
}

/// The first hero among `candidates`, by name — the one a boss calls out when
/// its `…RecognizeHero` switch is on.
pub(crate) fn first_hero_name(world: &World, candidates: &[i32]) -> Option<String> {
    candidates.iter().find_map(|&oid| {
        world
            .objects
            .get_component::<data::model::Player>(&oid)
            .filter(|p| p.is_hero)
            .map(|p| p.name.clone())
    })
}

/// The line a boss names the first hero among `candidates` in, on the screen
/// for 4 s.
pub(crate) fn hero_greeting(world: &World, candidates: &[i32]) -> Option<Vec<u8>> {
    /// `S1_YOU_CANNOT_HOPE_TO_DEFEAT_ME_WITH_YOUR_MEAGER_STRENGTH`; for Valakas
    /// Java builds the same words as a plain string ("<name>!!!! You cannot
    /// hope…").
    const HERO_GREETING: i32 = 1_000_520;
    let hero = first_hero_name(world, candidates)?;
    Some(network::server_packets::ex_show_screen_message_npc_string(
        HERO_GREETING,
        2,
        4000,
        &[&hero],
    ))
}

/// A boss's `isInCombat()`: `getAI().isAutoAttacking()`, the attack stance a
/// blow taken or a swing starts (`onActionAttacked` → `clientStartAutoAttack`)
/// and its timeout ends — not the hate list, which outlasts the fight.
pub(crate) fn in_combat(world: &World, npc_oid: i32) -> bool {
    crate::game_loop::combat::has_attack_stance(world, npc_oid)
}

/// The guard a boss's `manageSkills` opens with: alive, and not
/// `isCastingNow() || isCoreAIDisabled() || !isInCombat()`.
pub(crate) fn may_choose_skill(world: &World, boss_oid: i32) -> bool {
    use data::model::components::combat::{Casting, CoreAiDisabled};
    !is_dead(world, boss_oid)
        && !world.has::<Casting>(boss_oid)
        && !world.has::<CoreAiDisabled>(boss_oid)
        && in_combat(world, boss_oid)
}

/// Every NPC standing in zone `zone_id` (Java `zone.getCharactersInside()`
/// filtered to NPCs); none when the zone is not in the table.
pub(crate) fn npcs_in_zone(world: &World, zone_id: i32) -> Vec<i32> {
    let Some(zone) = world.data.zone_data.by_id(zone_id) else {
        return Vec::new();
    };
    world
        .npc_regions
        .values()
        .flatten()
        .copied()
        .filter(|oid| in_zone(world, *oid, zone))
        .collect()
}

/// Is the object inside a boss zone? Falls **open** when the zone table isn't
/// loaded (minimal test worlds) — the dist always carries these zones, so the
/// gates keyed on this never misfire in production.
pub(crate) fn in_boss_zone(world: &World, zone_id: i32, oid: i32) -> bool {
    let zone = world.data.zone_data.by_id(zone_id);
    world.has::<Position>(oid) && zone.is_none_or(|z| in_zone(world, oid, z))
}

/// The strict variant of [`in_boss_zone`]: a missing zone row counts as
/// **outside** — for the anti-exploit gates (Valakas' kill-from-outside rule)
/// where falling open would punish nobody but falling closed must not punish
/// everybody in a world that genuinely has the zone.
pub(crate) fn in_boss_zone_strict(world: &World, zone_id: i32, oid: i32) -> bool {
    let zone = world.data.zone_data.by_id(zone_id);
    zone.is_some_and(|z| in_zone(world, oid, z))
}

/// The `npc_id`s alive in the open world (no instance).
pub(crate) fn living_npcs(world: &World, npc_id: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc_id).to_vec();
    all.retain(|&n| instance_of(world, n) == 0 && !is_dead(world, n));
    all
}

/// The first of [`living_npcs`].
pub(crate) fn living_npc(world: &World, npc_id: i32) -> Option<i32> {
    world
        .npcs_with_id(npc_id)
        .iter()
        .copied()
        .find(|&oid| instance_of(world, oid) == 0 && !is_dead(world, oid))
}

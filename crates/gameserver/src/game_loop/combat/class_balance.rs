//! The world side of `Custom/ClassBalance.ini`: whose class a table is read
//! for, and Java's playable/PvP/PvE choice between a table pair.

use crate::config::class_balance::ClassMultipliers;
use crate::world::World;

/// `creature.asPlayer().getPlayerClass().getId()`: the player's class, or a
/// summon's owner's. `None` for any other creature (Java's `null`).
pub(crate) fn class_of(world: &World, object_id: i32) -> Option<i32> {
    let player_class = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .map(|p| p.class_id)
    };
    player_class(object_id)
        .or_else(|| crate::game_loop::servitor::owner_of(world, object_id).and_then(player_class))
}

/// The shape every attack and defence term takes:
/// `subject.isPlayable() ? (other.isPlayable() ? PVP : PVE)[subject's class] : 1`.
/// For a defence term the subject is the target.
pub(crate) fn playable_mul(
    world: &World,
    subject_oid: i32,
    other_oid: i32,
    pvp: &ClassMultipliers,
    pve: &ClassMultipliers,
) -> f64 {
    let is_playable = |oid: i32| crate::game_loop::helpers::is_playable(world, oid);
    if !is_playable(subject_oid) {
        return 1.0;
    }
    let table = if is_playable(other_oid) { pvp } else { pve };
    class_of(world, subject_oid).map_or(1.0, |c| table.get(c))
}

/// A table read for one creature's class, 1 when it has none.
pub(crate) fn class_mul(world: &World, object_id: i32, table: &ClassMultipliers) -> f64 {
    class_of(world, object_id).map_or(1.0, |c| table.get(c))
}

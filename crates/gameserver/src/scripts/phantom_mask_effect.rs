//! `ai/others/PhantomMaskEffect`: a Phantom Mask at +7 or more calls a Ghost
//! Knight out of the monsters its wearer kills.
//!
//! - Any NPC of level 76 or more with a title (the Ghost Knights excepted)
//!   is listened to. A hit from a player wearing Phantom Mask (100545) at
//!   +7 or more in the right hair slot marks the NPC.
//! - A marked NPC killed by such a player brings out the Ghost Knight of the
//!   mask's level: Soldier (+7), Fighter (+8), Berserker (+9) or Commander
//!   (+10), with 500 hate towards the killer.
//!
//! Java registers the ids at load from `NpcData`; here the kill and attack
//! paths call in directly and the same test is made on the template, since
//! the script registry is built before the game data.
//!
//! Java quirks kept:
//! - `SPAWN_CHANCE` is 1000 out of 1000: every marked kill calls a knight.
//! - The "blessed" mask id is the plain mask's (100545).
//! - Only the hitter's mask marks and only the killer's is read: one wearer
//!   marks, and anyone wearing a mask of +7 or more who lands the kill
//!   gets a knight of their own mask's level.
//! - A servitor's kill aims the knight's hate at `killer.asSummon()`, which
//!   is null for a player, so that knight comes out with no hate.

use crate::model::inventory::PaperdollSlot;
use crate::world::World;

const PHANTOM_MARK_VAR: &str = "PHANTOM_MARK";
const PHANTOM_MASK: i32 = 100545;
const BLESSED_PHANTOM_MASK: i32 = 100545;
const MIN_ENCHANT: i32 = 7;
const SPAWN_CHANCE: i32 = 1000;
const GHOST_HATE: f64 = 500.0;

/// `MASK_LEVEL_TO_NPC`.
fn ghost_for(enchant: i32) -> Option<i32> {
    match enchant {
        7 => Some(22899),
        8 => Some(22900),
        9 => Some(22901),
        10 => Some(22902),
        _ => None,
    }
}

/// The registration filter: level 76 or more, a non-empty title, not a
/// Ghost Knight.
fn listened(world: &World, npc_oid: i32) -> bool {
    crate::game_loop::npc::npc_template(world, npc_oid)
        .is_some_and(|t| t.level >= 76 && !t.title.is_empty() && !(22899..=22902).contains(&t.id))
}

/// The mask's enchant level when `player` wears one of +7 or more.
fn mask_enchant(world: &World, player: i32) -> Option<i32> {
    let inv = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&player)?;
    let item = inv.paperdoll_item(PaperdollSlot::Hair2)?;
    if item.item_id != PHANTOM_MASK && item.item_id != BLESSED_PHANTOM_MASK {
        return None;
    }
    (item.enchant_level >= MIN_ENCHANT).then_some(item.enchant_level)
}

/// `onAttack`.
pub(crate) fn on_attack(world: &mut World, attacker: i32, npc_oid: i32) {
    if !listened(world, npc_oid) || mask_enchant(world, attacker).is_none() {
        return;
    }
    if let Some(npc) = world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&npc_oid)
    {
        npc.vars.entry(PHANTOM_MARK_VAR.to_string()).or_insert(1);
    }
}

/// `onKill`.
pub(crate) fn on_kill(world: &mut World, killer: i32, npc_oid: i32, is_summon: bool) {
    if !listened(world, npc_oid) {
        return;
    }
    let marked = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_oid)
        .is_some_and(|n| n.vars.contains_key(PHANTOM_MARK_VAR));
    if !marked {
        return;
    }
    let Some(ghost_id) = mask_enchant(world, killer).and_then(ghost_for) else {
        return;
    };
    if world.roll(1000) >= SPAWN_CHANCE {
        return;
    }
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, npc_oid) else {
        return;
    };
    // `addSpawn(..., randomOffset = true, ...)`: ±50..100 per axis.
    let (mut x, mut y) = (pos.x, pos.y);
    for axis in [&mut x, &mut y] {
        let offset = world.roll(51) + 50;
        let sign = if world.roll(2) == 0 { -1 } else { 1 };
        *axis += offset * sign;
    }
    let Some(ghost) =
        crate::game_loop::npc::spawn_npc_at(world, ghost_id, x, y, pos.z + 20, pos.heading)
    else {
        return;
    };
    crate::game_loop::npc::introduce_npc(world, ghost);
    if !is_summon {
        crate::game_loop::npc::minions::add_hate(world, ghost, killer, GHOST_HATE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mask_level_has_its_knight() {
        assert_eq!(ghost_for(6), None);
        assert_eq!(ghost_for(7), Some(22899));
        assert_eq!(ghost_for(10), Some(22902));
        assert_eq!(ghost_for(11), None);
    }
}

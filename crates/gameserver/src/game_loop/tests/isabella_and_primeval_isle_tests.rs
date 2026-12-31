//! Isabella and her guard, and Primeval Isle. Every roll a test depends on is
//! pinned with `force_rolls`.

use super::*;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::quests;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::testutils::story::{PLAYER, SPOT, npc_here, strike, unhurt_world};
use data::model::npc::Npc;

const CROA: i32 = 26132;
const AMIS: i32 = 26133;

/// Isabella was not ported: Croamis now keeps her door, and she calls six of
/// her guard at 80%, 50% and 10% of her health, who leave with her.
#[test]
fn isabella_calls_her_guard_three_times() {
    let (mut world, _rx) = unhurt_world(105);
    // In her hall, where the guard comes.
    let lair = (-50_592, 83_219, -5129);
    stand(&mut world, PLAYER, (lair.0 + 100, lair.1, lair.2));
    let isabella =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 26131, lair.0, lair.1, lair.2, 0)
            .expect("spawned");
    let croamis = living(&world, 23563);
    assert_eq!(croamis.len(), 1, "Croamis at the door");
    let at = pos_of(&world, croamis[0]).unwrap();
    assert_eq!((at.0, at.1), (-51_033, 82_405));

    let before = living_any(&world, &[CROA, AMIS]).len();
    strike(&mut world, isabella, 0.75);
    pass(&mut world, 1);
    let guard = living_any(&world, &[CROA, AMIS]);
    assert_eq!(guard.len(), before + 6, "the first call");
    let called = guard
        .iter()
        .filter(|&&g| hate_on(&world, g, PLAYER) > 0.0)
        .count();
    assert!(called >= 6, "set on the striker: {called}");

    strike(&mut world, isabella, 0.7);
    pass(&mut world, 1);
    assert_eq!(
        living_any(&world, &[CROA, AMIS]).len(),
        before + 6,
        "once per mark"
    );
    strike(&mut world, isabella, 0.45);
    pass(&mut world, 1);
    assert_eq!(
        living_any(&world, &[CROA, AMIS]).len(),
        before + 12,
        "the second call"
    );

    slay(&mut world, PLAYER, isabella);
    assert!(
        living_any(&world, &[CROA, AMIS]).is_empty(),
        "they leave with her"
    );
}

/// The ferry answers the page's `TELEPORT` button, to Salvation's landing.
#[test]
fn gariachin_ferries_on_the_button() {
    let (mut world, _rx) = unhurt_world(80);
    let gariachin = npc_here(&mut world, 32112);
    talk(&mut world, gariachin, "ElrokiTeleporters");
    let here = pos_of(&world, PLAYER).unwrap();
    assert_eq!(
        (here.0, here.1),
        (SPOT.0, SPOT.1),
        "a talk is not the button"
    );
    event(&mut world, gariachin, "ElrokiTeleporters", "TELEPORT");
    let there = pos_of(&world, PLAYER).unwrap();
    assert_eq!((there.0, there.1), (7327, -5501));
}

/// The player kills `npc`, a `npc_id`, and the drop rolls `roll`.
fn notify_kill_rolling(world: &mut World, npc: i32, npc_id: i32, roll: i32) {
    world.force_rolls([roll]);
    quests::dispatch::notify_kill(world, PLAYER, npc, npc_id, false);
    world.clear_forced_rolls();
}

/// Primeval Isle's `onKill`: an egg leaves the Deinonychus stone on a 3%
/// roll; a Deinonychus never does.
#[test]
fn an_egg_leaves_the_stone_of_the_beginning() {
    const STONE: i32 = 14828;
    let (mut world, mut rx) = unhurt_world(85);
    let deino = npc_here(&mut world, 22743);
    notify_kill_rolling(&mut world, deino, 22743, 0);
    assert_eq!(item_count(&world, PLAYER, STONE), 0, "never a Deinonychus");

    let egg = npc_here(&mut world, 18344);
    notify_kill_rolling(&mut world, egg, 18344, 3);
    assert_eq!(item_count(&world, PLAYER, STONE), 0, "3 is not under 3");

    drain(&mut rx);
    notify_kill_rolling(&mut world, egg, 18344, 2);
    assert_eq!(item_count(&world, PLAYER, STONE), 1);
    assert!(says(&drain(&mut rx), 1_800_878), "Life Stone acquired");
}

/// A dinosaur's `SKILL_MULTIPLER` is 1 from its spawn, so its on-sight
/// specials can fire before the first blow.
#[test]
fn a_dinosaur_spawns_with_its_multiplier() {
    let (mut world, _rx) = unhurt_world(85);
    let ornit = npc_here(&mut world, 22742);
    let vars = |world: &World, key: &str| {
        let npc = world.comp::<Npc>(ornit);
        npc.vars.get(key).copied()
    };
    assert_eq!(vars(&world, "SKILL_MULTIPLER"), Some(1));
    assert_eq!(vars(&world, "SELFBUFF_USED"), Some(0));
}

/// The Tyrannosaurus's hunt ends with its prey dead and, after it, its
/// invincibility.
#[test]
fn the_tyrannosaurus_finishes_its_hunt() {
    let (mut world, _rx) = unhurt_world(85);
    stand(&mut world, PLAYER, (SPOT.0 + 5000, SPOT.1, SPOT.2));
    let trex = npc_here(&mut world, 22215);
    let prey = npc_here(&mut world, 22200);
    // A fresh spawn has no `TargetRef` yet (`set_ref` only rewrites one).
    world.objects.add_components(
        &trex,
        data::model::components::combat::TargetRef(Some(prey)),
    );
    quests::notify_spell_finished(&mut world, trex, 22215, 6172, prey);
    assert!(is_dead(&world, prey), "the prey falls");
    assert!(!has_buff(&world, trex, 5225));
    pass(&mut world, 35);
    assert!(has_buff(&world, trex, 5225), "invincible after the hunt");
}

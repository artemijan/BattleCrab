//! Round 20: Dragon Valley and the small areas — the page NPCs and the
//! monsters of `scripts/ai/areas/area_npcs.rs` / `scripts/ai/areas/area_monsters.rs`.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::*;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::quests::dispatch::notify_kill;
use crate::game_loop::skills::abnormal::has_buff;
use data::model::npc::{AggroList, Npc};

type Rx = UnboundedReceiver<bytes::Bytes>;

fn alive(world: &World, id: i32) -> Vec<i32> {
    let all = world.npcs_with_id(id).iter().copied();
    all.filter(|&oid| !is_dead(world, oid)).collect()
}

fn summoned(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Npc>(&oid)
        .is_some_and(|n| n.show_summon_animation)
}

fn hates_player(world: &World, npc: i32) -> bool {
    world
        .objects
        .get_component::<AggroList>(&npc)
        .is_some_and(|a| a.0.get(&PLAYER).is_some_and(|i| i.hate > 0.0))
}

/// The one of `id` that came besides `before`.
fn newcomer(world: &World, id: i32, before: &[i32]) -> i32 {
    let new: Vec<i32> = alive(world, id)
        .into_iter()
        .filter(|oid| !before.contains(oid))
        .collect();
    assert_eq!(new.len(), 1, "{id}: {new:?}");
    new[0]
}

/// A dead warrior of Dragon Valley calls another, which appears as one
/// summoned and goes for the killing player.
#[test]
fn the_called_dead_appear_summoned_and_go_for_the_killer() {
    let (mut world, _rx) = ti_world(85);
    let warrior = npc_here(&mut world, 23441);
    world.force_rolls([0]);
    notify_kill(&mut world, PLAYER, warrior, 23441, false);
    let called = newcomer(&world, 23441, &[warrior]);
    assert!(summoned(&world, called));
    assert!(hates_player(&world, called));
}

/// A Dragon Knight of the Lair rises again as a stronger one, summoned.
#[test]
fn the_risen_knight_appears_summoned() {
    let (mut world, _rx) = ti_world(85);
    let knight = npc_here(&mut world, 22844);
    world.force_rolls([99]);
    notify_kill(&mut world, PLAYER, knight, 22844, true);
    let risen = newcomer(&world, 22845, &[]);
    assert!(summoned(&world, risen));
    assert!(hates_player(&world, risen), "the owner");
}

/// Java: `getRandom(100) > 30`; a 30 keeps the knight down.
#[test]
fn a_knight_rolling_thirty_stays_down() {
    let (mut world, _rx) = ti_world(85);
    let knight = npc_here(&mut world, 22844);
    world.force_rolls([30]);
    notify_kill(&mut world, PLAYER, knight, 22844, false);
    assert!(alive(&world, 22845).is_empty());
}

/// The Dragon Vortex's raid (`isSummonSpawn`): a roll under 3 is the Muscle
/// Bomber, 500 on both offsets puts it right by the vortex.
#[test]
fn the_vortex_raid_appears_summoned() {
    let (mut world, _rx) = ti_world(85);
    give_item(&mut world, PLAYER, 999_500, 17248, 1);
    let vortex = npc_here(&mut world, 32871);
    world.force_rolls([2, 500, 500]);
    event(&mut world, vortex, "DragonVortex", "Spawn");
    let raid = newcomer(&world, 25724, &[]);
    assert!(summoned(&world, raid));
    let (x, y, _) = crate::game_loop::space::position::pos_of(&world, raid).unwrap();
    assert_eq!((x, y), (SPOT.0 + 50, SPOT.1));
}

/// The Altar of Souls' boss appears as one summoned.
#[test]
fn the_altar_boss_appears_summoned() {
    let (mut world, mut rx) = ti_world(88);
    give_item(&mut world, PLAYER, 999_501, 38572, 1);
    let altar = npc_here(&mut world, 33920);
    world.force_rolls([300, 300, 0]);
    drain(&mut rx);
    event(&mut world, altar, "AltarOfSouls", "request_boss_88");
    let terakan = newcomer(&world, 25944, &[]);
    assert!(summoned(&world, terakan));
    assert_eq!(item_count(&world, PLAYER, 38572), 0);
    event(&mut world, altar, "AltarOfSouls", "request_boss_88");
    assert_eq!(alive(&world, 25944).len(), 1, "one at a time");
}

fn theorn_world() -> (World, Rx, i32) {
    let (mut world, rx) = ti_world(99);
    give_item(&mut world, PLAYER, 999_502, 57, 100_000);
    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .sp = 500_000;
    let theorn = npc_here(&mut world, 33897);
    (world, rx, theorn)
}

/// Java: light wins on `getRandom(10) > 4`, darkness on `< 5`.
#[test]
fn theorns_light_wins_high_and_darkness_low() {
    for (button, roll, wins) in [
        ("light_1", 5, true),
        ("light_1", 4, false),
        ("darkness_1", 4, true),
        ("darkness_1", 5, false),
    ] {
        let (mut world, _rx, theorn) = theorn_world();
        world.force_rolls([roll]);
        event(&mut world, theorn, "Theorn", button);
        pass(&mut world, 7);
        assert_eq!(has_buff(&world, PLAYER, 16136), wins, "{button} {roll}");
    }
}

/// A Teleport Crystal shows the page of the spot it stands on; away from the
/// three it knows it shows none (Java's `super.onFirstTalk`, null).
#[test]
fn a_crystal_elsewhere_has_no_page() {
    let (mut world, mut rx) = ti_world(85);
    for (spot, page) in [
        ((173_147, -173_762, 3480), Some("32652-01.htm")),
        ((181_941, -174_614, 3480), Some("32652-02.htm")),
        (SPOT, None),
    ] {
        step(&mut world, PLAYER, spot);
        let (x, y, z) = spot;
        let crystal =
            crate::game_loop::npc::spawn::spawn_npc_at(&mut world, 32652, x + 50, y, z, 0).unwrap();
        drain(&mut rx);
        first_talk(&mut world, crystal);
        let expected = page.map(|page| {
            dist_page(
                &format!("data/scripts/ai/areas/MithrilMines/MithrilMinesTeleporter/{page}"),
                crystal,
            )
        });
        assert_eq!(served_any_html(&mut rx), expected, "at {spot:?}");
    }
}

/// The ghost knows two places only: `teleport1` takes a pass and the player
/// goes; a third button neither refuses nor takes the pass.
#[test]
fn the_ghost_knows_two_places() {
    const GHOST: i32 = 31920;
    const USED_GRAVE_PASS: i32 = 7261;
    let (mut world, mut rx) = ti_world(85);
    let ghost = npc_here(&mut world, GHOST);
    let press = |world: &mut World, rx: &mut Rx, button: &str| {
        drain(rx);
        event(world, ghost, "ElmoredenServantsGhost", button);
        !any_html(rx).is_empty()
    };
    assert!(
        press(&mut world, &mut rx, "teleport1"),
        "refused without a pass"
    );
    assert_eq!(pos(&world, PLAYER), (SPOT.0, SPOT.1));

    give_item(&mut world, PLAYER, 999_505, USED_GRAVE_PASS, 2);
    assert!(!press(&mut world, &mut rx, "teleport3"));
    assert_eq!(item_count(&world, PLAYER, USED_GRAVE_PASS), 2);
    assert_eq!(pos(&world, PLAYER), (SPOT.0, SPOT.1));

    let template = world.data.npc_data.get(GHOST).unwrap();
    let to = ["TelPos_X1", "TelPos_Y1"].map(|axis| template.ai_param_i32(axis, 0));
    assert!(!press(&mut world, &mut rx, "teleport1"));
    assert_eq!(item_count(&world, PLAYER, USED_GRAVE_PASS), 1);
    assert_eq!(pos(&world, PLAYER), (to[0], to[1]));
}

/// Lykus: any `trade…` but `trade1` polishes every shield.
#[test]
fn lykus_polishes_all_on_any_other_trade() {
    let (mut world, _rx) = ti_world(85);
    give_item(&mut world, PLAYER, 999_503, 57, 15_000);
    give_item(&mut world, PLAYER, 999_504, 17724, 3);
    let lykus = npc_here(&mut world, 33521);
    event(&mut world, lykus, "Lykus", "trade3");
    assert_eq!(item_count(&world, PLAYER, 17723), 3);
    assert_eq!(item_count(&world, PLAYER, 57), 0);
}

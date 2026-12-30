//! Round 20: the small area scripts with their own file (scripts batch 14).
//! Every roll a test depends on is pinned with `force_roll(s)`.

use super::last_areas_tests::world_of;
use super::round19_story_raid_instances_tests::script_value;
use super::talking_island_tests::{PLAYER, SPOT, npc_here};
use super::*;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::area;
use crate::game_loop::quests;
use crate::game_loop::space::position::pos_of;

fn living(world: &World, id: i32) -> Vec<i32> {
    world
        .npcs_with_id(id)
        .iter()
        .copied()
        .filter(|&oid| !is_dead(world, oid))
        .collect()
}

fn has_script_timer(world: &World, script: &str, event: &str, npc: i32) -> bool {
    world.script_timers.has_on_npc(script, event, npc)
}

/// The vortex rides on the Dimensional Stones (4401–4403), not their shards,
/// and Keplon sells a stone for 10,000 adena, as his page says.
#[test]
fn toi_vortex_runs_on_dimensional_stones_at_ten_thousand() {
    let (mut world, mut rx) = world_of(80);
    let vortex = npc_here(&mut world, 30952);
    give_item(&mut world, PLAYER, 999_401, 4405, 1); // Blue shard
    drain(&mut rx);
    event(&mut world, vortex, "ToIVortex", "4");
    assert!(
        any_html(&mut rx).contains("Dimensional Stone"),
        "a shard is no stone"
    );
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, SPOT.0, "nobody moved");

    give_item(&mut world, PLAYER, 999_402, 4402, 1); // Blue stone
    event(&mut world, vortex, "ToIVortex", "4");
    assert_eq!(count_of_item(&world, PLAYER, 4402), 0, "the stone is spent");
    assert_eq!(count_of_item(&world, PLAYER, 4405), 1, "the shard is not");
    let (x, y, _) = pos_of(&world, PLAYER).unwrap();
    assert!(
        (x - 114_636).abs() <= 200 && (y - 13_413).abs() <= 200,
        "the fourth floor: {x}, {y}"
    );

    let (mut world, _rx) = world_of(80);
    let keplon = npc_here(&mut world, 30949);
    give_item(&mut world, PLAYER, 999_403, 57, 15_000);
    event(&mut world, keplon, "ToIVortex", "GREEN");
    assert_eq!(adena_of(&world, PLAYER), 5_000, "10,000 for a stone");
    assert_eq!(
        count_of_item(&world, PLAYER, 4401),
        1,
        "a Green Dimensional Stone"
    );
}

/// Eilhalder von Hellmann walks only at night: daybreak never brings him,
/// even after a night kill.
#[test]
fn eilhalder_comes_only_at_night() {
    let (mut world, _rx) = world_of(80);
    area::eilhalder_on_day_night_change(&mut world, false);
    assert!(living(&world, area::EILHALDER).is_empty(), "not by day");

    area::eilhalder_on_day_night_change(&mut world, true);
    let boss = living(&world, area::EILHALDER);
    assert_eq!(boss.len(), 1, "night: he walks");
    world
        .objects
        .get_component_mut::<Vitals>(&boss[0])
        .unwrap()
        .dead = true;

    area::eilhalder_on_day_night_change(&mut world, false);
    assert!(
        living(&world, area::EILHALDER).is_empty(),
        "killed at night, he is not back at daybreak"
    );
    area::eilhalder_on_day_night_change(&mut world, true);
    assert_eq!(living(&world, area::EILHALDER).len(), 1, "the next night");
}

/// Rooney was never placed: the script puts him at one of his spots at boot.
/// A player in sight gets a welcome, four minutes of grumbling follow, and on
/// the fifth he goes elsewhere and waits again.
#[test]
fn rooney_is_placed_at_boot_and_moves_on() {
    let (mut world, mut rx) = world_of(80);
    world.force_roll(0);
    crate::scripts::ai::areas::forge_of_the_gods::spawn_rooney(&mut world);
    let rooney = living(&world, 32049);
    assert_eq!(rooney.len(), 1, "Rooney is in the world");
    let rooney = rooney[0];
    let (x, y, z) = pos_of(&world, rooney).unwrap();
    assert_eq!((x, y), (175_937, -112_167), "at the first spot");

    super::crystal_caverns_tests::stand(&mut world, PLAYER, (x + 50, y, z));
    drain(&mut rx);
    quests::handle_creature_see_sweep(&mut world);
    assert!(says(&drain(&mut rx), 1_800_886), "Welcome!");
    assert_eq!(script_value(&world, rooney), 1);

    pass(&mut world, 61);
    assert!(says(&drain(&mut rx), 1_800_882), "Hurry hurry");
    pass(&mut world, 180);
    assert_eq!(script_value(&world, rooney), 5, "four lines said");

    world.force_roll(10);
    pass(&mut world, 60);
    let (nx, ny, _) = pos_of(&world, rooney).unwrap();
    assert_eq!(
        (nx, ny),
        (183_847, -119_231),
        "he moved on to his eleventh spot"
    );
    assert_eq!(script_value(&world, rooney), 0, "and waits again");
}

/// Cruma Tower was not ported: Carsus points at the elevator every 15 s.
#[test]
fn carsus_points_at_the_elevator() {
    let (mut world, mut rx) = world_of(40);
    let carsus = npc_here(&mut world, 30483);
    assert!(has_script_timer(&world, "CrumaTower", "MESSAGE", carsus));
    drain(&mut rx);
    pass(&mut world, 16);
    assert!(says(&drain(&mut rx), 1_802_656), "the first time");
    pass(&mut world, 15);
    assert!(says(&drain(&mut rx), 1_802_656), "and again");
}

/// The Frightened Ragna Orc's timers are his own: one player frightening two
/// orcs sets both whimpering, and the bribe's reward rides on the orc.
#[test]
fn two_frightened_orcs_whimper_each() {
    let (mut world, _rx) = world_of(80);
    let first = npc_here(&mut world, 18807);
    let second = npc_here(&mut world, 18807);
    world.force_rolls([0, 0]);
    quests::notify_attack(&mut world, PLAYER, first, 18807, None, false, 1.0);
    quests::notify_attack(&mut world, PLAYER, second, 18807, None, false, 1.0);
    assert!(has_script_timer(&world, "FrightenedRagnaOrc", "say", first));
    assert!(
        has_script_timer(&world, "FrightenedRagnaOrc", "say", second),
        "the second orc's timer is not refused for the first one's"
    );

    world
        .objects
        .get_component_mut::<Vitals>(&second)
        .unwrap()
        .cur_hp = 1.0;
    quests::notify_attack(&mut world, PLAYER, second, 18807, None, false, 1.0);
    assert_eq!(script_value(&world, second), 2, "the bribe");
    assert!(has_script_timer(
        &world,
        "FrightenedRagnaOrc",
        "reward",
        second
    ));
    assert!(!has_script_timer(
        &world,
        "FrightenedRagnaOrc",
        "reward",
        first
    ));
}

/// J, fixed: Alexandria's draw always gave the first agathion; a draw past
/// the first 630 of 1000 gives the last one.
#[test]
fn alexandria_draws_by_the_listed_chances() {
    let (mut world, _rx) = world_of(80);
    let alexandria = npc_here(&mut world, 30098);
    for (i, (id, count)) in [
        (57, 3_550_000),
        (5094, 400),
        (6471, 200),
        (9814, 40),
        (9815, 30),
        (9816, 50),
        (9817, 50),
    ]
    .into_iter()
    .enumerate()
    {
        give_item(&mut world, PLAYER, 999_500 + i as i32, id, count);
    }
    world.force_roll(700);
    event(&mut world, alexandria, "Alexandria", "littleDevil");
    assert_eq!(
        count_of_item(&world, PLAYER, 10326),
        1,
        "the 370-in-1000 one"
    );
    assert_eq!(count_of_item(&world, PLAYER, 10321), 0);
    assert_eq!(count_of_item(&world, PLAYER, 10408), 0, "no elixir with it");
}

/// The Guillotine Fortress spirits lament within 1000, not 1250.
#[test]
fn the_spirits_lament_within_a_thousand() {
    let heard = |distance: i32| {
        let (mut world, mut rx) = world_of(90);
        game_loop::npc::spawn::spawn_npc_at(
            &mut world,
            33682,
            SPOT.0 + distance,
            SPOT.1,
            SPOT.2,
            0,
        )
        .expect("spawned");
        drain(&mut rx);
        pass(&mut world, 51);
        let out = drain(&mut rx);
        (1_801_495..=1_801_506).any(|line| says(&out, line))
    };
    assert!(heard(900), "near enough");
    assert!(!heard(1100), "too far");
}

/// One Atelia Crystal buys one coin. Java never takes it, so the same crystal
/// paid out coins and SP for as long as one clicked.
#[test]
fn merlot_takes_the_crystal_he_pays_for() {
    let (mut world, mut rx) = world_of(99);
    let merlot = npc_here(&mut world, 34018);
    give_item(&mut world, PLAYER, 999_402, 45610, 1);
    let sp = |w: &World| w.objects.get_component::<Player>(&PLAYER).unwrap().sp;
    let before = sp(&world);

    event(&mut world, merlot, "Merlot", "give_coin");
    assert_eq!(item_count(&world, PLAYER, 45610), 0, "the crystal is spent");
    assert_eq!(item_count(&world, PLAYER, 45941), 1);
    let paid = sp(&world);
    assert!(paid > before);

    world.tick += 100;
    drain(&mut rx);
    event(&mut world, merlot, "Merlot", "give_coin");
    assert!(any_html(&mut rx).contains("You don't have"));
    assert_eq!(
        item_count(&world, PLAYER, 45941),
        1,
        "one crystal, one coin"
    );
    assert_eq!(sp(&world), paid);
}

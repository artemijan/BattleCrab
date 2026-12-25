//! Beleth's chamber, the Wormhole that leads there, and quests 10455 and 10459.

use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, SPOT, complete, npc_here};
use super::tauti_tests::{RAID, appear, give_quest, raid, strike};
use super::*;
use crate::game_loop::helpers::in_zone;
use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::npc::bosses::grand_boss::{BELETH, BELETH_CHAMBER as CHAMBER};
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::space::distance::within_3d;
use crate::game_loop::space::position::pos_of;
use crate::scripts::ai::bosses::beleth::reset;
use data::model::components::combat::{Casting, Immobilized, SkillsDisabled};

const WORMHOLE: i32 = 33901;
const LIKENESS: i32 = 29119;
const COFFIN: i32 = 32470;
const PRIESTESS: i32 = 29128;
const WHIRLPOOL: i32 = 29125;
const RING: i32 = 10_314;
const DOORS: [i32; 2] = [20_240_001, 20_240_002];
const Q10455: &str = "Q10455_ElikiasLetter";
const Q10459: &str = "Q10459_ASickAmbition";
const ELIKIA: i32 = 31620;
const DEVIANNE: i32 = 31590;
const LEONA: i32 = 31595;

fn at_the_wormhole() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    world.grand_bosses.insert(
        BELETH,
        model::grand_boss::GrandBoss {
            boss_id: BELETH,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: 0,
        },
    );
    world.cfg.grand_boss.beleth_min_players = 14;
    for door in DOORS {
        let template = world.data.door_data.get(door).unwrap().clone();
        crate::game_loop::npc::doors::spawn_door_for_test(&mut world, template);
    }
    reset(&mut world);
    let wormhole = npc_here(&mut world, WORMHOLE);
    (world, rx, wormhole)
}

pub(super) fn living(world: &World, npc: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc).to_vec();
    all.retain(|&o| !game_loop::helpers::is_dead(world, o));
    all
}

fn status(world: &World) -> i32 {
    grand_boss::status(world, BELETH).unwrap()
}

fn within(world: &World) -> usize {
    let zone = world.data.zone_data.by_id(CHAMBER).unwrap();
    RAID.iter().filter(|&&m| in_zone(world, m, zone)).count()
}

fn held(world: &World, oid: i32) -> bool {
    let skills = world.objects.has_component::<SkillsDisabled>(&oid);
    let feet = world.objects.has_component::<Immobilized>(&oid);
    assert_eq!(skills, feet);
    skills
}

fn invulnerable(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<model::components::player::AdminFlags>(&oid)
        .is_some_and(|f| f.invul)
}

fn enter(world: &mut World, wormhole: i32) {
    event(world, wormhole, "Wormhole", "teleport");
    appear(world);
    assert_eq!(within(world), RAID.len());
    assert_eq!(status(world), 1);
}

fn ring_count(world: &World, player: i32) -> i64 {
    world
        .objects
        .get_component::<model::inventory::Inventory>(&player)
        .map_or(0, |i| i.count_of(RING))
}

/// Waits for whoever is to come, at most `seconds`.
fn await_npc(world: &mut World, npc: i32, seconds: u64) -> Vec<i32> {
    for _ in 0..seconds {
        pass(world, 1);
        let there = living(world, npc);
        if !there.is_empty() {
            return there;
        }
    }
    panic!("{npc} never came");
}

#[test]
fn the_wormhole_takes_a_raid() {
    let (mut world, mut rx, wormhole) = at_the_wormhole();
    let answer = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx);
        event(world, wormhole, "Wormhole", "teleport");
        any_html(rx)
    };
    world.cfg.grand_boss.beleth_min_players = 15;
    assert!(answer(&mut world, &mut rx).contains("at least 15"));
    world.cfg.grand_boss.beleth_min_players = 5;
    world.cfg.grand_boss.beleth_max_players = 13;
    assert!(
        answer(&mut world, &mut rx).contains("Between 5 and 13"),
        "F232"
    );
    world.cfg.grand_boss.beleth_max_players = 350;
    world.command_channels.get_mut(&1).unwrap().leader = RAID[7];
    assert!(answer(&mut world, &mut rx).contains("Association Leader"));
    world.command_channels.get_mut(&1).unwrap().leader = PLAYER;
    grand_boss::set_status(&mut world, BELETH, 3);
    assert!(answer(&mut world, &mut rx).contains("not here"));
    grand_boss::set_status(&mut world, BELETH, 0);
    enter(&mut world, wormhole);
    game_loop::space::position::set_position(&mut world, PLAYER, SPOT);
    assert!(answer(&mut world, &mut rx).contains("already engaged"));
}

#[test]
fn a_fight_nobody_goes_on_with() {
    let (mut world, _rx, wormhole) = at_the_wormhole();
    assert!(world.geo.doors.is_open(DOORS[0]));
    enter(&mut world, wormhole);
    pass(&mut world, 298);
    assert!(!held(&world, PLAYER));
    // The player was invulnerable before the scene; RAID[5] was not.
    game_loop::helpers::update_admin_flags(&mut world, PLAYER, |f| f.invul = true);
    pass(&mut world, 5);
    assert_eq!(status(&world), 2);
    assert!(held(&world, PLAYER) && held(&world, RAID[13]));
    assert!(invulnerable(&world, RAID[5]));
    // One is taken away during the scene.
    game_loop::death::teleport_player(&mut world, RAID[5], SPOT.0, SPOT.1, SPOT.2);
    appear(&mut world);
    let shown = await_npc(&mut world, BELETH, 60)[0];
    assert!(held(&world, shown) && !world.geo.doors.is_open(DOORS[0]));
    assert_eq!(await_npc(&mut world, LIKENESS, 60).len(), 6);
    pass(&mut world, 40);
    assert!(living(&world, BELETH).is_empty() && living(&world, LIKENESS).is_empty());
    assert!(!held(&world, PLAYER) && !held(&world, RAID[5]), "F232");
    assert!(!invulnerable(&world, RAID[5]));
    assert!(invulnerable(&world, PLAYER), "what was theirs stays");

    let likenesses = await_npc(&mut world, LIKENESS, 70);
    assert_eq!(likenesses.len(), 32);
    let rooted = likenesses
        .iter()
        .filter(|n| world.objects.has_component::<Immobilized>(n))
        .count();
    assert_eq!(rooted, 16);
    // Blows keep the fight going.
    for _ in 0..4 {
        pass(&mut world, 290);
        let one = living(&world, LIKENESS)[0];
        strike(&mut world, one, 0.99);
    }
    assert_eq!((status(&world), within(&world)), (2, RAID.len() - 1));
    for member in RAID {
        game_loop::death::teleport_player(&mut world, member, SPOT.0, SPOT.1, SPOT.2);
    }
    appear(&mut world);
    pass(&mut world, 970);
    assert_eq!(status(&world), 0);
    assert!(living(&world, LIKENESS).is_empty() && living(&world, WHIRLPOOL).is_empty());
    assert!(world.geo.doors.is_open(DOORS[0]), "F232");
    // Nothing of it is left to come; the next raid begins anew.
    pass(&mut world, 200);
    assert!(living(&world, LIKENESS).is_empty());
    enter(&mut world, wormhole);
    pass(&mut world, 303);
    assert!(held(&world, PLAYER));
}

#[test]
fn beleth_and_the_coffin() {
    let (mut world, mut rx, wormhole) = at_the_wormhole();
    give_quest(&mut world, RAID[13], Q10459, "1");
    enter(&mut world, wormhole);
    pass(&mut world, 300);
    await_npc(&mut world, WHIRLPOOL, 60);
    pass(&mut world, 70);
    for round in 1..=5 {
        let all = await_npc(&mut world, LIKENESS, 70);
        assert_eq!(all.len(), 32, "round {round}");
        let right = world.beleth.right;
        let wrong = *all.iter().find(|&&n| n != right).unwrap();
        npc_do_die(&mut world, wrong, PLAYER);
        assert_eq!(living(&world, LIKENESS).len(), 31);
        npc_do_die(&mut world, right, PLAYER);
        assert!(living(&world, LIKENESS).is_empty());
    }
    let beleth = await_npc(&mut world, BELETH, 70)[0];
    assert!(!held(&world, beleth));

    // He answers blows and healing.
    let at = pos_of(&world, beleth).unwrap();
    for member in RAID {
        game_loop::death::teleport_player(&mut world, member, at.0 + 300, at.1, at.2);
    }
    appear(&mut world);
    let busy = |world: &World| world.objects.has_component::<Casting>(&beleth);
    let mut cast = false;
    for _ in 0..20 {
        strike(&mut world, beleth, 0.9);
        cast |= busy(&world);
        pass(&mut world, 1);
    }
    assert!(cast);

    // A member of the second party strikes the last blow.
    npc_do_die(&mut world, beleth, RAID[9]);
    assert_eq!(status(&world), 3);
    let back = world.grand_bosses[&BELETH].respawn_time;
    assert_eq!(quest_cond(&world, RAID[13], Q10459), Some(2), "F232");
    assert!(held(&world, PLAYER));
    let priestess = await_npc(&mut world, PRIESTESS, 30)[0];
    pass(&mut world, 5);
    assert!(!held(&world, PLAYER) && !held(&world, RAID[9]));
    assert!(world.npcs_with_id(BELETH).is_empty());
    assert!(world.geo.doors.is_open(DOORS[1]) && !world.geo.doors.is_open(DOORS[0]));
    assert_eq!(status(&world), 3);
    assert_eq!(world.grand_bosses[&BELETH].respawn_time, back, "dead once");

    // F270: a restart before anybody takes it keeps the ring in its coffin.
    let gone = living(&world, COFFIN)[0];
    game_loop::npc::death::on_decay(&mut world, gone);
    world.beleth.heir = 0;
    crate::scripts::ai::bosses::beleth::restore_coffin(&mut world);
    assert_eq!(world.beleth.heir, PLAYER);

    // The ring is the raid leader's, once.
    let coffin = living(&world, COFFIN)[0];
    let (x, y, z) = pos_of(&world, coffin).unwrap();
    game_loop::death::teleport_player(&mut world, PLAYER, x + 50, y, z);
    appear(&mut world);
    assert!(page(&mut world, &mut rx, coffin, "Beleth").contains("ring lying"));
    assert!(page(&mut world, &mut rx, coffin, "Beleth").contains("doesn't budge"));
    assert_eq!(ring_count(&world, PLAYER), 1);
    assert_eq!(
        crate::game_loop::upkeep::global_vars::get_i64(&world, "BelethRingHeir", 0),
        0,
        "taken"
    );
    let (x, y, z) = pos_of(&world, priestess).unwrap();
    game_loop::death::teleport_player(&mut world, PLAYER, x + 50, y, z);
    appear(&mut world);
    drain(&mut rx);
    super::ai_others_tests::first_talk(&mut world, priestess);
    assert!(!any_html(&mut rx).contains("Coffin"), "F232");

    // He may be challenged again on his day.
    pass(&mut world, 1000);
    assert_eq!(status(&world), 3);
    grand_boss::handle_grand_boss_respawn(&mut world, BELETH);
    assert_eq!(status(&world), 0);
    assert!(world.geo.doors.is_open(DOORS[0]) && living(&world, BELETH).is_empty());
}

#[test]
fn beleth_goes_after_who_is_out_of_reach() {
    let (mut world, _rx, wormhole) = at_the_wormhole();
    enter(&mut world, wormhole);
    // No scene, only him.
    world.script_timers = Default::default();
    let beleth = game_loop::npc::spawn::spawn_npc_at(&mut world, BELETH, 16_323, 213_170, -9357, 0);
    let beleth = beleth.unwrap();
    for member in RAID {
        game_loop::death::teleport_player(&mut world, member, 16_323, 211_000, -9357);
    }
    appear(&mut world);
    assert!(!within_3d(&world, beleth, PLAYER, 890.0));
    game_loop::quests::timers::add(
        &mut world,
        "Beleth",
        "AFTER_CAST",
        100,
        beleth,
        PLAYER,
        false,
    );
    let mut cast = false;
    for _ in 0..15 {
        pass(&mut world, 1);
        cast |= world.objects.has_component::<Casting>(&beleth);
    }
    assert!(cast);
}

/// Round 6: the chase's `CAST` timer is timed with his **live** speed
/// (`isRunning() ? getRunSpeed() : getWalkSpeed()`), not the template's 160:
/// 2170 away, 1280 past his reach, at 200 a second is 6.4 s.
#[test]
fn beleth_times_his_chase_with_his_live_speed() {
    let (mut world, _rx, wormhole) = at_the_wormhole();
    enter(&mut world, wormhole);
    world.script_timers = Default::default();
    let beleth = game_loop::npc::spawn::spawn_npc_at(&mut world, BELETH, 16_323, 213_170, -9357, 0);
    let beleth = beleth.unwrap();
    for member in RAID {
        game_loop::death::teleport_player(&mut world, member, 16_323, 211_000, -9357);
    }
    appear(&mut world);
    {
        let s = world
            .objects
            .get_component_mut::<model::components::stats::Speeds>(&beleth)
            .unwrap();
        s.run_spd = 200.0;
        s.walk_spd = 200.0;
        s.move_multiplier = 1.0;
        s.swimming = false;
    }
    let t0 = world.tick;
    game_loop::quests::timers::add(
        &mut world,
        "Beleth",
        "AFTER_CAST",
        100,
        beleth,
        PLAYER,
        false,
    );
    advance_world(&mut world, 1);
    let fire_at = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .find_map(|(at, t)| match t {
            crate::game_loop::scheduler::ScheduledTask::ScriptTimer { event, npc, .. }
                if event == "CAST" && npc == beleth =>
            {
                Some(at)
            }
            _ => None,
        })
        .expect("the chase is timed");
    assert_eq!(fire_at, t0 + 1 + 64, "1280 / 200 s, not 1280 / 160");
}

/// Java measures his reach (890) in 2D: a player 850 away on the map but
/// 700 above him is in reach, and gets the fireball at once, not a chase.
#[test]
fn beleth_measures_his_reach_on_the_map() {
    let (mut world, _rx, wormhole) = at_the_wormhole();
    enter(&mut world, wormhole);
    world.script_timers = Default::default();
    let beleth = game_loop::npc::spawn::spawn_npc_at(&mut world, BELETH, 16_323, 213_170, -9357, 0);
    let beleth = beleth.unwrap();
    for member in RAID {
        game_loop::death::teleport_player(&mut world, member, 16_323, 211_000, -9357);
    }
    game_loop::death::teleport_player(&mut world, PLAYER, 16_323, 212_320, -8657);
    appear(&mut world);
    assert!(
        !within_3d(&world, beleth, PLAYER, 890.0),
        "out of reach in 3D"
    );
    game_loop::quests::timers::add(
        &mut world,
        "Beleth",
        "AFTER_CAST",
        100,
        beleth,
        PLAYER,
        false,
    );
    pass(&mut world, 1);
    assert!(
        world.objects.has_component::<Casting>(&beleth),
        "the fireball goes at once"
    );
}

#[test]
fn elikias_letter_and_a_sick_ambition() {
    let (mut world, mut rx, _) = at_the_wormhole();
    let elikia = npc_here(&mut world, ELIKIA);
    let devianne = npc_here(&mut world, DEVIANNE);
    let leona = npc_here(&mut world, LEONA);
    set_level(&mut world, PLAYER, 98);
    assert!(page(&mut world, &mut rx, elikia, Q10455).contains("Lv. 99"));
    set_level(&mut world, PLAYER, 99);
    assert!(!page(&mut world, &mut rx, elikia, Q10455).contains("%name%"));
    event(&mut world, elikia, Q10455, "31620-04.htm");
    assert!(page(&mut world, &mut rx, leona, Q10459).contains("Elikia's Letter"));
    talk(&mut world, devianne, Q10455);
    event(&mut world, devianne, Q10455, "31590-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10455), Some(2));
    talk(&mut world, leona, Q10455);
    event(&mut world, leona, Q10455, "31595-03.html");
    event(&mut world, devianne, Q10455, "31590-02.html");
    assert_ne!(quest_cond(&world, PLAYER, Q10455), Some(2));
    complete(&mut world, Q10455);
    set_level(&mut world, PLAYER, 99);

    talk(&mut world, leona, Q10459);
    event(&mut world, leona, Q10459, "33899-02.html");
    event(&mut world, leona, Q10459, "31595-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10459), Some(1));
    let darion = npc_here(&mut world, 25603);
    npc_do_die(&mut world, darion, PLAYER);
    assert!(page(&mut world, &mut rx, leona, Q10459).contains("illusion"));
    drain(&mut rx);
    event(&mut world, leona, Q10459, "33899-02.html");
    assert!(any_html(&mut rx).contains("gift of gratitude"));
    assert!(page(&mut world, &mut rx, leona, Q10459).contains("already"));
}

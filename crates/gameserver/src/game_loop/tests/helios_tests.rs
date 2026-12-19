//! Emperor Helios at his throne, Kekropus, and quest 10859.

use super::ai_others_tests::{first_talk, says};
use super::talking_island_tests::{PLAYER, SPOT, event, npc_here};
use super::tauti_tests::{RAID, appear, casts, give_quest, pass, raid, strike};
use super::*;
use crate::game_loop::abnormal::has_buff;
use crate::game_loop::grand_boss;
use crate::game_loop::helpers::{in_zone, is_dead};
use crate::game_loop::npc::npc_do_die;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::model::components::player::AdminFlags;
use crate::scripts::helios::{HELIOS, THRONE};

const KEKROPUS: i32 = 34222;
const FIRST: i32 = 29303;
const SECOND: i32 = 29304;
const LEOPOLD: i32 = 29306;
const RED: i32 = 29307;
const BLUE: i32 = 29308;
const ORIGINS: [i32; 2] = [29309, 29310];
const ESCORT: [i32; 4] = [29311, 29312, 29313, 29314];
const MIMILLION: i32 = 29315;
const MIMILLUS: i32 = 29316;
const RAGE: i32 = 16625;
const PRANARACH: i32 = 16624;
const AUDIENCE: i32 = 16613;
const ENTRANCE: (i32, i32) = (79_313, 153_617);
const PLACE: (i32, i32, i32) = (92_771, 161_909, 3494);
const Q10859: &str = "Q10859_OwnTheEarthAndTheHeavens";

fn superion() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    world.grand_bosses.insert(
        HELIOS,
        model::grand_boss::GrandBoss {
            boss_id: HELIOS,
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
    world.cfg.grand_boss.helios_min_players = 14;
    for member in RAID {
        set_level(&mut world, member, 102);
    }
    let kekropus = npc_here(&mut world, KEKROPUS);
    (world, rx, kekropus)
}

fn living(world: &World, npc: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc).to_vec();
    all.retain(|&o| !is_dead(world, o));
    all
}

fn status(world: &World) -> i32 {
    grand_boss::status(world, HELIOS).unwrap()
}

fn to_throne(world: &mut World) {
    let (x, y, z) = PLACE;
    for (i, member) in RAID.into_iter().enumerate() {
        let at = (x - 700, y - 60 * i as i32, z);
        set_position(world, member, at);
        world.set_player_region(member, crate::world::region_of(at.0, at.1));
    }
}

/// Up with Kekropus's help, and ten minutes later before Helios.
fn begin(world: &mut World, kekropus: i32) -> i32 {
    event(world, kekropus, "Kekropus", "helios");
    appear(world);
    assert_eq!(status(world), 1);
    for member in RAID {
        let (x, y, _) = pos_of(world, member).unwrap();
        let off = f64::from(x - ENTRANCE.0).hypot(f64::from(y - ENTRANCE.1));
        assert!(off < 300.0, "{off}");
    }
    pass(world, 590);
    assert!(living(world, FIRST).is_empty());
    to_throne(world);
    pass(world, 12);
    assert_eq!(status(world), 2);
    living(world, FIRST)[0]
}

/// This form falls, whatever killed it, and the next takes the throne.
fn next_form(world: &mut World, boss: i32, next: i32) -> i32 {
    npc_do_die(world, boss, 0);
    pass(world, 1);
    assert!(pos_of(world, boss).is_none(), "his old form is gone");
    assert_eq!(status(world), 2);
    pass(world, 15);
    living(world, next)[0]
}

/// None of his court does anything on its own.
fn hold_court(world: &mut World) {
    for npc in ESCORT.into_iter().chain([MIMILLION, MIMILLUS]) {
        for oid in living(world, npc) {
            let still = crate::model::components::combat::CoreAiDisabled;
            world.objects.add_components(&oid, still);
        }
    }
}

#[test]
fn kekropus_lets_a_raid_up() {
    let (mut world, mut rx, kekropus) = superion();
    let refusal = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx);
        event(world, kekropus, "Kekropus", "helios");
        any_html(rx)
    };
    first_talk(&mut world, kekropus);
    assert!(any_html(&mut rx).contains("Script Kekropus helios"));
    world.cfg.grand_boss.helios_min_players = 15;
    assert!(refusal(&mut world, &mut rx).contains("at least 15 of your comrades with Lv. 99"));
    world.cfg.grand_boss.helios_min_players = 14;
    set_level(&mut world, RAID[9], 98);
    assert!(refusal(&mut world, &mut rx).contains("at least 14"));
    set_level(&mut world, RAID[9], 99);
    world.command_channels.get_mut(&1).unwrap().leader = RAID[7];
    assert!(refusal(&mut world, &mut rx).contains("Association Leader"));
    world.command_channels.get_mut(&1).unwrap().leader = PLAYER;
    for (status, words) in [(2, "impossible to enter"), (3, "too late")] {
        grand_boss::set_status(&mut world, HELIOS, status);
        assert!(refusal(&mut world, &mut rx).contains(words));
    }
    grand_boss::set_status(&mut world, HELIOS, 0);

    event(&mut world, kekropus, "Kekropus", "teleport");
    let (x, y, _) = pos_of(&world, PLAYER).unwrap();
    assert_eq!((x, y), (79_827, 152_588));
    assert_eq!(status(&world), 0);
    set_position(&mut world, PLAYER, SPOT);
    begin(&mut world, kekropus);
    for npc in ESCORT {
        assert_eq!(living(&world, npc).len(), 5);
    }
}

#[test]
fn helios_falls_in_three_forms() {
    let (mut world, mut rx, kekropus) = superion();
    give_quest(&mut world, PLAYER, Q10859, "1");
    let first = begin(&mut world, kekropus);
    hold_court(&mut world);
    drain(&mut rx);
    strike(&mut world, first, 0.9);
    assert!(says_screen(&mut rx, 2_222_001));
    assert!(!has_buff(&world, first, RAGE) && !has_buff(&world, PLAYER, AUDIENCE));
    pass(&mut world, 7);
    assert!(has_buff(&world, PLAYER, AUDIENCE));
    strike(&mut world, first, 0.49);
    assert!(has_buff(&world, first, RAGE));

    let second = next_form(&mut world, first, SECOND);
    hold_court(&mut world);
    assert_eq!(living(&world, ESCORT[0]).len(), 10);
    strike(&mut world, second, 0.9);
    assert!(has_buff(&world, second, RAGE));
    pass(&mut world, 10);
    let (blue, red) = (living(&world, BLUE)[0], living(&world, RED)[0]);
    let invul = |oid: i32| {
        world
            .objects
            .get_component::<AdminFlags>(&oid)
            .unwrap()
            .invul
    };
    assert!(invul(blue) && invul(red));
    assert!(living(&world, MIMILLUS).is_empty());
    pass(&mut world, 10);
    hold_court(&mut world);
    let (mimillion, mimillus) = (living(&world, MIMILLION)[0], living(&world, MIMILLUS)[0]);
    assert!(living(&world, LEOPOLD).is_empty());
    assert!(casts(&mut world, red, None, 15).contains(&16617));
    let leopold = living(&world, LEOPOLD)[0];
    let at = pos_of(&world, leopold);
    assert!(!casts(&mut world, leopold, None, 60).is_empty());
    assert_eq!(pos_of(&world, leopold), at, "F240: it does not wander");
    // His watchman's death takes a spear away, and nobody speaks of it again.
    drain(&mut rx);
    npc_do_die(&mut world, mimillus, 0);
    assert!(says_screen(&mut rx, 2_222_010));
    assert!(living(&world, BLUE).is_empty() && living(&world, RED) == [red]);
    pass(&mut world, 125);
    let out = drain(&mut rx);
    assert!(screen(&out, 2_222_012) && !screen(&out, 2_222_013), "F240");

    let third = next_form(&mut world, second, HELIOS);
    assert!(living(&world, LEOPOLD).is_empty(), "a cannon to each form");
    npc_do_die(&mut world, mimillion, 0);
    assert!(living(&world, RED).is_empty());
    strike(&mut world, third, 0.9);
    assert!(living(&world, ORIGINS[0]).is_empty());
    strike(&mut world, third, 0.79);
    for origin in ORIGINS {
        assert_eq!(living(&world, origin).len(), 1);
    }
    strike(&mut world, third, 0.49);
    pass(&mut world, 7);
    assert!(has_buff(&world, third, PRANARACH));
    pass(&mut world, 5);
    assert_eq!(living(&world, LEOPOLD).len(), 1);
    // Nothing gets through the shield, until it is dissolved.
    let hp = |world: &World| {
        let v = world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&third);
        v.unwrap().cur_hp
    };
    let hurt = |world: &mut World| {
        let before = hp(world);
        combat::npc_receive_damage(world, third, PLAYER, 100_000.0, combat::DamageHit::SKILL);
        before - hp(world)
    };
    assert!(hurt(&mut world) < 1.0);
    let dissolver = world.data.skill_data.get(16626, 1).cloned().unwrap();
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, PLAYER, third, &dissolver);
    assert!(!has_buff(&world, third, PRANARACH));
    assert!(hurt(&mut world) > 1000.0);

    npc_do_die(&mut world, third, PLAYER);
    assert_eq!(status(&world), 3);
    assert!(world.helios.is_none());
    assert_eq!(quest_cond(&world, PLAYER, Q10859), Some(2));
    pass(&mut world, 60);
    for npc in ESCORT.into_iter().chain(ORIGINS).chain([LEOPOLD, FIRST]) {
        assert!(living(&world, npc).is_empty(), "{npc}");
    }
    assert!(world.grand_bosses[&HELIOS].respawn_time > commons::util::now_millis());
}

/// Is this announced on screen in these packets?
fn screen(out: &[Vec<u8>], line: i32) -> bool {
    out.iter()
        .any(|p| p.windows(4).any(|w| w == line.to_le_bytes()))
}

fn says_screen(rx: &mut UnboundedReceiver<bytes::Bytes>, line: i32) -> bool {
    let out = drain(rx);
    screen(&out, line) || says(&out, line)
}

#[test]
fn the_five_hours_end_in_any_form() {
    let (mut world, _rx, kekropus) = superion();
    let first = begin(&mut world, kekropus);
    let second = next_form(&mut world, first, SECOND);
    strike(&mut world, second, 0.9);
    let third = next_form(&mut world, second, HELIOS);
    strike(&mut world, third, 0.4);
    // Nobody to fight on while the hours run.
    for member in RAID {
        set_position(&mut world, member, SPOT);
        world.set_player_region(member, crate::world::region_of(SPOT.0, SPOT.1));
    }
    let timers = world.script_timers.len();
    world.script_timers.cancel("Helios", "resetRaid");
    assert_eq!(world.script_timers.len(), timers - 1, "F240: still running");
    set_position(&mut world, RAID[1], PLACE);
    game_loop::quests::timers::add(&mut world, "Helios", "resetRaid", 1000, 0, 0, false);
    pass(&mut world, 2);
    appear(&mut world);
    assert_eq!(status(&world), 0);
    assert!(world.helios.is_none() && living(&world, HELIOS).is_empty());
    let zone = world.data.zone_data.by_id(THRONE).unwrap();
    assert!(!in_zone(&world, RAID[1], zone));
    // The next raid has the whole of it again.
    for member in RAID {
        set_position(&mut world, member, SPOT);
    }
    let mut boss = begin(&mut world, kekropus);
    strike(&mut world, boss, 0.4);
    assert!(has_buff(&world, boss, RAGE), "F240");
    for next in [SECOND, HELIOS] {
        boss = next_form(&mut world, boss, next);
    }
    strike(&mut world, boss, 0.79);
    assert_eq!(living(&world, ORIGINS[0]).len(), 1, "F240");
}

#[test]
fn he_strikes_at_who_threatens_him() {
    let (mut world, _rx, kekropus) = superion();
    let mut boss = begin(&mut world, kekropus);
    let blows: [&[i32]; 3] = [
        &[16609, 16610, 16611],
        &[16612, 16614, 16615],
        &[16616, 16621, 16622, 16623],
    ];
    for (form, blows) in blows.into_iter().enumerate() {
        hold_court(&mut world);
        let mut seen = Vec::new();
        for _ in 0..12 {
            let casting = |world: &World| {
                let cast = world
                    .objects
                    .get_component::<crate::model::components::combat::Casting>(&boss);
                cast.map(|c| c.0.skill_id)
            };
            let before = casting(&world);
            strike(&mut world, boss, 0.9);
            if before.is_none() {
                seen.extend(casting(&world));
            }
            seen.extend(casts(&mut world, boss, None, 5));
        }
        assert!(seen.len() > 3, "{form}: {seen:?}");
        assert!(seen.iter().all(|s| blows.contains(s)), "{form}: {seen:?}");
        if let Some(&next) = [SECOND, HELIOS].get(form) {
            boss = next_form(&mut world, boss, next);
        }
    }
}

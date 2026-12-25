//! Lindvior at the Altar of Sacrifice, Kato Sicanus, and quest 10453.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, SPOT, npc_here};
use super::tauti_tests::{RAID, appear, give_quest, raid, strike};
use super::*;
use crate::game_loop::helpers::{in_zone, is_dead};
use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::npc::bosses::grand_boss::{LINDVIOR, LINDVIOR_LAIR as LAIR};
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::quests::{handle_creature_see_sweep, notify_attack};
use crate::game_loop::space::position::{pos_of, set_position};
use data::model::components::player::AdminFlags;
use data::model::components::stats::Vitals;

const SCRIPT: &str = "Lindvior";
const KATO: i32 = 33881;
const GROUND: i32 = 25899;
const AIR: i32 = 19424;
const GENERATOR: i32 = 19477;
const GUARD: i32 = 19479;
const LIONEL: i32 = 33886;
const CYCLONE: i32 = 25898;
const GIANT: i32 = 19427;
const CENTER: (i32, i32, i32) = (46_424, -26_200, -1400);
const Q10453: &str = "Q10453_StoppingTheWindDragon";

fn altar() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    world.grand_bosses.insert(
        LINDVIOR,
        model::grand_boss::GrandBoss {
            boss_id: LINDVIOR,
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
    world.cfg.grand_boss.lindvior_min_players = 14;
    for member in RAID {
        set_level(&mut world, member, 99);
    }
    let kato = npc_here(&mut world, KATO);
    (world, rx, kato)
}

fn within(world: &World) -> usize {
    let zone = world.data.zone_data.by_id(LAIR).unwrap();
    RAID.iter().filter(|&&m| in_zone(world, m, zone)).count()
}

fn status(world: &World) -> i32 {
    grand_boss::status(world, LINDVIOR).unwrap()
}

/// In through Kato Sicanus, up to the four generators.
fn to_generators(world: &mut World, kato: i32) -> Vec<i32> {
    event(world, kato, "KatoSicanus", "teleport");
    appear(world);
    assert_eq!((within(world), status(world)), (RAID.len(), 1));
    assert!(living(world, GENERATOR).is_empty());
    pass(world, 4);
    let generators = living(world, GENERATOR);
    assert_eq!((generators.len(), living(world, GUARD).len()), (4, 8));
    generators
}

fn put(world: &mut World, member: i32, (x, y, z): (i32, i32, i32)) {
    set_position(world, member, (x, y, z));
    world.set_player_region(member, data::model::region::region_of(x, y, z));
}

fn activate(world: &mut World, generators: &[i32]) {
    for &generator in generators {
        let at = pos_of(world, generator).unwrap();
        set_position(world, PLAYER, at);
        event(world, generator, SCRIPT, "stage_1_activate_generator");
    }
}

/// None of his brood gets to them.
fn keep_safe(world: &mut World, generators: &[i32]) {
    for &generator in generators {
        let flags = AdminFlags {
            invul: true,
            ..Default::default()
        };
        world.objects.add_components(&generator, flags);
    }
}

/// Three by each generator, until he falls.
fn to_lindvior(world: &mut World, kato: i32) -> i32 {
    let generators = to_generators(world, kato);
    activate(world, &generators);
    keep_safe(world, &generators);
    for (i, member) in RAID.into_iter().enumerate() {
        let at = pos_of(world, generators[i % 4]).unwrap();
        put(world, member, (at.0 + 100, at.1 + 10 * i as i32, at.2));
    }
    for _ in 0..200 {
        pass(world, 1);
        if let Some(&dragon) = living(world, GROUND).first() {
            return dragon;
        }
    }
    panic!("he never fell");
}

#[test]
fn kato_lets_a_raid_in() {
    let (mut world, mut rx, kato) = altar();
    let refusal = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx);
        event(world, kato, "KatoSicanus", "teleport");
        any_html(rx)
    };
    world.cfg.grand_boss.lindvior_min_players = 15;
    let few = refusal(&mut world, &mut rx);
    assert!(few.contains(">15<") && few.contains(">112<"), "{few}");
    world.cfg.grand_boss.lindvior_min_players = 14;
    let home = pos_of(&world, RAID[5]).unwrap();
    set_position(&mut world, RAID[5], (home.0 + 5000, home.1, home.2));
    let far = refusal(&mut world, &mut rx);
    assert!(far.contains(">14<"), "{far}");
    set_position(&mut world, RAID[5], home);
    set_level(&mut world, RAID[9], 98);
    assert!(refusal(&mut world, &mut rx).contains("99 Lvl"));
    set_level(&mut world, RAID[9], 99);
    world.command_channels.get_mut(&1).unwrap().leader = RAID[7];
    assert!(refusal(&mut world, &mut rx).contains("Association Leader"));
    world.command_channels.get_mut(&1).unwrap().leader = PLAYER;
    grand_boss::set_status(&mut world, LINDVIOR, 3);
    assert!(refusal(&mut world, &mut rx).contains("too late"));
    grand_boss::set_status(&mut world, LINDVIOR, 0);

    to_generators(&mut world, kato);
    set_position(&mut world, PLAYER, SPOT);
    assert!(
        refusal(&mut world, &mut rx).contains("impossible to enter"),
        "F239: nobody else while they are at the generators"
    );
    // The raid leaves; his brood comes on, and does not keep the place shut.
    for member in RAID {
        game_loop::death::teleport_player(&mut world, member, SPOT.0, SPOT.1, SPOT.2);
    }
    appear(&mut world);
    pass(&mut world, 880);
    assert_eq!(status(&world), 1);
    pass(&mut world, 31);
    assert_eq!(status(&world), 0, "F239");
    assert!(world.lindvior.is_none());
    for npc in [GENERATOR, GUARD, 25895, 25897] {
        assert!(living(&world, npc).is_empty(), "{npc}");
    }
    to_generators(&mut world, kato);
}

#[test]
fn a_generator_lost_is_the_fight_lost() {
    let (mut world, mut rx, kato) = altar();
    let generators = to_generators(&mut world, kato);
    let at = pos_of(&world, generators[0]).unwrap();
    set_position(&mut world, PLAYER, at);
    first_talk(&mut world, generators[0]);
    assert!(any_html(&mut rx).contains("stage_1_activate_generator"));
    activate(&mut world, &generators[..3]);
    activate(&mut world, &generators[..3]);
    set_position(&mut world, PLAYER, at);
    first_talk(&mut world, generators[0]);
    assert!(!any_html(&mut rx).contains("stage_1_activate_generator"));
    let invul = |world: &World, oid: i32| {
        let flags = world.objects.get_component::<AdminFlags>(&oid);
        flags.is_some_and(|f| f.invul)
    };
    assert!(invul(&world, generators[0]));
    activate(&mut world, &generators[3..]);
    assert!(!invul(&world, generators[0]), "now they can be hurt");
    npc_do_die(&mut world, generators[2], 0);
    assert!(living(&world, GUARD).is_empty());
    pass(&mut world, 18);
    assert_eq!((status(&world), within(&world)), (1, RAID.len()));
    pass(&mut world, 3);
    appear(&mut world);
    assert_eq!((status(&world), within(&world)), (0, 0));
}

#[test]
fn lindvior_flies_lands_and_falls() {
    let (mut world, mut rx, kato) = altar();
    give_quest(&mut world, PLAYER, Q10453, "1");
    let mut dragon = to_lindvior(&mut world, kato);
    assert_eq!(status(&world), 2);
    assert!(living(&world, GENERATOR).is_empty() && living(&world, GUARD).is_empty());
    assert_eq!(living(&world, LIONEL).len(), 1);
    drain(&mut rx);
    for member in RAID {
        put(&mut world, member, (CENTER.0 + 900, CENTER.1, CENTER.2));
    }
    // Down to a quarter at one blow: every form still has its turn.
    for (form, ratio) in [(AIR, 0.79), (GROUND, 0.2), (AIR, 0.2), (LINDVIOR, 0.2)] {
        strike(&mut world, dragon, ratio);
        let now = living(&world, form);
        assert_eq!(now.len(), 1, "{form}");
        dragon = now[0];
    }
    assert!(living(&world, GROUND).is_empty() && living(&world, AIR).is_empty());
    let v = *world.objects.get_component::<Vitals>(&dragon).unwrap();
    assert!((v.cur_hp / f64::from(v.max_hp) - 0.25).abs() < 0.01);

    npc_do_die(&mut world, dragon, PLAYER);
    assert_eq!(status(&world), 3);
    assert!(world.lindvior.is_none());
    assert_eq!(quest_cond(&world, PLAYER, Q10453), Some(2));
    pass(&mut world, 400);
    for npc in [25895, 25896, 25897, 29241, 29242, 29243, GIANT, LIONEL] {
        assert!(living(&world, npc).is_empty(), "F239: nobody comes {npc}");
    }
    let waits = world.grand_bosses[&LINDVIOR].respawn_time > commons::util::now_millis();
    assert!(waits);
}

#[test]
fn the_whirlwinds_come_and_go() {
    let (mut world, _rx, kato) = altar();
    let dragon = to_lindvior(&mut world, kato);
    for member in RAID {
        put(&mut world, member, (CENTER.0 + 3000, CENTER.1, CENTER.2));
    }
    strike(&mut world, dragon, 0.79);
    let dragon = living(&world, AIR)[0];
    assert_eq!(living(&world, CYCLONE).len(), 5);
    assert!(living(&world, GIANT).is_empty());
    strike(&mut world, dragon, 0.74);
    assert_eq!(living(&world, GIANT).len(), 1, "F239");
    assert_eq!(living(&world, AIR), [dragon]);

    // The small one throws whoever is near, and is spent; the rest stay.
    let vortex = living(&world, CYCLONE)[0];
    let at = pos_of(&world, vortex).unwrap();
    for oid in living(&world, CYCLONE) {
        let still = data::model::components::combat::CoreAiDisabled;
        world.objects.add_components(&oid, still);
        game_loop::space::position::stop_movement(&mut world, oid);
    }
    put(&mut world, PLAYER, (at.0 + 100, at.1, at.2));
    handle_creature_see_sweep(&mut world);
    let near = |world: &World| {
        let (p, v) = (
            pos_of(world, PLAYER).unwrap(),
            pos_of(world, vortex).unwrap(),
        );
        f64::from(p.0 - v.0).hypot(f64::from(p.1 - v.1)) < 250.0
    };
    assert!(near(&world));
    for _ in 0..8 {
        pass(&mut world, 1);
        if !near(&world) {
            break;
        }
    }
    assert!(!near(&world), "thrown");
    pass(&mut world, 6);
    assert!(is_dead(&world, vortex) || pos_of(&world, vortex).is_none());

    // The great one leaves a fifth, and never heals.
    let giant = living(&world, GIANT)[0];
    let still = data::model::components::combat::CoreAiDisabled;
    world.objects.add_components(&giant, still);
    let hp = |world: &mut World, member: i32, share: f64| {
        let v = world.objects.get_component_mut::<Vitals>(&member).unwrap();
        v.cur_hp = f64::from(v.max_hp) * share;
    };
    for (member, share) in [(PLAYER, 1.0), (RAID[1], 0.05)] {
        hp(&mut world, member, share);
        // Nothing but the giant may move their HP here.
        game_loop::helpers::update_admin_flags(&mut world, member, |f| f.invul = true);
    }
    handle_creature_see_sweep(&mut world);
    for _ in 0..11 {
        let at = pos_of(&world, giant).unwrap();
        for member in [PLAYER, RAID[1]] {
            put(&mut world, member, at);
        }
        pass(&mut world, 1);
    }
    let share = |member: i32| {
        let v = world.objects.get_component::<Vitals>(&member).unwrap();
        v.cur_hp / f64::from(v.max_hp)
    };
    assert!((0.15..0.3).contains(&share(PLAYER)), "{}", share(PLAYER));
    assert!(share(RAID[1]) < 0.15, "F239: {}", share(RAID[1]));
}

#[test]
fn who_strikes_from_outside_dies() {
    let (mut world, _rx, kato) = altar();
    let dragon = to_lindvior(&mut world, kato);
    set_position(&mut world, RAID[3], SPOT);
    notify_attack(&mut world, RAID[3], dragon, GROUND, None, false, 1.0);
    assert!(is_dead(&world, RAID[3]));
    assert!(!is_dead(&world, PLAYER));
}

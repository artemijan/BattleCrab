//! Messiah Castle's outer fort (265) and the castle dungeons (13–21). F251.

use super::ai_others_tests::says;
use super::crystal_caverns_tests::{pass, stand};
use super::pailaka_tests::lords;
use super::talking_island_tests::{PLAYER, SPOT, event, npc_here, talk, ti_world};
use super::tauti_tests::{alive, give_quest, strike};
use super::*;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::{npc_do_die, npc_id_of};
use crate::game_loop::party::command_channel::party_id_of;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::{instances, sayune};
use crate::model::command_channel::CommandChannel;
use crate::model::components::combat::Casting;
use crate::model::components::player::AdminFlags;

const FORT: &str = "MessiahOuter";
const DUNGEON: &str = "CastleDungeon";
const Q512: &str = "Q00512_BladeUnderFoot";
const MATES: i32 = 7_931;

pub(super) type Rx = UnboundedReceiver<bytes::Bytes>;

/// Three parties of seven in one channel, none of whom can be hurt, with Erda.
pub(super) fn army() -> (World, Rx, i32) {
    let (mut world, rx) = ti_world(100);
    world.cfg.general.instance_finish_time_min = 5;
    world.cfg.character.maximum_player_level = 110;
    let mut ids = vec![PLAYER];
    for n in 0..20 {
        let id = MATES + n;
        let _ = ingame_player(&mut world, 2 + n as u32, id, SPOT.0, SPOT.1, SPOT.2);
        set_level(&mut world, id, 100);
        ids.push(id);
    }
    for id in &ids {
        let flags = AdminFlags {
            invul: true,
            ..Default::default()
        };
        world.objects.add_components(id, flags);
        world
            .objects
            .get_component_mut::<crate::model::Player>(id)
            .unwrap()
            .class_id = 148;
    }
    for party in ids.chunks(7) {
        make_party(&mut world, party, LootRule::FindersKeepers);
    }
    let of = |world: &World, id| party_id_of(world, id).unwrap();
    let mut channel = CommandChannel::new(PLAYER, of(&world, PLAYER), 100);
    channel.parties.push(of(&world, ids[7]));
    channel.parties.push(of(&world, ids[14]));
    world.command_channels.insert(1, channel);
    let erda = npc_here(&mut world, 34319);
    (world, rx, erda)
}

fn fort() -> (World, Rx, i32) {
    let (mut world, rx, erda) = army();
    event(&mut world, erda, FORT, "enterInstance");
    for client in 1..=21 {
        game_loop::death::handle_appearing(&mut world, client);
    }
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    (world, rx, id)
}

/// The gun nearest to a point of one of the strongholds.
fn gun_at(world: &World, id: i32, (x, y): (i32, i32)) -> i32 {
    [24023, 24042]
        .iter()
        .flat_map(|&g| alive(world, id, g))
        .min_by_key(|&g| {
            let p = pos_of(world, g).unwrap();
            (p.0 - x).abs() + (p.1 - y).abs()
        })
        .unwrap()
}

const DEVIANNE_1: (i32, i32) = (-251_671, 140_871);
const ELIKIA_1: (i32, i32) = (-235_541, 145_780);

/// The one commander (from 26199 on) who may come next.
fn next_is(world: &mut World, id: i32, boss: i32) {
    let all = (1_i64 << 31) - 1;
    world
        .instances
        .set_var(id, "bosses", all & !(1 << (boss - 26199)));
}

fn summon(world: &mut World, id: i32, at: (i32, i32), boss: i32) -> i32 {
    next_is(world, id, boss);
    let gun = gun_at(world, id, at);
    npc_do_die(world, gun, PLAYER);
    alive(world, id, boss)[0]
}

#[test]
fn who_may_attack_the_fort() {
    let (mut world, mut rx, erda) = army();
    let channel = world.command_channels.get_mut(&1).unwrap();
    let third = channel.parties.pop().unwrap();
    event(&mut world, erda, FORT, "enterInstance");
    assert!(any_html(&mut rx).contains("no command channel"));
    world
        .command_channels
        .get_mut(&1)
        .unwrap()
        .parties
        .push(third);
    set_level(&mut world, MATES + 19, 99);
    drain(&mut rx);
    event(&mut world, erda, FORT, "enterInstance");
    assert!(any_html(&mut rx).contains("not strong enough"));
    assert_eq!(instance_of(&world, PLAYER), 0);
    set_level(&mut world, MATES + 19, 100);
    event(&mut world, erda, FORT, "enterInstance");
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    assert_eq!(instance_of(&world, MATES + 19), id);
}

#[test]
fn a_stronghold_and_its_sayune() {
    let (mut world, mut rx, id) = fort();
    let on_the_sayune = (-252_745, 141_602, 1580);
    stand(&mut world, PLAYER, on_the_sayune);
    assert_eq!(sayune::zone_of(&world, PLAYER), None, "shut");

    let gun = gun_at(&world, id, DEVIANNE_1);
    let p = pos_of(&world, gun).unwrap();
    stand(&mut world, PLAYER, p);
    strike(&mut world, gun, 0.9);
    assert!(world.objects.has_component::<Casting>(&gun), "F251");

    // Two at once, each with a call for help of his own.
    let varonia = summon(&mut world, id, DEVIANNE_1, 26225);
    let out = drain(&mut rx);
    assert!(says(&out, 14_250_034) && says(&out, 14_250_045));
    strike(&mut world, varonia, 0.4);
    assert_eq!(alive(&world, id, 26232).len(), 8);
    let p = gun_at(&world, id, ELIKIA_1);
    let p = pos_of(&world, p).unwrap();
    stand(&mut world, PLAYER, p);
    let aronia = summon(&mut world, id, ELIKIA_1, 26226);
    strike(&mut world, aronia, 0.4);
    assert_eq!(alive(&world, id, 26232).len(), 16, "F251");
    strike(&mut world, aronia, 0.3);
    assert_eq!(alive(&world, id, 26232).len(), 16, "once");

    let soldiers = alive(&world, id, 34300).len();
    drain(&mut rx);
    npc_do_die(&mut world, varonia, PLAYER);
    assert_eq!(alive(&world, id, 26232).len(), 8, "F251: Aronia's stay");
    assert_eq!(alive(&world, id, 34300).len(), soldiers + 2);
    assert!(says(&drain(&mut rx), 14_250_007));
    // The killer stands in Elikia's stronghold, and Devianne's is open.
    stand(&mut world, PLAYER, (-235_097, 146_863, 4150));
    assert_eq!(sayune::zone_of(&world, PLAYER), None, "F251");
    stand(&mut world, PLAYER, on_the_sayune);
    assert!(sayune::zone_of(&world, PLAYER).is_some());
    // In no other fort, nor outside.
    let other = instances::create_from_template(&mut world, 265).unwrap();
    assert!(!game_loop::space::zones::sayune_enabled(
        &world,
        other,
        world
            .data
            .zone_data
            .sayune_zone_at(on_the_sayune.0, on_the_sayune.1, on_the_sayune.2)
            .unwrap(),
    ));
}

#[test]
fn a_commander_who_strengthens_himself() {
    let (mut world, mut rx, id) = fort();
    let p = pos_of(&world, gun_at(&world, id, DEVIANNE_1)).unwrap();
    stand(&mut world, PLAYER, p);
    let grom = summon(&mut world, id, DEVIANNE_1, 26201);
    strike(&mut world, grom, 0.4);
    assert!(says(&drain(&mut rx), 14_250_062));
    let cast = world.objects.get_component::<Casting>(&grom);
    assert_eq!(cast.map(|c| c.0.skill_id), Some(16889));
}

#[test]
fn twelve_commanders_and_the_fort_is_taken() {
    let (mut world, _rx, id) = fort();
    let mut came = std::collections::HashSet::new();
    for n in 1..=12 {
        let gun = [24023, 24042]
            .iter()
            .flat_map(|&g| alive(&world, id, g))
            .next()
            .unwrap();
        npc_do_die(&mut world, gun, PLAYER);
        let boss: Vec<i32> = (26199..=26229).flat_map(|b| alive(&world, id, b)).collect();
        assert_eq!(boss.len(), 1);
        assert!(came.insert(npc_id_of(&world, boss[0])), "nobody twice");
        let before = alive(&world, id, 34300).len();
        npc_do_die(&mut world, boss[0], PLAYER);
        assert_eq!(alive(&world, id, 34300).len(), before + 2);
        assert_eq!(world.instances.get(id).unwrap().status, n);
    }
    assert!(alive(&world, id, 24014).is_empty());
    let end = world.instances.get(id).unwrap().end_tick.unwrap();
    assert_eq!(end - world.tick, 3000);
}

#[test]
fn the_dungeon_under_the_castle() {
    let (mut world, mut rx, warden) = lords();
    world.cfg.general.instance_finish_time_min = 5;
    let mate = pailaka_tests::MATE;
    make_party(&mut world, &[PLAYER, mate], LootRule::FindersKeepers);
    for player in [PLAYER, mate] {
        give_quest(&mut world, player, Q512, "1");
        let flags = AdminFlags {
            invul: true,
            ..Default::default()
        };
        world.objects.add_components(&player, flags);
    }
    talk(&mut world, warden, DUNGEON);
    assert!(any_html(&mut rx).contains("does not possess"));
    world.clans.get_mut(&77).unwrap().castle_id = 1;
    talk(&mut world, warden, DUNGEON);
    let id = instance_of(&world, PLAYER);
    assert_eq!(world.instances.get(id).map(|i| i.template_id), Some(13));
    for client in 1..=2 {
        game_loop::death::handle_appearing(&mut world, client);
    }
    pass(&mut world, 118);
    let leaders: [&[i32]; 3] = [
        &[25546, 25549, 25552],
        &[25553, 25554, 25557, 25560],
        &[25563, 25566, 25569],
    ];
    for gang in leaders {
        let there = |world: &World| -> Vec<i32> {
            gang.iter().flat_map(|&g| alive(world, id, g)).collect()
        };
        assert!(there(&world).is_empty());
        pass(&mut world, 4);
        let leader = there(&world);
        assert_eq!(leader.len(), 1);
        npc_do_die(&mut world, leader[0], PLAYER);
        pass(&mut world, 118);
    }
    for player in [PLAYER, mate] {
        assert_eq!(item_count(&world, player, 9798), 1260);
    }
    instances::destroy(&mut world, id);
    assert_eq!(instance_of(&world, PLAYER), 0);
    stand(&mut world, PLAYER, SPOT);
    stand(&mut world, mate, SPOT);
    drain(&mut rx);
    talk(&mut world, warden, DUNGEON);
    assert!(any_html(&mut rx).contains("once every 24 hours"));
}

/// Camille's inner fort (266), from Fafurion: Erda's second button lets the
/// channel in, Mamut opens the doors, Isburg brings the Transmission Unit up
/// to Camille, and her death counts for 10883 and ends the instance.
#[test]
fn camille_waits_in_the_inner_fort() {
    use crate::model::components::space::InstanceDoorOpen;
    let (mut world, mut rx, erda) = army();
    give_quest(&mut world, PLAYER, "Q10883_ImmortalHonor", "1");
    event(&mut world, erda, "Camille", "enterInstance");
    for client in 1..=21 {
        game_loop::death::handle_appearing(&mut world, client);
    }
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0, "inside");
    assert_eq!(instance_of(&world, MATES + 19), id, "the whole channel");
    let doors_open = |world: &World| {
        world.instances.get(id).unwrap().doors.iter().all(|d| {
            world
                .objects
                .get_component::<InstanceDoorOpen>(d)
                .is_some_and(|o| o.0)
        })
    };
    assert!(!doors_open(&world));

    let mamut = alive(&world, id, 26243)[0];
    npc_do_die(&mut world, mamut, PLAYER);
    assert!(doors_open(&world), "Mamut opens the way");
    assert!(alive(&world, id, 34324).is_empty());
    let isburg = alive(&world, id, 26244)[0];
    npc_do_die(&mut world, isburg, PLAYER);
    let unit = alive(&world, id, 34324)[0];
    let (x, y, z) = pos_of(&world, unit).unwrap();
    stand(&mut world, PLAYER, (x + 50, y, z));
    drain(&mut rx);
    super::ai_others_tests::first_talk(&mut world, unit);
    assert!(any_html(&mut rx).contains("Script Camille teleup"));
    event(&mut world, unit, "Camille", "teleup");
    let at = pos_of(&world, MATES + 5).unwrap();
    assert_eq!((at.0, at.1), (-245_752, 150_392), "up with Camille");

    let camille = alive(&world, id, 26236)[0];
    npc_do_die(&mut world, camille, PLAYER);
    // Kain van Halter, the other half of 10883, stands nowhere yet.
    let camille_counted = world
        .objects
        .get_component::<crate::model::components::social::Quests>(&PLAYER)
        .and_then(|q| q.0.get("Q10883_ImmortalHonor").cloned())
        .is_some_and(|q| q.vars.get("26236").map(String::as_str) == Some("1"));
    assert!(camille_counted, "10883 counts her");
    pass(&mut world, 5 * 60 + 5);
    assert!(world.instances.get(id).is_none(), "over");
}

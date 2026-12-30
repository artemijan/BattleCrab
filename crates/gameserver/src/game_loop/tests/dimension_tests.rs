//! The Dimensional Warp (250), Makkum in the Dimension (10658) and the Tainted
//! Dimension (192). F250.

use super::crystal_caverns_tests::{MATE, arrive, step_to};
use super::*;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::testutils::story::{
    PLAYER, SPOT, complete, give_quest, npc_here, open_chat, ti_world,
};
use data::model::components::player::AdminFlags;
use data::model::components::space::InstanceDoorOpen;

const WARP: &str = "DimensionalWrap";
const CRYSTAL: i32 = 39597;
const PART_1: &str = "Q10801_TheDimensionalWarpPart1";

type Rx = UnboundedReceiver<bytes::Bytes>;

/// `n` of the sixth class before Resed, a hundred crystals on each.
fn squad(n: i32) -> (World, Vec<Rx>, i32) {
    let (mut world, rx) = ti_world(99);
    world.cfg.general.instance_finish_time_min = 5;
    world.cfg.character.maximum_player_level = 110;
    let mut all = vec![rx];
    let ids: Vec<i32> = (0..n)
        .map(|i| if i == 0 { PLAYER } else { MATE + i - 1 })
        .collect();
    for (i, &id) in ids.iter().enumerate() {
        if i > 0 {
            let client = 1 + i as u32;
            all.push(ingame_player(
                &mut world, client, id, SPOT.0, SPOT.1, SPOT.2,
            ));
        }
        world.player_mut(id).class_id = 148;
        set_level(&mut world, id, 99);
        give_item(&mut world, id, 992_000 + i as i32, CRYSTAL, 100);
    }
    if n > 1 {
        make_party(&mut world, &ids, LootRule::FindersKeepers);
    }
    let resed = npc_here(&mut world, 33974);
    (world, all, resed)
}

fn warp(n: i32) -> (World, Vec<Rx>, i32, i32) {
    let (mut world, all, resed) = squad(n);
    event(&mut world, resed, WARP, "enterInstance");
    let id = arrive(&mut world);
    assert_eq!(world.instances.get(id).map(|i| i.template_id), Some(250));
    assert_eq!(item_count(&world, PLAYER, CRYSTAL), 97, "the way in");
    let einster = alive(&world, id, 33975)[0];
    step_to(&mut world, einster);
    (world, all, id, einster)
}

fn shield(world: &mut World, player: i32) {
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&player, flags);
}

fn floor(world: &World, id: i32) -> i32 {
    world.instances.get(id).unwrap().status
}

fn monsters(world: &World, id: i32) -> Vec<i32> {
    (23462..=23483)
        .filter(|n| ![23466, 23473].contains(n))
        .flat_map(|n| alive(world, id, n))
        .collect()
}

/// No imps.
fn slay(world: &mut World, id: i32) {
    world.instances.set_var(id, "chance", 0);
    for npc in monsters(world, id) {
        npc_do_die(world, npc, PLAYER);
    }
}

fn open(world: &World, id: i32, door: i32) -> bool {
    world.instances.get(id).unwrap().doors.iter().any(|oid| {
        let it = world.objects.get_component::<model::door::Door>(oid);
        let open = world.objects.get_component::<InstanceDoorOpen>(oid);
        it.is_some_and(|d| d.door_id == door) && open.is_some_and(|o| o.0)
    })
}

fn left(world: &World, id: i32) -> u64 {
    world.instances.get(id).unwrap().end_tick.unwrap() - world.tick
}

#[test]
fn only_the_sixth_class_and_the_leader_enter_the_warp() {
    let (mut world, mut all, resed) = squad(2);
    let class = |world: &mut World, class| {
        let player = world
            .objects
            .get_component_mut::<data::model::Player>(&PLAYER);
        player.unwrap().class_id = class;
    };
    class(&mut world, 88);
    drain(&mut all[0]);
    event(&mut world, resed, WARP, "enterInstance");
    assert!(any_html(&mut all[0]).contains("have Awakened"));
    class(&mut world, 148);
    let ask = format!("npc_{resed}_Script {WARP} enterInstance");
    bypass(&mut world, 2, &ask);
    assert_eq!(instance_of(&world, MATE), 0);
    event(&mut world, resed, WARP, "enterInstance");
    let id = arrive(&mut world);
    assert_ne!(id, 0);
    assert_eq!(instance_of(&world, MATE), id);
}

#[test]
fn a_floor_of_the_warp() {
    let (mut world, mut all, id, einster) = warp(2);
    // Two hundred and forty are 120 each, and nobody has that many.
    drain(&mut all[1]);
    event(&mut world, einster, WARP, "240_warp_crystals");
    assert!(any_html(&mut all[1]).contains("120 Warp Crystals"));
    assert_eq!(floor(&world, id), 0);
    event(&mut world, einster, WARP, "12_warp_crystals");
    event(&mut world, einster, WARP, "12_warp_crystals");
    for player in [PLAYER, MATE] {
        assert_eq!(item_count(&world, player, CRYSTAL), 91, "F250: once");
        shield(&mut world, player);
    }
    assert_eq!(world.instances.get_var(id, "chance"), 3);

    pass_with_sweeps(&mut world, 4);
    assert_eq!(monsters(&world, id).len(), 3);
    assert_eq!(alive(&world, id, 19556).len(), 1);
    // The first one out: the floors go on without them.
    game_loop::space::instances::exit(&mut world, PLAYER);
    assert_eq!(instance_of(&world, PLAYER), 0);
    slay(&mut world, id);
    pass_with_sweeps(&mut world, 42);
    assert_eq!(monsters(&world, id).len(), 3, "F250");
    assert_eq!(world.instances.get_var(id, "ThirdWave"), 0);
    slay(&mut world, id);
    assert!(!open(&world, id, 13250001), "one wave more");
    pass_with_sweeps(&mut world, 41);
    assert_eq!(monsters(&world, id).len(), 7);
    slay(&mut world, id);
    assert!(open(&world, id, 13250001));

    let before = left(&world, id);
    pass_with_sweeps(&mut world, 8);
    let gained = left(&world, id) as i64 - before as i64 + 80;
    assert_eq!(gained, 1800, "F250: to the second");
    assert_eq!(floor(&world, id), 2);
    assert!(alive(&world, id, 19556).is_empty());
    assert_eq!(alive(&world, id, 33975).len(), 1);
    pass_with_sweeps(&mut world, 12);
    assert_eq!(monsters(&world, id).len(), 3);
}

#[test]
fn einster_sends_up_those_who_finished_the_quest() {
    let (mut world, mut all, id, einster) = warp(1);
    event(&mut world, einster, WARP, "send_6_f");
    assert!(any_html(&mut all[0]).contains("haven't paid"));
    event(&mut world, einster, WARP, "12_warp_crystals");
    shield(&mut world, PLAYER);
    pass_with_sweeps(&mut world, 4);
    drain(&mut all[0]);
    event(&mut world, einster, WARP, "send_6_f");
    assert!(any_html(&mut all[0]).contains("cannot send you"));
    assert_eq!(floor(&world, id), 1);

    give_quest(&mut world, PLAYER, PART_1, "1");
    complete(&mut world, PART_1);
    event(&mut world, einster, WARP, "send_6_f");
    assert_eq!(floor(&world, id), 6, "F250");
    let at = pos_of(&world, PLAYER).unwrap();
    assert_eq!((at.0, at.1), (-219544, 248776));
    arrive(&mut world);
    assert!(monsters(&world, id).is_empty());
    pass_with_sweeps(&mut world, 8);
    let wave = monsters(&world, id).len();
    assert_eq!(wave, 3, "the sixth's first");
    // The first floor's second wave does not come.
    pass_with_sweeps(&mut world, 30);
    assert_eq!(monsters(&world, id).len(), wave);

    // Back below, and up again: the floor is left as it is.
    step_to(&mut world, einster);
    event(&mut world, einster, WARP, "send_6_f");
    assert_eq!(monsters(&world, id).len(), wave, "F250");
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, -219544);
    event(&mut world, einster, WARP, "jump_location");
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, -219544);
}

#[test]
fn imps_the_abyss_and_the_end_of_the_warp() {
    let (mut world, mut all, id, einster) = warp(1);
    shield(&mut world, PLAYER);
    event(&mut world, einster, WARP, "12_warp_crystals");
    world.instances.set_status(id, 20);
    pass_with_sweeps(&mut world, 4);
    // Two Einsters on the twentieth floor.
    let upstairs = alive(&world, id, 33975)[1];
    step_to(&mut world, upstairs);
    drain(&mut all[0]);
    open_chat(&mut world, upstairs);
    assert!(any_html(&mut all[0]).contains("haven't paid"));
    let archon = alive(&world, id, 23475)[0];
    world.instances.set_var(id, "chance", 1000);
    npc_do_die(&mut world, archon, PLAYER);
    assert_eq!(alive(&world, id, 19555).len(), 1, "an imp");
    pass_with_sweeps(&mut world, 81);
    slay(&mut world, id);
    assert!(open(&world, id, 13250020));
    step_to(&mut world, upstairs);
    drain(&mut all[0]);
    open_chat(&mut world, upstairs);
    assert!(any_html(&mut all[0]).contains("Abyssal Space"));
    event(&mut world, upstairs, WARP, "jump_location");
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, -76136);
    arrive(&mut world);

    pass_with_sweeps(&mut world, 8);
    assert_eq!(floor(&world, id), 21);
    world.instances.set_status(id, 35);
    pass_with_sweeps(&mut world, 100);
    let makkum = alive(&world, id, 26090)[0];
    npc_do_die(&mut world, makkum, PLAYER);
    assert_eq!(left(&world, id), 1800);
}

#[test]
fn the_traps_of_the_warp() {
    let (mut world, _all, _resed) = squad(2);
    let at = |world: &mut World, id| npc_here(world, id);
    // The nearer pair of eyes: 50 away, and a hundred.
    let weak = at(&mut world, 19559);
    let _strong = at(&mut world, 19562);
    let p = pos_of(&world, weak).unwrap();
    for player in [PLAYER, MATE] {
        stand(&mut world, player, (p.0 + 90, p.1, p.2));
    }
    let hurt = |world: &World, who| affected(world, who, 16411) || affected(world, who, 16413);
    pass_with_sweeps(&mut world, 4);
    assert!(!hurt(&world, PLAYER), "F250: it reaches 50");
    for player in [PLAYER, MATE] {
        stand(&mut world, player, (p.0 + 20, p.1, p.2));
    }
    // The eye rolls one of its two skills for each player in turn, and both
    // have a 10 s reuse: the second player is hit only when the roll picks
    // the other skill. Left to chance, the same one is skipped five rounds
    // running about three times in a hundred. The round is pinned: the stun
    // for the first (0), then its land roll, and the poison for the second
    // (9), then its cast's two rolls.
    world.force_rolls([0, 0, 9, 0, 0]);
    let mut hit = [false; 2];
    for _ in 0..12 {
        pass_with_sweeps(&mut world, 1);
        hit[0] |= hurt(&world, PLAYER);
        hit[1] |= hurt(&world, MATE);
    }
    assert_eq!(world.forced_rolls_len(), 0, "the eye took its round");
    assert_eq!(hit, [true, true], "F250: both");
}

#[test]
fn makkum_in_the_dimension() {
    const QUEST: &str = "Q10658_MakkumInTheDimension";
    const SCRIPT: &str = "DimensionMakkum";
    let (mut world, mut rx) = ti_world(100);
    world.cfg.general.instance_finish_time_min = 5;
    let lias = npc_here(&mut world, 34265);
    event(&mut world, lias, SCRIPT, "enter_instance");
    assert_eq!(
        instance_of(&world, PLAYER),
        0,
        "F250: not without the quest"
    );
    give_quest(&mut world, PLAYER, QUEST, "1");
    event(&mut world, lias, SCRIPT, "enter_instance");
    shield(&mut world, PLAYER);
    let id = arrive(&mut world);
    let makkum = alive(&world, id, 26195)[0];
    npc_do_die(&mut world, makkum, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, QUEST), Some(2));
    pass_with_sweeps(&mut world, 5);
    let piore = alive(&world, id, 34290)[0];
    step_to(&mut world, piore);
    drain(&mut rx);
    open_chat(&mut world, piore);
    assert!(any_html(&mut rx).contains("actually defeated Makkum"));
    event(&mut world, piore, SCRIPT, "exitInstance");
    assert_eq!(instance_of(&world, PLAYER), 0);
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, 140_613);
}

#[test]
fn makkum_is_gone_after_seven_minutes() {
    let (mut world, _rx) = ti_world(100);
    let lias = npc_here(&mut world, 34265);
    give_quest(&mut world, PLAYER, "Q10658_MakkumInTheDimension", "1");
    event(&mut world, lias, "DimensionMakkum", "enter_instance");
    shield(&mut world, PLAYER);
    let id = arrive(&mut world);
    pass_with_sweeps(&mut world, 425);
    assert_eq!(alive(&world, id, 26195).len(), 1);
    pass_with_sweeps(&mut world, 10);
    assert!(alive(&world, id, 26195).is_empty());
}

/// Through the waterfall: to the city, or first into the scene.
#[test]
fn the_anghel_waterfall() {
    let (mut world, mut rx) = ti_world(99);
    let through = |world: &mut World| {
        stand(world, PLAYER, (SPOT.0, SPOT.1, SPOT.2));
        game_loop::space::zones::revalidate_zone(world, PLAYER, true);
        stand(world, PLAYER, (175_150, 90600, -2300));
        game_loop::space::zones::revalidate_zone(world, PLAYER, true);
    };
    through(&mut world);
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, 207_559);
    assert_eq!(instance_of(&world, PLAYER), 0);
    arrive(&mut world);

    let quest = crate::scripts::quests::q10301_shadow_of_terror_blackish_red_fog::QUEST_NAME;
    give_quest(&mut world, PLAYER, quest, "3");
    through(&mut world);
    let id = arrive(&mut world);
    assert_ne!(id, 0);
    let priests = alive(&world, id, 33361);
    assert_eq!(priests.len(), 10);
    assert_eq!(alive(&world, id, 33137).len(), 7);
    let victims: Vec<i32> = (33364..=33372).flat_map(|v| alive(&world, id, v)).collect();
    assert_eq!(victims.len(), 9);

    drain(&mut rx);
    pass_with_sweeps(&mut world, 17);
    let out = drain(&mut rx);
    for line in [
        8888102, 8888103, 8888104, 8888105, 8888109, 8888111, 8888113, 8888115,
    ] {
        assert!(says(&out, line), "{line}");
    }
    pass_with_sweeps(&mut world, 10);
    assert!(victims.iter().all(|&v| is_dead(&world, v)));
    assert!(says(&drain(&mut rx), 2010111));
    pass_with_sweeps(&mut world, 10);
    assert_eq!(alive(&world, id, 19117).len(), 4);
    assert_eq!(alive(&world, id, 19118).len(), 3);
    pass_with_sweeps(&mut world, 4);
    let out = drain(&mut rx);
    assert!((44440000..=44440003).any(|l| says(&out, l)), "F250");
    pass_with_sweeps(&mut world, 3);
    assert_eq!(instance_of(&world, PLAYER), 0);
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, 207_528);
}

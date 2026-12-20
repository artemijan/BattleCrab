//! The ceremony in Ancient Arcan City, the Limit Barrier, the guards of the
//! castles, and what an open item window keeps one from. F258.

use super::crystal_caverns_tests::stand;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::tauti_tests::pass;
use super::*;
use crate::game_loop::abnormal::has_buff;
use crate::game_loop::npc::spawn_npc_at;
use crate::model::components::combat::{Immobilized, SeesSilentMove};
use crate::model::components::commerce::EnchantRequest;
use crate::model::components::player::AdminFlags;
use crate::model::components::stats::Vitals;
use crate::model::npc::AggroList;

type Rx = UnboundedReceiver<bytes::Bytes>;

fn world_of(level: i32) -> (World, Rx) {
    let (mut world, rx) = ti_world(level);
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&PLAYER, flags);
    (world, rx)
}

fn heard(rx: &mut Rx, line: i32) -> usize {
    let line = line.to_le_bytes();
    let has = |p: &&Vec<u8>| p.windows(4).any(|w| w == line);
    drain(rx).iter().filter(has).count()
}

fn hit(world: &mut World, npc: i32, times: usize) {
    for _ in 0..times {
        combat::npc_receive_damage(world, npc, PLAYER, 0.001, combat::DamageHit::default());
    }
}

#[test]
fn arcan_holds_its_ceremony_every_other_half_hour() {
    let (mut world, mut rx) = world_of(99);
    crate::scripts::arcan_city::start(&mut world);
    stand(&mut world, PLAYER, (207_559, 86_429, -1000));
    game_loop::space::zones::revalidate_zone(&mut world, PLAYER, true);
    assert!(
        world
            .objects
            .has_component::<crate::model::components::space::InMovie>(&PLAYER),
        "the scene at the first visit"
    );
    let cats = |world: &World| world.npcs_with_id(33093).len();
    pass(&mut world, 1790);
    assert_eq!(cats(&world), 0);
    drain(&mut rx);
    pass(&mut world, 20);
    assert!(cats(&world) > 5);
    assert_eq!(heard(&mut rx, 8_888_106), 1);
    pass(&mut world, 1800);
    assert_eq!(cats(&world), 0);
}

#[test]
fn six_hundred_blows_bring_the_barrier_down() {
    for (blows, falls) in [(0, false), (599, false), (600, true)] {
        let (mut world, mut rx) = world_of(99);
        let boss = npc_here(&mut world, 29006);
        let share = |world: &World| {
            let v = world.objects.get_component::<Vitals>(&boss).unwrap();
            v.cur_hp / f64::from(v.max_hp)
        };
        hit(&mut world, boss, 1);
        pass(&mut world, 2);
        assert!(!has_buff(&world, boss, 32203));
        let v = world.objects.get_component_mut::<Vitals>(&boss).unwrap();
        v.cur_hp = f64::from(v.max_hp) * 0.59;
        drain(&mut rx);
        hit(&mut world, boss, 3);
        advance_ticks(&mut world, 3);
        hit(&mut world, boss, 3);
        assert_eq!(heard(&mut rx, 1_083_481), 1, "said once");
        pass(&mut world, 1);
        assert!(has_buff(&world, boss, 32203));
        hit(&mut world, boss, blows);
        pass(&mut world, 15);
        assert!(!has_buff(&world, boss, 32203), "{blows}");
        let line = if falls { 1_083_492 } else { 1_083_493 };
        assert_eq!(heard(&mut rx, line), 1);
        assert_eq!(share(&world) < 0.7, falls);
    }
}

#[test]
fn some_see_through_silent_movement() {
    let (mut world, _rx) = world_of(80);
    for (npc, sees) in [(22750, true), (25882, true), (20001, false)] {
        let npc = npc_here(&mut world, npc);
        assert_eq!(world.objects.has_component::<SeesSilentMove>(&npc), sees);
    }
}

#[test]
fn castle_guards_stand_fast_and_spare_other_defenders() {
    let (mut world, _rx) = world_of(80);
    for (guard, fast) in [(35010, false), (35011, false), (35012, true), (35013, true)] {
        let guard = npc_here(&mut world, guard);
        assert_eq!(world.objects.has_component::<Immobilized>(&guard), fast);
    }
    let guard = npc_here(&mut world, 35010);
    for (side, hated) in [(2, false), (1, true)] {
        world
            .objects
            .get_component_mut::<Player>(&PLAYER)
            .unwrap()
            .siege_state = side;
        hit(&mut world, guard, 1);
        let aggro = world.objects.get_component::<AggroList>(&guard).unwrap();
        assert_eq!(aggro.0[&PLAYER].hate > 0.0, hated);
    }
}

#[test]
fn an_open_item_window_holds_one_back() {
    let (mut world, mut rx) = world_of(80);
    let keeper = spawn_npc_at(&mut world, 30005, SPOT.0 + 30, SPOT.1, SPOT.2, 0).unwrap();
    give_item(&mut world, PLAYER, 999_400, 57, 1000);
    let mut deposit = |world: &mut World| {
        drain(&mut rx);
        handle_request_bypass_to_server(world, 1, &bypass_body(&format!("npc_{keeper}_DepositP")));
        // `WareHouseDepositList`
        drain(&mut rx).iter().any(|p| p[0] == 0x41)
    };
    assert!(deposit(&mut world));
    world
        .objects
        .add_components(&PLAYER, EnchantRequest::default());
    assert!(!deposit(&mut world));
    game_loop::net::handle_request_restart(&mut world, 1);
    assert!(world.objects.has_component::<Player>(&PLAYER), "stays");
    world.objects.remove_component::<EnchantRequest>(&PLAYER);
    game_loop::net::handle_request_restart(&mut world, 1);
    assert!(!world.objects.has_component::<Player>(&PLAYER));
}

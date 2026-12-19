//! Fortuna, wave by wave, and For Forgotten Heroes (10304) in it.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, event, npc_here, ti_world};
use super::*;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::{npc_do_die, npc_id_of};
use crate::model::components::player::AdminFlags;

const SCRIPT: &str = "Fortuna";
const Q10304: &str = "Q10304_ForForgottenHeroes";
const PARTY: [i32; 7] = [PLAYER, 7_901, 7_902, 7_903, 7_904, 7_905, 7_906];

fn pass(world: &mut World, seconds: u64) {
    for _ in 0..seconds {
        advance_world(world, 10);
    }
}

/// Everything alive inside but Izael.
fn foes(world: &World, id: i32) -> Vec<i32> {
    let Some(inst) = world.instances.get(id) else {
        return Vec::new();
    };
    inst.npcs
        .iter()
        .copied()
        .filter(|&o| npc_id_of(world, o).is_some_and(|n| n != 33153) && !is_dead(world, o))
        .collect()
}

/// A party of seven before Izael, none of whom can be hurt.
fn party() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx) = ti_world(92);
    world.cfg.general.instance_finish_time_min = 5;
    let p = game_loop::space::position::pos_of(&world, PLAYER).unwrap();
    for (i, &mate) in PARTY.iter().enumerate().skip(1) {
        let _rx = ingame_player(&mut world, i as u32 + 1, mate, p.0, p.1, p.2);
        set_level(&mut world, mate, 92);
    }
    for member in PARTY {
        let flags = AdminFlags {
            invul: true,
            ..Default::default()
        };
        world.objects.add_components(&member, flags);
    }
    make_party(&mut world, &PARTY, LootRule::FindersKeepers);
    let izael = npc_here(&mut world, 32894);
    first_talk(&mut world, izael);
    (world, rx, izael)
}

#[test]
fn twenty_seven_waves_and_ron() {
    let (mut world, _rx, izael) = party();
    event(&mut world, izael, SCRIPT, "request_enter_fortuna");
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    for (client, &member) in PARTY.iter().enumerate() {
        assert_eq!(instance_of(&world, member), id);
        game_loop::combat::death::teleport_player(&mut world, member, 42104, -175320, -7974);
        game_loop::death::handle_appearing(&mut world, client as u32 + 1);
    }
    let mut quests = model::components::social::Quests::default();
    let qs = quests.0.entry(Q10304.to_string()).or_default();
    qs.state = model::quest::state::STARTED;
    qs.vars.insert("cond".into(), "2".into());
    world.objects.add_components(&PLAYER, quests);

    pass(&mut world, 60);
    assert!(foes(&world, id).is_empty(), "a minute's grace");
    pass(&mut world, 2);
    assert_eq!(foes(&world, id).len(), 2);
    pass(&mut world, 20);
    assert_eq!(world.instances.status(id), 1, "not while they live");

    let steps = [
        (10, 3),
        (15, 4),
        (18, 5),
        (22, 6),
        (25, 7),
        (26, 8),
        (27, 9),
    ];
    for wave in 1..=27 {
        let mut waited = 0;
        while world.instances.status(id) < wave {
            pass(&mut world, 1);
            waited += 1;
            assert!(waited <= 66, "wave {wave}");
        }
        assert_eq!(world.instances.status(id), wave);
        let after_boss = steps.iter().any(|&(w, _)| w + 1 == wave);
        assert!(!after_boss || waited >= 30, "a pause before {wave}");
        assert!(!foes(&world, id).is_empty(), "wave {wave}");
        for foe in foes(&world, id) {
            npc_do_die(&mut world, foe, PLAYER);
        }
        if let Some(&(_, cond)) = steps.iter().find(|&&(w, _)| w == wave) {
            assert_eq!(quest_cond(&world, PLAYER, Q10304), Some(cond), "F221");
        }
    }
    let now = world.now_millis();
    assert!(world.instances.instance_time(PLAYER, 179, now).0.is_some());
    pass(&mut world, 301);
    assert!(world.instances.get(id).is_none());
}

/// Whoever fell out comes back by either button, and the waves go on as they
/// were.
#[test]
fn coming_back() {
    let (mut world, _rx, izael) = party();
    event(&mut world, izael, SCRIPT, "request_re_enter_fortuna");
    assert_eq!(instance_of(&world, PLAYER), 0, "nobody is inside");
    event(&mut world, izael, SCRIPT, "request_enter_fortuna");
    let id = instance_of(&world, PLAYER);
    for button in ["request_re_enter_fortuna", "request_enter_fortuna"] {
        game_loop::space::instances::exit(&mut world, PLAYER);
        game_loop::death::handle_appearing(&mut world, 1);
        assert_eq!(instance_of(&world, PLAYER), 0);
        first_talk(&mut world, izael);
        event(&mut world, izael, SCRIPT, button);
        assert_eq!(instance_of(&world, PLAYER), id, "{button}");
        pass(&mut world, 20);
    }
    pass(&mut world, 22);
    assert_eq!(foes(&world, id).len(), 2, "F221: a minute from the first");
    pass(&mut world, 60);
    assert_eq!(foes(&world, id).len(), 2, "and no second count");
}

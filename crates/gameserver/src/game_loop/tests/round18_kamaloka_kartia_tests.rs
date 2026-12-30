//! Round 18: Kamaloka and Kartia — Incarnation's `onOffense`, the Kartia
//! boss's minions by its parameters, Nightmare Kamaloka's re-entry notice.

use super::doppelganger_tests::{MOB, OWNER, clone_attack, world as clone_world};
use super::kartia_tests::{enter_party, in_world, monsters, set_hp};
use super::party_chambers_tests::pair;
use super::*;
use crate::game_loop::npc::doppelganger;
use crate::game_loop::testutils::story::{PLAYER, npc_here};
use data::model::components::space::NpcFollow;
use data::model::components::summons::Doppelganger;
use network::server_packets::sm_ids;

const OTHER_MOB: i32 = NPC_OID + 51;

fn hunting(world: &World, clone: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Doppelganger>(&clone)
        .and_then(|d| d.hunting)
}

fn follows(world: &World, clone: i32) -> Option<i32> {
    world
        .objects
        .get_component::<NpcFollow>(&clone)
        .map(|f| f.target_object_id)
}

/// `Incarnation.onOffense`: the summoner's blow on another monster sends its
/// Incarnations there; once that one is dead they follow the summoner again.
#[test]
fn incarnations_take_up_the_summoners_target() {
    let (mut world, ..) = clone_world();
    add_test_npc(&mut world, OTHER_MOB, 20001, "Monster", 40, 200, 0, 0);
    let clones = clone_attack(&mut world);
    assert_eq!(clones.len(), 3);
    for &c in &clones {
        assert_eq!(hunting(&world, c), None);
    }

    // On itself, nothing.
    doppelganger::on_summoner_offense(&mut world, OWNER, OWNER);
    assert!(clones.iter().all(|&c| hunting(&world, c).is_none()));

    doppelganger::on_summoner_offense(&mut world, OWNER, OTHER_MOB);
    for &c in &clones {
        assert_eq!(hunting(&world, c), Some(OTHER_MOB));
        assert_eq!(follows(&world, c), None, "no longer after the summoner");
    }

    game_loop::npc::death::npc_do_die(&mut world, OTHER_MOB, OWNER);
    advance_ticks(&mut world, 10);
    for &c in &clones {
        assert_eq!(hunting(&world, c), None);
        assert_eq!(follows(&world, c), Some(OWNER));
    }
    // The first target is still the attack task's.
    assert_eq!(
        world
            .objects
            .get_component::<Doppelganger>(&clones[0])
            .and_then(|d| d.target),
        Some(MOB)
    );
}

/// The party labyrinth's Zellaka has no `cartia_level`: it calls no one,
/// as the datapack has it (the solo one is `the_boss_calls_for_help`).
#[test]
fn the_party_boss_calls_no_one() {
    let (mut world, _rx, id) = enter_party();
    let zellaka = in_world(&world, id, 25882)[0];
    let before = monsters(&world, id);
    for fraction in [0.7, 0.45, 0.2] {
        set_hp(&mut world, zellaka, fraction);
        let hit = combat::DamageHit::default();
        combat::npc_receive_damage(&mut world, zellaka, PLAYER, 1.0, hit);
    }
    assert_eq!(monsters(&world, id), before);
}

/// Nightmare Kamaloka: a member still locked out is named to the others
/// (`broadcastToPartyMembers(member, …)`), not to himself.
#[test]
fn nightmare_kamaloka_names_the_locked_member_to_the_others() {
    const MATE: i32 = 7_902;
    let (mut world, mut rx, mut mate_rx) = pair(99);
    let kurtiz = npc_here(&mut world, 30870);
    let until = world.now_millis() + 3_600_000;
    world.instances.set_reenter_penalty(MATE, 258, until);
    drain(&mut rx);
    drain(&mut mate_rx);
    event(&mut world, kurtiz, "NightmareKamaloka", "enterInstance");
    assert_eq!(game_loop::helpers::instance_of(&world, PLAYER), 0);
    assert!(has_system_message(
        &drain(&mut rx),
        sm_ids::C1_MAY_NOT_RE_ENTER_YET
    ));
    assert!(!has_system_message(
        &drain(&mut mate_rx),
        sm_ids::C1_MAY_NOT_RE_ENTER_YET
    ));
}

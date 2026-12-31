//! Balok's prison (instance 167) and the kill that Fioren's quest (181) asks for.

use super::*;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::quests::handle_creature_see_sweep;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::game_loop::testutils::story::{
    PLAYER, RAID, appear, give_quest, npc_here, raid, strike,
};
use commons::number::ToNumber;

const SCRIPT: &str = "BalokWarzone";
const BALOK: i32 = 29218;
const WARDEN: i32 = 23123;
const INVINCIBILITY: i32 = 14190;
const KEY: i32 = 10015;
const Q181: &str = "Q00181_DevilsStrikeBackAdventOfBalok";

/// The party of seven inside, each with a key of an earlier visit.
pub(super) fn inside() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    world.command_channels.clear();
    for (i, member) in RAID[..7].iter().enumerate() {
        give_item(&mut world, *member, 95_000 + i.to_i32(), KEY, 2);
    }
    let portal = npc_here(&mut world, 33523);
    event(&mut world, portal, SCRIPT, "enterInstance");
    appear(&mut world);
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    (world, rx, id)
}

/// The minute of waiting and the two films; the party stays out of his reach.
pub(super) fn balok(world: &mut World, id: i32) -> i32 {
    set_position(world, RAID[1], (153_567, 143_200, -12_736));
    handle_creature_see_sweep(world);
    pass(world, 152);
    assert!(alive(world, id, BALOK).is_empty(), "the films are on");
    pass(world, 4);
    let balok = alive(world, id, BALOK)[0];
    world
        .objects
        .add_components(&balok, data::model::components::combat::CoreAiDisabled);
    balok
}

pub(super) fn invincible(world: &World, npc: i32) -> bool {
    has_buff(world, npc, INVINCIBILITY)
}

/// Seconds until one of the wardens can be hurt, and that one.
pub(super) fn next_warden(world: &mut World, id: i32) -> i32 {
    for _ in 0..60 {
        let come = alive(world, id, WARDEN)
            .into_iter()
            .find(|&w| !invincible(world, w));
        if let Some(come) = come {
            return come;
        }
        pass(world, 1);
    }
    panic!("no warden comes");
}

#[test]
fn balok_falls_once_his_wardens_have() {
    let (mut world, _rx, id) = inside();
    for member in &RAID[..7] {
        assert_eq!(instance_of(&world, *member), id);
        assert_eq!(item_count(&world, *member, KEY), 0, "F238: no old keys");
        give_quest(&mut world, *member, Q181, "1");
    }
    let balok = balok(&mut world, id);
    strike(&mut world, balok, 0.86);
    commons::assert_empty!(alive(&world, id, WARDEN));
    strike(&mut world, balok, 0.84);
    let wardens = alive(&world, id, WARDEN);
    assert_eq!(wardens.len(), 8);
    assert!(wardens.iter().all(|&w| invincible(&world, w)));
    assert!(!invincible(&world, balok));

    // Half gone: nothing hurts him, and blow upon blow holds nobody up.
    strike(&mut world, balok, 0.49);
    assert!(invincible(&world, balok));
    for left in (0..8).rev() {
        let mut come = None;
        for _ in 0..60 {
            strike(&mut world, balok, 0.49);
            pass(&mut world, 1);
            come = alive(&world, id, WARDEN)
                .into_iter()
                .find(|&w| !invincible(&world, w));
            if come.is_some() {
                break;
            }
        }
        npc_do_die(&mut world, come.expect("F238: a warden comes"), PLAYER);
        assert_eq!(alive(&world, id, WARDEN).len(), left);
        assert_eq!(invincible(&world, balok), left > 0);
    }

    strike(&mut world, balok, 0.24);
    assert_eq!(alive(&world, id, 19040).len(), 1, "Hell's gate");
    pass(&mut world, 3);
    assert_eq!(alive(&world, id, 29219).len(), 4, "his disciples");
    strike(&mut world, balok, 0.23);
    pass(&mut world, 3);
    assert_eq!(alive(&world, id, 29219).len(), 4, "once");

    let now = world.now_millis();
    let at = pos_of(&world, balok).unwrap();
    for member in &RAID[..7] {
        set_position(&mut world, *member, at);
    }
    npc_do_die(&mut world, balok, PLAYER);
    commons::assert_empty!(alive(&world, id, 29219));
    let back = world.instances.instance_time(PLAYER, 167, now).0;
    assert!(back.is_some(), "F238: not again today");
    for member in &RAID[..7] {
        assert_eq!(quest_cond(&world, *member, Q181), Some(2));
    }
}

#[test]
fn he_feeds_on_a_warden_who_is_let_live() {
    let (mut world, _rx, id) = inside();
    let balok = balok(&mut world, id);
    strike(&mut world, balok, 0.49);
    let warden = next_warden(&mut world, id);
    let before = health(&world, balok);
    pass(&mut world, 12);
    assert!(health(&world, balok) > before, "he drew on it");
    let others = alive(&world, id, WARDEN)
        .into_iter()
        .filter(|&w| w != warden);
    assert_eq!(others.clone().count(), 7);
    let mut others = others;
    assert!(others.all(|w| invincible(&world, w)), "F238: one at a time");
}

/// [`inside`] with everyone standing 250 units east of Balok: the
/// world, his id and where he stands.
pub(super) fn crowd_beside_balok() -> (World, UnboundedReceiver<bytes::Bytes>, i32, (i32, i32, i32))
{
    let (mut world, rx, id) = inside();
    let balok = balok(&mut world, id);
    let at = pos_of(&world, balok).unwrap();
    for member in &RAID[..7] {
        set_position(&mut world, *member, (at.0 + 250, at.1, at.2));
    }
    (world, rx, balok, at)
}

/// Balok, struck below half, starts locking the first of the party up.
pub(super) fn lock_one_up(world: &mut World, balok: i32) {
    strike(world, balok, 0.84);
    world.clear_forced_rolls();
    world.force_rolls([0; 8]);
    strike(world, balok, 0.49);
    world.clear_forced_rolls();
}

#[test]
fn whoever_he_locks_up_lands_in_a_cell() {
    let (mut world, _rx, balok, _) = crowd_beside_balok();
    let cells = [
        (154_428, 140_551),
        (155_061, 141_204),
        (155_268, 142_097),
        (154_438, 143_581),
        (152_695, 143_560),
        (151_819, 142_063),
        (152_055, 141_231),
        (153_608, 140_371),
    ];
    let in_cell = |world: &World| {
        RAID[..7]
            .iter()
            .filter(|m| pos_of(world, **m).is_some_and(|p| cells.contains(&(p.0, p.1))))
            .count()
    };
    lock_one_up(&mut world, balok);
    pass(&mut world, 3);
    assert_eq!(in_cell(&world), 0, "four seconds");
    pass(&mut world, 2);
    assert_eq!(in_cell(&world), 1, "one of them");
}

#[test]
fn a_skill_from_behind_may_break_what_protects_him() {
    for (dy, roll, holds) in [(100, 0, true), (-100, 40, true), (-100, 39, false)] {
        let (mut world, _rx, id) = inside();
        let balok = balok(&mut world, id);
        strike(&mut world, balok, 0.49);
        // Facing north, so behind him is south, with the smaller y.
        let place = world.position_mut(balok);
        place.heading = 16_565;
        let at = pos_of(&world, balok).unwrap();
        set_position(&mut world, PLAYER, (at.0, at.1 + dy, at.2));
        world.force_rolls([roll]);
        crate::game_loop::quests::notify_skill_see(
            &mut world,
            PLAYER,
            balok,
            BALOK,
            1,
            1,
            &[],
            false,
        );
        world.clear_forced_rolls();
        assert_eq!(invincible(&world, balok), holds, "{dy} {roll}");
    }
}

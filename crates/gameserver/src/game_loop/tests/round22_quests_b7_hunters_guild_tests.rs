//! Round 22, quests batch 7 (Hunters' Guild, Garden of Genesis, the Orbis
//! and Spezion story): the fixes of
//! `docs/salvation/parity-audit-2026-12-24-round22-quests-b7-hunters-guild.md`.

use super::hunters_guild_tests::{MATE, mate_on};
use super::talking_island_tests::{PLAYER, kill, npc_here, ti_world};
use super::*;
use crate::game_loop::quests;

const Q462: &str = "Q00462_StuffedAncientHeroes";
const Q466: &str = "Q00466_PlacingMySmallPower";
const Q665: &str = "Q00665_BasicTrainingForHunterGuildMember";
const Q10312: &str = "Q10312_AbandonedGodsCreature";
const MIDDLE: &str = "ItemSound.quest_middle";
const ITEMGET: &str = "ItemSound.quest_itemget";

/// The player holding `quest` at `cond`.
fn player_on(world: &mut World, quest: &str, cond: i32) {
    let quests = world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap();
    let qs = quests.0.entry(quest.to_string()).or_default();
    qs.state = model::quest::state::STARTED;
    qs.vars.insert("cond".into(), cond.to_string());
}

/// Isadora falls to the player, the quest's one roll forced to `roll`; she
/// is a boss of 665 alone, so no other script draws before it.
fn isadora_falls(world: &mut World, roll: i32) {
    const ISADORA: i32 = 25877;
    let boss = npc_here(world, ISADORA);
    world.force_rolls([roll]);
    quests::dispatch::notify_kill(world, PLAYER, boss, ISADORA, false);
    world.clear_forced_rolls();
}

fn sounds(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<String> {
    sound_names(&drain(rx))
}

/// 665: one draw over the whole party's hunters, of both missions. The
/// player on the basic mission is drawn three times over, the mate on the
/// intermediate one once, and the fourth lot goes to the mate. Drawing the
/// basic mission's hunters first gave the mate nothing while the player
/// still hunted.
#[test]
fn q665_one_draw_over_both_missions() {
    let (mut world, _rx) = ti_world(85);
    player_on(&mut world, Q665, 2);
    mate_on(&mut world, Q665, 3, 100);
    isadora_falls(&mut world, 3);
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(2), "not drawn");
    assert_eq!(quest_var_int(&world, MATE, Q665, "AncientGhosts"), 1);
    assert_eq!(quest_cond(&world, MATE, Q665), Some(3), "one of two");
    isadora_falls(&mut world, 0);
    assert_eq!(
        quest_cond(&world, PLAYER, Q665),
        Some(4),
        "the killer's lot"
    );
}

/// 665: a hunter out of `AltPartyRange` is not drawn; the lot falls to one
/// who stands by.
#[test]
fn q665_draws_only_hunters_in_range() {
    let (mut world, _rx) = ti_world(85);
    player_on(&mut world, Q665, 2);
    mate_on(&mut world, Q665, 3, 5000);
    isadora_falls(&mut world, 2);
    assert_eq!(quest_var_int(&world, MATE, Q665, "AncientGhosts"), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(4));
}

/// 10312: Java credits the party with Apherus wherever its members are; a
/// member out of `AltPartyRange` is not credited.
#[test]
fn q10312_apherus_counts_for_the_party_in_range() {
    let (mut world, _rx) = ti_world(90);
    player_on(&mut world, Q10312, 1);
    mate_on(&mut world, Q10312, 1, 5000);
    kill(&mut world, 25775);
    assert_eq!(quest_cond(&world, PLAYER, Q10312), Some(2));
    assert_eq!(quest_cond(&world, MATE, Q10312), Some(1), "too far");
}

/// 462: the first champion moves on with the sound, the second to the tenth
/// in silence, and only those past ten play the item sound.
#[test]
fn q462_champions_two_to_ten_are_silent() {
    let (mut world, mut rx) = ti_world(95);
    player_on(&mut world, Q462, 1);
    drain(&mut rx);
    kill(&mut world, 25760);
    assert!(sounds(&mut rx).iter().any(|s| s == MIDDLE));
    for _ in 2..=10 {
        kill(&mut world, 25760);
        let heard = sounds(&mut rx);
        assert!(
            !heard.iter().any(|s| s == MIDDLE || s == ITEMGET),
            "{heard:?}"
        );
    }
    assert_eq!(quest_cond(&world, PLAYER, Q462), Some(3));
    kill(&mut world, 25760);
    assert!(sounds(&mut rx).iter().any(|s| s == ITEMGET));
    assert_eq!(quest_var_int(&world, PLAYER, Q462, "KillCount"), 11);
}

/// 466: the five tonics move the quest on to cond 5 without a sound (Java's
/// `setCond(5)`).
#[test]
fn q466_the_tonics_move_on_quietly() {
    let (mut world, mut rx) = ti_world(90);
    let noeti = npc_here(&mut world, 32895);
    player_on(&mut world, Q466, 4);
    {
        let script = world.quests.by_name(Q466).expect("registered").clone();
        let mut ctx = quests::QuestCtx::outside_event(&mut world, 1, PLAYER, script);
        ctx.give_items(17596, 5);
    }
    drain(&mut rx);
    talk(&mut world, noeti, Q466);
    assert_eq!(quest_cond(&world, PLAYER, Q466), Some(5));
    assert!(!sounds(&mut rx).iter().any(|s| s == MIDDLE));
}

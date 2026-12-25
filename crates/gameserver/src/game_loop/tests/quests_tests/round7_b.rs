//! Round 7 of the parity audit, quests batch 2: levels 76–84
//! (docs/salvation/parity-audit-2026-12-23-round7-quests-b.md).

use super::super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::super::tauti_tests::give_quest;
use super::*;
use crate::game_loop::space::position::set_position;
use network::server_packets::quest_sounds;

const A_Q764: &str = "Q00764_WeakeningTheVarkaSilenosForces";

/// 764 and 765 after the daily reset: F201 offers the quest on the first
/// talk, where Java showed the no-quest page and read the start conditions
/// on the next one; a player who has left the level band since is turned
/// away with the level page, not offered a quest the start button refuses.
#[test]
fn a_weakening_forces_offer_after_the_reset_checks_the_level() {
    let (mut world, mut rx) = ti_world(76);
    set_level_race_class(&mut world, PLAYER, 76, 0, 88);
    let hansen = npc_here(&mut world, 33853);
    talk(&mut world, hansen, A_Q764);
    event(&mut world, hansen, A_Q764, "33853-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, A_Q764), Some(1));
    give_item(&mut world, PLAYER, 0x3667_4000, 36674, 50);
    event(&mut world, hansen, A_Q764, "33853-06a.html");
    assert!(quest_completed(&world, PLAYER, A_Q764));
    // The day is over.
    world
        .objects
        .get_component_mut::<data::model::components::social::Quests>(&PLAYER)
        .unwrap()
        .0
        .get_mut(A_Q764)
        .unwrap()
        .vars
        .insert(data::model::quest::RESTART_VAR.into(), "0".into());

    set_level_race_class(&mut world, PLAYER, 81, 0, 88);
    drain(&mut rx);
    talk(&mut world, hansen, A_Q764);
    let html = any_html(&mut rx);
    assert!(
        html.contains("strong enough to take on this task"),
        "the level page: {html}"
    );
    assert!(!html.contains("33853-02.htm"), "not offered");

    set_level_race_class(&mut world, PLAYER, 76, 0, 88);
    drain(&mut rx);
    talk(&mut world, hansen, A_Q764);
    assert!(
        any_html(&mut rx).contains("33853-02.htm"),
        "back in the band"
    );
}

const B_Q10501: &str = "Q10501_ZakenEmbroideredSoulCloak";
const B_ZAKEN: i32 = 29181;
const B_ZAKENS_SOUL_FRAGMENT: i32 = 21722;

/// The soul cloaks count Zaken's (Freya's, Halisha's) death in range without
/// the height, as Java's `checkIfInRange(ALT_PARTY_RANGE, npc, player,
/// false)`: two thousand above the boss still collects, fifteen hundred and
/// fifty to the side does not.
#[test]
fn soul_cloak_fragments_ignore_height() {
    let (mut world, _rx) = ti_world(80);
    world.cfg.character.alt_party_range = 1500;
    give_quest(&mut world, PLAYER, B_Q10501, "1");

    // The boss stands 50 east of SPOT; the player 1550 west of it.
    set_position(&mut world, PLAYER, (SPOT.0 - 1_500, SPOT.1, SPOT.2));
    world.force_rolls([0; 1000]);
    let zaken = npc_here(&mut world, B_ZAKEN);
    crate::game_loop::npc::death::npc_do_die(&mut world, zaken, PLAYER);
    world.clear_forced_rolls();
    assert_eq!(
        item_count(&world, PLAYER, B_ZAKENS_SOUL_FRAGMENT),
        0,
        "out of range on the ground"
    );

    // Straight above: out of reach in 3D, in reach in 2D.
    set_position(&mut world, PLAYER, (SPOT.0, SPOT.1, SPOT.2 + 2_000));
    world.force_rolls([0; 1000]);
    let zaken = npc_here(&mut world, B_ZAKEN);
    crate::game_loop::npc::death::npc_do_die(&mut world, zaken, PLAYER);
    world.clear_forced_rolls();
    assert!(
        item_count(&world, PLAYER, B_ZAKENS_SOUL_FRAGMENT) > 0,
        "the height is not counted"
    );
}

const C_Q10370: &str = "Q10370_MenacingTimes";
const C_Q10371: &str = "Q10371_GraspThyPower";
const C_Q10372: &str = "Q10372_PurgatoryVolvere";
const C_Q901: &str = "Q00901_HowLavasaurusesAreMade";
const C_GERKENSHTEIN: i32 = 33648;
const C_FLAGS: &str = "__compltdStateFlags";

/// Gerkenshtein's step in 10370 and his report in 10372 go from cond 2 to 3
/// through 0, as Java's `setCond(0); setCond(3, true)`: the step flags are
/// stored (steps 1 and 3, step 2 skipped).
#[test]
fn q10370_and_q10372_gerkenshtein_steps_go_through_cond_zero() {
    for (quest, page) in [(C_Q10370, "33648-02.html"), (C_Q10372, "33648-07.html")] {
        let (mut world, _rx) = ti_world(78);
        world.data.root = data::DIST_GAME.to_string();
        give_quest(&mut world, PLAYER, quest, "2");
        let gerkenshtein = npc_here(&mut world, C_GERKENSHTEIN);
        event(&mut world, gerkenshtein, quest, page);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(3), "{quest}");
        assert_eq!(
            quest_var_int(&world, PLAYER, quest, C_FLAGS),
            0x8000_0005u32 as i32,
            "{quest}"
        );
    }
}

/// 10371 gives the count to a party member, and Java's `playSound(killer, …)`
/// plays the item sound to the killer, not to the member.
#[test]
fn q10371_count_sound_goes_to_the_killer() {
    const MEMBER: i32 = 7402;
    let (mut world, mut rx) = ti_world(78);
    let mut rx2 = ingame_player(&mut world, 2, MEMBER, SPOT.0, SPOT.1, SPOT.2);
    set_level(&mut world, MEMBER, 78);
    give_quest(&mut world, MEMBER, C_Q10371, "1");
    make_party(&mut world, &[PLAYER, MEMBER], LootRule::FindersKeepers);
    let mob = npc_here(&mut world, 23181); // Succubus Soldier
    drain(&mut rx);
    drain(&mut rx2);
    // The killer holds no quest: the member is the only candidate.
    crate::game_loop::npc::death::npc_do_die(&mut world, mob, PLAYER);
    assert_eq!(quest_var_int(&world, MEMBER, C_Q10371, "23181"), 1);
    assert!(
        sound_names(&drain(&mut rx))
            .iter()
            .any(|s| s == quest_sounds::ITEMGET),
        "the killer hears the count"
    );
    assert!(
        !sound_names(&drain(&mut rx2))
            .iter()
            .any(|s| s == quest_sounds::ITEMGET),
        "the member does not"
    );
}

/// 901 moves to cond 2 with the last of the forty fragments: Java waited for
/// one kill more.
#[test]
fn q901_last_fragment_closes_the_count() {
    let (mut world, _rx) = ti_world(78);
    give_quest(&mut world, PLAYER, C_Q901, "1");
    give_item(&mut world, PLAYER, 0x0901_0001, 21909, 10); // stone
    give_item(&mut world, PLAYER, 0x0901_0002, 21910, 10); // head
    give_item(&mut world, PLAYER, 0x0901_0003, 21911, 10); // body
    give_item(&mut world, PLAYER, 0x0901_0004, 21912, 9); // horn
    let mob = npc_here(&mut world, 18802); // Lavasaurus Elderly
    crate::game_loop::npc::death::npc_do_die(&mut world, mob, PLAYER);
    assert_eq!(item_count(&world, PLAYER, 21912), 10);
    assert_eq!(quest_cond(&world, PLAYER, C_Q901), Some(2));
}

/// 488's Adventurer at cond 2 says "The hero returns!" (32327-06), as 476,
/// 485 and 489 do: Java's script sends the cond 1 reminder (32327-05)
/// there, and its 32327-06 is never shown.
#[test]
fn q488_adventurer_greets_the_returning_hunter_at_cond_2() {
    let (mut world, mut rx) = ti_world(76);
    world.data.root = data::DIST_GAME.to_string();
    give_quest(&mut world, PLAYER, "Q00488_WondersOfCaring", "2");
    let adventurer = npc_here(&mut world, 32327);
    drain(&mut rx);
    talk(&mut world, adventurer, "Q00488_WondersOfCaring");
    let html = any_html(&mut rx);
    assert!(html.contains("The hero returns!"), "{html}");
}

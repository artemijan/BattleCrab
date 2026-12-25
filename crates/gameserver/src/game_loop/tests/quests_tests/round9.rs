//! Round 9 of the parity audit, quests batch 4: Seven Signs, Rafforty's line
//! to Freya, Beast Farm
//! (docs/salvation/parity-audit-2026-12-23-round9-quests.md).

use super::super::freya_line_tests::{beside, inner, stand_by};
use super::super::level_81_tests::created;
use super::super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::super::tauti_tests::give_quest;
use super::*;

// 192–198: Seven Signs.

const A_Q00192: &str = "Q00192_SevenSignsSeriesOfDoubt";
const A_Q00193: &str = "Q00193_SevenSignsDyingMessage";
const A_Q00194: &str = "Q00194_SevenSignsMammonsContract";
const A_Q00197: &str = "Q00197_SevenSignsTheSacredBookOfSeal";
const A_Q00198: &str = "Q00198_SevenSignsEmbryo";

/// The hate `monster` holds for the player.
fn a_hate_on_player(world: &World, monster: i32) -> f64 {
    world
        .objects
        .get_component::<data::model::npc::AggroList>(&monster)
        .and_then(|list| list.0.get(&PLAYER))
        .map_or(0.0, |entry| entry.hate)
}

/// 192: under level 79 the Unidentified Body (a start NPC) answers its own
/// requirement page, not Croop's "Off with ye"; Croop still answers his.
#[test]
fn a_q00192_body_refuses_with_its_own_page() {
    let (mut world, mut rx) = ti_world(78);
    world.data.root = data::DIST_GAME.to_string();
    let body = npc_here(&mut world, 32568);
    drain(&mut rx);
    talk(&mut world, body, A_Q00192);
    let html = any_html(&mut rx);
    assert!(html.contains("Unidentifiable Body"), "{html}");
    assert!(!html.contains("Off with ye"), "{html}");

    let croop = npc_here(&mut world, 30676);
    talk(&mut world, croop, A_Q00192);
    assert!(any_html(&mut rx).contains("Off with ye"));
}

/// 193: Cain's fight puts Java's 999 hate on the player, once (the port
/// added 999 and then `addAttackPlayerDesire`'s 999 on top).
#[test]
fn a_q00193_evil_thoughts_hate_the_player_999() {
    let (mut world, _rx) = ti_world(80);
    give_quest(&mut world, PLAYER, A_Q00193, "4");
    let cain = npc_here(&mut world, 32569);
    world.force_rolls([0]); // the first heal in 30 s
    event(&mut world, cain, A_Q00193, "fight");
    let monsters = living(&world, 27343);
    assert_eq!(monsters.len(), 1, "one Shilen's Evil Thoughts");
    assert_eq!(a_hate_on_player(&world, monsters[0]), 999.0);
}

/// 194: Colin's buttons, sent by hand at Sir Gustav, neither cast a
/// disguise nor move the step; at Colin they do.
#[test]
fn a_q00194_colins_buttons_only_at_colin() {
    let (mut world, _rx) = ti_world(80);
    give_quest(&mut world, PLAYER, A_Q00194, "3");
    give_item(&mut world, PLAYER, 990_194, 13818, 1); // Athebaldt's Introduction
    let gustav = npc_here(&mut world, 30760);
    event(&mut world, gustav, A_Q00194, "32571-05.html");
    assert_eq!(quest_cond(&world, PLAYER, A_Q00194), Some(3));
    assert_eq!(item_count(&world, PLAYER, 13818), 1, "introduction kept");

    let colin = npc_here(&mut world, 32571);
    event(&mut world, colin, A_Q00194, "32571-05.html");
    assert_eq!(quest_cond(&world, PLAYER, A_Q00194), Some(4));
    assert_eq!(item_count(&world, PLAYER, 13818), 0, "introduction taken");
}

/// 197: Lawrence's fight button shows his cry (`32595-04.html`, which
/// Java forgot to return) and calls one monster with 999 hate; pressed
/// again while it lives, it shows his busy page and calls no second one.
#[test]
fn a_q00197_lawrence_fight_shows_his_page() {
    let (mut world, mut rx) = ti_world(80);
    world.data.root = data::DIST_GAME.to_string();
    give_quest(&mut world, PLAYER, A_Q00197, "3");
    let lawrence = npc_here(&mut world, 32595);
    drain(&mut rx);
    event(&mut world, lawrence, A_Q00197, "32595-04.html");
    let html = any_html(&mut rx);
    assert!(html.contains("The Book of Seals?! A myth!"), "{html}");
    let monsters = living(&world, 27396);
    assert_eq!(monsters.len(), 1, "one Shilen's Evil Thoughts");
    assert_eq!(a_hate_on_player(&world, monsters[0]), 999.0);

    event(&mut world, lawrence, A_Q00197, "32595-04.html");
    let html = any_html(&mut rx);
    assert!(html.contains("otherwise engaged"), "{html}");
    assert_eq!(living(&world, 27396).len(), 1, "no second monster");
}

/// 198: Franz's last button, sent by hand at Wood, does not take the
/// sculpture or finish the step; at Franz it does.
#[test]
fn a_q00198_franz_buttons_only_at_franz() {
    let (mut world, _rx) = ti_world(80);
    give_quest(&mut world, PLAYER, A_Q00198, "2");
    give_item(&mut world, PLAYER, 990_198, 14355, 1); // Sculpture of Doubt
    let wood = npc_here(&mut world, 32593);
    event(&mut world, wood, A_Q00198, "32597-11.html");
    assert_eq!(quest_cond(&world, PLAYER, A_Q00198), Some(2));
    assert_eq!(item_count(&world, PLAYER, 14355), 1, "sculpture kept");

    let franz = npc_here(&mut world, 32597);
    event(&mut world, franz, A_Q00198, "32597-11.html");
    assert_eq!(quest_cond(&world, PLAYER, A_Q00198), Some(3));
    assert_eq!(item_count(&world, PLAYER, 14355), 0, "sculpture taken");
}

// 10292–10296, 10418: the Library, the Monastery, Solina's tomb; Zaken.

const B_Q10292: &str = "Q10292_SevenSignsGirlOfDoubt";
const B_Q10293: &str = "Q10293_SevenSignsForbiddenBookOfTheElmoreAdenKingdom";
const B_Q10294: &str = "Q10294_SevenSignsToTheMonasteryOfSilence";
const B_Q10295: &str = "Q10295_SevenSignsSolinasTomb";
const B_Q10296: &str = "Q10296_SevenSignsOneWhoSeeksThePowerOfTheSeal";
const B_Q10418: &str = "Q10418_TheImmortalPirateKing";
const B_HARDIN: i32 = 30832;
const B_WOOD: i32 = 32593;
const B_FRANZ: i32 = 32597;
const B_ELCADIA: i32 = 32784;
const B_ERIS: i32 = 32792;
const B_SOLINA: i32 = 32793;

/// A button pressed by hand at the wrong NPC does nothing; at the NPC whose
/// page carries it, it moves the quest.
fn b_only_at(world: &mut World, quest: &str, cond: &str, wrong: i32, right: i32, button: &str) {
    give_quest(world, PLAYER, quest, cond);
    let from: i32 = cond.parse().unwrap();
    let npc = npc_here(world, wrong);
    event(world, npc, quest, button);
    assert_eq!(
        quest_cond(world, PLAYER, quest),
        Some(from),
        "{quest} {button} at {wrong}"
    );
    let npc = npc_here(world, right);
    event(world, npc, quest, button);
    assert_eq!(
        quest_cond(world, PLAYER, quest),
        Some(from + 1),
        "{quest} {button} at {right}"
    );
}

/// 10292, 10293, 10294, 10296: Java takes a step button at any NPC; the
/// port only at the NPC whose page carries it.
#[test]
fn b_seven_signs_step_buttons_only_at_their_npc() {
    let (mut world, _rx) = ti_world(81);
    // (quest, cond, a wrong NPC, the right NPC, button)
    let steps = [
        (B_Q10292, "1", B_HARDIN, B_FRANZ, "32597-07.html"),
        (B_Q10292, "2", B_HARDIN, B_ELCADIA, "32784-03.html"),
        (B_Q10292, "6", B_HARDIN, B_ELCADIA, "32784-14.html"),
        (B_Q10292, "7", B_WOOD, B_HARDIN, "30832-02.html"),
        (B_Q10293, "1", B_HARDIN, 32861, "32861-04.html"),
        (B_Q10293, "3", B_HARDIN, 32861, "32861-08.html"),
        (B_Q10293, "4", B_HARDIN, 32785, "32785-07.html"),
        (B_Q10293, "5", B_HARDIN, 32861, "32861-11.html"),
        (B_Q10294, "1", B_HARDIN, B_ERIS, "32792-03.html"),
        (B_Q10296, "3", B_HARDIN, B_ELCADIA, "32784-03.html"),
        (B_Q10296, "4", B_WOOD, B_HARDIN, "30832-03.html"),
    ];
    for (quest, cond, wrong, right, button) in steps {
        b_only_at(&mut world, quest, cond, wrong, right, button);
    }
}

/// 10292: Elcadia's mark button takes the ten marks only at Elcadia.
#[test]
fn b_q10292_marks_go_only_to_elcadia() {
    const MARK: i32 = 17226;
    let (mut world, _rx) = ti_world(81);
    give_quest(&mut world, PLAYER, B_Q10292, "4");
    give_item(&mut world, PLAYER, 900_001, MARK, 10);
    let hardin = npc_here(&mut world, B_HARDIN);
    event(&mut world, hardin, B_Q10292, "32784-08.html");
    assert_eq!(item_count(&world, PLAYER, MARK), 10);
    assert_eq!(quest_cond(&world, PLAYER, B_Q10292), Some(4));
    let elcadia = npc_here(&mut world, B_ELCADIA);
    event(&mut world, elcadia, B_Q10292, "32784-08.html");
    assert_eq!(item_count(&world, PLAYER, MARK), 0);
    assert_eq!(quest_cond(&world, PLAYER, B_Q10292), Some(5));
}

/// 10293: Solina's biography comes only from the first pile of books.
#[test]
fn b_q10293_biography_only_from_the_pile() {
    const BIOGRAPHY: i32 = 17213;
    let (mut world, _rx) = ti_world(81);
    give_quest(&mut world, PLAYER, B_Q10293, "6");
    let sophia = npc_here(&mut world, 32861);
    event(&mut world, sophia, B_Q10293, "32809-02.html");
    assert_eq!(item_count(&world, PLAYER, BIOGRAPHY), 0);
    assert_eq!(quest_cond(&world, PLAYER, B_Q10293), Some(6));
    let pile = npc_here(&mut world, 32809);
    event(&mut world, pile, B_Q10293, "32809-02.html");
    assert_eq!(item_count(&world, PLAYER, BIOGRAPHY), 1);
    assert_eq!(quest_cond(&world, PLAYER, B_Q10293), Some(7));
}

/// 10296: Franz's reward button pays only at Franz.
#[test]
fn b_q10296_franz_pays_only_at_franz() {
    const CERTIFICATE: i32 = 17265;
    let (mut world, _rx) = ti_world(81);
    give_quest(&mut world, PLAYER, B_Q10296, "5");
    let wood = npc_here(&mut world, B_WOOD);
    event(&mut world, wood, B_Q10296, "32597-03.html");
    assert_eq!(item_count(&world, PLAYER, CERTIFICATE), 0);
    assert_eq!(quest_cond(&world, PLAYER, B_Q10296), Some(5));
    let franz = npc_here(&mut world, B_FRANZ);
    event(&mut world, franz, B_Q10296, "32597-03.html");
    assert_eq!(item_count(&world, PLAYER, CERTIFICATE), 1);
    assert!(quest_completed(&world, PLAYER, B_Q10296));
}

/// 10418: the reward button pays only at Jeronin.
#[test]
fn b_q10418_jeronin_pays_only_at_jeronin() {
    let (mut world, _rx) = ti_world(83);
    give_quest(&mut world, PLAYER, B_Q10418, "2");
    let hardin = npc_here(&mut world, B_HARDIN);
    event(&mut world, hardin, B_Q10418, "30121-07.html");
    assert_eq!(item_count(&world, PLAYER, 57), 0);
    assert_eq!(quest_cond(&world, PLAYER, B_Q10418), Some(2));
    let jeronin = npc_here(&mut world, 30121);
    event(&mut world, jeronin, B_Q10418, "30121-07.html");
    assert_eq!(item_count(&world, PLAYER, 57), 359064);
    assert!(quest_completed(&world, PLAYER, B_Q10418));
}

/// The player in a monastery of their own (Odd Globe), on 10295 at `cond`.
fn b_in_monastery(cond: &str) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = ti_world(81);
    world.data.root = data::DIST_GAME.to_string();
    give_quest(&mut world, PLAYER, B_Q10295, cond);
    let globe = beside(&mut world, 32815);
    talk(&mut world, globe, "SSQMonasteryOfSilence");
    (world, rx)
}

/// 10295: an altar's relic comes with Java's item sound and its page; a
/// second press gives nothing and says nothing.
#[test]
fn b_q10295_altar_relic_comes_once_with_its_sound() {
    const STAFF_RELIC: i32 = 17231;
    let (mut world, mut rx) = b_in_monastery("1");
    let altar = inner(&world, 32857)[0];
    stand_by(&mut world, altar);
    drain(&mut rx);
    event(&mut world, altar, B_Q10295, "32857-02.html");
    let out = drain(&mut rx);
    assert_eq!(item_count(&world, PLAYER, STAFF_RELIC), 1);
    assert!(
        sound_names(&out)
            .iter()
            .any(|s| s == "ItemSound.quest_itemget")
    );
    assert!(out.iter().any(|p| decode_any_html(p).is_some()), "the page");

    event(&mut world, altar, B_Q10295, "32857-02.html");
    let out = drain(&mut rx);
    assert_eq!(item_count(&world, PLAYER, STAFF_RELIC), 1);
    assert!(sound_names(&out).is_empty(), "no sound");
    assert!(!out.iter().any(|p| decode_any_html(p).is_some()), "no page");
}

/// 10295: Solina's two step buttons, sent by hand at Eris, do nothing; at
/// Solina they move the quest.
#[test]
fn b_q10295_solinas_buttons_only_at_solina() {
    let (mut world, _rx) = b_in_monastery("1");
    world
        .objects
        .get_component_mut::<data::model::components::social::Quests>(&PLAYER)
        .unwrap()
        .0
        .get_mut(B_Q10295)
        .unwrap()
        .vars
        .insert("progress".into(), "3".into());
    let eris = inner(&world, B_ERIS)[0];
    let solina = inner(&world, B_SOLINA)[0];
    for (button, from) in [("32793-04.html", 1), ("32793-08.html", 2)] {
        stand_by(&mut world, eris);
        event(&mut world, eris, B_Q10295, button);
        assert_eq!(
            quest_cond(&world, PLAYER, B_Q10295),
            Some(from),
            "{button} at Eris"
        );
        stand_by(&mut world, solina);
        event(&mut world, solina, B_Q10295, button);
        assert_eq!(
            quest_cond(&world, PLAYER, B_Q10295),
            Some(from + 1),
            "{button} at Solina"
        );
    }
}

// 10283–10289: Rafforty's line to Freya.

const C_RAFFORTY: i32 = 32020;
const C_JINIA: i32 = 32760;
const C_KEGOR: i32 = 32761;
const C_SIRRA: i32 = 32762;
const C_Q10284: &str = "Q10284_AcquisitionOfDivineSword";
const C_Q10285: &str = "Q10285_MeetingSirra";
const C_Q10286: &str = "Q10286_ReunionWithSirra";
const C_Q10287: &str = "Q10287_StoryOfThoseLeft";
const C_Q10288: &str = "Q10288_SecretMission";

/// Sets `var` of the player's `quest` (made by `give_quest`).
fn c_quest_var(world: &mut World, quest: &str, var: &str, value: &str) {
    world
        .objects
        .get_component_mut::<data::model::components::social::Quests>(&PLAYER)
        .unwrap()
        .0
        .get_mut(quest)
        .unwrap()
        .vars
        .insert(var.into(), value.into());
}

/// The quest at `cond`, in the hideout talk (memo state 1).
fn c_hideout_world(quest: &str, cond: &str) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = ti_world(82);
    give_quest(&mut world, PLAYER, quest, cond);
    c_quest_var(&mut world, quest, "memoState", "1");
    (world, rx)
}

/// 10284: Jinia's story and farewell buttons, sent by hand at Rafforty, do
/// nothing; at Jinia they tell the story and end the hideout step.
#[test]
fn c_q10284_jinias_buttons_only_at_jinia() {
    let (mut world, _rx) = c_hideout_world(C_Q10284, "2");
    c_quest_var(&mut world, C_Q10284, "ex2", "1");
    c_quest_var(&mut world, C_Q10284, "ex3", "1");
    let rafforty = npc_here(&mut world, C_RAFFORTY);
    let jinia = npc_here(&mut world, C_JINIA);

    event(&mut world, rafforty, C_Q10284, "32760-02c.html");
    assert_eq!(
        quest_var_int(&world, PLAYER, C_Q10284, "ex1"),
        0,
        "not told"
    );
    event(&mut world, jinia, C_Q10284, "32760-02c.html");
    assert_eq!(quest_var_int(&world, PLAYER, C_Q10284, "ex1"), 1);

    event(&mut world, rafforty, C_Q10284, "32760-07.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10284), Some(2));
    event(&mut world, jinia, C_Q10284, "32760-07.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10284), Some(3));
}

/// 10285: each hideout step moves only at the NPC whose page carries it;
/// Jinia's call for Sirra at Rafforty brings no Sirra into the open world.
#[test]
fn c_q10285_hideout_steps_only_at_their_npc() {
    let (mut world, _rx) = c_hideout_world(C_Q10285, "2");
    let rafforty = npc_here(&mut world, C_RAFFORTY);
    let jinia = npc_here(&mut world, C_JINIA);
    let kegor = npc_here(&mut world, C_KEGOR);

    event(&mut world, rafforty, C_Q10285, "32760-02.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10285), Some(2));
    event(&mut world, jinia, C_Q10285, "32760-02.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10285), Some(3));

    event(&mut world, jinia, C_Q10285, "32761-02.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10285), Some(3), "Kegor's");
    event(&mut world, kegor, C_Q10285, "32761-02.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10285), Some(4));

    event(&mut world, rafforty, C_Q10285, "32760-06.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10285), Some(4));
    assert!(npcs_of(&mut world, C_SIRRA).is_empty(), "no stray Sirra");
    event(&mut world, jinia, C_Q10285, "32760-06.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10285), Some(5));
    assert_eq!(npcs_of(&mut world, C_SIRRA).len(), 1);
}

/// 10285: "Leave the Hall" shows Jinia's farewell page, at Jinia only.
#[test]
fn c_q10285_leave_the_hall_shows_the_farewell() {
    let (mut world, mut rx) = ti_world(82);
    world.data.root = data::DIST_GAME.to_string();
    give_quest(&mut world, PLAYER, C_Q10285, "7");
    c_quest_var(&mut world, C_Q10285, "memoState", "2");
    let rafforty = npc_here(&mut world, C_RAFFORTY);
    let jinia = npc_here(&mut world, C_JINIA);
    drain(&mut rx);
    event(&mut world, rafforty, C_Q10285, "32760-14.html");
    assert_eq!(any_html(&mut rx), "", "not at Rafforty");
    event(&mut world, jinia, C_Q10285, "32760-14.html");
    assert!(any_html(&mut rx).contains("Good luck to you!"));
}

/// 10286: Sirra's call, her cores and the hideout's end move only at the NPC
/// whose page carries them.
#[test]
fn c_q10286_hideout_steps_only_at_their_npc() {
    let (mut world, _rx) = c_hideout_world(C_Q10286, "2");
    let rafforty = npc_here(&mut world, C_RAFFORTY);
    let jinia = npc_here(&mut world, C_JINIA);

    event(&mut world, rafforty, C_Q10286, "32760-05.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10286), Some(2));
    assert!(npcs_of(&mut world, C_SIRRA).is_empty(), "no stray Sirra");
    event(&mut world, jinia, C_Q10286, "32760-05.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10286), Some(3));

    let sirra = npc_here(&mut world, C_SIRRA);
    event(&mut world, jinia, C_Q10286, "32762-04.html");
    assert_eq!(item_count(&world, PLAYER, 15470), 0, "no cores at Jinia");
    event(&mut world, sirra, C_Q10286, "32762-04.html");
    assert_eq!(item_count(&world, PLAYER, 15470), 5);
    assert_eq!(quest_cond(&world, PLAYER, C_Q10286), Some(4));

    event(&mut world, sirra, C_Q10286, "32760-07.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10286), Some(4));
    event(&mut world, jinia, C_Q10286, "32760-07.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10286), Some(5));
}

/// 10287: Jinia's and Kegor's steps move only at them.
#[test]
fn c_q10287_hideout_steps_only_at_their_npc() {
    let (mut world, _rx) = c_hideout_world(C_Q10287, "2");
    let jinia = npc_here(&mut world, C_JINIA);
    let kegor = npc_here(&mut world, C_KEGOR);

    event(&mut world, kegor, C_Q10287, "32760-03.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10287), Some(2));
    event(&mut world, jinia, C_Q10287, "32760-03.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10287), Some(3));

    event(&mut world, jinia, C_Q10287, "32761-03.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10287), Some(3));
    event(&mut world, kegor, C_Q10287, "32761-03.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10287), Some(4));
}

/// 10288: Aquilani's step and Greymore's pay work only at them.
#[test]
fn c_q10288_letter_buttons_only_at_their_npc() {
    let (mut world, _rx) = ti_world(82);
    give_quest(&mut world, PLAYER, C_Q10288, "1");
    give_item(&mut world, PLAYER, 9_000_001, 15529, 1); // the letter
    let dominic = npc_here(&mut world, 31350);
    let aquilani = npc_here(&mut world, 32780);
    let greymore = npc_here(&mut world, 32757);

    event(&mut world, dominic, C_Q10288, "32780-03.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10288), Some(1));
    event(&mut world, aquilani, C_Q10288, "32780-03.html");
    assert_eq!(quest_cond(&world, PLAYER, C_Q10288), Some(2));

    event(&mut world, aquilani, C_Q10288, "32757-03.html");
    assert!(!quest_completed(&world, PLAYER, C_Q10288));
    assert_eq!(item_count(&world, PLAYER, 57), 0, "no pay at Aquilani");
    event(&mut world, greymore, C_Q10288, "32757-03.html");
    assert!(quest_completed(&world, PLAYER, C_Q10288));
    assert_eq!(item_count(&world, PLAYER, 57), 106_583);
}

// 237–240, 254, 278, 452–464: Beast Farm, Legendary Tales, the 84 dailies.

const D_Q452: &str = "Q00452_FindingtheLostSoldiers";
const D_Q455: &str = "Q00455_WingsOfSand";
const D_Q457: &str = "Q00457_LostAndFound";
/// An NPC none of these quests talks through.
const D_BELKADHI: i32 = 30485;

/// 237, 238, 239, 254, 278, 464: a button that moves the quest or pays,
/// sent by hand at another NPC, does nothing; at its own NPC it does.
#[test]
fn d_buttons_answer_only_at_their_npc() {
    // (quest, cond, an item the step needs, the button, its NPC)
    let buttons: [(&str, &str, Option<(i32, i64)>, &str, i32); 6] = [
        ("Q00237_WindsOfChange", "1", None, "30969-05.html", 30969),
        (
            "Q00238_SuccessFailureOfBusiness",
            "2",
            Some((14867, 10)),
            "32641-06.html",
            32641,
        ),
        (
            "Q00239_WontYouJoinUs",
            "2",
            Some((14869, 10)),
            "32643-07.html",
            32643,
        ),
        (
            "Q00254_LegendaryTales",
            "2",
            Some((17249, 7)),
            "13457",
            30754,
        ),
        (
            "Q00278_HomeSecurity",
            "2",
            Some((15531, 300)),
            "31537-07.html",
            31537,
        ),
        ("Q00464_Oath", "1", Some((15538, 1)), "32596-04.html", 32596),
    ];
    for (quest, cond, item, button, npc_id) in buttons {
        let (mut world, _rx) = ti_world(85);
        give_quest(&mut world, PLAYER, quest, cond);
        if let Some((item_id, count)) = item {
            give_item(&mut world, PLAYER, 9_100_001, item_id, count);
        }
        let before = (
            quest_state(&world, PLAYER, quest),
            quest_cond(&world, PLAYER, quest),
        );
        let stranger = npc_here(&mut world, D_BELKADHI);
        event(&mut world, stranger, quest, button);
        assert_eq!(
            (
                quest_state(&world, PLAYER, quest),
                quest_cond(&world, PLAYER, quest)
            ),
            before,
            "{quest}: nothing at another NPC"
        );

        let own = npc_here(&mut world, npc_id);
        world.force_rolls([0]); // 278's and 464's draw
        event(&mut world, own, quest, button);
        world.clear_forced_rolls();
        assert_ne!(
            (
                quest_state(&world, PLAYER, quest),
                quest_cond(&world, PLAYER, quest)
            ),
            before,
            "{quest}: the step at its NPC"
        );
    }
}

/// 240 and 455: the start button, sent by hand at another NPC, does not
/// start the quest; at the quest's NPC it does.
#[test]
fn d_start_buttons_answer_only_at_their_npc() {
    // (quest, the button, its NPC)
    let starts = [
        ("Q00240_ImTheOnlyOneYouCanTrust", "32640-3.htm", 32640),
        ("Q00455_WingsOfSand", "32864-05.htm", 32864),
    ];
    for (quest, button, npc_id) in starts {
        let (mut world, _rx) = ti_world(85);
        created(&mut world, quest);
        let stranger = npc_here(&mut world, D_BELKADHI);
        event(&mut world, stranger, quest, button);
        assert!(
            !quest_started(&world, PLAYER, quest),
            "{quest}: not at another NPC"
        );
        let own = npc_here(&mut world, npc_id);
        event(&mut world, own, quest, button);
        assert_eq!(
            quest_cond(&world, PLAYER, quest),
            Some(1),
            "{quest}: at its NPC"
        );
    }
}

/// 452: the corpse search, sent by hand at another NPC, neither searches
/// nor deletes that NPC; at a corpse it does both.
#[test]
fn d_q452_search_only_at_a_corpse() {
    let (mut world, _rx) = ti_world(85);
    give_quest(&mut world, PLAYER, D_Q452, "1");
    let stranger = npc_here(&mut world, D_BELKADHI);
    world.force_rolls([0]);
    event(&mut world, stranger, D_Q452, "corpse-2.html");
    assert_eq!(world.forced_rolls_len(), 1, "no search");
    assert_eq!(npc_count(&mut world, D_BELKADHI), 1, "Belkadhi stays");
    assert_eq!(quest_cond(&world, PLAYER, D_Q452), Some(1));

    let corpse = npc_here(&mut world, 32769);
    event(&mut world, corpse, D_Q452, "corpse-2.html");
    assert_eq!(quest_cond(&world, PLAYER, D_Q452), Some(2));
    assert_eq!(item_count(&world, PLAYER, 15513), 1, "the tag");
    assert_eq!(npc_count(&mut world, 32769), 0, "the corpse is gone");
}

/// 455: a dragon far above the player but within party range on the map
/// still leaves him a baby dragon (Java's range is flat).
#[test]
fn d_q455_party_range_is_flat() {
    let (mut world, _rx) = ti_world(85);
    give_quest(&mut world, PLAYER, D_Q455, "1");
    let dragon = crate::game_loop::npc::spawn::spawn_npc_at(
        &mut world,
        25718,
        SPOT.0,
        SPOT.1,
        SPOT.2 + 5000,
        0,
    )
    .expect("spawned");
    world.force_rolls([0]);
    crate::game_loop::quests::dispatch::notify_kill(&mut world, PLAYER, dragon, 25718, false);
    assert_eq!(item_count(&world, PLAYER, 17250), 1);
    assert_eq!(quest_cond(&world, PLAYER, D_Q455), Some(2));
}

/// 457: Gumiel finds the exit marker by flat distance, however far above
/// him it stands, and pays.
#[test]
fn d_q457_gumiel_finds_the_exit_flat() {
    let (mut world, _rx) = ti_world(85);
    let gumiel = npc_here(&mut world, 32759);
    talk(&mut world, gumiel, D_Q457);
    event(&mut world, gumiel, D_Q457, "32759-06.html");
    assert_eq!(quest_cond(&world, PLAYER, D_Q457), Some(1));
    crate::game_loop::npc::spawn::spawn_npc_at(
        &mut world,
        32764,
        SPOT.0 + 50,
        SPOT.1,
        SPOT.2 + 1500,
        0,
    )
    .expect("spawned");
    advance_ticks(&mut world, data::model::ticks::ms_to_ticks(2_000));
    assert!(quest_completed(&world, PLAYER, D_Q457));
    assert_eq!(item_count(&world, PLAYER, 15716), 1, "the Packaged Book");
}

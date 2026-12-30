//! Which page a quest answers with: by its state, the player's level and
//! class, what they carry, and buttons pressed out of their turn.

use super::penny_missions_tests::PENNY;
use super::*;
use crate::game_loop::testutils::story::{
    PLAYER, complete, give_quest, guild_points, new_day, npc_here, talk_page, ti_world,
};
use data::model::components::social::Quests;
use data::model::quest::{QuestState, state};

const NO_QUEST: &str = "You are either not on a quest that involves this NPC";
const DUELIST: i32 = 88;
const WARRIOR: i32 = 1;

const ZENYA: i32 = 32140;
const KEUCEREUS: i32 = 32548;
const FERGASON: i32 = 33681;
const ENDRIGO: i32 = 30632;
const LYDIA: i32 = 32892;
const BELOA: i32 = 34227;
const TAUTIS_FRAGMENT: i32 = 34960;

const Q10374: &str = "Q10374_ThatPlaceSuccubus";
const Q10375: &str = "Q10375_SuccubusDisciples";
const Q10381: &str = "Q10381_ToTheSeedOfHellfire";
const Q10384: &str = "Q10384_AnAudienceWithTauti";
const Q10379: &str = "Q10379_AnUninvitedGuest";
const Q10380: &str = "Q10380_TheExecutionersExecution";
const Q144: &str = "Q00144_PailakaInjuredDragon";
const Q10704: &str = "Q10704_BottleOfOctavisSoul";
const Q10800: &str = "Q10800_ReconnaissanceAtDragonValley";
const Q10373: &str = "Q10373_ExploringTheDimensionSealingTheDimension";

/// `quest` in the state `st`, at `cond` unless it is 0; the others stay.
fn put_quest(world: &mut World, quest: &str, st: u8, cond: i32) {
    let mut vars = rustc_hash::FxHashMap::default();
    if cond > 0 {
        vars.insert("cond".to_string(), cond.to_string());
    }
    world
        .comp_mut::<Quests>(PLAYER)
        .0
        .insert(quest.to_string(), QuestState { state: st, vars });
}

/// The page a button is answered with.
fn event_page(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc: i32,
    quest: &str,
    ev: &str,
) -> String {
    drain(rx);
    event(world, npc, quest, ev);
    any_html(rx)
}

/// Zenya turns away all but the third class before she looks at the quest:
/// so too for a quest not yet taken or already done.
#[test]
fn zenya_turns_away_other_classes_in_any_state() {
    let (mut world, mut rx) = ti_world(85);
    let zenya = npc_here(&mut world, ZENYA);
    set_level_class(&mut world, PLAYER, 85, WARRIOR);
    put_quest(&mut world, Q10374, state::COMPLETED, 0);
    let page = talk_page(&mut world, &mut rx, zenya, Q10374);
    assert!(page.contains("3rd Class Transfer"), "{page}");

    put_quest(&mut world, Q10375, state::COMPLETED, 0);
    let page = talk_page(&mut world, &mut rx, zenya, Q10375);
    assert!(page.contains("3rd Class Transfer"), "{page}");

    // The third class sees the quest's own answer.
    set_level_class(&mut world, PLAYER, 85, DUELIST);
    let page = talk_page(&mut world, &mut rx, zenya, Q10375);
    assert!(!page.contains("3rd Class Transfer"), "{page}");
}

/// Keucereus has a word only while the player is still to find Kbaldir.
#[test]
fn keucereus_is_silent_once_kbaldir_is_found() {
    let (mut world, mut rx) = ti_world(97);
    let keucereus = npc_here(&mut world, KEUCEREUS);
    put_quest(&mut world, Q10381, state::STARTED, 1);
    let page = talk_page(&mut world, &mut rx, keucereus, Q10381);
    assert!(page.contains("Haven't you left"), "{page}");
    put_quest(&mut world, Q10381, state::STARTED, 2);
    let page = talk_page(&mut world, &mut rx, keucereus, Q10381);
    assert!(page.contains(NO_QUEST), "{page}");
}

/// Fergason's last page wants Tauti's fragment in the bag.
#[test]
fn fergason_wants_the_fragment() {
    let (mut world, mut rx) = ti_world(97);
    let fergason = npc_here(&mut world, FERGASON);
    put_quest(&mut world, Q10384, state::STARTED, 3);
    let page = talk_page(&mut world, &mut rx, fergason, Q10384);
    assert!(page.contains(NO_QUEST), "{page}");
    give_item(&mut world, PLAYER, 990_001, TAUTIS_FRAGMENT, 1);
    let page = talk_page(&mut world, &mut rx, fergason, Q10384);
    assert!(page.contains("Finally I get"), "{page}");
    // An event no page names is answered with the no-quest page.
    let page = event_page(&mut world, &mut rx, fergason, Q10384, "nonsense");
    assert!(page.contains(NO_QUEST), "{page}");
}

/// What the no-quest page answers: an event for a quest the player has no
/// state of (10373, 10800), a soul bottle's hand-in button outside its step
/// (10704), and in 10380 an event it does not know and the reward before the
/// Guillotine is down. 10379 answers an unknown event with nothing.
#[test]
fn an_event_out_of_place_gets_the_no_quest_page() {
    // (quest, level, its state and cond, NPC, event, what the page says)
    for (quest, level, before, npc_id, ev, says) in [
        (Q10373, 97, None, BELOA, "34227-04.htm", NO_QUEST),
        (Q10800, 80, None, 33973, "33973-02.htm", NO_QUEST),
        (
            Q10704,
            97,
            Some((state::CREATED, 0)),
            LYDIA,
            "32892-06.html",
            NO_QUEST,
        ),
        (
            Q10380,
            97,
            Some((state::STARTED, 1)),
            ENDRIGO,
            "nonsense",
            NO_QUEST,
        ),
        (
            Q10380,
            97,
            Some((state::STARTED, 1)),
            ENDRIGO,
            "warden_endrigo_q10380_10.html",
            NO_QUEST,
        ),
        (
            Q10379,
            97,
            Some((state::STARTED, 1)),
            ENDRIGO,
            "nonsense",
            "",
        ),
    ] {
        let (mut world, mut rx) = ti_world(level);
        let npc = npc_here(&mut world, npc_id);
        if let Some((st, cond)) = before {
            put_quest(&mut world, quest, st, cond);
            talk(&mut world, npc, quest);
        }
        let page = event_page(&mut world, &mut rx, npc, quest, ev);
        if says.is_empty() {
            assert_eq!(page, "", "{quest} {ev}");
        } else {
            assert!(page.contains(says), "{quest} {ev}: {page}");
        }
        assert_eq!(
            quest_state(&world, PLAYER, quest),
            before.map(|(st, _)| st),
            "{quest} {ev}"
        );
    }
}

/// An accept button pressed again once the quest is under way shows its
/// page (Java's `startQuest` is a no-op past CREATED) and changes nothing. 13
/// and 451 give no second gift (Java gives one at every press: J, fixed);
/// 485 is a daily of the shared `adventurer_daily_hunt.rs`; Lionel (10876)
/// answers only while the hunter's list is held, as Java's `hasItem` case.
#[test]
fn a_stale_accept_shows_its_page_only() {
    const HUNTERS_LIST: i32 = 47829;
    // (quest, level, cond, NPC, button, the page, a gift, an item it wants)
    for (quest, level, cond, npc_id, button, says, gift, wants) in [
        (
            "Q10398_ASuspiciousBadge",
            52,
            2,
            33845,
            "33845-03.html",
            "Andy the Patrol",
            None,
            None,
        ),
        (
            "Q00013_ParcelDelivery",
            74,
            1,
            31274,
            "31274-02.html",
            "",
            Some(7263),
            None,
        ),
        (
            "Q00451_LuciensAltar",
            80,
            1,
            30537,
            "30537-05.htm",
            "",
            Some(14877),
            None,
        ),
        (
            "Q00485_HotSpringWater",
            70,
            1,
            32327,
            "32327-04.htm",
            "",
            None,
            None,
        ),
        (
            "Q10876_LeadersGrace",
            99,
            1,
            34138,
            "34138-04.html",
            "",
            None,
            Some(HUNTERS_LIST),
        ),
    ] {
        let (mut world, mut rx) = ti_world(level);
        put_quest(&mut world, quest, state::STARTED, cond);
        let npc = npc_here(&mut world, npc_id);
        if let Some(item) = wants {
            let page = event_page(&mut world, &mut rx, npc, quest, button);
            assert_eq!(page, "", "{quest}: no list, no page");
            give_item(&mut world, PLAYER, 990_001, item, 1);
        }
        let page = event_page(&mut world, &mut rx, npc, quest, button);
        assert!(
            !page.is_empty() && !page.contains(NO_QUEST) && page.contains(says),
            "{quest}: {page}"
        );
        if let Some(item) = gift {
            assert_eq!(item_count(&world, PLAYER, item), 0, "{quest}");
        }
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(cond), "{quest}");
    }
}

/// 129, 144, 10282: what an NPC tells a player who is done, as in Java; the
/// port answered "no quest".
#[test]
fn a_finished_quest_has_a_page_of_its_own() {
    for (quest, level, npc_id, says) in [
        (
            "Q00129_PailakaDevilsLegacy",
            65,
            32501,
            "occupied Devil's Isle",
        ),
        (Q144, 75, 32502, "I no longer sense the dark energy"),
        // Klemis, as Kbaldir does.
        (
            "Q10282_ToTheSeedOfAnnihilation",
            85,
            32734,
            "talk to <font color=\"LEVEL\">Ermian</font>",
        ),
    ] {
        let (mut world, mut rx) = ti_world(level);
        complete(&mut world, quest);
        let npc = npc_here(&mut world, npc_id);
        let page = talk_page(&mut world, &mut rx, npc, quest);
        assert!(page.contains(says), "{quest}: {page}");
    }
}

/// 144: a spent officer's buff button shows nothing.
#[test]
fn q144_a_spent_officer_shows_nothing() {
    let (mut world, mut rx) = ti_world(75);
    give_quest(&mut world, PLAYER, Q144, "3");
    let officer = npc_here(&mut world, 32509);
    world.comp_mut::<model::npc::Npc>(officer).script_value = 1;
    drain(&mut rx);
    event(&mut world, officer, Q144, "buff 0");
    assert!(served_any_html(&mut rx).is_none(), "no page once spent");
}

/// The first talk after the daily reset offers the quest again (Java reset
/// the state and showed nothing, or the no-quest page: F201), by the start
/// conditions: a player who has left the level band since (762, 764) is
/// turned away, not offered a quest the start button refuses.
#[test]
fn the_talk_after_a_daily_reset_checks_the_offer() {
    const Q764: &str = "Q00764_WeakeningTheVarkaSilenosForces";
    const LEVEL_PAGE: &str = "strong enough to take on this task";
    // (quest, level, NPC, what the page says)
    for (quest, level, npc_id, says) in [
        ("Q00483_IntendedTactic", 50, 33357, "strong fighter"),
        ("Q00762_AnOminousRequest", 71, 31522, "On second thought"),
        (Q764, 81, 33853, LEVEL_PAGE),
        (Q764, 76, 33853, "33853-02.htm"),
    ] {
        let label = format!("{quest} at {level}");
        let (mut world, mut rx) = ti_world(level);
        if quest == Q764 {
            set_level_race_class(&mut world, PLAYER, level, 0, DUELIST);
        }
        put_quest(&mut world, quest, state::COMPLETED, 0);
        new_day(&mut world, quest);
        let npc = npc_here(&mut world, npc_id);
        let page = talk_page(&mut world, &mut rx, npc, quest);
        assert!(page.contains(says), "{label}: {page}");
        if says == LEVEL_PAGE {
            assert!(!page.contains("33853-02.htm"), "{label}: not offered");
        }
        if quest == "Q00483_IntendedTactic" {
            let now = quest_state(&world, PLAYER, quest);
            assert_eq!(now, Some(state::CREATED), "{label}");
        }
    }
}

/// Three pages that came up blank: 184's low-level offer (Java named
/// `30621-02.html`, the file is `.htm`), 371's refusal under 59 (Java named
/// `30867-03.htm`, the file is `.html`), and the page after Kyuori's `02` in
/// 482 (Java's switch had no case for it).
#[test]
fn a_page_java_misnamed_opens() {
    const Q482: &str = "Q00482_RecertificationOfValue";
    // (quest, level, NPC, the button or a talk, what the page says)
    for (quest, level, npc_id, button, says) in [
        (
            "Q00184_ArtOfPersuasion",
            39,
            30621,
            None,
            "level 40 and above",
        ),
        (
            "Q00371_ShrieksOfGhosts",
            58,
            30867,
            None,
            "level 59 or above",
        ),
        (
            Q482,
            50,
            33358,
            Some("oman_cuori_q0482_04.htm"),
            "monster clean up gig",
        ),
    ] {
        let (mut world, mut rx) = ti_world(level);
        complete(&mut world, "Q00183_RelicExploration"); // 184 follows it
        let npc = npc_here(&mut world, npc_id);
        let page = if let Some(button) = button {
            put_quest(&mut world, quest, state::STARTED, 2);
            event_page(&mut world, &mut rx, npc, quest, button)
        } else {
            talk_page(&mut world, &mut rx, npc, quest)
        };
        assert!(page.contains(says), "{quest}: {page}");
    }
}

/// Penny's reward button before the mission is done answers with Java's "not
/// yet" page, the way to the host, and pays nothing; before the mission is
/// taken it has no page at all.
#[test]
fn pennys_reward_too_early_answers_not_yet() {
    const LAPATHIA: &str = "Do the mission that Lapathia gives";
    // (quest, level, amity points, the reward button, what the page says)
    for (quest, level, amity_points, reward, says) in [
        (
            "Q00562_BasicMissionAltarOfEvil",
            85,
            0,
            "34413-07.html",
            LAPATHIA,
        ),
        (
            "Q00563_BasicMissionBloodySwampland",
            86,
            0,
            "34413-06.html",
            "Vollodos the Grocer",
        ),
        (
            "Q00565_BasicMissionFairySettlementWest",
            88,
            9601,
            "34413-07.html",
            LAPATHIA,
        ),
        (
            "Q00566_BasicMissionFairySettlementEast",
            90,
            40000,
            "34413-07.html",
            LAPATHIA,
        ),
        (
            "Q00567_BasicMissionIsleOfSouls",
            93,
            40000,
            "34413-10.html",
            LAPATHIA,
        ),
        (
            "Q00568_SpecialMissionNornilsCave",
            93,
            40000,
            "34413-10.html",
            LAPATHIA,
        ),
    ] {
        let (mut world, mut rx) = ti_world(level);
        game_loop::helpers::set_player_var_int(&mut world, PLAYER, "ADVENTURE_GUILD", amity_points);
        let penny = npc_here(&mut world, PENNY);
        talk(&mut world, penny, quest);
        let page = event_page(&mut world, &mut rx, penny, quest, reward);
        assert_eq!(page, "", "{quest}: not taken");
        event(&mut world, penny, quest, "34413-04.htm");
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");
        let page = event_page(&mut world, &mut rx, penny, quest, reward);
        assert!(page.contains(says), "{quest}: {page}");
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");
        assert!(!quest_completed(&world, PLAYER, quest), "{quest}");
        assert_eq!(guild_points(&world), amity_points, "{quest}: no pay");
    }
}

/// 488's Adventurer at cond 2 says "The hero returns!" (32327-06), as 476,
/// 485 and 489 do: Java's script sends the cond 1 reminder (32327-05)
/// there, and its 32327-06 is never shown.
#[test]
fn q488_adventurer_greets_the_returning_hunter_at_cond_2() {
    let (mut world, mut rx) = ti_world(76);
    give_quest(&mut world, PLAYER, "Q00488_WondersOfCaring", "2");
    let adventurer = npc_here(&mut world, 32327);
    drain(&mut rx);
    talk(&mut world, adventurer, "Q00488_WondersOfCaring");
    let html = any_html(&mut rx);
    assert!(html.contains("The hero returns!"), "{html}");
}

/// 146: the chooser names The Zero Hour by Java's NpcString block 640, where
/// a quest is otherwise named by its own number (109 beside it). Kahman lists
/// 146, too hard for a level 20 ("01"), and the finished 109 ("03").
#[test]
fn q146_names_itself_by_block_640() {
    let (mut world, mut rx) = ti_world(20);
    complete(&mut world, "Q00109_InSearchOfTheNest");
    let kahman = npc_here(&mut world, 31554);
    drain(&mut rx);
    bypass(&mut world, 1, &format!("npc_{kahman}_Script"));
    let page = any_html(&mut rx);
    assert!(
        page.contains("Script Q00146_TheZeroHour\"><fstring>64001</fstring>"),
        "{page}"
    );
    assert!(
        page.contains("Script Q00109_InSearchOfTheNest\"><fstring>10903</fstring>"),
        "{page}"
    );
}

/// 10504: Theodric's briefing pages want the level and the portal stone.
#[test]
fn q10504_briefing_wants_the_stone() {
    const Q10504: &str = "Q10504_JewelOfAntharas";
    let (mut world, mut rx) = ti_world(85);
    let theodric = npc_here(&mut world, 30755);
    // The first talk, stone in the bag, gives the quest its state.
    give_item(&mut world, PLAYER, 990_504, 3865, 1);
    talk(&mut world, theodric, Q10504);
    world.bag_mut(PLAYER).remove_item(3865, 1);
    drain(&mut rx);
    event(&mut world, theodric, Q10504, "30755-05.htm");
    assert!(served_any_html(&mut rx).is_none(), "no stone, no briefing");

    give_item(&mut world, PLAYER, 990_505, 3865, 1);
    event(&mut world, theodric, Q10504, "30755-05.htm");
    assert!(any_html(&mut rx).contains("Clear Crystal"));
}

/// At cond 2 Kaysia offers 817's reward page only to a holder of
/// the powder, as Java's `onTalk` does; without it she has the no-quest page.
#[test]
fn kaysia_wants_the_powder_for_the_reward_page() {
    const RESEARCH: &str = "Q00817_BlackAteliaResearch";
    let (mut world, mut rx) = ti_world(101);
    give_quest(&mut world, PLAYER, RESEARCH, "2");
    let kaysia = npc_here(&mut world, 34_051);
    drain(&mut rx);
    talk(&mut world, kaysia, RESEARCH);
    let page = any_html(&mut rx);
    assert!(!page.contains("34051-07.html"), "{page}");

    give_item(&mut world, PLAYER, 990_817, 46_145, 1);
    talk(&mut world, kaysia, RESEARCH);
    let page = any_html(&mut rx);
    assert!(page.contains("34051-07.html"), "{page}");
}

/// After the hundredth trace closes 928 for good, Lias answers with
/// Java's "already completed" page, not the daily-reset notice; a day's
/// mission still gets the daily notice.
#[test]
fn lias_after_the_hundredth_trace() {
    const SUBJUGATION: &str = "Q00928_100DaySubjugationOperation";
    const TRACES: i32 = 47_511;
    for (held, page_says) in [(0, "daily quest"), (99, "already completed")] {
        let (mut world, mut rx) = ti_world(100);
        give_quest(&mut world, PLAYER, SUBJUGATION, "2");
        if held > 0 {
            give_item(&mut world, PLAYER, 990_928, TRACES, held);
        }
        let lias = npc_here(&mut world, 34_265);
        event(&mut world, lias, SUBJUGATION, "34265-07.html");
        assert!(quest_completed(&world, PLAYER, SUBJUGATION));
        assert_eq!(item_count(&world, PLAYER, TRACES), held + 1);
        drain(&mut rx);
        talk(&mut world, lias, SUBJUGATION);
        let page = any_html(&mut rx);
        assert!(page.contains(page_says), "{held}: {page}");
    }
}

/// 827–831: the quest's report NPCs in the field, with the first line of the
/// report page and of the start NPC's day's-done page.
const GLUDIN_DAILIES: [(&str, i32, &str, &str); 5] = [
    (
        "Q00827_EinhasadsOrder",
        34_151,
        "Did you succeed?",
        "Their ambitions will never",
    ),
    (
        "Q00828_EvasBlessing",
        34_152,
        "you saved many of the captives",
        "Come back later.",
    ),
    (
        "Q00829_MaphrsSalvation",
        34_153,
        "Did you find the box?",
        "I have not a mission for you today",
    ),
    (
        "Q00830_TheWayOfTheGiantsPawn",
        34_154,
        "Did you succeed?",
        "Their ambitions will never",
    ),
    (
        "Q00831_SayhasScheme",
        34_155,
        "You're done! Any injuries?",
        "I was born and raised in Aden",
    ),
];

/// In 827–831 the field NPC asks for the report at any step, as
/// Java's does (its button still pays at cond 2 only), and answers a quest
/// done for the day with the day's-done page, not the no-quest page.
#[test]
fn gludin_dailies_field_npc_answers_every_step() {
    for (quest, field_id, report, done) in GLUDIN_DAILIES {
        let (mut world, mut rx) = ti_world(100);
        give_quest(&mut world, PLAYER, quest, "1");
        let field = npc_here(&mut world, field_id);
        drain(&mut rx);
        talk(&mut world, field, quest);
        let page = any_html(&mut rx);
        assert!(page.contains(report), "{quest} at cond 1: {page}");

        event(&mut world, field, quest, &format!("{field_id}-02.html"));
        assert_eq!(
            quest_cond(&world, PLAYER, quest),
            Some(1),
            "{quest}: no pay at cond 1"
        );

        complete(&mut world, quest);
        drain(&mut rx);
        talk(&mut world, field, quest);
        let page = any_html(&mut rx);
        assert!(page.contains(done), "{quest} done for the day: {page}");
    }
}

/// Elikia's cond-2 page is there only with all eight thousand proofs; short
/// of them, Java answers with the no-quest page.
#[test]
fn q10812_elikia_waits_for_every_proof() {
    const PROOF_OF_DISPOSAL: i32 = 45871;
    let (mut world, mut rx) = ti_world(99);
    give_quest(&mut world, PLAYER, "Q10812_FacingSadness", "2");
    give_item(&mut world, PLAYER, 0x4783_9001, PROOF_OF_DISPOSAL, 7_999);
    let elikia = npc_here(&mut world, 31620);
    drain(&mut rx);
    talk(&mut world, elikia, "Q10812_FacingSadness");
    assert!(!any_html(&mut rx).contains("Are you done?"));

    give_item(&mut world, PLAYER, 0x4783_9002, PROOF_OF_DISPOSAL, 1);
    talk(&mut world, elikia, "Q10812_FacingSadness");
    assert!(any_html(&mut rx).contains("Are you done?"));
}

/// 10774 and 10779 (`letters_from_the_queen.rs`): the town NPC's `-03`
/// step after it is done answers nothing and gives no second scroll, as
/// F194 made 10792's; the `-02` page still answers.
#[test]
fn a_letter_step_after_the_step_answers_nothing() {
    // (quest, town NPC, step, the scroll the step gives)
    let letters = [
        (
            "Q10774_LettersFromTheQueenCrumaTowerPart2",
            30070,
            "30070-03.html",
            39596,
        ),
        (
            "Q10779_LettersFromTheQueenSeaOfSpores",
            30191,
            "30191-03.html",
            39575,
        ),
    ];
    for (quest, npc_id, step, scroll) in letters {
        let (mut world, mut rx) = ti_world(52);
        set_level_race_class(&mut world, PLAYER, 52, 6, 182);
        give_quest(&mut world, PLAYER, quest, "3");
        let npc = npc_here(&mut world, npc_id);
        drain(&mut rx);
        event(&mut world, npc, quest, step);
        assert_eq!(any_html(&mut rx), "", "{quest}: no page");
        assert_eq!(item_count(&world, PLAYER, scroll), 0, "{quest}: no scroll");
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(3));

        event(&mut world, npc, quest, &step.replace("-03", "-02"));
        assert!(
            any_html(&mut rx).contains(step),
            "{quest}: the -02 page, with its button"
        );
    }
}

const Q10791: &str = "Q10791_TheManOfMystery";
const Q10794: &str = "Q10794_InvestigateTheForest";
const Q10797: &str = "Q10797_CrossingFate";

/// Which refusal page the three Ertheia quests answer with, in Java's order of
/// their start conditions; the last one is the quest before not being done.
#[test]
fn ertheia_refusals_name_the_condition_that_failed() {
    const ERTHEIA: i32 = 6;
    const HUMAN: i32 = 0;
    const MARAUDER: i32 = 184;
    const CLOUD_BREAKER: i32 = 185;
    const HUMAN_MAGE: i32 = 10;
    // (quest, its NPC, [(level, race, class, page)])
    let quests = [
        (
            Q10791,
            33847,
            vec![
                (64, ERTHEIA, MARAUDER, "no_level.html"),
                (65, HUMAN, HUMAN_MAGE, "noErtheia.html"),
                (65, ERTHEIA, CLOUD_BREAKER, "no_quest.html"),
                (65, ERTHEIA, MARAUDER, "restriction.html"),
            ],
        ),
        (
            Q10794,
            33849,
            vec![
                (65, HUMAN, HUMAN_MAGE, "33849-00.htm"),
                (64, ERTHEIA, CLOUD_BREAKER, "33849-01.htm"),
                (65, ERTHEIA, MARAUDER, "33849-01.htm"),
                (65, ERTHEIA, CLOUD_BREAKER, "restriction.html"),
            ],
        ),
        (
            Q10797,
            31683,
            vec![
                (69, ERTHEIA, MARAUDER, "no_level.html"),
                (70, HUMAN, HUMAN_MAGE, "noErtheia.html"),
                (70, ERTHEIA, MARAUDER, "restriction.html"),
            ],
        ),
    ];
    let (mut world, mut rx) = ti_world(65);
    for (quest, npc_id, rows) in quests {
        let npc = npc_here(&mut world, npc_id);
        for (level, race, class, page) in rows {
            set_level_race_class(&mut world, PLAYER, level, race, class);
            drain(&mut rx);
            talk(&mut world, npc, quest);
            assert_eq!(
                any_html(&mut rx),
                dist_page(&format!("data/scripts/quests/{quest}/{page}"), npc),
                "{quest}: level {level}, race {race}, class {class} gets {page}"
            );
        }
    }
}

/// 10388's `addCondMinLevel(…, getNoQuestMsg)` answers a low-level player
/// with the no-quest page, not the quest's own `nolvl.html`.
#[test]
fn conspiracy_behind_door_refuses_low_levels_with_the_no_quest_page() {
    const Q10388: &str = "Q10388_ConspiracyBehindDoor";
    let (mut world, mut rx) = ti_world(90);
    let elia = npc_here(&mut world, 31329);
    drain(&mut rx);
    talk(&mut world, elia, Q10388);
    let page = any_html(&mut rx);
    assert!(page.contains(NO_QUEST), "{page}");
}

/// 149's reward button answers with the reward page even when it does not
/// pay.
#[test]
fn istinas_reward_button_shows_its_page_without_pay() {
    const Q149: &str = "Q00149_PrimalMotherIstina";
    const BRACELET: i32 = 19455;
    let (mut world, mut rx) = ti_world(90);
    give_quest(&mut world, PLAYER, Q149, "1");
    let rumiese = npc_here(&mut world, 33293);
    drain(&mut rx);
    event(&mut world, rumiese, Q149, "reward_9546");
    let page = any_html(&mut rx);
    assert!(page.contains("Officer Limier"), "{page}");
    assert_eq!(item_count(&world, PLAYER, BRACELET), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q149), Some(1));
}

/// 468's level refusal names `32892-00a.html`, which the datapack lacks: as in
/// Java a missing page shows nothing, not even the no-quest page.
#[test]
fn mysterious_scent_level_refusal_shows_nothing() {
    const Q468: &str = "Q00468_BeLostInTheMysteriousScent";
    let (mut world, mut rx) = ti_world(85);
    let selina = npc_here(&mut world, 33032);
    let no_quest = ("data/html/noquest.htm", "<html>no quest</html>");
    let refusal = format!("data/scripts/quests/{Q468}/32892-00a.html");
    let mut answer = |files: &[(&str, &str)]| {
        crate::game_loop::testutils::with_datapack_files(files, |root| {
            world.data.root = root.to_string();
            drain(&mut rx);
            talk(&mut world, selina, Q468);
            any_html(&mut rx)
        })
    };
    assert_eq!(answer(&[no_quest]), "", "the page is missing");
    let too_low = "<html>too low</html>";
    assert_eq!(answer(&[no_quest, (refusal.as_str(), too_low)]), too_low);
}

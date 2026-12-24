//! Round 22 parity: quests batch 8 (Seeds, Guillotine Fortress, Tauti, the
//! soul bottles). See
//! `docs/salvation/parity-audit-2026-12-24-round22-quests-b8-seeds-tauti.md`.

use super::talking_island_tests::{PLAYER, npc_here, ti_world};
use super::*;
use crate::model::components::player::LastFolkNpc;
use crate::model::components::social::Quests;
use crate::model::quest::{QuestState, state};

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
const Q10704: &str = "Q10704_BottleOfOctavisSoul";
const Q10373: &str = "Q10373_ExploringTheDimensionSealingTheDimension";

fn set_quest(world: &mut World, quest: &str, st: u8, cond: i32) {
    let mut vars = rustc_hash::FxHashMap::default();
    if cond > 0 {
        vars.insert("cond".to_string(), cond.to_string());
    }
    world
        .objects
        .get_component_mut::<Quests>(&PLAYER)
        .unwrap()
        .0
        .insert(quest.to_string(), QuestState { state: st, vars });
}

fn talk_page(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc: i32,
    quest: &str,
) -> String {
    drain(rx);
    talk(world, npc, quest);
    any_html(rx)
}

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
    set_quest(&mut world, Q10374, state::COMPLETED, 0);
    let page = talk_page(&mut world, &mut rx, zenya, Q10374);
    assert!(page.contains("3rd Class Transfer"), "{page}");

    set_quest(&mut world, Q10375, state::COMPLETED, 0);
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
    set_quest(&mut world, Q10381, state::STARTED, 1);
    let page = talk_page(&mut world, &mut rx, keucereus, Q10381);
    assert!(page.contains("Haven't you left"), "{page}");
    set_quest(&mut world, Q10381, state::STARTED, 2);
    let page = talk_page(&mut world, &mut rx, keucereus, Q10381);
    assert!(page.contains(NO_QUEST), "{page}");
}

/// Fergason's last page wants Tauti's fragment in the bag.
#[test]
fn fergason_wants_the_fragment() {
    let (mut world, mut rx) = ti_world(97);
    let fergason = npc_here(&mut world, FERGASON);
    set_quest(&mut world, Q10384, state::STARTED, 3);
    let page = talk_page(&mut world, &mut rx, fergason, Q10384);
    assert!(page.contains(NO_QUEST), "{page}");
    give_item(&mut world, PLAYER, 990_001, TAUTIS_FRAGMENT, 1);
    let page = talk_page(&mut world, &mut rx, fergason, Q10384);
    assert!(page.contains("Finally I get"), "{page}");
    // An event no page names is answered with the no-quest page.
    let page = event_page(&mut world, &mut rx, fergason, Q10384, "nonsense");
    assert!(page.contains(NO_QUEST), "{page}");
}

/// 10380 answers an event it does not know with the no-quest page; 10379
/// with nothing.
#[test]
fn endrigo_unknown_events() {
    let (mut world, mut rx) = ti_world(97);
    let endrigo = npc_here(&mut world, ENDRIGO);
    set_quest(&mut world, Q10380, state::STARTED, 1);
    talk(&mut world, endrigo, Q10380);
    let page = event_page(&mut world, &mut rx, endrigo, Q10380, "nonsense");
    assert!(page.contains(NO_QUEST), "{page}");
    // The reward before the Guillotine is down: the no-quest page, no pay.
    let page = event_page(
        &mut world,
        &mut rx,
        endrigo,
        Q10380,
        "warden_endrigo_q10380_10.html",
    );
    assert!(page.contains(NO_QUEST), "{page}");
    assert!(quest_started(&world, PLAYER, Q10380));

    set_quest(&mut world, Q10379, state::STARTED, 1);
    talk(&mut world, endrigo, Q10379);
    let page = event_page(&mut world, &mut rx, endrigo, Q10379, "nonsense");
    assert!(page.is_empty(), "{page}");
}

/// A soul bottle's hand-in button outside its step: the no-quest page.
#[test]
fn bottle_hand_in_outside_its_step() {
    let (mut world, mut rx) = ti_world(97);
    let lydia = npc_here(&mut world, LYDIA);
    set_quest(&mut world, Q10704, state::CREATED, 0);
    talk(&mut world, lydia, Q10704);
    let page = event_page(&mut world, &mut rx, lydia, Q10704, "32892-06.html");
    assert!(page.contains(NO_QUEST), "{page}");
}

/// An event for a quest the player has no state of: the no-quest page.
#[test]
fn event_without_quest_state() {
    let (mut world, mut rx) = ti_world(97);
    let beloa = npc_here(&mut world, BELOA);
    world.objects.add_components(&PLAYER, LastFolkNpc(beloa));
    let page = event_page(&mut world, &mut rx, beloa, Q10373, "34227-04.htm");
    assert!(page.contains(NO_QUEST), "{page}");
    assert!(quest_state(&world, PLAYER, Q10373).is_none());
}

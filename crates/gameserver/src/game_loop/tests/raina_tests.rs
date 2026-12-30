//! Raina, the Subclass/Dual Class Master (`ai/areas/TalkingIsland/Raina`), on
//! the real templates, categories and htmls.

use super::*;
use crate::game_loop::quests;
use data::model::components::player::LastFolkNpc;

const PLAYER: i32 = 7501;
const SPOT: (i32, i32, i32) = (-114500, 255000, -1440);
const RAINA: i32 = 33491;

const HUMAN: i32 = 0;
const ERTHEIA: i32 = 6;
const PHOENIX_KNIGHT: i32 = 90;
const PALADIN: i32 = 5;
const DARK_AVENGER: i32 = 6;
const GLADIATOR: i32 = 2;
const WARLORD: i32 = 3;
const EVISCERATOR: i32 = 188;
const SIGEL_PHOENIX_KNIGHT: i32 = 148;

const SUBCLASS_CERTIFICATE: i32 = 30433;
const CHAOS_POMANDER: i32 = 37375;
const Q10385: &str = "Q10385_RedThreadOfFate";
const Q10472: &str = "Q10472_WindsOfFateEncroachingShadows";

/// A player of `class` (and `race`) at `level`, standing at Raina.
fn raina_world(level: i32, race: i32, class: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    set_level_race_class(&mut world, PLAYER, level, race, class);
    let raina =
        game_loop::npc::spawn::spawn_npc_at(&mut world, RAINA, SPOT.0 + 50, SPOT.1, SPOT.2, 0)
            .unwrap();
    world.objects.add_components(&PLAYER, LastFolkNpc(raina));
    (world, rx, raina)
}

fn event(world: &mut World, npc: i32, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_{npc}_Script Raina {event}")),
    );
}

fn menu(world: &mut World, ask: i32, reply: i32) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("menu_select?ask={ask}&reply={reply}")),
    );
}

fn complete(world: &mut World, quest: &str) {
    let qs = world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap();
    qs.0.entry(quest.to_string()).or_default().state = model::quest::state::COMPLETED;
}

/// `<fstring p1="ask" p2="class">` rows offer `class`.
fn offers(html: &str, ask: i32, class: i32) -> bool {
    html.contains(&format!("p1=\"{ask}\" p2=\"{class}\""))
}

#[test]
fn raina_greets_and_turns_away_a_player_without_the_quest() {
    let (mut world, mut rx, raina) = raina_world(85, HUMAN, PHOENIX_KNIGHT);
    quests::notify_first_talk(&mut world, 1, PLAYER, raina, RAINA);
    assert_eq!(
        served_html(&mut rx).as_deref(),
        Some(
            dist_page(
                "data/scripts/ai/areas/TalkingIsland/Raina/33491.html",
                raina
            )
            .as_str()
        )
    );
    event(&mut world, raina, "addSubclass");
    assert_eq!(
        served_html(&mut rx).as_deref(),
        Some(
            dist_page(
                "data/scripts/ai/areas/TalkingIsland/Raina/noQuest.html",
                raina
            )
            .as_str()
        ),
        "Q10385 not done"
    );
}

#[test]
fn raina_lists_subclasses_without_the_sister_classes() {
    let (mut world, mut rx, raina) = raina_world(85, HUMAN, PHOENIX_KNIGHT);
    complete(&mut world, Q10385);
    event(&mut world, raina, "addSubclass");
    let html = served_html(&mut rx).expect("the class list");
    assert!(offers(&html, 0, GLADIATOR), "{html}");
    assert!(offers(&html, 0, WARLORD));
    assert!(!offers(&html, 0, PALADIN), "the base class's own line");
    assert!(!offers(&html, 0, DARK_AVENGER), "Paladin's sister class");
    assert!(!offers(&html, 0, 51), "never an Overlord");
    assert!(!offers(&html, 0, 128), "no Kamael class for a human");
}

#[test]
fn raina_adds_a_subclass_and_switches_to_it() {
    let (mut world, mut rx, raina) = raina_world(85, HUMAN, PHOENIX_KNIGHT);
    complete(&mut world, Q10385);
    menu(&mut world, 0, GLADIATOR);
    let html = served_html(&mut rx).expect("the confirm page");
    assert!(offers(&html, 1, GLADIATOR), "{html}");
    menu(&mut world, 1, GLADIATOR);
    assert_eq!(
        served_html(&mut rx).as_deref(),
        Some(
            dist_page(
                "data/scripts/ai/areas/TalkingIsland/Raina/addSuccess.html",
                raina
            )
            .as_str()
        )
    );
    let p = player(&world, PLAYER);
    assert_eq!(p.class_id, GLADIATOR);
    assert_eq!(p.class_index, 1);
    assert_eq!(p.level, world.cfg.character.base_subclass_level);
    assert_eq!(p.base_level, 85);
    assert!(!p.has_dual_class());
}

/// F91: the add step re-runs the menu's gates; a hand-made reply can't skip
/// the quest or pick a class the list leaves out.
#[test]
fn raina_refuses_a_forged_add() {
    let (mut world, _rx, _raina) = raina_world(85, HUMAN, PHOENIX_KNIGHT);
    menu(&mut world, 1, GLADIATOR);
    assert!(
        player(&world, PLAYER).subclasses.is_empty(),
        "no quest, no subclass"
    );
    complete(&mut world, Q10385);
    menu(&mut world, 1, DARK_AVENGER);
    menu(&mut world, 1, SIGEL_PHOENIX_KNIGHT);
    assert!(
        player(&world, PLAYER).subclasses.is_empty(),
        "not on the list"
    );
}

#[test]
fn raina_replaces_a_subclass_and_changing_needs_a_certificate() {
    let (mut world, mut rx, raina) = raina_world(85, HUMAN, PHOENIX_KNIGHT);
    complete(&mut world, Q10385);
    menu(&mut world, 1, GLADIATOR);
    drain(&mut rx);

    event(&mut world, raina, "changeSubclass");
    assert_eq!(
        served_html(&mut rx).as_deref(),
        Some(
            dist_page(
                "data/scripts/ai/areas/TalkingIsland/Raina/noCertificate.html",
                raina
            )
            .as_str()
        )
    );

    event(&mut world, raina, "removeSubclass");
    assert!(
        offers(&served_html(&mut rx).unwrap(), 2, 1),
        "slot 1 listed"
    );
    menu(&mut world, 2, 1);
    assert!(offers(&served_html(&mut rx).unwrap(), 3, WARLORD));
    menu(&mut world, 4, WARLORD);
    let p = player(&world, PLAYER);
    assert_eq!(p.subclasses.len(), 1);
    assert_eq!(p.subclasses[0].class_id, WARLORD);
    assert_eq!(p.class_id, WARLORD, "the replaced slot is active");
    assert_eq!(p.level, world.cfg.character.base_subclass_level);

    // With a certificate the change menu lists the slot; the changed class
    // keeps the slot's level.
    drain(&mut rx);
    give_item(&mut world, PLAYER, 990_001, SUBCLASS_CERTIFICATE, 1);
    event(&mut world, raina, "changeSubclass");
    let html = served_html(&mut rx).unwrap();
    assert!(offers(&html, 7, 1), "slot 1 listed: {html}");
    set_level(&mut world, PLAYER, 60);
    menu(&mut world, 7, 1);
    drain(&mut rx);
    menu(&mut world, 9, GLADIATOR);
    let p = player(&world, PLAYER);
    assert_eq!(p.class_id, GLADIATOR);
    assert_eq!(p.level, 60, "change keeps the level");
}

#[test]
fn raina_gives_an_awakened_ertheia_a_dual_class() {
    let (mut world, mut rx, raina) = raina_world(85, ERTHEIA, EVISCERATOR);
    event(&mut world, raina, "ertheiaDualClass");
    assert_eq!(
        served_html(&mut rx).as_deref(),
        Some(
            dist_page(
                "data/scripts/ai/areas/TalkingIsland/Raina/addDualClassErtheiaFailed.html",
                raina
            )
            .as_str()
        ),
        "Q10472 not done"
    );
    complete(&mut world, Q10472);
    event(&mut world, raina, "addDualClass_SIXTH_SIGEL_GROUP");
    let html = served_html(&mut rx).unwrap();
    assert!(
        html.contains(&format!("ask=6&reply={SIGEL_PHOENIX_KNIGHT}")),
        "{html}"
    );
    assert!(
        !html.contains("reply=152"),
        "a Tyrr class is not in the Sigel group"
    );

    menu(&mut world, 6, SIGEL_PHOENIX_KNIGHT);
    let p = player(&world, PLAYER);
    assert_eq!(p.class_id, SIGEL_PHOENIX_KNIGHT);
    assert!(p.has_dual_class() && p.is_dual_class_active());
    assert_eq!(item_count(&world, PLAYER, 32264), 1, "the Sigel power item");
    assert_eq!(item_count(&world, PLAYER, CHAOS_POMANDER), 2);

    // Only one dual class.
    menu(&mut world, 6, 152);
    assert_eq!(player(&world, PLAYER).subclasses.len(), 1);
}

#[test]
fn raina_reawakens_a_dual_class_for_the_fee() {
    const SIGEL_CLOAK: i32 = 30310;
    const SIGEL_HELL_KNIGHT: i32 = 149;
    let (mut world, mut rx, raina) = raina_world(85, ERTHEIA, EVISCERATOR);
    complete(&mut world, Q10472);
    menu(&mut world, 6, SIGEL_PHOENIX_KNIGHT);
    set_level(&mut world, PLAYER, 86);
    drain(&mut rx);

    event(&mut world, raina, "reawakenDualclassConfirm");
    assert!(
        served_html(&mut rx).unwrap().contains("90000000"),
        "no fee or cloak yet: the level-86 price"
    );
    give_item(&mut world, PLAYER, 990_010, 57, 100_000_000);
    give_item(&mut world, PLAYER, 990_011, SIGEL_CLOAK, 1);
    menu(&mut world, 5, SIGEL_HELL_KNIGHT);
    let p = player(&world, PLAYER);
    assert_eq!(p.class_id, SIGEL_HELL_KNIGHT);
    assert!(p.is_dual_class_active());
    assert_eq!(p.level, 85, "back to the dual-class start level");
    assert_eq!(item_count(&world, PLAYER, 57), 10_000_000, "90M taken");
    assert_eq!(
        item_count(&world, PLAYER, SIGEL_CLOAK),
        1,
        "the cloak comes back"
    );
    assert_eq!(item_count(&world, PLAYER, CHAOS_POMANDER), 2);
}

/// `AltDualClassWithoutQuest`: a subclass of 80+ becomes the dual class, which
/// the replace menu then leaves out (F92).
#[test]
fn raina_upgrades_a_subclass_to_dual_and_will_not_replace_it() {
    let (mut world, mut rx, raina) = raina_world(85, HUMAN, PHOENIX_KNIGHT);
    world.cfg.character.alt_dual_class_without_quest = true;
    complete(&mut world, Q10385);
    menu(&mut world, 1, GLADIATOR);
    event(&mut world, raina, "upgradeSubClassToDualClass");
    assert!(
        !player(&world, PLAYER).has_dual_class(),
        "the subclass is under 80"
    );

    set_level(&mut world, PLAYER, 80);
    event(&mut world, raina, "upgradeSubClassToDualClass");
    let p = player(&world, PLAYER);
    assert!(p.has_dual_class() && p.is_dual_class_active());

    drain(&mut rx);
    event(&mut world, raina, "removeSubclass");
    let html = served_html(&mut rx).unwrap();
    assert!(!offers(&html, 2, 1), "the dual slot is not offered: {html}");
    menu(&mut world, 2, 1);
    menu(&mut world, 4, WARLORD);
    assert_eq!(
        player(&world, PLAYER).class_id,
        GLADIATOR,
        "a forged replace is refused"
    );
}

fn know(world: &mut World, skill: i32, level: i32) {
    world
        .objects
        .get_component_mut::<data::model::components::skills::SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(skill, level);
}

fn knows(world: &World, skill: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::skills::SkillBook>(&PLAYER)
        .unwrap()
        .0
        .contains_key(&skill)
}

/// A retired support class changes once for free; the skills only it taught go
/// and their SP comes back.
#[test]
fn raina_changes_a_retired_support_class_once() {
    const BISHOP: i32 = 16;
    const SORCERER: i32 = 12;
    const PEACE: i32 = 1075;
    const ANTI_MAGIC: i32 = 146;
    let (mut world, mut rx, raina) = raina_world(60, HUMAN, BISHOP);
    know(&mut world, PEACE, 1);
    know(&mut world, ANTI_MAGIC, 5);
    let cost: i64 = world
        .data
        .skill_trees
        .complete_entries(BISHOP)
        .iter()
        .filter(|e| e.skill_id == PEACE && e.skill_level == 1)
        .map(|e| e.level_up_sp)
        .sum();
    assert!(cost > 0, "sanity: a Bishop buys Peace");
    let sp = player(&world, PLAYER).sp;

    event(&mut world, raina, "freeClassChange");
    let html = served_html(&mut rx).expect("the class list");
    assert!(html.contains("freeClassChange_12"), "{html}");
    assert!(!html.contains("freeClassChange_17"), "Prophet is gone too");
    assert!(!html.contains("freeClassChange_5\""), "no fighter class");

    event(&mut world, raina, "freeClassChange_12");
    let p = player(&world, PLAYER);
    assert_eq!((p.class_id, p.base_class_id), (SORCERER, SORCERER));
    assert_eq!(p.level, 60);
    assert_eq!(p.sp, sp + cost, "Peace refunded, nothing else");
    assert!(!knows(&world, PEACE));
    assert!(knows(&world, ANTI_MAGIC), "both classes teach it");

    drain(&mut rx);
    event(&mut world, raina, "freeClassChange_13");
    assert_eq!(player(&world, PLAYER).class_id, SORCERER, "only once");
}

/// A class id the list does not offer is refused, and so is a class that is
/// still taught.
#[test]
fn raina_refuses_a_forged_free_change() {
    let (mut world, mut rx, raina) = raina_world(60, HUMAN, 16);
    event(&mut world, raina, "freeClassChange");
    drain(&mut rx);
    for forged in [
        "freeClassChange_5",
        "freeClassChange_94",
        "freeClassChange_x",
    ] {
        event(&mut world, raina, forged);
        assert_eq!(player(&world, PLAYER).class_id, 16, "{forged}");
    }
    let (mut world, _rx, raina) = raina_world(60, HUMAN, GLADIATOR);
    event(&mut world, raina, "freeClassChange");
    event(&mut world, raina, "freeClassChange_3");
    assert_eq!(player(&world, PLAYER).class_id, GLADIATOR);
}

/// An awakened support lands on an awakened class of the same line.
#[test]
fn raina_changes_an_awakened_support() {
    const ISS_HIEROPHANT: i32 = 171;
    const FEOH_ARCHMAGE: i32 = 166;
    let (mut world, mut rx, raina) = raina_world(90, HUMAN, ISS_HIEROPHANT);
    event(&mut world, raina, "freeClassChange");
    drain(&mut rx);
    event(&mut world, raina, "freeClassChange_166");
    assert_eq!(player(&world, PLAYER).class_id, FEOH_ARCHMAGE);
}

/// No menu of hers offers a retired class.
#[test]
fn raina_offers_no_retired_class() {
    use data::model::class_names::is_retired;
    let (mut world, mut rx, raina) = raina_world(85, HUMAN, PHOENIX_KNIGHT);
    complete(&mut world, Q10385);
    event(&mut world, raina, "addSubclass");
    let html = served_html(&mut rx).expect("the class list");
    for c in data::model::class_names::all_class_ids().filter(|&c| is_retired(c)) {
        assert!(!offers(&html, 0, c), "class {c}");
    }
}

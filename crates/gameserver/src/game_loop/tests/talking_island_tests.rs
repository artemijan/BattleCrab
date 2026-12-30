//! Talking Island's newbie chain, first half: 10320, 10321, 10541–10544, the
//! Museum Dungeon (182) and the Pantheon and Toyron AIs, on the real
//! templates and htmls.

use super::*;
use crate::game_loop::quests;
use data::model::components::space::InMovie;

pub(super) const PLAYER: i32 = 7401;
pub(super) const SPOT: (i32, i32, i32) = (-114500, 255000, -1440);

const PANTHEON: i32 = 32972;
const THEODORE: i32 = 32975;
const SHANNON: i32 = 32974;
const GUIDE: i32 = 32981;
const DUMMY: i32 = 27457;
const TOYRON: i32 = 33004;
const DESK: i32 = 33126;
const THIEF: i32 = 23121;
const WILFORD: i32 = 30005;
const KATERINA: i32 = 30004;
const LECTOR: i32 = 30001;
const JACKSON: i32 = 30002;
const TREVOR: i32 = 32166;
const RIVIAN: i32 = 32147;

const Q10320: &str = "Q10320_LetsGoToTheCentralSquare";
const Q10321: &str = "Q10321_QualificationsOfTheSeeker";
const Q10541: &str = "Q10541_TrainLikeTheRealThing";
const Q10542: &str = "Q10542_SearchingForNewPower";
const Q10543: &str = "Q10543_SheddingWeight";
const Q10544: &str = "Q10544_SeekerSupplies";

const SOULSHOTS: i32 = 5789;
const BOOK: i32 = 17575;

pub(super) fn ti_world(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    set_level(&mut world, PLAYER, level);
    (world, rx)
}

/// An NPC next to the player.
pub(super) fn npc_here(world: &mut World, npc_id: i32) -> i32 {
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, SPOT.0 + 50, SPOT.1, SPOT.2, 0)
        .expect("spawned")
}

pub(super) fn complete(world: &mut World, quest: &str) {
    let qs = world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap();
    qs.0.entry(quest.to_string()).or_default().state = model::quest::state::COMPLETED;
}

/// Pantheon to Theodore (10320), Theodore to Shannon (10321). Over level 20
/// Pantheon turns the player away.
#[test]
fn q10320_and_q10321_walk_to_shannon() {
    let (mut world, mut rx) = ti_world(1);
    let pantheon = npc_here(&mut world, PANTHEON);
    let theodore = npc_here(&mut world, THEODORE);
    let shannon = npc_here(&mut world, SHANNON);

    talk(&mut world, pantheon, Q10320);
    assert!(any_html(&mut rx).contains("Pantheon"), "Pantheon's offer");
    event(&mut world, pantheon, Q10320, "32972-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10320), Some(1));
    event(&mut world, theodore, Q10320, "32975-02.html");
    assert!(quest_completed(&world, PLAYER, Q10320));

    talk(&mut world, theodore, Q10321);
    drain(&mut rx);
    event(&mut world, theodore, Q10321, "32975-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10321), Some(1));
    event(&mut world, shannon, Q10321, "32974-02.html");
    assert!(quest_completed(&world, PLAYER, Q10321));

    let (mut world, mut rx) = ti_world(21);
    let pantheon = npc_here(&mut world, PANTHEON);
    talk(&mut world, pantheon, Q10320);
    assert!(
        any_html(&mut rx).contains("below level 20"),
        "the level gate's page"
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10320), None, "not started");
    event(&mut world, pantheon, Q10320, "32972-03.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10320),
        None,
        "still not started"
    );
}

/// Four dummies, Shannon, the guide's buffs, four more, Shannon's reward.
/// F75: the guide's buff button does nothing before cond 3.
#[test]
fn q10541_trains_on_the_dummies() {
    let (mut world, _rx) = ti_world(5);
    complete(&mut world, Q10321);
    let shannon = npc_here(&mut world, SHANNON);
    let guide = npc_here(&mut world, GUIDE);
    talk(&mut world, shannon, Q10541);
    event(&mut world, shannon, Q10541, "32974-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10541), Some(1));

    let before = all_buff_ids(&world, PLAYER).len();
    event(&mut world, guide, Q10541, "buff");
    assert_eq!(
        all_buff_ids(&world, PLAYER).len(),
        before,
        "F75: no buffs at cond 1"
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10541), Some(1));

    for _ in 0..4 {
        let dummy = npc_here(&mut world, DUMMY);
        game_loop::npc::death::npc_do_die(&mut world, dummy, PLAYER);
    }
    assert_eq!(
        quest_cond(&world, PLAYER, Q10541),
        Some(2),
        "four dummies down"
    );
    talk(&mut world, shannon, Q10541);
    assert_eq!(quest_cond(&world, PLAYER, Q10541), Some(3));
    assert_eq!(quest_var_int(&world, PLAYER, Q10541, "KillCount"), 0);

    event(&mut world, guide, Q10541, "buff");
    assert_eq!(quest_cond(&world, PLAYER, Q10541), Some(4));
    assert!(
        all_buff_ids(&world, PLAYER).len() >= before + 8,
        "seven melodies and a harmony"
    );

    for _ in 0..4 {
        let dummy = npc_here(&mut world, DUMMY);
        game_loop::npc::death::npc_do_die(&mut world, dummy, PLAYER);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10541), Some(5));
    talk(&mut world, shannon, Q10541);
    assert!(quest_completed(&world, PLAYER, Q10541));
}

/// Shannon's shots (once — F76), the Museum, Toyron (F77: his own page),
/// the book, the thieves (skills only), and the reward.
#[test]
fn q10542_museum_run() {
    let (mut world, mut rx) = ti_world(10);
    complete(&mut world, Q10541);
    let shannon = npc_here(&mut world, SHANNON);
    talk(&mut world, shannon, Q10542);
    event(&mut world, shannon, Q10542, "check");
    assert_eq!(quest_cond(&world, PLAYER, Q10542), Some(1));
    assert_eq!(item_count(&world, PLAYER, SOULSHOTS), 100);
    event(&mut world, shannon, Q10542, "check");
    assert_eq!(
        item_count(&world, PLAYER, SOULSHOTS),
        100,
        "F76: shots once"
    );

    event(&mut world, shannon, "MuseumDungeon", "enter_instance");
    let id = world
        .instances
        .allowed_instance_of(PLAYER)
        .expect("entered");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10542),
        Some(2),
        "entering makes cond 2"
    );
    let npcs = |world: &World, npc_id: i32| -> Vec<i32> {
        world
            .instances
            .get(id)
            .unwrap()
            .npcs
            .iter()
            .copied()
            .filter(|&o| game_loop::npc::npc_id_of(world, o) == Some(npc_id))
            .collect()
    };
    let desks = npcs(&world, DESK);
    assert_eq!(desks.len(), 4);
    let book_desk: Vec<i32> = desks
        .iter()
        .copied()
        .filter(|d| {
            world
                .objects
                .get_component::<model::npc::Npc>(d)
                .and_then(|n| n.vars.get("book").copied())
                == Some(1)
        })
        .collect();
    assert_eq!(book_desk.len(), 1, "one desk holds the book");
    let toyron = npcs(&world, TOYRON)[0];

    let stand_by = |world: &mut World, npc: i32| {
        let p = *world.objects.get_component::<Position>(&npc).unwrap();
        let me = world
            .objects
            .get_component_mut::<Position>(&PLAYER)
            .unwrap();
        (me.x, me.y, me.z) = (p.x + 30, p.y, p.z);
    };
    stand_by(&mut world, toyron);
    talk(&mut world, toyron, Q10542);
    assert_eq!(quest_cond(&world, PLAYER, Q10542), Some(3));
    drain(&mut rx);
    event(&mut world, toyron, Q10542, "33004-02.html");
    assert!(
        any_html(&mut rx).contains("search around the bookshelf"),
        "F77: Toyron's own page"
    );

    // A desk without the book, then the right one.
    let wrong = *desks.iter().find(|d| **d != book_desk[0]).unwrap();
    stand_by(&mut world, wrong);
    world
        .objects
        .add_components(&PLAYER, data::model::components::player::LastFolkNpc(wrong));
    quests::notify_first_talk(&mut world, 1, PLAYER, wrong, DESK);
    assert_eq!(quest_cond(&world, PLAYER, Q10542), Some(3));
    stand_by(&mut world, book_desk[0]);
    drain(&mut rx);
    quests::notify_first_talk(&mut world, 1, PLAYER, book_desk[0], DESK);
    assert_eq!(quest_cond(&world, PLAYER, Q10542), Some(4));
    // Round 6: Java's "Watch out!" banner carries the effect flag.
    let banner =
        server_packets::ex_show_screen_message_npc_string_effect(1_032_322, 2, 4500, true, &[]);
    assert!(
        drain(&mut rx).contains(&banner),
        "the banner with its effect"
    );
    assert_eq!(item_count(&world, PLAYER, BOOK), 1);

    advance_world(&mut world, 20); // SPAWN_THIEFS_STAGE_1 after 1 s
    let thieves = npcs(&world, THIEF);
    assert_eq!(thieves.len(), 2, "two thieves jump out");

    // A plain hit does nothing; a skill hit takes half the HP.
    let thief = thieves[0];
    let max = f64::from(nvit(&world, thief).max_hp);
    let hit = game_loop::combat::DamageHit::default();
    assert_eq!(
        game_loop::combat::fire_damage_events(&mut world, PLAYER, thief, 50.0, hit),
        Some(game_loop::quests::DamageReturn::Terminate)
    );
    let skill = game_loop::combat::DamageHit {
        skill: true,
        ..Default::default()
    };
    assert_eq!(
        game_loop::combat::fire_damage_events(&mut world, PLAYER, thief, 50.0, skill),
        Some(game_loop::quests::DamageReturn::Override(max * 0.5))
    );

    game_loop::npc::death::npc_do_die(&mut world, thieves[0], PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10542), Some(4));
    game_loop::npc::death::npc_do_die(&mut world, thieves[1], PLAYER);
    assert_eq!(
        quest_cond(&world, PLAYER, Q10542),
        Some(5),
        "the last thief"
    );

    // "Speak with Toyron in order to return to Shannon": his
    // `museum_teleport` closes the instance and puts the player outside.
    stand_by(&mut world, toyron);
    event(&mut world, toyron, "Toyron", "museum_teleport");
    let (x, y, z) = SPOT;
    game_loop::death::teleport_player(&mut world, PLAYER, x, y, z);
    talk(&mut world, shannon, Q10542);
    event(&mut world, shannon, Q10542, "32974-08.html");
    assert!(quest_completed(&world, PLAYER, Q10542));
    assert_eq!(item_count(&world, PLAYER, SOULSHOTS), 200);
    assert_eq!(
        item_count(&world, PLAYER, BOOK),
        0,
        "the book is a quest item"
    );
}

/// F78: Wilford's weapons come once.
#[test]
fn q10543_weapons_once() {
    let (mut world, _rx) = ti_world(10);
    complete(&mut world, Q10542);
    let shannon = npc_here(&mut world, SHANNON);
    let wilford = npc_here(&mut world, WILFORD);
    talk(&mut world, shannon, Q10543);
    event(&mut world, shannon, Q10543, "32974-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10543), Some(1));
    assert_eq!(item_count(&world, PLAYER, 47601), 1, "the training log");
    event(&mut world, wilford, Q10543, "30005-03.html");
    assert!(quest_completed(&world, PLAYER, Q10543));
    assert_eq!(item_count(&world, PLAYER, 7821), 1);
    assert_eq!(item_count(&world, PLAYER, 47601), 0, "the log is taken");
    event(&mut world, wilford, Q10543, "30005-03.html");
    assert_eq!(item_count(&world, PLAYER, 7821), 1, "F78: once");
}

/// The four supply boxes, then the race master: an elf goes to Rivian, whose
/// page names him. F79: boxes only in turn, the reward once.
#[test]
fn q10544_supply_round() {
    let (mut world, mut rx) = ti_world(10);
    set_level_race(&mut world, PLAYER, 10, 1); // an elf
    complete(&mut world, Q10543);
    let wilford = npc_here(&mut world, WILFORD);
    let katerina = npc_here(&mut world, KATERINA);
    let lector = npc_here(&mut world, LECTOR);
    let jackson = npc_here(&mut world, JACKSON);
    let trevor = npc_here(&mut world, TREVOR);
    let rivian = npc_here(&mut world, RIVIAN);

    talk(&mut world, wilford, Q10544);
    event(&mut world, wilford, Q10544, "30005-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10544), Some(1));
    event(&mut world, jackson, Q10544, "30002-02.html");
    assert_eq!(
        item_count(&world, PLAYER, 39523),
        0,
        "F79: no armor box out of turn"
    );

    event(&mut world, katerina, Q10544, "30004-02.html");
    event(&mut world, lector, Q10544, "30001-02.html");
    event(&mut world, jackson, Q10544, "30002-02.html");
    event(&mut world, trevor, Q10544, "32166-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10544), Some(6), "an elf's cond");
    drain(&mut rx);
    talk(&mut world, trevor, Q10544);
    assert!(
        any_html(&mut rx).contains("Administrative Office"),
        "F79: the reminder"
    );

    talk(&mut world, rivian, Q10544);
    let page = any_html(&mut rx);
    assert!(
        !page.contains("%name%") && page.contains("supply items"),
        "{page}"
    );
    event(&mut world, rivian, Q10544, "32153-03.html");
    assert!(quest_completed(&world, PLAYER, Q10544));
    assert_eq!(item_count(&world, PLAYER, 112), 2, "two earrings");
    assert_eq!(
        item_count(&world, PLAYER, 39525),
        0,
        "boxes are quest items"
    );
    event(&mut world, rivian, Q10544, "32153-03.html");
    assert_eq!(item_count(&world, PLAYER, 112), 2, "F79: the reward once");
}

/// Pantheon asks about destiny every ten seconds, points a player who has not
/// begun 10320 at the tutorial, and lets only level 20 into the museum.
#[test]
fn pantheon_points_at_the_tutorial_and_spams() {
    const DESTINY: i32 = 1_811_291;
    const BEGIN_TUTORIAL_QUESTS: i32 = 1_600_026;
    let (mut world, mut rx) = ti_world(5);
    let pantheon = npc_here(&mut world, PANTHEON);
    for _ in 0..2 {
        drain(&mut rx);
        pass(&mut world, 11);
        assert!(says(&drain(&mut rx), DESTINY), "every ten seconds");
    }
    world.objects.add_components(
        &PLAYER,
        data::model::components::player::LastFolkNpc(pantheon),
    );
    quests::notify_first_talk(&mut world, 1, PLAYER, pantheon, PANTHEON);
    let out = drain(&mut rx);
    assert!(
        out.iter().any(|p| decode_npc_html(p).is_some()),
        "Pantheon's chat window"
    );
    assert!(says(&out, BEGIN_TUTORIAL_QUESTS), "not begun yet");
    event(&mut world, pantheon, "Pantheon", "teleport_museum");
    assert!(
        any_html(&mut rx).contains("not sufficient for the museum"),
        "under level 20: no museum"
    );
    assert_eq!(pos(&world, PLAYER), (SPOT.0, SPOT.1));

    talk(&mut world, pantheon, Q10320);
    event(&mut world, pantheon, Q10320, "32972-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10320), Some(1));
    drain(&mut rx);
    quests::notify_first_talk(&mut world, 1, PLAYER, pantheon, PANTHEON);
    let out = drain(&mut rx);
    assert!(
        out.iter().any(|p| decode_npc_html(p).is_some()),
        "the window still opens"
    );
    assert!(!says(&out, BEGIN_TUTORIAL_QUESTS), "begun: no pointer");

    set_level(&mut world, PLAYER, 20);
    event(&mut world, pantheon, "Pantheon", "teleport_museum");
    assert_eq!(pos(&world, PLAYER), (-114_711, 243_911), "the museum");
}

const Q10330: &str = "Q10330_ToTheRuinsOfYeSagira";
const Q10362: &str = "Q10362_CertificationOfTheSeeker";
const Q10363: &str = "Q10363_RequestOfTheSeeker";
const Q10364: &str = "Q10364_ObligationsOfTheSeeker";
const Q10365: &str = "Q10365_ForTheSearchdogKing";
const Q10366: &str = "Q10366_ReportOnTheSituationAtTheRuins";

const FRANCO: i32 = 32153;
const MILA: i32 = 30006;
const LAKCIS: i32 = 32977;
const CHESHA: i32 = 33449;
const NAGEL: i32 = 33450;
const CELIN: i32 = 33451;
const WALTER: i32 = 33452;
const DEP: i32 = 33453;
const SEBION: i32 = 32978;

/// Kill `npc_id` next to the player.
pub(super) fn kill(world: &mut World, npc_id: i32) {
    let mob = npc_here(world, npc_id);
    game_loop::npc::death::npc_do_die(world, mob, PLAYER);
}

/// The master of the player's race offers the quest, another race's master
/// does not. F80: Lakcis pays only after Mila.
#[test]
fn q10330_to_the_ruins() {
    let (mut world, mut rx) = ti_world(8);
    complete(&mut world, Q10544);
    let rivian = npc_here(&mut world, RIVIAN);
    let franco = npc_here(&mut world, FRANCO);
    let mila = npc_here(&mut world, MILA);
    let lakcis = npc_here(&mut world, LAKCIS);
    talk(&mut world, rivian, Q10330);
    let elf_page = any_html(&mut rx);
    talk(&mut world, franco, Q10330);
    let human_page = any_html(&mut rx);
    assert_ne!(elf_page, human_page, "Rivian turns a human away");
    event(&mut world, franco, Q10330, "32153-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10330), Some(1));

    event(&mut world, lakcis, Q10330, "32977-02.html");
    assert!(
        !quest_completed(&world, PLAYER, Q10330),
        "F80: not before Mila"
    );
    event(&mut world, mila, Q10330, "32169-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10330), Some(2));
    event(&mut world, lakcis, Q10330, "32977-02.html");
    assert!(quest_completed(&world, PLAYER, Q10330));
    assert_eq!(item_count(&world, PLAYER, 875), 2, "two Rings of Knowledge");
}

/// Ten of each husk for Chesha; F81: her button does not undo cond 3.
#[test]
fn q10362_ten_of_each() {
    let (mut world, _rx) = ti_world(10);
    complete(&mut world, Q10330);
    let lakcis = npc_here(&mut world, LAKCIS);
    let chesha = npc_here(&mut world, CHESHA);
    let nagel = npc_here(&mut world, NAGEL);
    talk(&mut world, lakcis, Q10362);
    event(&mut world, lakcis, Q10362, "32977-04.htm");
    event(&mut world, chesha, Q10362, "33449-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10362), Some(2));
    for _ in 0..12 {
        kill(&mut world, 22992);
    }
    assert_eq!(
        quest_cond(&world, PLAYER, Q10362),
        Some(2),
        "crawlers still due"
    );
    for _ in 0..10 {
        kill(&mut world, 22991);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10362), Some(3));
    // Round 6: through cond 0, as Java's `setCond(0)`: step 2 shows skipped.
    assert_eq!(
        quest_var_int(&world, PLAYER, Q10362, "__compltdStateFlags"),
        0x8000_0005u32 as i32
    );
    event(&mut world, chesha, Q10362, "33449-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10362), Some(3), "F81");
    event(&mut world, nagel, Q10362, "33450-02.html");
    assert!(quest_completed(&world, PLAYER, Q10362));
}

/// 10363 to 10366: the drops (topped up to the limit, where the next kill
/// moves the quest), then the kill count.
#[test]
fn q10363_to_q10366_through_the_ruins() {
    let (mut world, _rx) = ti_world(17);
    complete(&mut world, Q10362);
    let nagel = npc_here(&mut world, NAGEL);
    let celin = npc_here(&mut world, CELIN);
    let walter = npc_here(&mut world, WALTER);
    let dep = npc_here(&mut world, DEP);
    let sebion = npc_here(&mut world, SEBION);

    talk(&mut world, nagel, Q10363);
    event(&mut world, nagel, Q10363, "33450-03.htm");
    give_item(&mut world, PLAYER, 990_001, 47606, 15);
    kill(&mut world, 22996);
    assert_eq!(quest_cond(&world, PLAYER, Q10363), Some(2));
    event(&mut world, celin, Q10363, "33451-02.html");
    assert!(quest_completed(&world, PLAYER, Q10363));
    assert_eq!(item_count(&world, PLAYER, 47606), 0);

    // `set_level` leaves the exp at 0; the rewards' exp re-levels the player.
    set_level(&mut world, PLAYER, 17);
    talk(&mut world, celin, Q10364);
    event(&mut world, celin, Q10364, "33451-03.html");
    event(&mut world, walter, Q10364, "33452-04.html");
    give_item(&mut world, PLAYER, 990_002, 17578, 5);
    kill(&mut world, 22994);
    assert_eq!(quest_cond(&world, PLAYER, Q10364), Some(3));
    event(&mut world, dep, Q10364, "33453-04.html");
    assert!(quest_completed(&world, PLAYER, Q10364));
    assert_eq!(item_count(&world, PLAYER, 37), 1, "Leather Shoes");

    set_level(&mut world, PLAYER, 17);
    talk(&mut world, dep, Q10365);
    event(&mut world, dep, Q10365, "33453-04.htm");
    give_item(&mut world, PLAYER, 990_003, 47607, 20);
    kill(&mut world, 22993);
    assert_eq!(quest_cond(&world, PLAYER, Q10365), Some(2));
    event(&mut world, sebion, Q10365, "32978-02.html");
    assert!(quest_completed(&world, PLAYER, Q10365));

    set_level(&mut world, PLAYER, 17);
    talk(&mut world, sebion, Q10366);
    event(&mut world, sebion, Q10366, "32978-03.htm");
    for _ in 0..39 {
        kill(&mut world, 22995);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10366), Some(1));
    kill(&mut world, 23122);
    assert_eq!(quest_cond(&world, PLAYER, Q10366), Some(2), "forty husks");
    event(&mut world, sebion, Q10366, "32978-06.html");
    assert!(quest_completed(&world, PLAYER, Q10366));
}

/// Round 5: 10364 and 10365 move on from their drops through cond 0, as
/// Java's `setCond(0)` does, so the quest log's step flags are Java's: 10364
/// shows step 2 as skipped (steps 1 and 3 done), 10365 steps 1 and 2.
#[test]
fn q10364_and_q10365_drops_move_the_cond_through_zero() {
    const FLAGS: &str = "__compltdStateFlags";
    let (mut world, _rx) = ti_world(17);
    complete(&mut world, Q10363);
    let celin = npc_here(&mut world, CELIN);
    let walter = npc_here(&mut world, WALTER);
    let dep = npc_here(&mut world, DEP);

    talk(&mut world, celin, Q10364);
    event(&mut world, celin, Q10364, "33451-03.html");
    event(&mut world, walter, Q10364, "33452-04.html");
    give_item(&mut world, PLAYER, 990_004, 17578, 5);
    kill(&mut world, 22994);
    assert_eq!(quest_cond(&world, PLAYER, Q10364), Some(3));
    assert_eq!(
        quest_var_int(&world, PLAYER, Q10364, FLAGS),
        0x8000_0005u32 as i32
    );
    event(&mut world, dep, Q10364, "33453-04.html");
    assert!(quest_completed(&world, PLAYER, Q10364));

    set_level(&mut world, PLAYER, 17);
    talk(&mut world, dep, Q10365);
    event(&mut world, dep, Q10365, "33453-04.htm");
    give_item(&mut world, PLAYER, 990_005, 47607, 20);
    kill(&mut world, 22993);
    assert_eq!(quest_cond(&world, PLAYER, Q10365), Some(2));
    assert_eq!(
        quest_var_int(&world, PLAYER, Q10365, FLAGS),
        0x8000_0003u32 as i32
    );
}

/// The devices teleport; the observatory's movie plays once.
#[test]
fn ye_sagira_devices_teleport_and_play_the_ruins_movie_once() {
    use crate::scripts::ai::areas::talking_island::ye_segira_teleport_device::on_player_create;
    assert_eq!(on_player_create(1).len(), 1);
    assert!(on_player_create(6).is_empty());

    let (mut world, _rx) = ti_world(10);
    game_loop::helpers::set_player_var(&mut world, PLAYER, "TI_YESEGIRA_MOVIE", "true");
    let device = npc_here(&mut world, 33180);
    event(&mut world, device, "YeSegiraTeleportDevice", "observatory");
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    assert!(
        (p.x + 114675).abs() <= 50 && (p.y - 230171).abs() <= 50,
        "{p:?}"
    );
    let movie = world.objects.get_component::<InMovie>(&PLAYER).unwrap();
    let movie_id = movie.movie_id;
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "TI_YESEGIRA_MOVIE"),
        None
    );

    // Watched to the end; the second trip only teleports.
    game_loop::admin::effects::handle_end_scene_player(&mut world, 1, &movie_id.to_le_bytes());
    assert!(!world.objects.has_component::<InMovie>(&PLAYER));
    set_position(&mut world, PLAYER, SPOT);
    event(&mut world, device, "YeSegiraTeleportDevice", "observatory");
    assert!(
        (pos(&world, PLAYER).1 - 230_171).abs() <= 50,
        "teleported again"
    );
    assert!(!world.objects.has_component::<InMovie>(&PLAYER));
}

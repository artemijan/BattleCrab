//! Talking Island's newbie chain, first half: 10320, 10321, 10541–10544, the
//! Museum Dungeon (182) and the Pantheon and Toyron AIs, on the real
//! templates and htmls.

use super::*;
use crate::game_loop::quests;
use crate::model::components::space::InMovie;

const PLAYER: i32 = 7401;
const SPOT: (i32, i32, i32) = (-114500, 255000, -1440);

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

fn ti_world(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    set_level(&mut world, PLAYER, level);
    (world, rx)
}

/// An NPC next to the player.
fn npc_here(world: &mut World, npc_id: i32) -> i32 {
    game_loop::npc::spawn_npc_at(world, npc_id, SPOT.0 + 50, SPOT.1, SPOT.2, 0).expect("spawned")
}

fn event(world: &mut World, npc: i32, script: &str, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_{npc}_Script {script} {event}")),
    );
}

fn talk(world: &mut World, npc: i32, quest: &str) {
    handle_request_bypass_to_server(world, 1, &bypass_body(&format!("npc_{npc}_Script {quest}")));
}

fn complete(world: &mut World, quest: &str) {
    let qs = world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap();
    qs.0.entry(quest.to_string()).or_default().state = model::quest::state::COMPLETED;
}

/// A new non-Ertheia character is flagged for the presentation movie, which
/// plays once, on the first walk into the square.
#[test]
fn q10320_presentation_movie_plays_once() {
    use crate::scripts::q10320_lets_go_to_the_central_square::on_player_create;
    assert_eq!(
        on_player_create(0),
        vec![("TI_presentation_movie".to_string(), "true".to_string())]
    );
    assert!(on_player_create(6).is_empty(), "no movie for an Ertheia");

    let (mut world, _rx) = ti_world(1);
    game_loop::helpers::set_player_var(&mut world, PLAYER, "TI_presentation_movie", "true");
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 200034);
    assert!(
        world.objects.has_component::<InMovie>(&PLAYER),
        "the movie plays"
    );
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "TI_presentation_movie"),
        None,
        "and is spent"
    );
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
        game_loop::npc::npc_do_die(&mut world, dummy, PLAYER);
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
        game_loop::npc::npc_do_die(&mut world, dummy, PLAYER);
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
    world.objects.add_components(
        &PLAYER,
        crate::model::components::player::LastFolkNpc(wrong),
    );
    quests::notify_first_talk(&mut world, 1, PLAYER, wrong, DESK);
    assert_eq!(quest_cond(&world, PLAYER, Q10542), Some(3));
    stand_by(&mut world, book_desk[0]);
    quests::notify_first_talk(&mut world, 1, PLAYER, book_desk[0], DESK);
    assert_eq!(quest_cond(&world, PLAYER, Q10542), Some(4));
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
        Some(0.0)
    );
    let skill = game_loop::combat::DamageHit {
        skill: true,
        ..Default::default()
    };
    assert_eq!(
        game_loop::combat::fire_damage_events(&mut world, PLAYER, thief, 50.0, skill),
        Some(max * 0.5)
    );

    game_loop::npc::npc_do_die(&mut world, thieves[0], PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10542), Some(4));
    game_loop::npc::npc_do_die(&mut world, thieves[1], PLAYER);
    assert_eq!(
        quest_cond(&world, PLAYER, Q10542),
        Some(5),
        "the last thief"
    );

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

#[test]
fn pantheon_points_at_the_tutorial_and_spams() {
    let (mut world, mut rx) = ti_world(5);
    let pantheon = npc_here(&mut world, PANTHEON);
    world.objects.add_components(
        &PLAYER,
        crate::model::components::player::LastFolkNpc(pantheon),
    );
    quests::notify_first_talk(&mut world, 1, PLAYER, pantheon, PANTHEON);
    let out = drain(&mut rx);
    assert!(
        out.iter().any(|p| decode_npc_html(p).is_some()),
        "Pantheon's chat window"
    );
    event(&mut world, pantheon, "Pantheon", "teleport_museum");
    assert!(
        any_html(&mut rx).contains("not sufficient for the museum"),
        "under level 20: no museum"
    );
}

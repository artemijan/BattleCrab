//! The end of the Seven Signs story, 10293–10296, in the Library of Sages
//! and the Monastery of Silence.

use super::ai_others_tests::says;
use super::freya_line_tests::{beside, inner, inner_talk, inside, seconds, stand_by};
use super::level_81_tests::created;
use super::talking_island_tests::{PLAYER, complete, event, talk, ti_world};
use super::*;
use crate::model::components::player::{AdminFlags, AdminVisuals};
use crate::model::components::space::{InMovie, Position};
use game_loop::space::instances;

const Q10292: &str = "Q10292_SevenSignsGirlOfDoubt";
const Q10293: &str = "Q10293_SevenSignsForbiddenBookOfTheElmoreAdenKingdom";
const Q10294: &str = "Q10294_SevenSignsToTheMonasteryOfSilence";
const Q10295: &str = "Q10295_SevenSignsSolinasTomb";
const Q10296: &str = "Q10296_SevenSignsOneWhoSeeksThePowerOfTheSeal";
const LIBRARY: &str = "SSQLibraryOfSages";
const MONASTERY: &str = "SSQMonasteryOfSilence";
const ELCADIA: i32 = 32787;
const ERIS: i32 = 32792;

fn at(world: &World, oid: i32) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&oid).unwrap();
    (p.x, p.y)
}

fn die(world: &mut World, npc: i32) {
    game_loop::npc::npc_do_die(world, npc, PLAYER);
}

/// What the one NPC of `npc_id` in the player's instance says to a click.
fn click(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, npc_id: i32) -> String {
    let npc = inner(world, npc_id)[0];
    stand_by(world, npc);
    drain(rx);
    game_loop::quests::dispatch::notify_first_talk(world, 1, PLAYER, npc, npc_id);
    any_html(rx)
}

/// The player next to the NPC of `npc_id` in their instance, its button
/// pressed.
fn press(world: &mut World, npc_id: i32, script: &str, button: &str) {
    let npc = inner(world, npc_id)[0];
    stand_by(world, npc);
    event(world, npc, script, button);
}

fn set_subclass(world: &mut World, index: i32) {
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .class_index = index as _;
}

/// The movie the player is watching, which then ends.
fn movie(world: &mut World) -> Option<i32> {
    let movie = world
        .objects
        .get_component::<InMovie>(&PLAYER)
        .map(|m| m.movie_id);
    world.objects.remove_component::<InMovie>(&PLAYER);
    movie
}

fn door_open(world: &World, door_id: i32) -> bool {
    super::instance_script_tests::door_open(world, inside(world), door_id)
}

fn script_ctx<R>(
    world: &mut World,
    quest: &str,
    f: impl FnOnce(&mut game_loop::quests::QuestCtx) -> R,
) -> R {
    let script = world.quests.by_name(quest).unwrap().clone();
    f(&mut game_loop::quests::QuestCtx::new_for_test(
        world, 1, PLAYER, script,
    ))
}

/// Sophia, Elcadia, Solina's biography. F176, F210.
#[test]
fn q10293_forbidden_book() {
    let (mut world, mut rx) = ti_world(81);
    let elcadia = beside(&mut world, 32784);
    created(&mut world, Q10293);
    event(&mut world, elcadia, Q10293, "32784-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10293), Some(0), "F176: 10292");
    complete(&mut world, Q10292);
    event(&mut world, elcadia, Q10293, "32784-04.html");
    event(&mut world, elcadia, Q10293, "REWARD");
    assert_eq!(quest_cond(&world, PLAYER, Q10293), Some(1), "F210: cond 8");

    let sophia = beside(&mut world, 32596);
    talk(&mut world, sophia, LIBRARY);
    assert_ne!(inside(&world), 0);
    for dead in [32861, 32785, 32809, 32810, 32811, 32812, 32813] {
        let html = click(&mut world, &mut rx, dead);
        assert!(html.contains("bypass"), "F210: {dead} answers: {html}");
    }
    press(&mut world, 32861, Q10293, "32861-04.html");
    inner_talk(&mut world, 32785, Q10293);
    press(&mut world, 32861, Q10293, "32861-08.html");
    press(&mut world, 32785, Q10293, "32785-07.html");
    press(&mut world, 32809, Q10293, "32809-02.html");
    assert_eq!(item_count(&world, PLAYER, 17213), 0, "not yet");
    press(&mut world, 32861, Q10293, "32861-11.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10293), Some(6));

    press(&mut world, 32861, LIBRARY, "TELEPORT2");
    assert_eq!(at(&world, PLAYER), (37355, -50065));
    let companion = inner(&world, 32785)[0];
    assert_eq!(at(&world, companion), (37355, -50065), "with Elcadia");
    press(&mut world, 32810, Q10293, "32810-02.html");
    press(&mut world, 32809, Q10293, "32809-02.html");
    assert_eq!(item_count(&world, PLAYER, 17213), 1);
    assert!(click(&mut world, &mut rx, 32863).contains("32863-02"));
    press(&mut world, 32863, LIBRARY, "ENTER");
    assert_eq!(at(&world, PLAYER), (37063, -49813));
    inner_talk(&mut world, 32785, Q10293);
    assert_eq!(quest_cond(&world, PLAYER, Q10293), Some(8));
    press(&mut world, 32861, LIBRARY, "exit");
    assert_eq!(inside(&world), 0);

    stand_by(&mut world, elcadia);
    set_subclass(&mut world, 1);
    event(&mut world, elcadia, Q10293, "REWARD");
    assert_eq!(quest_cond(&world, PLAYER, Q10293), Some(8), "main class");
    set_subclass(&mut world, 0);
    event(&mut world, elcadia, Q10293, "REWARD");
    assert!(quest_completed(&world, PLAYER, Q10293));
    assert_eq!(item_count(&world, PLAYER, 17213), 0);
}

/// Elcadia talks every ten seconds and comes along; whoever comes back finds
/// one of her, not two. F210.
#[test]
fn elcadia_keeps_up_in_the_library() {
    let (mut world, mut rx) = ti_world(81);
    let sophia = beside(&mut world, 32596);
    talk(&mut world, sophia, LIBRARY);
    let elcadia = inner(&world, 32785)[0];
    drain(&mut rx);
    let spoke = |out: &[Vec<u8>]| (1029351..=1029354).any(|line| says(out, line));
    seconds(&mut world, 2);
    assert!(!spoke(&drain(&mut rx)));
    seconds(&mut world, 2);
    assert!(spoke(&drain(&mut rx)), "after three seconds");
    let (x, y) = at(&world, PLAYER);
    game_loop::death::teleport_player(&mut world, PLAYER, x + 250, y, -1128);
    advance_world(&mut world, crate::scheduler::ms_to_ticks(12_000u64));
    assert!(spoke(&drain(&mut rx)), "and every ten");
    assert_ne!(at(&world, elcadia), (x, y), "she follows");

    let library = inside(&world);
    game_loop::quests::dispatch::notify_instance_enter(&mut world, PLAYER, library, false);
    assert_eq!(inner(&world, 32785), vec![elcadia], "F210: one Elcadia");
    assert_eq!(at(&world, elcadia), at(&world, PLAYER));

    // Sent off in mid-stride, she does not walk on from where she was.
    let (x, y) = at(&world, PLAYER);
    game_loop::death::teleport_player(&mut world, PLAYER, x - 250, y, -1128);
    let walking = |world: &World| {
        world
            .objects
            .has_component::<crate::model::components::space::Movement>(&elcadia)
    };
    for _ in 0..150 {
        if walking(&world) {
            break;
        }
        advance_world(&mut world, 1);
    }
    assert!(walking(&world));
    press(&mut world, 32861, LIBRARY, "TELEPORT2");
    advance_world(&mut world, crate::scheduler::ms_to_ticks(1_000u64));
    let (x, y) = at(&world, elcadia);
    assert!(
        (x - 37355).abs() < 150 && (y + 50065).abs() < 150,
        "{x} {y}"
    );
}

/// Through the Odd Globe.
fn to_monastery(world: &mut World) {
    let globe = beside(world, 32815);
    talk(world, globe, MONASTERY);
    assert_ne!(inside(world), 0, "in the monastery");
}

/// The books of the four rooms. F176, F210.
#[test]
fn q10294_to_the_monastery_of_silence() {
    let (mut world, mut rx) = ti_world(81);
    let elcadia = beside(&mut world, 32784);
    created(&mut world, Q10294);
    event(&mut world, elcadia, Q10294, "32784-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10294), Some(0), "F176: 10293");
    complete(&mut world, Q10293);
    event(&mut world, elcadia, Q10294, "32784-05.html");
    event(&mut world, elcadia, Q10294, "RIGHT_BOOK1");
    to_monastery(&mut world);
    for dead in [ERIS, 32817, 32818, 32819, ELCADIA] {
        let html = click(&mut world, &mut rx, dead);
        assert!(html.contains("bypass"), "F210: {dead} answers: {html}");
    }

    // F210: the blessing is the player's.
    let blessed = |world: &World, oid| {
        world
            .objects
            .get_component::<Buffs>(&oid)
            .is_some_and(|b| b.0.iter().any(|b| b.skill_id == 6714))
    };
    press(&mut world, ELCADIA, Q10294, "BUFF");
    assert!(blessed(&world, PLAYER));
    let companion = inner(&world, ELCADIA)[0];
    assert!(!blessed(&world, companion));

    press(&mut world, ERIS, Q10294, "32792-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10294), Some(2));
    press(&mut world, ERIS, Q10294, "RIGHT_BOOK1");
    press(&mut world, ERIS, MONASTERY, "TELE2");
    assert_eq!(at(&world, PLAYER), (85794, -249788));
    assert_eq!(movie(&mut world), None);
    seconds(&mut world, 3);
    assert_eq!(movie(&mut world), Some(24));
    inner_talk(&mut world, 32803, Q10294);
    assert_eq!(quest_cond(&world, PLAYER, Q10294), Some(2), "F210: no book");

    for (device, way, room) in [
        (32817, "EAST", (88665, -249784)),
        (32818, "WEST", (82531, -249405)),
        (32819, "NORTH", (85792, -252336)),
        (32820, "SOUTH", (85798, -246566)),
    ] {
        press(&mut world, device, MONASTERY, way);
        assert_eq!(at(&world, PLAYER), room);
        let companion = inner(&world, ELCADIA)[0];
        assert_eq!(at(&world, companion), room);
    }

    press(&mut world, 32821, Q10294, "RIGHT_BOOK1");
    press(&mut world, 32821, Q10294, "RIGHT_BOOK1");
    seconds(&mut world, 21);
    assert!(inner(&world, 32888).is_empty());
    seconds(&mut world, 2);
    assert_eq!(inner(&world, 32888).len(), 1);
    assert_eq!(inner(&world, 27415).len(), 1);
    assert_eq!(inner(&world, 22125).len(), 2);
    press(&mut world, 32825, Q10294, "RIGHT_BOOK2");
    let judes = inner(&world, 32797).len();
    press(&mut world, 32829, Q10294, "RIGHT_BOOK3");
    press(&mut world, 32829, Q10294, "RIGHT_BOOK3");
    assert_eq!(inner(&world, 32797).len(), judes + 1, "F210: once");
    assert_eq!(movie(&mut world), None);
    press(&mut world, 32833, Q10294, "RIGHT_BOOK4");
    assert_eq!(movie(&mut world), Some(25), "the last one");
    inner_talk(&mut world, 32803, Q10294);
    assert_eq!(quest_cond(&world, PLAYER, Q10294), Some(3));

    // F210: whoever leaves now may come back.
    press(&mut world, ERIS, MONASTERY, "EXIT");
    assert_eq!(inside(&world), 0);
    let globe = beside(&mut world, 32815);
    drain(&mut rx);
    talk(&mut world, globe, Q10294);
    assert!(any_html(&mut rx).contains(MONASTERY));
    talk(&mut world, globe, MONASTERY);
    set_subclass(&mut world, 1);
    press(&mut world, ERIS, Q10294, "32792-08.html");
    assert!(!quest_completed(&world, PLAYER, Q10294), "F210: main class");
    set_subclass(&mut world, 0);
    press(&mut world, ERIS, Q10294, "32792-08.html");
    assert!(quest_completed(&world, PLAYER, Q10294));
}

/// What Elcadia says as she goes depends on the tomb; in a fight she helps.
#[test]
fn elcadia_in_the_monastery() {
    let (mut world, mut rx) = ti_world(81);
    to_monastery(&mut world);
    drain(&mut rx);
    seconds(&mut world, 4);
    let out = drain(&mut rx);
    assert!((1029450..=1029452).any(|line| says(&out, line)));
    created(&mut world, Q10295);
    seconds(&mut world, 10);
    assert!(says(&drain(&mut rx), 1029552), "the relics");
    complete(&mut world, Q10295);
    seconds(&mut world, 10);
    let out = drain(&mut rx);
    assert!(!(1029450..=1029552).any(|line| says(&out, line)), "nothing");
    let until = world.tick + crate::scheduler::ms_to_ticks(15_000u64);
    world
        .objects
        .get_component_mut::<crate::model::components::combat::AttackState>(&PLAYER)
        .unwrap()
        .stance_until_tick = until;
    seconds(&mut world, 10);
    assert!(says(&drain(&mut rx), 1029550), "in a fight");
}

const RELICS: [(i32, &str, i32, &str, i32, i32); 4] = [
    (
        32857,
        "32857-02.html",
        32841,
        "enable_staff_guardian",
        18952,
        17231,
    ),
    (
        32858,
        "32858-02.html",
        32840,
        "enable_sword_guardian",
        18953,
        17230,
    ),
    (
        32860,
        "32860-02.html",
        32839,
        "enable_shield_guardian",
        18954,
        17229,
    ),
    (
        32859,
        "32859-02.html",
        32838,
        "enable_scroll_guardian",
        18955,
        17228,
    ),
];

fn barrier(world: &World, guardian: i32) -> (bool, bool) {
    (
        world
            .objects
            .get_component::<AdminFlags>(&guardian)
            .is_some_and(|f| f.invul),
        world
            .objects
            .get_component::<AdminVisuals>(&guardian)
            .is_some_and(|v| v.0.contains(&33)),
    )
}

/// Relics, guardians, the trap, Solina. F176, F210.
#[test]
fn q10295_solinas_tomb() {
    let (mut world, mut rx) = ti_world(81);
    to_monastery(&mut world);
    created(&mut world, Q10295);
    let eris = inner(&world, ERIS)[0];
    stand_by(&mut world, eris);
    drain(&mut rx);
    talk(&mut world, eris, Q10295);
    assert!(!any_html(&mut rx).is_empty(), "F210: a refusal is said");
    event(&mut world, eris, Q10295, "32792-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10295), Some(0), "F176: 10294");
    complete(&mut world, Q10294);
    event(&mut world, eris, Q10295, "32792-03.htm");
    drain(&mut rx);
    event(&mut world, eris, Q10295, "intro_movie");
    assert_eq!(at(&world, PLAYER), (45545, -249423));
    assert!(says(&drain(&mut rx), 21100206), "the altars glow");
    assert_eq!(movie(&mut world), Some(26));

    for (altar, take, device, enable, guardian, relic) in RELICS {
        let guardian = inner(&world, guardian)[0];
        assert_eq!(barrier(&world, guardian), (true, true));
        press(&mut world, device, Q10295, enable);
        assert_eq!(barrier(&world, guardian), (true, true), "F210: no relic");
        assert!(!door_open(&world, 21100001));
        press(&mut world, altar, Q10295, take);
        press(&mut world, altar, Q10295, take);
        assert_eq!(item_count(&world, PLAYER, relic), 1);
    }
    for wall in [21100001, 21100006, 21100010, 21100014] {
        assert!(door_open(&world, wall), "{wall}");
    }
    for (_, _, device, enable, guardian, relic) in RELICS {
        assert_eq!(movie(&mut world), None);
        let guardian = inner(&world, guardian)[0];
        press(&mut world, device, Q10295, enable);
        assert_eq!(item_count(&world, PLAYER, relic), 0);
        assert_eq!(barrier(&world, guardian), (false, false));
        stand_by(&mut world, guardian);
        die(&mut world, guardian);
    }
    assert_eq!(movie(&mut world), Some(27), "the fourth");

    stand_by(&mut world, eris);
    drain(&mut rx);
    talk(&mut world, eris, Q10295);
    assert!(any_html(&mut rx).contains("teleport_to_room"), "F210");
    event(&mut world, eris, Q10295, "teleport_to_room_2");
    assert_ne!(at(&world, PLAYER), (55955, -250394), "not yet");
    event(&mut world, eris, Q10295, "teleport_to_room");
    assert_eq!(at(&world, PLAYER), (56078, -252944));
    press(&mut world, 32843, Q10295, "activate_trap");
    press(&mut world, 32843, Q10295, "activate_trap");
    let mut trap = inner(&world, 27403);
    trap.extend(inner(&world, 27404));
    assert_eq!(trap.len(), 28, "F210: sprung once");
    assert!(door_open(&world, 21100101));

    // Starting the room over empties it.
    press(&mut world, 32837, Q10295, "teleport_to_room");
    assert!(inner(&world, 27403).is_empty());
    assert!(!door_open(&world, 21100101));
    press(&mut world, 32843, Q10295, "activate_trap");
    let mut trap = inner(&world, 27403);
    trap.extend(inner(&world, 27404));
    let tomb = inner(&world, 32843)[0];
    stand_by(&mut world, tomb);
    for &monster in &trap[..26] {
        die(&mut world, monster);
    }
    assert!(!door_open(&world, 21100018));
    die(&mut world, trap[26]);
    assert!(door_open(&world, 21100018), "one left is none");
    assert!(
        click(&mut world, &mut rx, 32843).contains("stone wall"),
        "F210: the tomb knows"
    );

    press(&mut world, 32842, Q10295, "teleport_to_room_2");
    assert_eq!(at(&world, PLAYER), (55955, -250394));
    press(&mut world, 32793, Q10295, "32793-04.html");
    press(&mut world, 32793, Q10295, "32793-08.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10295), Some(3));
    press(&mut world, 32793, Q10295, "32793-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10295), Some(3), "F210");
    press(&mut world, 32793, Q10295, "teleport_back");
    assert_eq!(at(&world, PLAYER), (120727, -86868));
    stand_by(&mut world, eris);
    talk(&mut world, eris, Q10295);
    assert!(quest_completed(&world, PLAYER, Q10295));
}

/// A new monastery has a new tomb: relics and guardians start over, but
/// four dead guardians stay done. F210.
#[test]
fn q10295_a_new_tomb_starts_over() {
    let (mut world, _rx) = ti_world(81);
    to_monastery(&mut world);
    complete(&mut world, Q10294);
    inner_talk(&mut world, ERIS, Q10295);
    press(&mut world, ERIS, Q10295, "32792-03.htm");
    for (altar, take, ..) in RELICS {
        press(&mut world, altar, Q10295, take);
    }
    press(&mut world, 32841, Q10295, "enable_staff_guardian");
    let guardian = inner(&world, 18952)[0];
    stand_by(&mut world, guardian);
    die(&mut world, guardian);
    let kills = |world: &mut World| script_ctx(world, Q10295, |ctx| ctx.get_int("guardianKills"));
    assert_eq!(kills(&mut world), 1);

    // The same monastery keeps it all.
    let instance = inside(&world);
    game_loop::quests::dispatch::notify_instance_enter(&mut world, PLAYER, instance, false);
    assert_eq!(item_count(&world, PLAYER, 17230), 1);
    instances::destroy(&mut world, instance);
    to_monastery(&mut world);
    assert_eq!(item_count(&world, PLAYER, 17230), 0);
    assert_eq!(kills(&mut world), 0);

    script_ctx(&mut world, Q10295, |ctx| ctx.set_var("progress", "2"));
    let instance = inside(&world);
    instances::destroy(&mut world, instance);
    to_monastery(&mut world);
    press(&mut world, ERIS, Q10295, "teleport_to_room");
    assert_eq!(
        at(&world, PLAYER),
        (56078, -252944),
        "the guardians are done"
    );
}

/// Etis, and the way out. F176, F210.
#[test]
fn q10296_power_of_the_seal() {
    let (mut world, mut rx) = ti_world(81);
    to_monastery(&mut world);
    created(&mut world, Q10296);
    let eris = inner(&world, ERIS)[0];
    stand_by(&mut world, eris);
    event(&mut world, eris, Q10296, "32792-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10296), Some(0), "F176: 10295");
    complete(&mut world, Q10295);
    event(&mut world, eris, Q10296, "32792-03.htm");
    event(&mut world, eris, Q10296, "teleport_to_unknown");
    assert_eq!(quest_cond(&world, PLAYER, Q10296), Some(1), "F210: a timer");
    event(&mut world, eris, Q10296, "start_video_1");
    assert_eq!(movie(&mut world), Some(29));
    seconds(&mut world, 61);
    assert_eq!(at(&world, PLAYER), (76707, -241022));
    assert_eq!(quest_cond(&world, PLAYER, Q10296), Some(2));
    press(&mut world, ELCADIA, Q10296, "exit_instance");
    assert_ne!(inside(&world), 0, "F210: Etis first");
    assert!(inner(&world, 18949).is_empty());
    seconds(&mut world, 10);
    let etis = inner(&world, 18949)[0];
    stand_by(&mut world, etis);
    die(&mut world, etis);
    assert_eq!(movie(&mut world), Some(30));
    assert!(inner(&world, ELCADIA).is_empty());
    seconds(&mut world, 61);
    drain(&mut rx);
    inner_talk(&mut world, ELCADIA, Q10296);
    assert!(any_html(&mut rx).contains("exit_instance"));
    press(&mut world, ELCADIA, Q10296, "exit_instance");
    assert_eq!(inside(&world), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q10296), Some(3));

    for (npc_id, button, cond) in [
        (32784, "32784-03.html", Some(4)),
        (30832, "30832-03.html", Some(5)),
        (32597, "32597-03.html", None),
    ] {
        let npc = beside(&mut world, npc_id);
        event(&mut world, npc, Q10296, button);
        if cond.is_some() {
            assert_eq!(quest_cond(&world, PLAYER, Q10296), cond);
        }
    }
    assert!(quest_completed(&world, PLAYER, Q10296));
    assert_eq!(item_count(&world, PLAYER, 17265), 1);
}

/// A player who leaves while Elcadia is away after the fight finds her when
/// they come back. F210.
#[test]
fn q10296_elcadia_comes_back() {
    let (mut world, _rx) = ti_world(81);
    to_monastery(&mut world);
    complete(&mut world, Q10295);
    inner_talk(&mut world, ERIS, Q10296);
    press(&mut world, ERIS, Q10296, "32792-03.htm");
    press(&mut world, ERIS, Q10296, "start_video_1");
    seconds(&mut world, 71);
    let etis = inner(&world, 18949)[0];
    stand_by(&mut world, etis);
    die(&mut world, etis);
    let instance = inside(&world);
    game_loop::quests::dispatch::notify_instance_enter(&mut world, PLAYER, instance, false);
    assert_eq!(inner(&world, ELCADIA).len(), 1, "F210");
    seconds(&mut world, 61);
    assert_eq!(inner(&world, ELCADIA).len(), 1, "and no second one");
    press(&mut world, ELCADIA, Q10296, "exit_instance");
    assert_eq!(quest_cond(&world, PLAYER, Q10296), Some(3));
}

//! Level 79: the Seven Signs story, 192–197.

use super::forsaken_plains_tests::stand_at;
use super::talking_island_tests::{PLAYER, complete, event, npc_here, talk, ti_world};
use super::*;
use crate::model::components::space::Position;
use crate::scheduler::ms_to_ticks;

/// Where the player stands, x and y.
fn at(world: &World) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    (p.x, p.y)
}

fn disguise(world: &mut World, form: i32) {
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .transform_id = form;
}

const Q192: &str = "Q00192_SevenSignsSeriesOfDoubt";

/// 192: the movie, Hector, Stan, the body, the letter. F203: `back` is the
/// movie's timer, not a button.
#[test]
fn q192_series_of_doubt() {
    let (mut world, _rx) = ti_world(78);
    let croop = npc_here(&mut world, 30676);
    talk(&mut world, croop, Q192);
    event(&mut world, croop, Q192, "30676-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q192), None, "78 is refused");
    set_level(&mut world, PLAYER, 79);
    talk(&mut world, croop, Q192);
    event(&mut world, croop, Q192, "30676-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q192), Some(1));
    let home = at(&world);
    event(&mut world, croop, Q192, "back");
    assert_eq!(at(&world), home, "F203: no teleport by button");
    event(&mut world, croop, Q192, "video");
    assert_eq!(quest_cond(&world, PLAYER, Q192), Some(2));
    advance_ticks(&mut world, ms_to_ticks(33_000u64));
    assert_eq!(at(&world), (81654, 54851), "back after the movie");
    stand_at(&mut world, croop);
    talk(&mut world, croop, Q192);
    assert_eq!(item_count(&world, PLAYER, 13813), 1);
    let hector = npc_here(&mut world, 30197);
    event(&mut world, hector, Q192, "30197-03.html");
    let stan = npc_here(&mut world, 30200);
    event(&mut world, stan, Q192, "30200-04.html");
    let body = npc_here(&mut world, 32568);
    event(&mut world, body, Q192, "32568-02.html");
    assert_eq!(item_count(&world, PLAYER, 13814), 1);
    event(&mut world, croop, Q192, "30676-14.html");
    assert_eq!(quest_cond(&world, PLAYER, Q192), Some(7));
    let hollint = npc_here(&mut world, 30191);
    event(&mut world, hollint, Q192, "reward");
    assert!(quest_completed(&world, PLAYER, Q192));
    assert_eq!(item_count(&world, PLAYER, 13815), 0);
}

const Q193: &str = "Q00193_SevenSignsDyingMessage";

/// 193: one necklace, one fight at a time; the monster leaves after five
/// minutes and Cain can call it again. F176, F203.
#[test]
fn q193_dying_message() {
    let (mut world, _rx) = ti_world(79);
    let hollint = npc_here(&mut world, 30191);
    talk(&mut world, hollint, Q193);
    event(&mut world, hollint, Q193, "30191-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q193), None, "192 first");
    complete(&mut world, Q192);
    talk(&mut world, hollint, Q193);
    event(&mut world, hollint, Q193, "30191-02.html");
    event(&mut world, hollint, Q193, "30191-02.html");
    assert_eq!(item_count(&world, PLAYER, 13814), 1, "F176: one necklace");
    let cain = npc_here(&mut world, 32569);
    event(&mut world, cain, Q193, "32569-05.html");
    let eric = npc_here(&mut world, 32570);
    event(&mut world, eric, Q193, "32570-02.html");
    event(&mut world, cain, Q193, "showmovie");
    assert_eq!(quest_cond(&world, PLAYER, Q193), Some(4));
    event(&mut world, cain, Q193, "fight");
    event(&mut world, cain, Q193, "fight");
    assert_eq!(npc_count(&mut world, 27343), 1, "F203: one fight at a time");
    advance_ticks(&mut world, ms_to_ticks(301_000u64));
    assert_eq!(npc_count(&mut world, 27343), 0, "it leaves");
    event(&mut world, cain, Q193, "fight");
    let monster = npcs_of(&mut world, 27343)[0];
    stand_at(&mut world, monster);
    game_loop::npc::npc_do_die(&mut world, monster, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q193), Some(5));
    assert_eq!(item_count(&world, PLAYER, 14353), 1);
    stand_at(&mut world, cain);
    event(&mut world, cain, Q193, "32569-12.html");
    let gustav = npc_here(&mut world, 30760);
    event(&mut world, gustav, Q193, "reward");
    assert!(quest_completed(&world, PLAYER, Q193));
}

const Q194: &str = "Q00194_SevenSignsMammonsContract";

/// 194: three disguises, three items. F203: the frog keeps its bead from a
/// player out of disguise.
#[test]
fn q194_mammons_contract() {
    let (mut world, _rx) = ti_world(79);
    complete(&mut world, Q193);
    let gustav = npc_here(&mut world, 30760);
    talk(&mut world, gustav, Q194);
    event(&mut world, gustav, Q194, "30760-02.html");
    event(&mut world, gustav, Q194, "showmovie");
    event(&mut world, gustav, Q194, "30760-07.html");
    let colin = npc_here(&mut world, 32571);
    event(&mut world, colin, Q194, "32571-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q194), Some(4));
    for (giver, form, take, item, hand_in, next) in [
        (
            32572,
            111,
            "32572-05.html",
            13820,
            "32571-11.html",
            "32571-13.html",
        ),
        (
            32573,
            112,
            "32573-04.html",
            13821,
            "32571-19.html",
            "32571-21.html",
        ),
        (32574, 124, "32574-05.html", 13819, "32571-27.html", ""),
    ] {
        let npc = npc_here(&mut world, giver);
        disguise(&mut world, 0);
        event(&mut world, npc, Q194, take);
        assert_eq!(item_count(&world, PLAYER, item), 0, "F203: not in disguise");
        disguise(&mut world, form);
        event(&mut world, npc, Q194, take);
        assert_eq!(item_count(&world, PLAYER, item), 1);
        event(&mut world, colin, Q194, hand_in);
        assert_eq!(item_count(&world, PLAYER, item), 0);
        if !next.is_empty() {
            event(&mut world, colin, Q194, next);
        }
    }
    assert_eq!(quest_cond(&world, PLAYER, Q194), Some(12));
    let claudia = npc_here(&mut world, 31001);
    event(&mut world, claudia, Q194, "31001-03.html");
    assert!(quest_completed(&world, PLAYER, Q194));
}

const Q195: &str = "Q00195_SevenSignsSecretRitualOfThePriests";

/// 195: the card, the disguise, the password device's teleport, the shelf.
#[test]
fn q195_secret_ritual_of_the_priests() {
    let (mut world, _rx) = ti_world(79);
    complete(&mut world, Q194);
    let claudia = npc_here(&mut world, 31001);
    talk(&mut world, claudia, Q195);
    event(&mut world, claudia, Q195, "31001-06.html");
    let john = npc_here(&mut world, 32576);
    event(&mut world, john, Q195, "32576-02.html");
    assert_eq!(item_count(&world, PLAYER, 13822), 1);
    let raymond = npc_here(&mut world, 30289);
    event(&mut world, raymond, Q195, "30289-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q195), Some(3));
    let device = npc_here(&mut world, 32577);
    talk(&mut world, device, Q195);
    assert_eq!(at(&world), (-78240, 205858));
    let shelf = npc_here(&mut world, 32580);
    stand_at(&mut world, shelf);
    talk(&mut world, shelf, Q195);
    talk(&mut world, shelf, Q195);
    assert_eq!(item_count(&world, PLAYER, 13823), 1, "one contract");
    stand_at(&mut world, raymond);
    event(&mut world, raymond, Q195, "30289-08.html");
    assert_eq!(quest_cond(&world, PLAYER, Q195), Some(4));
    let iason = npc_here(&mut world, 30969);
    event(&mut world, iason, Q195, "reward");
    assert!(quest_completed(&world, PLAYER, Q195));
}

const Q196: &str = "Q00196_SevenSignsSealOfTheEmperor";

/// 196: Iason's merchant serves the player he spoke to first. F203: his
/// buttons do nothing from Iason, and the staff comes once.
#[test]
fn q196_seal_of_the_emperor() {
    let (mut world, _rx) = ti_world(79);
    complete(&mut world, Q195);
    let iason = npc_here(&mut world, 30969);
    talk(&mut world, iason, Q196);
    event(&mut world, iason, Q196, "30969-05.html");
    event(&mut world, iason, Q196, "32584-05.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q196),
        Some(1),
        "F203: not from Iason"
    );
    assert!(
        world
            .objects
            .get_component::<model::npc::Npc>(&iason)
            .is_some(),
        "F203: Iason stays"
    );
    event(&mut world, iason, Q196, "ssq_mammon");
    event(&mut world, iason, Q196, "ssq_mammon");
    assert_eq!(npc_count(&mut world, 32584), 1, "one merchant");
    let merchant = npcs_of(&mut world, 32584)[0];
    stand_at(&mut world, merchant);
    event(&mut world, merchant, Q196, "32584-05.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q196),
        Some(1),
        "he has not spoken to the player"
    );
    talk(&mut world, merchant, Q196);
    event(&mut world, merchant, Q196, "32584-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q196), Some(2));
    assert_eq!(npc_count(&mut world, 32584), 0, "he leaves");
    stand_at(&mut world, iason);
    talk(&mut world, iason, Q196);
    assert_eq!(quest_cond(&world, PLAYER, Q196), Some(3));
    let magician = npc_here(&mut world, 32598);
    event(&mut world, magician, Q196, "32598-02.html");
    event(&mut world, magician, Q196, "32598-02.html");
    assert_eq!(item_count(&world, PLAYER, 13809), 1, "F203: one staff");
    let shunaiman = npc_here(&mut world, 32586);
    event(&mut world, shunaiman, Q196, "32586-07.html");
    assert_eq!(item_count(&world, PLAYER, 15310), 1);
    give_item(&mut world, PLAYER, 0x7000_0001, 13846, 4);
    event(&mut world, shunaiman, Q196, "32586-14.html");
    assert_eq!(item_count(&world, PLAYER, 13809), 0, "all taken");
    event(&mut world, iason, Q196, "30969-14.html");
    let wood = npc_here(&mut world, 32593);
    event(&mut world, wood, Q196, "finish");
    assert!(quest_completed(&world, PLAYER, Q196));
}

const Q197: &str = "Q00197_SevenSignsTheSacredBookOfSeal";

/// 197: Lawrence's fight, one at a time (F203), and Sophia's text.
#[test]
fn q197_the_sacred_book_of_seal() {
    let (mut world, _rx) = ti_world(79);
    complete(&mut world, Q196);
    let wood = npc_here(&mut world, 32593);
    talk(&mut world, wood, Q197);
    event(&mut world, wood, Q197, "32593-04.html");
    let orven = npc_here(&mut world, 30857);
    event(&mut world, orven, Q197, "30857-04.html");
    let leopard = npc_here(&mut world, 32594);
    event(&mut world, leopard, Q197, "32594-03.html");
    let lawrence = npc_here(&mut world, 32595);
    event(&mut world, lawrence, Q197, "32595-04.html");
    event(&mut world, lawrence, Q197, "32595-04.html");
    assert_eq!(npc_count(&mut world, 27396), 1, "F203: one fight at a time");
    let monster = npcs_of(&mut world, 27396)[0];
    stand_at(&mut world, monster);
    game_loop::npc::npc_do_die(&mut world, monster, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q197), Some(4));
    stand_at(&mut world, lawrence);
    event(&mut world, lawrence, Q197, "32595-09.html");
    let sophia = npc_here(&mut world, 32596);
    event(&mut world, sophia, Q197, "32596-04.html");
    event(&mut world, wood, Q197, "32593-09.html");
    assert!(quest_completed(&world, PLAYER, Q197));
}

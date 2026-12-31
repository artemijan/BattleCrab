//! The Seven Signs story: 192–198 from level 79, 10292 from 81, and the
//! instances they pass through.

use super::freya_line_tests::inner_talk;
use super::*;
use crate::game_loop::testutils::story::{
    PLAYER, beside, complete, created, give_quest, inner, inside, npc_here, stand_at, ti_world,
    warp_to_npc,
};
use data::model::ticks::ms_to_ticks;

fn disguise(world: &mut World, form: i32) {
    world.player_mut(PLAYER).transform_id = form;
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
    let home = pos(&world, PLAYER);
    event(&mut world, croop, Q192, "back");
    assert_eq!(pos(&world, PLAYER), home, "F203: no teleport by button");
    event(&mut world, croop, Q192, "video");
    assert_eq!(quest_cond(&world, PLAYER, Q192), Some(2));
    advance_ticks(&mut world, ms_to_ticks(33_000u64));
    assert_eq!(pos(&world, PLAYER), (81654, 54851), "back after the movie");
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
    game_loop::npc::death::npc_do_die(&mut world, monster, PLAYER);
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
    assert_eq!(pos(&world, PLAYER), (-78240, 205_858));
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
    game_loop::npc::death::npc_do_die(&mut world, monster, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q197), Some(4));
    stand_at(&mut world, lawrence);
    event(&mut world, lawrence, Q197, "32595-09.html");
    let sophia = npc_here(&mut world, 32596);
    event(&mut world, sophia, Q197, "32596-04.html");
    event(&mut world, wood, Q197, "32593-09.html");
    assert!(quest_completed(&world, PLAYER, Q197));
}

/// Iason's merchant nobody turns to, and Lawrence's monster nobody beats, say
/// a last line and leave when their time is up.
#[test]
fn the_merchant_and_the_monster_leave_when_their_time_is_up() {
    type Summon = (&'static str, i32, &'static str, &'static str);
    let summons: [(Summon, i32, u64, i32); 2] = [
        ((Q196, 30969, "1", "ssq_mammon"), 32584, 120_000, 19605),
        ((Q197, 32595, "3", "32595-04.html"), 27396, 300_000, 19305),
    ];
    for ((quest, summoner, cond, button), summoned, ms, line) in summons {
        let (mut world, mut rx) = ti_world(79);
        give_quest(&mut world, PLAYER, quest, cond);
        let summoner = npc_here(&mut world, summoner);
        event(&mut world, summoner, quest, button);
        let npc = npcs_of(&mut world, summoned)[0];
        warp_to_npc(&mut world, npc);
        advance_ticks(&mut world, ms_to_ticks(ms) - 1);
        assert_eq!(npc_count(&mut world, summoned), 1, "{quest}: still there");
        drain(&mut rx);
        advance_ticks(&mut world, 2);
        assert_eq!(npc_count(&mut world, summoned), 0, "{quest}: gone");
        let said = i32s_at(&drain(&mut rx), server_packets::opcodes::NPC_SAY, 13);
        assert_eq!(said, [line], "{quest}: the last line");
    }
}

const Q198: &str = "Q00198_SevenSignsEmbryo";
const HIDEOUT: &str = "SSQHideoutOfTheDawn";
const EVIL_THOUGHTS: i32 = 27346;

/// Wood's hideout, Franz, the monster, and its sculpture read. F176, F209.
#[test]
fn q198_embryo() {
    let (mut world, _rx) = ti_world(79);
    let wood = beside(&mut world, 32593);
    created(&mut world, Q198);
    event(&mut world, wood, Q198, "32593-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q198), Some(0), "F176: 197");
    complete(&mut world, Q197);
    event(&mut world, wood, Q198, "32593-02.html");
    talk(&mut world, wood, HIDEOUT);
    let franz = inner_talk(&mut world, 32597, Q198);
    event(&mut world, franz, Q198, "fight");
    event(&mut world, franz, Q198, "fight");
    assert_eq!(inner(&world, EVIL_THOUGHTS).len(), 1, "F209: one at a time");

    // F209: whoever's hideout closed on the fight finds Franz ready again.
    let instance = inside(&world);
    game_loop::space::instances::destroy(&mut world, instance);
    warp_to_npc(&mut world, wood);
    talk(&mut world, wood, HIDEOUT);
    let franz = inner_talk(&mut world, 32597, Q198);
    event(&mut world, franz, Q198, "fight");
    let monster = inner(&world, EVIL_THOUGHTS)[0];
    warp_to_npc(&mut world, monster);
    slay(&mut world, PLAYER, monster);
    assert_eq!(quest_cond(&world, PLAYER, Q198), Some(2));
    let franz = inner_talk(&mut world, 32597, Q198);
    event(&mut world, franz, Q198, "32597-11.html");
    assert_eq!(item_count(&world, PLAYER, 14355), 0);
    inner_talk(&mut world, 32617, HIDEOUT);
    assert_eq!(inside(&world), 0, "Jeina lets the player out");
    warp_to_npc(&mut world, wood);
    talk(&mut world, wood, Q198);
    assert!(quest_completed(&world, PLAYER, Q198));
    assert_eq!(item_count(&world, PLAYER, 15312), 1);
}

/// Franz heals the fighter while the monster lives, which leaves after five
/// minutes; he does not go on without it. F209.
#[test]
fn q198_franz_stands_by() {
    let (mut world, _rx) = ti_world(79);
    let wood = beside(&mut world, 32593);
    complete(&mut world, Q197);
    talk(&mut world, wood, Q198);
    event(&mut world, wood, Q198, "32593-02.html");
    talk(&mut world, wood, HIDEOUT);
    let franz = inner_talk(&mut world, 32597, Q198);
    event(&mut world, franz, Q198, "fight");
    let heals = |world: &mut World, s: u64| {
        let mut heals = false;
        for _ in 0..s * 2 {
            advance_ticks(world, ms_to_ticks(500u64));
            heals |= world
                .objects
                .get_component::<data::model::components::combat::Casting>(&franz)
                .is_some_and(|c| c.0.skill_id == 4065);
        }
        heals
    };
    assert!(heals(&mut world, 31), "a heal within half a minute");
    seconds(&mut world, 270);
    assert!(inner(&world, EVIL_THOUGHTS).is_empty(), "it has left");
    // A heal begun in the monster's last second is still being cast (2 s)
    // when it goes, once in a couple of hundred runs: let that one run out.
    seconds(&mut world, 3);
    assert!(!heals(&mut world, 60), "F209: and Franz rests");
    assert_eq!(quest_cond(&world, PLAYER, Q198), Some(1));
}

const Q10292: &str = "Q10292_SevenSignsGirlOfDoubt";
const TENT: &str = "SSQElcadiasTent";

/// Franz, Elcadia's two tests and Hardin. F176, F209.
#[test]
fn q10292_girl_of_doubt() {
    let (mut world, mut rx) = ti_world(81);
    let man = beside(&mut world, 32862);
    drain(&mut rx);
    game_loop::quests::dispatch::notify_first_talk(&mut world, 1, PLAYER, man, 32862);
    assert!(any_html(&mut rx).contains(TENT), "F209: he answers");
    talk(&mut world, man, TENT);
    assert_eq!(inside(&world), 0, "no business there");

    let wood = beside(&mut world, 32593);
    created(&mut world, Q10292);
    event(&mut world, wood, Q10292, "32593-05.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10292), Some(0), "F176: 198");
    complete(&mut world, Q198);
    event(&mut world, wood, Q10292, "32593-05.htm");
    talk(&mut world, wood, HIDEOUT);
    let franz = inner_talk(&mut world, 32597, Q10292);
    event(&mut world, franz, Q10292, "32597-07.html");
    event(&mut world, franz, Q10292, "32597-07.html");
    inner_talk(&mut world, 32617, HIDEOUT);

    warp_to_npc(&mut world, man);
    talk(&mut world, man, TENT);
    let elcadia = inner_talk(&mut world, 32784, Q10292);
    event(&mut world, elcadia, Q10292, "32784-03.html");
    talk(&mut world, elcadia, TENT);
    assert_eq!(inside(&world), 0, "Elcadia lets the player out");
    for _ in 0..10 {
        let bandit = beside(&mut world, 18906);
        slay(&mut world, PLAYER, bandit);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10292), Some(4));
    warp_to_npc(&mut world, man);
    talk(&mut world, man, TENT);
    let elcadia = inner_talk(&mut world, 32784, Q10292);
    event(&mut world, elcadia, Q10292, "32784-08.html");

    event(&mut world, elcadia, Q10292, "SPAWN");
    event(&mut world, elcadia, Q10292, "SPAWN");
    assert_eq!(inner(&world, 27422).len(), 1, "one pair at a time");
    let first = inner(&world, 27422)[0];
    slay(&mut world, PLAYER, first);
    seconds(&mut world, 61);
    assert!(inner(&world, 27424).is_empty(), "time is up");
    event(&mut world, elcadia, Q10292, "SPAWN");
    let second = inner(&world, 27424)[0];
    slay(&mut world, PLAYER, second);
    assert_eq!(quest_cond(&world, PLAYER, Q10292), Some(5), "both at once");
    let first = inner(&world, 27422)[0];
    slay(&mut world, PLAYER, first);
    let elcadia = inner_talk(&mut world, 32784, Q10292);
    event(&mut world, elcadia, Q10292, "32784-14.html");
    talk(&mut world, elcadia, TENT);

    let hardin = beside(&mut world, 30832);
    event(&mut world, hardin, Q10292, "30832-02.html");
    warp_to_npc(&mut world, man);
    talk(&mut world, man, TENT);
    inner_talk(&mut world, 32784, Q10292);
    assert!(quest_completed(&world, PLAYER, Q10292));
    let elcadia = inner(&world, 32784)[0];
    talk(&mut world, elcadia, TENT);
    // F209: a look at the next quest does not shut the tent.
    warp_to_npc(&mut world, man);
    talk(&mut world, man, TENT);
    assert_ne!(inside(&world), 0, "the next quest starts there");
}

/// Franz's button only sends on a player he has not sent yet. F209.
#[test]
fn q10292_franz_does_not_turn_the_quest_back() {
    let (mut world, _rx) = ti_world(81);
    complete(&mut world, Q198);
    let wood = beside(&mut world, 32593);
    talk(&mut world, wood, Q10292);
    event(&mut world, wood, Q10292, "32593-05.htm");
    talk(&mut world, wood, HIDEOUT);
    let franz = inner_talk(&mut world, 32597, Q10292);
    event(&mut world, franz, Q10292, "32597-07.html");
    let script = world.quests.by_name(Q10292).unwrap().clone();
    game_loop::quests::QuestCtx::outside_event(&mut world, 1, PLAYER, script).set_cond(5, false);
    event(&mut world, franz, Q10292, "32597-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10292), Some(5), "F209");
}

//! Level-60 quests around Rune: Sweet Whispers (15), Divinity Protector
//! (470), Waiting for the Summer (474), Into the Flame (618) and Heart in
//! Search of Power (627).

use super::*;
use crate::game_loop::testutils::story::{PLAYER, kill, npc_here, ti_world};

const Q15: &str = "Q00015_SweetWhispers";
const Q470: &str = "Q00470_DivinityProtector";
const Q474: &str = "Q00474_WaitingForTheSummer";
const Q618: &str = "Q00618_IntoTheFlame";
const Q627: &str = "Q00627_HeartInSearchOfPower";
const ADVENTURER: i32 = 32327;
const M_NECROMANCER: i32 = 31518;

/// Vladimir, the necromancer, the Hierarch. F176: level 60.
#[test]
fn q15_sweet_whispers() {
    let (mut world, _rx) = ti_world(59);
    let vladimir = npc_here(&mut world, 31302);
    let necromancer = npc_here(&mut world, M_NECROMANCER);
    let hierarch = npc_here(&mut world, 31517);
    talk(&mut world, vladimir, Q15);
    event(&mut world, vladimir, Q15, "31302-01.html");
    assert!(!quest_started(&world, PLAYER, Q15), "F176: level 60");
    set_level(&mut world, PLAYER, 60);
    talk(&mut world, vladimir, Q15);
    event(&mut world, vladimir, Q15, "31302-01.html");
    event(&mut world, necromancer, Q15, "31518-01.html");
    event(&mut world, hierarch, Q15, "31517-01.html");
    assert!(quest_completed(&world, PLAYER, Q15));
}

/// Twenty ashes, Agripel pays, and the daily is done for the day. F176:
/// the level band.
#[test]
fn q470_divinity_protector() {
    let (mut world, _rx) = ti_world(65);
    let adventurer = npc_here(&mut world, ADVENTURER);
    let agripel = npc_here(&mut world, 31348);
    talk(&mut world, adventurer, Q470);
    event(&mut world, adventurer, Q470, "32327-04.htm");
    assert!(!quest_started(&world, PLAYER, Q470), "F176: 60–64");
    set_level(&mut world, PLAYER, 62);
    talk(&mut world, adventurer, Q470);
    event(&mut world, adventurer, Q470, "32327-04.htm");
    for _ in 0..1000 {
        if quest_cond(&world, PLAYER, Q470) == Some(2) {
            break;
        }
        kill(&mut world, 21520);
    }
    assert_eq!(item_count(&world, PLAYER, 19489), 20);
    let adena = item_count(&world, PLAYER, 57);
    talk(&mut world, agripel, Q470);
    assert!(quest_completed(&world, PLAYER, Q470));
    assert!(item_count(&world, PLAYER, 57) >= adena + 194_000);
    assert_eq!(item_count(&world, PLAYER, 19489), 0);
}

/// Thirty of each meat, then Vishotsky pays.
#[test]
fn q474_waiting_for_the_summer() {
    let (mut world, _rx) = ti_world(60);
    let adventurer = npc_here(&mut world, ADVENTURER);
    let vishotsky = npc_here(&mut world, 31981);
    talk(&mut world, adventurer, Q474);
    event(&mut world, adventurer, Q474, "32327-04.htm");
    for _ in 0..3000 {
        if quest_cond(&world, PLAYER, Q474) == Some(2) {
            break;
        }
        for mob in [22093, 22095, 22097] {
            kill(&mut world, mob);
        }
    }
    for meat in [19490, 19491, 19492] {
        assert_eq!(item_count(&world, PLAYER, meat), 30);
    }
    talk(&mut world, vishotsky, Q474);
    assert!(quest_completed(&world, PLAYER, Q474));
}

/// Fifty ores, Hilda smelts, Klein pays the floating stone. F188: the
/// party member's own ore counts, not the killer's.
#[test]
fn q618_into_the_flame() {
    let (mut world, _rx) = ti_world(60);
    let klein = npc_here(&mut world, 31540);
    let hilda = npc_here(&mut world, 31271);
    talk(&mut world, klein, Q618);
    event(&mut world, klein, Q618, "31540-03.htm");
    event(&mut world, hilda, Q618, "31271-02.html");
    for _ in 0..500 {
        if quest_cond(&world, PLAYER, Q618) == Some(3) {
            break;
        }
        kill(&mut world, 21290);
    }
    assert_eq!(item_count(&world, PLAYER, 7265), 50);
    kill(&mut world, 21290);
    assert_eq!(item_count(&world, PLAYER, 7265), 50, "no ore past fifty");
    event(&mut world, hilda, Q618, "31271-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q618), Some(4));
    event(&mut world, klein, Q618, "31540-05.html");
    assert_eq!(item_count(&world, PLAYER, 7267), 1);
    assert!(!quest_started(&world, PLAYER, Q618));
}

/// F189: no reward without the gem. 300 beads, the seal, the gem, cokes.
#[test]
fn q627_heart_in_search_of_power() {
    let (mut world, _rx) = ti_world(60);
    let necromancer = npc_here(&mut world, M_NECROMANCER);
    let enfeux = npc_here(&mut world, 31519);
    talk(&mut world, necromancer, Q627);
    event(&mut world, necromancer, Q627, "31518-02.htm");
    let adena = item_count(&world, PLAYER, 57);
    event(&mut world, necromancer, Q627, "cokes");
    assert_eq!(
        item_count(&world, PLAYER, 36561),
        0,
        "F189: no gem, no cokes"
    );
    assert_eq!(item_count(&world, PLAYER, 57), adena);
    assert_eq!(quest_cond(&world, PLAYER, Q627), Some(1));

    for _ in 0..1000 {
        if quest_cond(&world, PLAYER, Q627) == Some(2) {
            break;
        }
        kill(&mut world, 21539);
    }
    event(&mut world, necromancer, Q627, "31518-06.html");
    assert_eq!(item_count(&world, PLAYER, 7170), 1);
    event(&mut world, enfeux, Q627, "31519-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q627), Some(4));
    event(&mut world, necromancer, Q627, "cokes");
    assert_eq!(item_count(&world, PLAYER, 36561), 28);
    assert!(item_count(&world, PLAYER, 57) >= adena + 6400);
    assert!(!quest_started(&world, PLAYER, Q627));
}

const Q16: &str = "Q00016_TheComingDarkness";
const Q17: &str = "Q00017_LightAndDarkness";
const HIERARCH: i32 = 31517;

/// The four saints' altars, then the five evil altars. F192: an altar
/// without blood shows its own page, and the start gives the items once.
#[test]
fn q17_and_q16_the_altars() {
    let (mut world, mut rx) = ti_world(61);
    let hierarch = npc_here(&mut world, HIERARCH);
    crate::game_loop::testutils::story::complete(&mut world, Q15);
    talk(&mut world, hierarch, Q17);
    event(&mut world, hierarch, Q17, "31517-03.htm");
    event(&mut world, hierarch, Q17, "31517-03.htm");
    assert_eq!(
        item_count(&world, PLAYER, 7168),
        4,
        "F192: four bloods, once"
    );
    let saints: Vec<i32> = [31508, 31509, 31510, 31511]
        .iter()
        .map(|&id| npc_here(&mut world, id))
        .collect();
    event(&mut world, saints[0], Q17, "31508-02.htm");
    event(&mut world, saints[1], Q17, "31509-02.htm");
    crate::game_loop::character::inventory::take_items(&mut world, 1, PLAYER, 7168, -1);
    drain(&mut rx);
    event(&mut world, saints[2], Q17, "31510-02.htm");
    assert!(
        any_html(&mut rx).contains("Blood of Saint is gone"),
        "F192: the altar's own page"
    );
    assert_eq!(quest_cond(&world, PLAYER, Q17), Some(3));
    give_item(&mut world, PLAYER, 900_010, 7168, 2);
    event(&mut world, saints[2], Q17, "31510-02.htm");
    event(&mut world, saints[3], Q17, "31511-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q17), Some(5));
    talk(&mut world, hierarch, Q17);
    assert!(quest_completed(&world, PLAYER, Q17));

    set_level(&mut world, PLAYER, 62);
    talk(&mut world, hierarch, Q16);
    event(&mut world, hierarch, Q16, "31517-03.htm");
    for id in 31512..=31516 {
        let altar = npc_here(&mut world, id);
        event(&mut world, altar, Q16, &format!("{id}-02.htm"));
    }
    assert_eq!(quest_cond(&world, PLAYER, Q16), Some(6));
    talk(&mut world, hierarch, Q16);
    assert!(quest_completed(&world, PLAYER, Q16));
}

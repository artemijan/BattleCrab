//! Rafforty in the Frozen Labyrinth: The Other Side of Truth (115) and An
//! Ice Merchant's Dream (648).

use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;

const Q115: &str = "Q00115_TheOtherSideOfTruth";
const Q648: &str = "Q00648_AnIceMerchantsDream";

const MISA: i32 = 32018;
const RAFFORTY: i32 = 32020;
const KIER: i32 = 32022;
const SCULPTURES: [i32; 4] = [32021, 32077, 32078, 32079];
const ICE_SHELF: i32 = 32023;
const PIECE_OF_TABLET: i32 = 8081;

fn ex(world: &World) -> String {
    world
        .objects
        .get_component::<model::components::social::Quests>(&PLAYER)
        .and_then(|q| q.0.get(Q115).and_then(|qs| qs.vars.get("ex").cloned()))
        .unwrap_or_default()
}

/// Misa's letter, the four sculptures (F184: the first one twice changes
/// nothing; the third offers the piece), Kier's report and the reward.
#[test]
fn q115_the_other_side_of_truth() {
    let (mut world, _rx) = ti_world(53);
    let rafforty = npc_here(&mut world, RAFFORTY);
    let misa = npc_here(&mut world, MISA);
    let kier = npc_here(&mut world, KIER);
    let s: Vec<i32> = SCULPTURES
        .iter()
        .map(|&id| npc_here(&mut world, id))
        .collect();
    talk(&mut world, misa, Q115);
    event(&mut world, misa, Q115, "32020-02.html");
    assert_ne!(
        quest_cond(&world, PLAYER, Q115),
        Some(1),
        "F184: only Rafforty starts it"
    );
    talk(&mut world, rafforty, Q115);
    event(&mut world, rafforty, Q115, "32020-02.html");
    talk(&mut world, misa, Q115);
    event(&mut world, rafforty, Q115, "32020-07.html");
    event(&mut world, rafforty, Q115, "32020-10.html");
    event(&mut world, rafforty, Q115, "32020-15.html");
    talk(&mut world, rafforty, Q115);
    event(&mut world, misa, Q115, "32018-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q115), Some(7));

    talk(&mut world, s[0], Q115);
    assert_eq!(ex(&world), "1");
    talk(&mut world, s[0], Q115);
    assert_eq!(ex(&world), "1", "F184: a second visit marks nothing");
    talk(&mut world, s[1], Q115);
    assert_eq!(ex(&world), "3");
    event(&mut world, s[2], Q115, "32021-02.html");
    assert_eq!(item_count(&world, PLAYER, PIECE_OF_TABLET), 1);
    assert_eq!(ex(&world), "7");
    event(&mut world, s[3], Q115, "32021-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q115), Some(8));

    event(&mut world, kier, Q115, "32022-02.html");
    event(&mut world, rafforty, Q115, "32020-23.html");
    event(&mut world, rafforty, Q115, "finish");
    assert!(quest_completed(&world, PLAYER, Q115));
}

/// After 115 the crystals and hemocytes; the ice shelf's game; Rafforty
/// buys. F185: no start under 53.
#[test]
fn q648_an_ice_merchants_dream() {
    let (mut world, _rx) = ti_world(52);
    let rafforty = npc_here(&mut world, RAFFORTY);
    let shelf = npc_here(&mut world, ICE_SHELF);
    talk(&mut world, rafforty, Q648);
    event(&mut world, rafforty, Q648, "ACCEPT");
    assert_ne!(quest_cond(&world, PLAYER, Q648), Some(1), "F185: level 53");
    set_level(&mut world, PLAYER, 53);
    event(&mut world, rafforty, Q648, "ACCEPT");
    assert_eq!(
        quest_cond(&world, PLAYER, Q648),
        Some(2),
        "no 115: straight to 2"
    );
    for _ in 0..30 {
        kill(&mut world, 22093);
    }
    let silver = item_count(&world, PLAYER, 8077);
    assert!(silver > 2, "silver crystals {silver}");
    assert_eq!(
        item_count(&world, PLAYER, 8057),
        0,
        "no hemocytes without 115"
    );

    talk(&mut world, shelf, Q648);
    event(&mut world, shelf, Q648, "32023-04.html");
    let target: i32 = world
        .objects
        .get_component::<model::components::social::Quests>(&PLAYER)
        .and_then(|q| q.0.get(Q648).and_then(|qs| qs.vars.get("ex")?.parse().ok()))
        .unwrap();
    // The shelf hides a digit 1–4 (the target / 10); one +1 step and the
    // REPLY4 guess wins only for 1.
    event(&mut world, shelf, Q648, "32023-05.html");
    event(&mut world, shelf, Q648, "REPLY4");
    let black = item_count(&world, PLAYER, 8078);
    assert_eq!(black, i64::from(target == 10), "target {target}");
    assert_eq!(item_count(&world, PLAYER, 8077), silver - 1);

    let adena = item_count(&world, PLAYER, 57);
    event(&mut world, rafforty, Q648, "REWARD");
    assert!(item_count(&world, PLAYER, 57) >= adena + (silver - 1) * 300 + black * 1200);
    assert_eq!(item_count(&world, PLAYER, 8077), 0);
}

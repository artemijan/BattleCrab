//! Two classic quests of the 50s: Hardin's More Than Meets the Eye (136)
//! and Reva's Shrieks of Ghosts (371).

use super::*;
use crate::game_loop::testutils::story::{PLAYER, kill, npc_here, ti_world};

const Q136: &str = "Q00136_MoreThanMeetsTheEye";
const Q371: &str = "Q00371_ShrieksOfGhosts";

const HARDIN: i32 = 30832;
const ERRICKIN: i32 = 30701;
const CLAYTON: i32 = 30464;
const REVA: i32 = 30867;
const PATRIN: i32 = 30929;

/// `kills` of `npc_id` bring quest 136 to `cond`.
#[track_caller]
fn assert_kills_bring_q136_to(world: &mut World, kills: usize, npc_id: i32, cond: i32) {
    for _ in 0..kills {
        kill(world, npc_id);
    }
    assert_eq!(quest_cond(world, PLAYER, Q136), Some(cond));
}

/// F183: the last button pays nothing before the last step; the whole
/// chain through Errickin's ectoplasm, Clayton's crystals and the seal.
#[test]
fn q136_more_than_meets_the_eye() {
    let (mut world, _rx) = ti_world(50);
    let hardin = npc_here(&mut world, HARDIN);
    let errickin = npc_here(&mut world, ERRICKIN);
    let clayton = npc_here(&mut world, CLAYTON);
    talk(&mut world, hardin, Q136);
    event(&mut world, hardin, Q136, "30832-03.htm");
    event(&mut world, hardin, Q136, "30832-19.html");
    assert_eq!(item_count(&world, PLAYER, 9648), 0, "F183: no book yet");
    event(&mut world, hardin, Q136, "30832-14.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q136),
        Some(1),
        "F183: no order yet"
    );
    event(&mut world, hardin, Q136, "30832-07.html");
    event(&mut world, errickin, Q136, "30701-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q136), Some(3));
    assert_kills_bring_q136_to(&mut world, 40, 20636, 4);
    talk(&mut world, errickin, Q136);
    talk(&mut world, errickin, Q136);
    assert_eq!(quest_cond(&world, PLAYER, Q136), Some(5));
    talk(&mut world, hardin, Q136);
    event(&mut world, hardin, Q136, "30832-11.html");
    event(&mut world, hardin, Q136, "30832-14.html");
    assert_eq!(quest_cond(&world, PLAYER, Q136), Some(6));
    event(&mut world, clayton, Q136, "30464-03.html");
    assert_kills_bring_q136_to(&mut world, 5, 20250, 8);
    talk(&mut world, clayton, Q136);
    assert_eq!(quest_cond(&world, PLAYER, Q136), Some(9));
    talk(&mut world, hardin, Q136);
    talk(&mut world, hardin, Q136);
    event(&mut world, hardin, Q136, "30832-19.html");
    assert!(quest_completed(&world, PLAYER, Q136));
    assert_eq!(
        item_count(&world, PLAYER, 9648),
        1,
        "the transformation book"
    );
}

/// F182: no start below 59 or at Patrin, no drops before the start; Reva
/// buys the urns, Patrin appraises porcelain, and the quest repeats.
#[test]
fn q371_shrieks_of_ghosts() {
    let (mut world, _rx) = ti_world(59);
    let reva = npc_here(&mut world, REVA);
    let patrin = npc_here(&mut world, PATRIN);
    talk(&mut world, reva, Q371);
    for _ in 0..30 {
        kill(&mut world, 20978);
    }
    assert_eq!(item_count(&world, PLAYER, 5903), 0, "F182: not started");
    event(&mut world, patrin, Q371, "30867-02.htm");
    assert_ne!(
        quest_cond(&world, PLAYER, Q371),
        Some(1),
        "F182: Reva starts it"
    );
    event(&mut world, reva, Q371, "30867-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q371), Some(1));
    for _ in 0..100 {
        kill(&mut world, 20978);
    }
    let urns = item_count(&world, PLAYER, 5903);
    let porcelain = item_count(&world, PLAYER, 6002);
    assert!(
        urns > 0 && porcelain > 0,
        "urns {urns}, porcelain {porcelain}"
    );
    let adena = item_count(&world, PLAYER, 57);
    event(&mut world, reva, Q371, "30867-05.html");
    assert_eq!(item_count(&world, PLAYER, 5903), 0);
    assert!(item_count(&world, PLAYER, 57) >= adena + urns * 1000 + 15000);
    event(&mut world, patrin, Q371, "30929-03.html");
    assert_eq!(item_count(&world, PLAYER, 6002), porcelain - 1);
    event(&mut world, reva, Q371, "30867-09.html");
    assert!(!quest_completed(&world, PLAYER, Q371));
    assert_eq!(
        quest_cond(&world, PLAYER, Q371),
        None,
        "repeatable: the state is gone"
    );
}

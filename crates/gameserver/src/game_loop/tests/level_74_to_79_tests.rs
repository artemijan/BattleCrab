//! Levels 74–79: the Antique Brooch's lullaby (119), Fundin's parcel (13),
//! Lekon's flying lessons (10273, 10274), and the Adventurer's dailies for
//! Dolphren and Bestian (488, 489).

use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;

const Q13: &str = "Q00013_ParcelDelivery";
const Q119: &str = "Q00119_LastImperialPrince";
const Q488: &str = "Q00488_WondersOfCaring";
const Q489: &str = "Q00489_InThisQuietPlace";
const Q10273: &str = "Q10273_GoodDayToFly";
const Q10274: &str = "Q10274_CollectingInTheAir";
const ADVENTURER: i32 = 32327;
const LEKON: i32 = 32557;

/// 13: one package, delivered once. F176: a second press of the start
/// button gives no second package.
#[test]
fn q13_parcel_delivery() {
    let (mut world, _rx) = ti_world(74);
    let fundin = npc_here(&mut world, 31274);
    let vulcan = npc_here(&mut world, 31539);
    talk(&mut world, fundin, Q13);
    event(&mut world, fundin, Q13, "31274-02.html");
    event(&mut world, fundin, Q13, "31274-02.html");
    assert_eq!(item_count(&world, PLAYER, 7263), 1);
    event(&mut world, vulcan, Q13, "31539-01.html");
    assert!(quest_completed(&world, PLAYER, Q13));
}

/// 119, F197: coming back without the brooch drops the quest, so it can be
/// taken again once the brooch is back.
#[test]
fn q119_last_imperial_prince() {
    let (mut world, _rx) = ti_world(74);
    let spirit = npc_here(&mut world, 31453);
    let devorin = npc_here(&mut world, 32009);
    talk(&mut world, spirit, Q119);
    event(&mut world, spirit, Q119, "31453-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q119), Some(0), "F176: no brooch");

    give_item(&mut world, PLAYER, 990_101, 7262, 1);
    talk(&mut world, spirit, Q119);
    event(&mut world, spirit, Q119, "31453-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q119), Some(1));
    crate::game_loop::character::inventory::take_items(&mut world, 1, PLAYER, 7262, -1);
    talk(&mut world, spirit, Q119);
    assert!(
        !quest_completed(&world, PLAYER, Q119),
        "F197: not completed"
    );
    assert_eq!(quest_cond(&world, PLAYER, Q119), None);

    give_item(&mut world, PLAYER, 990_102, 7262, 1);
    talk(&mut world, spirit, Q119);
    event(&mut world, spirit, Q119, "31453-04.html");
    event(&mut world, devorin, Q119, "32009-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q119), Some(2));
    event(&mut world, spirit, Q119, "31453-11.html");
    assert!(quest_completed(&world, PLAYER, Q119));
}

/// 10273 → 10274. F197: the bird forms are offered only while 10273 runs.
#[test]
fn q10273_and_q10274_lekons_lessons() {
    let (mut world, _rx) = ti_world(75);
    let lekon = npc_here(&mut world, LEKON);
    talk(&mut world, lekon, Q10273);
    event(&mut world, lekon, Q10273, "32557-06.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10273), Some(1));
    event(&mut world, lekon, Q10273, "32557-09.html");
    for _ in 0..5 {
        kill(&mut world, 22614);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10273), Some(2));
    talk(&mut world, lekon, Q10273);
    assert!(quest_completed(&world, PLAYER, Q10273));
    assert_eq!(item_count(&world, PLAYER, 13553), 1, "the falcon's reward");
    event(&mut world, lekon, Q10273, "32557-10.html");
    assert_eq!(
        world
            .objects
            .get_component::<model::components::social::Quests>(&PLAYER)
            .unwrap()
            .0[Q10273]
            .get_int("transform"),
        0,
        "F197: no form after the quest"
    );

    set_level(&mut world, PLAYER, 75);
    talk(&mut world, lekon, Q10274);
    event(&mut world, lekon, Q10274, "32557-03.html");
    event(&mut world, lekon, Q10274, "32557-03.html");
    assert_eq!(
        item_count(&world, PLAYER, 13844),
        8,
        "F176: eight scrolls once"
    );
    for stone in [18684, 18684, 18684, 18687, 18687, 18687, 18690, 18690] {
        let oid = npc_here(&mut world, stone);
        crate::game_loop::quests::dispatch::notify_skill_see(
            &mut world,
            PLAYER,
            oid,
            stone,
            2630,
            1,
            &[oid],
        );
        assert!(game_loop::helpers::is_dead(&world, oid), "the stone breaks");
    }
    assert_eq!(item_count(&world, PLAYER, 13858), 3);
    talk(&mut world, lekon, Q10274);
    assert!(quest_completed(&world, PLAYER, Q10274));
}

/// 488 and 489: the Adventurer's dailies.
fn adventurer_daily(quest: &str, payer: i32, monster: i32, (item, needed): (i32, i64)) {
    let (mut world, _rx) = ti_world(75);
    let adventurer = npc_here(&mut world, ADVENTURER);
    let payer_oid = npc_here(&mut world, payer);
    talk(&mut world, adventurer, quest);
    event(&mut world, adventurer, quest, "32327-04.htm");
    for _ in 0..2000 {
        if quest_cond(&world, PLAYER, quest) == Some(2) {
            break;
        }
        kill(&mut world, monster);
    }
    assert_eq!(item_count(&world, PLAYER, item), needed);
    talk(&mut world, payer_oid, quest);
    assert!(quest_completed(&world, PLAYER, quest));
    assert_eq!(item_count(&world, PLAYER, item), 0);
}

#[test]
fn q488_wonders_of_caring() {
    adventurer_daily(Q488, 32880, 20965, (19500, 50));
}

#[test]
fn q489_in_this_quiet_place() {
    adventurer_daily(Q489, 31280, 21646, (19501, 77));
}

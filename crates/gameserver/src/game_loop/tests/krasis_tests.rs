//! The Krasis quests in the Tower of Insolence: Certification of Value
//! (10353), its daily repeat (482) and Ende's daily blood hunt (483). None
//! of their NPCs spawn in Salvation; the tests place them.

use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;

const Q10353: &str = "Q10353_CertificationOfValue";
const Q482: &str = "Q00482_RecertificationOfValue";
const Q483: &str = "Q00483_IntendedTactic";

const RIEYI: i32 = 33155;
const RIEYI_DAILY: i32 = 33406;
const KYUORI: i32 = 33358;
const ENDE: i32 = 33357;
const TOKEN: i32 = 17624;

/// Pretends the daily reset has passed.
fn reset_daily(world: &mut World, quest: &str) {
    let quests = world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap();
    let qs = quests.0.get_mut(quest).unwrap();
    qs.vars
        .insert(model::quest::RESTART_VAR.to_string(), "1".to_string());
}

/// F181: Kyuori pays only at the last step and takes the go-ahead only at
/// the first; then 482 twice, a day apart (F180).
#[test]
fn certification_and_recertification() {
    let (mut world, _rx) = ti_world(48);
    let rieyi = npc_here(&mut world, RIEYI);
    let kyuori = npc_here(&mut world, KYUORI);
    talk(&mut world, rieyi, Q10353);
    event(&mut world, rieyi, Q10353, "33155-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10353), Some(1));
    event(&mut world, kyuori, Q10353, "33358-06.html");
    assert_eq!(item_count(&world, PLAYER, TOKEN), 0, "F181: no pay yet");
    event(&mut world, kyuori, Q10353, "33358-03.html");
    for _ in 0..10 {
        kill(&mut world, 23044);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10353), Some(3));
    event(&mut world, kyuori, Q10353, "33358-03.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10353),
        Some(3),
        "F181: no step back"
    );
    event(&mut world, kyuori, Q10353, "33358-06.html");
    assert!(quest_completed(&world, PLAYER, Q10353));
    assert_eq!(item_count(&world, PLAYER, TOKEN), 1);

    set_level(&mut world, PLAYER, 48);
    let daily = npc_here(&mut world, RIEYI_DAILY);
    for round in 0..2 {
        talk(&mut world, daily, Q482);
        event(&mut world, daily, Q482, "liason_starter2_q0482_08.htm");
        assert_eq!(quest_cond(&world, PLAYER, Q482), Some(1), "round {round}");
        event(&mut world, kyuori, Q482, "oman_cuori_q0482_02.htm");
        for _ in 0..5 {
            kill(&mut world, 23044);
            kill(&mut world, 23112);
        }
        assert_eq!(
            quest_cond(&world, PLAYER, Q482),
            Some(3),
            "F180: any kind counts"
        );
        talk(&mut world, kyuori, Q482);
        assert!(quest_completed(&world, PLAYER, Q482));
        assert_eq!(item_count(&world, PLAYER, TOKEN), 2 + round);
        talk(&mut world, daily, Q482);
        assert_eq!(quest_cond(&world, PLAYER, Q482), Some(0), "done for today");
        assert!(quest_completed(&world, PLAYER, Q482));
        reset_daily(&mut world, Q482);
        set_level(&mut world, PLAYER, 48);
    }
}

/// F181: no reward before the ten bloods; the leaders' blood adds a token.
#[test]
fn intended_tactic() {
    let (mut world, _rx) = ti_world(48);
    let ende = npc_here(&mut world, ENDE);
    talk(&mut world, ende, Q483);
    event(&mut world, ende, Q483, "33357-08.htm");
    event(&mut world, ende, Q483, "endquest");
    assert_eq!(quest_cond(&world, PLAYER, Q483), Some(1), "F181: not yet");
    for _ in 0..1000 {
        if quest_cond(&world, PLAYER, Q483) == Some(2) {
            break;
        }
        kill(&mut world, 23069);
    }
    assert_eq!(item_count(&world, PLAYER, 17736), 10);
    for _ in 0..10 {
        kill(&mut world, 25809);
    }
    event(&mut world, ende, Q483, "endquest");
    assert!(quest_completed(&world, PLAYER, Q483));
    assert_eq!(item_count(&world, PLAYER, TOKEN), 1);
    assert_eq!(item_count(&world, PLAYER, 17737), 0);
}

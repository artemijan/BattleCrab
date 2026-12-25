//! The Guillotine Fortress: its monsters' shields and proofs, and quests 751
//! and 10377–10380.

use super::ai_others_tests::first_talk;
use super::hunters_guild_tests::{MATE, mate_on};
use super::isle_of_souls_tests::kill_rolling;
use super::kimerian_apherus_tests::affected;
use super::level_74_to_79_tests::kill_until;
use super::level_80_tests::new_day;
use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, complete, kill, npc_here, ti_world};
use super::*;
use crate::game_loop::quests;

const ENDRIGO: i32 = 30632;
const RODERIK: i32 = 30631;
const SADIAC: i32 = 23199;
const SCALDISECT: i32 = 23212;
const GUILLOTINE: i32 = 25892;
const PROOF: i32 = 34898;
const FLESH: i32 = 34971;
const Q751: &str = "Q00751_LiberatingTheSpirits";
const Q10377: &str = "Q10377_TheInvadedExecutionGrounds";
const Q10378: &str = "Q10378_WeedingWork";
const Q10379: &str = "Q10379_AnUninvitedGuest";
const Q10380: &str = "Q10380_TheExecutionersExecution";

/// Each step once and in its turn, and the tombstones keep their pages (F222).
#[test]
fn q10377_the_three_tombstones() {
    let (mut world, mut rx) = ti_world(94);
    let [sylvain, harlan, roderik, endrigo] =
        [30070, 30074, RODERIK, ENDRIGO].map(|n| npc_here(&mut world, n));
    let [houpon, crook, guillotine] = [33718, 33719, 33717].map(|n| npc_here(&mut world, n));
    talk(&mut world, sylvain, Q10377);
    event(&mut world, sylvain, Q10377, "sylvain_q10377_06.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q10377), Some(1), "level 95");
    set_level(&mut world, PLAYER, 95);
    talk(&mut world, sylvain, Q10377);
    event(&mut world, sylvain, Q10377, "sylvain_q10377_06.htm");
    event(&mut world, roderik, Q10377, "warden_roderik_q10377_03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10377), Some(1));
    event(&mut world, harlan, Q10377, "hitsran_q10377_03.html");
    event(&mut world, harlan, Q10377, "hitsran_q10377_03.html");
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10377),
            item_count(&world, PLAYER, 34972)
        ),
        (Some(2), 1)
    );
    event(&mut world, roderik, Q10377, "warden_roderik_q10377_03.html");
    assert_eq!(
        (
            item_count(&world, PLAYER, 34972),
            item_count(&world, PLAYER, 34973)
        ),
        (0, 1)
    );

    drain(&mut rx);
    first_talk(&mut world, crook);
    assert!(any_html(&mut rx).contains("tombstone of the criminal Crook"));
    assert_eq!(
        quest_cond(&world, PLAYER, Q10377),
        Some(3),
        "Houpon's first"
    );
    for (stone, step) in [(houpon, 4), (crook, 5), (guillotine, 6)] {
        first_talk(&mut world, stone);
        assert_eq!(quest_cond(&world, PLAYER, Q10377), Some(step));
    }
    event(&mut world, harlan, Q10377, "hitsran_q10377_03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10377), Some(6));
    talk(&mut world, endrigo, Q10377);
    let adena = item_count(&world, PLAYER, 57);
    event(&mut world, endrigo, Q10377, "warden_endrigo_q10377_02.html");
    assert!(quest_completed(&world, PLAYER, Q10377));
    assert_eq!(item_count(&world, PLAYER, 57), adena + 2_970_560);
    assert_eq!(item_count(&world, PLAYER, 35292), 2);
}

/// Five of each for everyone near who wants them, and no pay before.
#[test]
fn q10378_weeding_work() {
    let (mut world, _rx) = ti_world(95);
    let dadfena = npc_here(&mut world, 33697);
    talk(&mut world, dadfena, Q10378);
    event(&mut world, dadfena, Q10378, "33697-02.htm");
    mate_on(&mut world, Q10378, 1, 100);
    for _ in 0..7 {
        kill_rolling(&mut world, 23210, 50);
    }
    assert_eq!(
        (
            item_count(&world, PLAYER, 34974),
            quest_cond(&world, PLAYER, Q10378)
        ),
        (5, Some(1))
    );
    event(&mut world, dadfena, Q10378, "33697-05.html");
    assert!(!quest_completed(&world, PLAYER, Q10378), "F222");
    for _ in 0..5 {
        kill_rolling(&mut world, 23211, 50);
    }
    assert_eq!(quest_cond(&world, MATE, Q10378), Some(2));
    event(&mut world, dadfena, Q10378, "33697-05.html");
    assert!(quest_completed(&world, PLAYER, Q10378));
    assert_eq!(
        (
            item_count(&world, PLAYER, 34974),
            item_count(&world, PLAYER, 35292)
        ),
        (0, 2)
    );
}

/// One of the executed in twenty calls the prey, whose death ends the hunt.
#[test]
fn q10379_and_q10380_endrigos_hunts() {
    let (mut world, mut rx) = ti_world(95);
    let endrigo = npc_here(&mut world, ENDRIGO);
    assert!(page(&mut world, &mut rx, endrigo, Q10379).contains("The Invaded Execution Grounds"));
    complete(&mut world, Q10377);

    talk(&mut world, endrigo, Q10379);
    event(&mut world, endrigo, Q10379, "warden_endrigo_q10379_06.htm");
    kill_rolling(&mut world, SCALDISECT, 50);
    kill_rolling(&mut world, SADIAC, 5);
    assert_eq!(quest_cond(&world, PLAYER, Q10379), Some(1));
    let before = npc_count(&mut world, SCALDISECT);
    kill_rolling(&mut world, SADIAC, 4);
    assert_eq!(quest_cond(&world, PLAYER, Q10379), Some(2));
    assert_eq!(npc_count(&mut world, SCALDISECT), before + 1, "it has come");
    event(&mut world, endrigo, Q10379, "warden_endrigo_q10379_09.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10379), Some(2));
    kill_rolling(&mut world, SCALDISECT, 50);
    assert_eq!(quest_cond(&world, PLAYER, Q10379), Some(3));
    event(&mut world, endrigo, Q10379, "warden_endrigo_q10379_09.html");
    assert!(quest_completed(&world, PLAYER, Q10379));
    assert_eq!(item_count(&world, PLAYER, 35292), 2);

    // A reward works the level out again from the exp.
    set_level(&mut world, PLAYER, 95);
    talk(&mut world, endrigo, Q10380);
    event(&mut world, endrigo, Q10380, "warden_endrigo_q10380_06.htm");
    event(&mut world, endrigo, Q10380, "warden_endrigo_q10380_10.html");
    assert_eq!(item_count(&world, PLAYER, 35291), 0, "F222");
    kill_rolling(&mut world, SADIAC, 4);
    assert_eq!(npc_count(&mut world, GUILLOTINE), 1);
    assert_eq!(quest_cond(&world, PLAYER, Q10380), Some(1));
    kill_rolling(&mut world, GUILLOTINE, 50);
    assert_eq!(quest_cond(&world, PLAYER, Q10380), Some(2));
    event(&mut world, endrigo, Q10380, "warden_endrigo_q10380_10.html");
    assert!(quest_completed(&world, PLAYER, Q10380));
    assert_eq!(item_count(&world, PLAYER, 35291), 1);
}

/// 751: the fortieth piece calls Scaldisect, the party's quest keeps what it
/// finds, and tomorrow again.
#[test]
fn q751_liberating_the_spirits() {
    let (mut world, mut rx) = ti_world(95);
    let roderik = npc_here(&mut world, RODERIK);
    talk(&mut world, roderik, Q751);
    mate_on(&mut world, Q751, 1, 100);
    for _ in 0..10 {
        kill(&mut world, SADIAC);
    }
    assert_eq!(item_count(&world, PLAYER, FLESH), 0, "F222: the mate's");
    event(&mut world, roderik, Q751, "30631-3.html");
    game_loop::space::position::set_position(&mut world, MATE, (0, 0, 0));
    for _ in 0..3000 {
        if item_count(&world, PLAYER, FLESH) == 40 {
            break;
        }
        assert_eq!(npc_count(&mut world, SCALDISECT), 0);
        kill(&mut world, SADIAC);
    }
    assert_eq!(item_count(&world, PLAYER, FLESH), 40);
    assert_eq!(npc_count(&mut world, SCALDISECT), 1);
    event(&mut world, roderik, Q751, "30631-5.html");
    assert_eq!(quest_cond(&world, PLAYER, Q751), Some(1), "F222");
    kill_until(&mut world, Q751, SCALDISECT, 1);
    assert_eq!(quest_cond(&world, PLAYER, Q751), Some(2));
    event(&mut world, roderik, Q751, "30631-5.html");
    assert!(quest_completed(&world, PLAYER, Q751));
    assert!(page(&mut world, &mut rx, roderik, Q751).contains("once a day"));
    // A reward works the level out again from the exp.
    set_level(&mut world, PLAYER, 95);
    new_day(&mut world, Q751);
    assert!(page(&mut world, &mut rx, roderik, Q751).contains("30631-1.htm"));
}

/// The shield goes up at the first blow and breaks at 85%, with one word of
/// it; a Proof of Survival in the bag calls Scaldisect once in a hundred.
#[test]
fn shields_and_proofs() {
    let (mut world, mut rx) = ti_world(95);
    let sadiac = npc_here(&mut world, SADIAC);
    let shielded = |world: &World| affected(world, sadiac, 15208);
    let mut hit = |world: &mut World, hp: f64, roll: i32| {
        let v = world
            .objects
            .get_component_mut::<model::components::stats::Vitals>(&sadiac)
            .unwrap();
        v.cur_hp = f64::from(v.max_hp) * hp;
        drain(&mut rx);
        world.force_rolls([roll; 8]);
        quests::notify_attack(world, PLAYER, sadiac, SADIAC, None, false, 1.0);
        world.clear_forced_rolls();
        advance_world(world, 5);
        drain(&mut rx)
            .iter()
            .filter(|p| {
                p.windows(4)
                    .any(|w| w == 1801773i32.to_le_bytes().as_slice())
            })
            .count()
    };
    assert_eq!(hit(&mut world, 0.9, 50), 0);
    assert!(shielded(&world));
    assert_eq!(hit(&mut world, 0.8, 50), 1);
    assert!(!shielded(&world));
    assert_eq!(hit(&mut world, 0.7, 0), 0, "F222: once");
    assert_eq!(npc_count(&mut world, SCALDISECT), 0, "no proof");

    kill_rolling(&mut world, SADIAC, 4);
    assert_eq!(item_count(&world, PLAYER, PROOF), 1);
    hit(&mut world, 0.7, 1);
    assert_eq!(item_count(&world, PLAYER, PROOF), 1);
    hit(&mut world, 0.7, 0);
    assert_eq!(item_count(&world, PLAYER, PROOF), 0);
    assert_eq!(npc_count(&mut world, SCALDISECT), 1);
}

/// A spirit laments every fifty seconds.
#[test]
fn the_spirits_lament() {
    let (mut world, mut rx) = ti_world(95);
    npc_here(&mut world, 33683);
    let said = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx)
            .iter()
            .filter(|p| {
                (1801507..1801516i32)
                    .any(|id| p.windows(4).any(|w| w == id.to_le_bytes().as_slice()))
            })
            .count()
    };
    said(&mut rx);
    advance_world(&mut world, 490);
    assert_eq!(said(&mut rx), 0);
    advance_world(&mut world, 520);
    assert_eq!(said(&mut rx), 2);
}

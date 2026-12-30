//! The Salvation second class transfer: Certification of Fate (10360), on
//! the real templates and htmls.

use super::*;
use crate::game_loop::testutils::story::{PLAYER, complete, npc_here, ti_world};

const Q10360: &str = "Q10360_CertificationOfFate";
const Q10331: &str = "Q10331_StartOfFate";

const RAINS: i32 = 30288;
const RAYMOND: i32 = 30289;
const RENFAD: i32 = 33524;
const JOEL: i32 = 33516;
const SCHUAZEN: i32 = 33517;
const SELON: i32 = 33518;
const KANILOV: i32 = 27459;
const POSLOF: i32 = 27460;
const SAKUM: i32 = 27453;

const SHINE_STONE: i32 = 17587;
const PAULINA_EQUIPMENT_SET: i32 = 46850;

const HUMAN: i32 = 0;
const WARRIOR: i32 = 1;
const GLADIATOR: i32 = 2;
const FIGHTER: i32 = 0;

/// A level-40 Human Warrior.
fn certification_world(start_of_fate_done: bool) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = ti_world(40);
    set_level_race_class(&mut world, PLAYER, 40, HUMAN, WARRIOR);
    // The payout's exp recomputes the level from the total.
    let exp = world.data.experience.exp_for_level(40);
    world.player_mut(PLAYER).exp = exp;
    if start_of_fate_done {
        complete(&mut world, Q10331);
    }
    (world, rx)
}

fn page(file: &str, npc: i32) -> String {
    dist_page(
        &format!("data/scripts/quests/Q10360_CertificationOfFate/{file}"),
        npc,
    )
}

fn has_usm(pkts: &[Vec<u8>], video_id: i32) -> bool {
    pkts.iter().any(|p| {
        p[0] == server_packets::opcodes::EX
            && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_SHOW_USM
            && i32::from_le_bytes([p[3], p[4], p[5], p[6]]) == video_id
    })
}

/// Without Start of Fate the master answers `restriction.html`; with it, the
/// fighter master offers the quest and the mystic master turns a fighter away.
#[test]
fn the_masters_gate_on_start_of_fate_and_the_players_side() {
    let (mut world, mut rx) = certification_world(false);
    let rains = npc_here(&mut world, RAINS);
    drain(&mut rx);
    talk(&mut world, rains, Q10360);
    assert_eq!(any_html(&mut rx), page("restriction.html", rains));

    let (mut world, mut rx) = certification_world(true);
    let rains = npc_here(&mut world, RAINS);
    let raymond = npc_here(&mut world, RAYMOND);
    drain(&mut rx);
    talk(&mut world, rains, Q10360);
    assert_eq!(any_html(&mut rx), page("30288-02.htm", rains));
    talk(&mut world, raymond, Q10360);
    assert_eq!(any_html(&mut rx), page("30289-01.html", raymond));
}

/// Round 6: Selon's race button answers at cond 7 only. Java's sets the
/// race's cond at any step, so a sent bypass skipped the three captains.
#[test]
fn selons_race_button_waits_for_the_shine_stone() {
    let (mut world, _rx) = certification_world(true);
    let rains = npc_here(&mut world, RAINS);
    talk(&mut world, rains, Q10360);
    event(&mut world, rains, Q10360, "30288-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10360), Some(1));
    let selon = npc_here(&mut world, SELON);
    event(&mut world, selon, Q10360, "33518-06.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10360), Some(1));
}

/// The whole chain on a Human Warrior: Rains, Renfad, Kanilov, Joel, Poslof,
/// Schuazen (and the transfer video), Sakum's Shine Stone, Selon's race
/// cond, then Rains' class change into a Gladiator with its payout.
#[test]
fn a_human_warrior_becomes_a_gladiator() {
    let (mut world, mut rx) = certification_world(true);
    let rains = npc_here(&mut world, RAINS);
    talk(&mut world, rains, Q10360);
    event(&mut world, rains, Q10360, "30288-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10360), Some(1));

    let renfad = npc_here(&mut world, RENFAD);
    drain(&mut rx);
    talk(&mut world, renfad, Q10360);
    assert_eq!(any_html(&mut rx), page("33524-01.htm", renfad));
    event(&mut world, renfad, Q10360, "33524-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10360), Some(2));

    let kanilov = npc_here(&mut world, KANILOV);
    game_loop::npc::death::npc_do_die(&mut world, kanilov, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10360), Some(3));

    let joel = npc_here(&mut world, JOEL);
    event(&mut world, joel, Q10360, "33516-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10360), Some(4));
    let poslof = npc_here(&mut world, POSLOF);
    game_loop::npc::death::npc_do_die(&mut world, poslof, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10360), Some(5));

    let schuazen = npc_here(&mut world, SCHUAZEN);
    drain(&mut rx);
    event(&mut world, schuazen, Q10360, "33517-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10360), Some(6));
    assert!(has_usm(&drain(&mut rx), 4), "SECOND_TRANSFER_QUEST");

    let sakum = npc_here(&mut world, SAKUM);
    game_loop::npc::death::npc_do_die(&mut world, sakum, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10360), Some(7));
    assert_eq!(item_count(&world, PLAYER, SHINE_STONE), 1);

    let selon = npc_here(&mut world, SELON);
    drain(&mut rx);
    event(&mut world, selon, Q10360, "33518-06.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10360), Some(8));
    assert_eq!(quest_html(&mut rx), page("33518-07.htm", selon));

    talk(&mut world, rains, Q10360);
    assert_eq!(any_html(&mut rx), page("class_select_warrior.html", rains));

    // Back to the Fighter the Warrior came from: a cheat.
    event(&mut world, rains, Q10360, &format!("classChange;{FIGHTER}"));
    assert_eq!(class_id(&world, PLAYER), WARRIOR);
    assert!(quest_started(&world, PLAYER, Q10360));

    drain(&mut rx);
    event(
        &mut world,
        rains,
        Q10360,
        &format!("classChange;{GLADIATOR}"),
    );
    assert_eq!(class_id(&world, PLAYER), GLADIATOR);
    // The payout's inventory updates lead with EX packets, which
    // `any_html` would misread as a quest window.
    assert_eq!(
        served_html(&mut rx).unwrap_or_default(),
        page("transfer_complete_gladiator.html", rains)
    );
    assert!(quest_completed(&world, PLAYER, Q10360));
    assert_eq!(item_count(&world, PLAYER, SHINE_STONE), 0);
    assert_eq!(item_count(&world, PLAYER, PAULINA_EQUIPMENT_SET), 1);

    talk(&mut world, rains, Q10360);
    assert_eq!(any_html(&mut rx), page("30288-07.html", rains));
}

/// Joel's first talk: his quest page before his step, even with no quest
/// state at all, and the NPC's own window once the quest is done.
#[test]
fn joels_first_talk_shows_his_page_until_the_quest_is_done() {
    let (mut world, mut rx) = certification_world(true);
    let joel = npc_here(&mut world, JOEL);
    drain(&mut rx);
    first_talk(&mut world, PLAYER, joel);
    assert_eq!(any_html(&mut rx), page("33516.html", joel));

    complete(&mut world, Q10360);
    first_talk(&mut world, PLAYER, joel);
    assert_eq!(
        any_html(&mut rx),
        dist_page("data/html/default/33516.htm", joel)
    );
}

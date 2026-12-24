//! Round 22 parity: quests batch 9, the Exalted road and the Atelia/Kamael
//! story (docs/salvation/parity-audit-2026-12-24-round22-quests-b9-exalted-atelia.md).

use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::tauti_tests::give_quest;
use super::*;
use crate::network::server_packets::quest_sounds;

const Q10812: &str = "Q10812_FacingSadness";
const Q10814: &str = "Q10814_BefittingOfTheStatus";
const Q10853: &str = "Q10853_ToWeakenTheGiants";
const Q10883: &str = "Q10883_ImmortalHonor";
const Q10568: &str = "Q10568_KamaelsTechnologicalAdvancement";
const Q181: &str = "Q00181_DevilsStrikeBackAdventOfBalok";

const PROOF_OF_DISPOSAL: i32 = 45871;
const PARTNER: i32 = 0x4783_9100;

fn kill_one(world: &mut World, npc_id: i32) {
    let mob = npc_here(world, npc_id);
    crate::game_loop::npc::npc_do_die(world, mob, PLAYER);
}

fn log_lists(rx: &mut UnboundedReceiver<bytes::Bytes>) -> usize {
    drain(rx)
        .iter()
        .filter(|p| {
            is_ex(
                p.as_slice(),
                crate::network::server_packets::opcodes::EX_QUEST_NPC_LOG_LIST,
            )
        })
        .count()
}

/// Elikia's cond-2 page is there only with all eight thousand proofs; short
/// of them, Java answers with the no-quest page.
#[test]
fn q10812_elikia_waits_for_every_proof() {
    let (mut world, mut rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10812, "2");
    give_item(&mut world, PLAYER, 0x4783_9001, PROOF_OF_DISPOSAL, 7_999);
    let elikia = npc_here(&mut world, 31620);
    drain(&mut rx);
    talk(&mut world, elikia, Q10812);
    assert!(!any_html(&mut rx).contains("Are you done?"));

    give_item(&mut world, PLAYER, 0x4783_9002, PROOF_OF_DISPOSAL, 1);
    talk(&mut world, elikia, Q10812);
    assert!(any_html(&mut rx).contains("Are you done?"));
}

/// Galladucci's `setCond(cond + 1)` makes no step sound.
#[test]
fn q10814_an_accessory_handed_in_makes_no_step_sound() {
    let (mut world, mut rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10814, "1");
    give_item(&mut world, PLAYER, 0x4783_9003, 6844, 1);
    let galladucci = npc_here(&mut world, 30097);
    drain(&mut rx);
    event(&mut world, galladucci, Q10814, "insertItem_6844");
    assert_eq!(quest_cond(&world, PLAYER, Q10814), Some(2));
    assert_eq!(item_count(&world, PLAYER, 6844), 0);
    let sounds = sound_names(&drain(&mut rx));
    assert!(
        !sounds.iter().any(|s| s == quest_sounds::MIDDLE),
        "{sounds:?}"
    );
}

/// 10853 sends the Mimillions' list once a kill (Java's `onKill`), and the
/// last kill of the step still shows the full count.
#[test]
fn q10853_the_list_goes_out_once_a_kill() {
    let (mut world, mut rx) = ti_world(100);
    give_quest(&mut world, PLAYER, Q10853, "1");
    drain(&mut rx);
    kill_one(&mut world, 26138);
    assert_eq!(log_lists(&mut rx), 1);
    kill_one(&mut world, 26139);
    assert_eq!(log_lists(&mut rx), 1);
    kill_one(&mut world, 26140);
    // The `cond` write's empty list, then the full one, as Java.
    assert_eq!(log_lists(&mut rx), 2, "the step's last kill");
    assert_eq!(quest_cond(&world, PLAYER, Q10853), Some(2));
}

/// 10883 sends each member's list once: the killer's comes from the kill
/// dispatch's tail alone while the step lasts.
#[test]
fn q10883_the_killer_gets_one_list_a_kill() {
    let (mut world, mut rx) = ti_world(104);
    give_quest(&mut world, PLAYER, Q10883, "1");
    drain(&mut rx);
    kill_one(&mut world, 26236);
    assert_eq!(log_lists(&mut rx), 1);
    kill_one(&mut world, 26235);
    // The `cond` write's empty list, then the full one, as Java.
    assert_eq!(log_lists(&mut rx), 2, "the step's last kill");
    assert_eq!(quest_cond(&world, PLAYER, Q10883), Some(2));
}

/// The party member who takes 10568's kill sees their own count move.
#[test]
fn q10568_the_member_who_takes_the_kill_gets_the_list() {
    let (mut world, mut rx) = ti_world(102);
    let mut partner_rx = ingame_player(&mut world, 2, PARTNER, SPOT.0, SPOT.1, SPOT.2);
    set_level(&mut world, PARTNER, 102);
    make_party(&mut world, &[PLAYER, PARTNER], LootRule::FindersKeepers);
    give_quest(&mut world, PARTNER, Q10568, "1");
    drain(&mut rx);
    drain(&mut partner_rx);
    // The partner is the only candidate: the pick needs no pinned roll.
    kill_one(&mut world, 23816);
    assert_eq!(quest_var_int(&world, PARTNER, Q10568, "AncientGhosts"), 1);
    assert_eq!(log_lists(&mut partner_rx), 1);
    assert_eq!(log_lists(&mut rx), 0, "the killer holds no quest");
}

/// 181 plays the item sound for the contract and for the reward, as Java.
#[test]
fn q181_contract_and_reward_play_the_item_sound() {
    let (mut world, mut rx) = ti_world(97);
    give_quest(&mut world, PLAYER, Q181, "1");
    drain(&mut rx);
    kill_one(&mut world, 29218);
    assert_eq!(quest_cond(&world, PLAYER, Q181), Some(2));
    let sounds = sound_names(&drain(&mut rx));
    assert!(
        sounds.iter().any(|s| s == quest_sounds::ITEMGET),
        "{sounds:?}"
    );

    let fioren = npc_here(&mut world, 33044);
    // Whichever prize the roll picks, the sounds are the same.
    event(&mut world, fioren, Q181, "reward");
    let sounds = sound_names(&drain(&mut rx));
    assert!(
        sounds.iter().any(|s| s == quest_sounds::ITEMGET),
        "{sounds:?}"
    );
    assert!(
        sounds.iter().any(|s| s == quest_sounds::FINISH),
        "{sounds:?}"
    );
}

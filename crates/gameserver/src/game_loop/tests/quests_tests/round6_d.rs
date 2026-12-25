//! Round 6 of the parity audit: the quests from 10000 up with the highest
//! start levels (docs/salvation/parity-audit-2026-12-23-round6-quests-d.md).

use super::super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::super::tauti_tests::give_quest;
use super::*;
use crate::game_loop::space::position::set_position;

const Q10838: &str = "Q10838_TheReasonForNotBeingAbleToGetOut";
const Q10839: &str = "Q10839_BlackbirdsNameValue";
const Q10840: &str = "Q10840_TimeToRecover";
const Q10852: &str = "Q10852_TheMotherTreeRevivalProject";
const Q10857: &str = "Q10857_SecretTeleport";
const Q10874: &str = "Q10874_AgainstTheNewEnemy";

const PROOF_OF_QUALIFICATION: i32 = 47839;
const SUPERION_MAP_PIECE: i32 = 47191;

fn kill_one(world: &mut World, npc_id: i32) {
    let mob = npc_here(world, npc_id);
    crate::game_loop::npc::death::npc_do_die(world, mob, PLAYER);
}

fn log(world: &mut World, quest: &str) -> Vec<(i32, bool, i32)> {
    let script = world.quests.by_name(quest).expect("registered").clone();
    let mut ctx =
        crate::game_loop::quests::QuestCtx::outside_event(world, 1, PLAYER, script.clone());
    script.npc_log_list(&mut ctx)
}

/// 10874 counts a kill without the height (Java's `checkIfInRange(…,
/// false)`), stops at ten thousand proofs, and moves on only from level 103:
/// below it Sporcha already says every proof is there, and the first kill
/// after the level is back moves the step on without a proof more.
#[test]
fn q10874_proofs_ignore_height_and_the_step_waits_for_level_103() {
    let (mut world, mut rx) = ti_world(102);
    world.cfg.character.alt_party_range = 1500;
    give_quest(&mut world, PLAYER, Q10874, "1");
    give_item(
        &mut world,
        PLAYER,
        0x4783_9000,
        PROOF_OF_QUALIFICATION,
        9_998,
    );
    // Two thousand above the monster: out of reach in 3D, not in 2D.
    set_position(&mut world, PLAYER, (SPOT.0, SPOT.1, SPOT.2 + 2_000));
    world.force_rolls([0; 1000]);
    kill_one(&mut world, 23811);
    assert_eq!(
        item_count(&world, PLAYER, PROOF_OF_QUALIFICATION),
        9_999,
        "the height is not counted"
    );
    kill_one(&mut world, 23811);
    assert_eq!(item_count(&world, PLAYER, PROOF_OF_QUALIFICATION), 10_000);
    assert_eq!(
        quest_cond(&world, PLAYER, Q10874),
        Some(1),
        "not below level 103"
    );

    set_position(&mut world, PLAYER, SPOT);
    let sporcha = npc_here(&mut world, 34230);
    drain(&mut rx);
    talk(&mut world, sporcha, Q10874);
    assert!(any_html(&mut rx).contains("You have 10.000"));

    set_level(&mut world, PLAYER, 103);
    kill_one(&mut world, 23811);
    world.clear_forced_rolls();
    assert_eq!(
        item_count(&world, PLAYER, PROOF_OF_QUALIFICATION),
        10_000,
        "no proof past ten thousand"
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10874), Some(2));
}

/// 10857 calls Java's `giveItemRandomly` without the NPC: a champion's kill
/// brings one piece of the map, not the champion's multiple.
#[test]
fn q10857_map_pieces_take_no_champion_bonus() {
    let (mut world, _rx) = ti_world(102);
    world.cfg.champion = data::config::ChampionConfig {
        enable: true,
        rewards_amount: 5.0,
        ..Default::default()
    };
    world.cfg.rates.quest_item_drop_amount_multiplier = 1.0;
    give_quest(&mut world, PLAYER, Q10857, "2");
    let mob = npc_here(&mut world, 23774);
    world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&mob)
        .unwrap()
        .champion = true;
    // Every roll of the kill hits, the quest's included.
    world.force_rolls([0; 1000]);
    crate::game_loop::npc::death::npc_do_die(&mut world, mob, PLAYER);
    world.clear_forced_rolls();
    assert_eq!(item_count(&world, PLAYER, SUPERION_MAP_PIECE), 1);
}

/// The Embryo hunts of 10838, 10839 and 10840 list nothing before the first
/// kill, and a kill sends the list once, from `addKillId`'s tail, as 10852's
/// does: the scripts sent it a second time.
#[test]
fn hunt_lists_start_at_the_first_kill_and_go_out_once() {
    for (quest, mob, listed) in [
        (Q10838, 23506, Some(583_811)),
        (Q10839, 23512, Some(583_911)),
        (Q10840, 23512, Some(584_011)),
        (Q10852, 23566, None),
    ] {
        let (mut world, mut rx) = ti_world(102);
        give_quest(&mut world, PLAYER, quest, "1");
        if listed.is_some() {
            assert!(log(&mut world, quest).is_empty(), "{quest}");
        }
        drain(&mut rx);
        kill_one(&mut world, mob);
        let lists = drain(&mut rx)
            .iter()
            .filter(|p| {
                is_ex(
                    p.as_slice(),
                    network::server_packets::opcodes::EX_QUEST_NPC_LOG_LIST,
                )
            })
            .count();
        assert_eq!(lists, 1, "{quest}");
        if let Some(string) = listed {
            assert_eq!(log(&mut world, quest), [(string, true, 1)], "{quest}");
        }
    }
}

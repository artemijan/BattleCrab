//! Round 32 backlog, path-search/login-skill tail
//! (`parity-audit-2026-12-24-round32-backlog-tail.md`). Deterministic: no
//! roll is drawn, no wall clock is read by what is asserted.

use super::round31_backlog_tail_tests::{
    ME, SKILL_LIST, all_user_info_full, etc_status_updates, log_in, skill_list_has,
};
use super::*;
use crate::game_loop::space::position;
use crate::geo::worker::PathEvent;
use crate::model::components::space::{MoveToPawnState, PathWait};
use crate::model::components::stats::{ExpertisePenalty, WeightPenalty};
use crate::model::npc::NpcAi;
use crate::network::server_packets::opcodes;

const MOB: i32 = 32_301;
const MOB_ID: i32 = 93_201;

// --- §1: a stop drops a path search still out --------------------------------

/// `clientStopMoving`: a mover whose search is still out counts as moving
/// (Java's search would already have started the move). The request goes,
/// the offset with it, `StopMove` is broadcast, and the reply lands stale:
/// no chase starts after the stop.
#[test]
fn a_stop_during_a_path_search_drops_the_search() {
    let (mut world, ..) = test_world();
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(
            20,
            18,
            crate::geo::synthetic_region(crate::geo::fence_column),
        );
    let (tx, paths) = std::sync::mpsc::channel();
    world.path = tx;
    let mut rx = ingame_player(&mut world, 1, ME, 8, 16_008, 0);
    let item = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        3,
        0,
        400,
        16_008,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    );
    combat::start_pickup_intent(&mut world, ME, item);
    let to = paths.try_recv().expect("the fence: a search").to;
    let seq = world.objects.get_component::<PathWait>(&ME).unwrap().seq;
    drain(&mut rx);

    position::stop_movement(&mut world, ME);

    assert!(!world.objects.has_component::<PathWait>(&ME));
    assert_eq!(
        world
            .objects
            .get_component::<MoveToPawnState>(&ME)
            .map_or(0, |s| s.offset),
        0
    );
    assert!(
        drain(&mut rx).iter().any(|p| p[0] == opcodes::STOP_MOVE),
        "the stop is announced"
    );

    handle_path_result(
        &mut world,
        PathEvent {
            seq,
            client_id: 1,
            object_id: ME,
            to,
            path: Some(vec![(8, 16_200, 0), (390, 16_200, 0), (to.0, to.1, 0)]),
        },
    );
    assert!(
        !world.objects.has_component::<Movement>(&ME),
        "the stale reply starts nothing"
    );
}

/// The same for an NPC: the offset is zeroed and the search dropped.
#[test]
fn an_npc_stop_during_a_path_search_drops_it() {
    let (mut world, _db, _l) = combat_test_world();
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    world.objects.add_components(&MOB, PathWait { seq: 1 });
    world
        .objects
        .get_component_mut::<NpcAi>(&MOB)
        .unwrap()
        .pawn_offset = 40;

    position::stop_movement(&mut world, MOB);

    assert!(!world.objects.has_component::<PathWait>(&MOB));
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&MOB)
            .unwrap()
            .pawn_offset,
        0
    );
}

// --- §2: item skills are in place before the load-time penalties -------------

/// A D-grade Expertise Rune in the bag lifts a level-1 character's
/// expertise a grade, so the D-grade sword in hand carries no penalty. Java's
/// restore grants the rune passive before `refreshExpertisePenalty`: the
/// burst lists the rune skill and no 6209, its one `EtcStatusUpdate` shows
/// no penalty, and no masked `UserInfo` or second skill list follows.
#[test]
fn an_expertise_rune_at_login_is_in_place_before_the_penalty() {
    const RUNE: i32 = 9601;
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    world.cfg.character.expertise_penalty = true;
    let mut t = crate::data::item_data::template::ItemTemplate::default();
    t.item_id = RUNE;
    t.name = "Rune".into();
    t.etc_item_type = crate::data::item_data::kinds::EtcItemType::EnchtAttrRune;
    t.item_skills = vec![(17569, 1)];
    world.data.item_data.insert_for_test(t);

    let pkts = log_in(
        &mut world,
        vec![
            paperdoll_row(0x3200_0001, 69, 5),
            item_row_at(0x3200_0002, RUNE, 1, "INVENTORY", 0),
        ],
    );

    let ep = *world
        .objects
        .get_component::<ExpertisePenalty>(&ME)
        .unwrap();
    assert_eq!((ep.weapon, ep.armor), (0, 0));
    let etc = etc_status_updates(&pkts);
    assert_eq!(etc.len(), 1, "the burst's EtcStatusUpdate only");
    assert_eq!((etc[0][6], etc[0][7]), (0, 0));
    let lists: Vec<_> = pkts.iter().filter(|p| p[0] == SKILL_LIST).collect();
    assert_eq!(lists.len(), 1, "the burst's SkillList only");
    assert!(skill_list_has(lists[0], 17569, 1));
    assert!(!skill_list_has(lists[0], 6209, 1));
    assert!(all_user_info_full(&pkts));
}

// --- §3: the skill list lists 4270 ---------------------------------------------

/// `refreshOverloaded`'s `addSkill(WEIGHT_PENALTY)` puts 4270 among the
/// skills `sendSkillList` lists: the login burst's list carries the band.
#[test]
fn a_weight_band_at_login_is_listed_as_4270() {
    const BRICK: i32 = 9602;
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut t = crate::data::item_data::template::ItemTemplate::default();
    t.item_id = BRICK;
    t.name = "Brick".into();
    t.weight = 1000;
    t.is_stackable = true;
    world.data.item_data.insert_for_test(t);
    world.data.skill_data = dist::skills_owned();
    world.data.stat_bonus = crate::data::StatBonus::load_from(crate::data::DIST_GAME).into();

    let pkts = log_in(
        &mut world,
        vec![item_row_at(0x3200_0003, BRICK, 1_000_000, "INVENTORY", 0)],
    );

    assert_eq!(
        world
            .objects
            .get_component::<WeightPenalty>(&ME)
            .unwrap()
            .level,
        4
    );
    let lists: Vec<_> = pkts.iter().filter(|p| p[0] == SKILL_LIST).collect();
    assert_eq!(lists.len(), 1);
    assert!(skill_list_has(lists[0], 4270, 4));
}

/// In game the list follows the band: 4270 at the band's level while one is
/// on, gone without.
#[test]
fn the_in_game_skill_list_follows_the_weight_band() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.skill_data = dist::skills_owned();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let has_4270 = |world: &World, level: i32| {
        crate::game_loop::helpers::skill_list_rows(world, ME)
            .unwrap()
            .iter()
            .any(|r| r.id == 4270 && r.level == level)
    };
    world.objects.add_components(
        &ME,
        WeightPenalty {
            level: 2,
            overloaded: false,
        },
    );
    assert!(has_4270(&world, 2));

    world.objects.add_components(&ME, WeightPenalty::default());
    assert!(!(1..=4).any(|l| has_4270(&world, l)));
}

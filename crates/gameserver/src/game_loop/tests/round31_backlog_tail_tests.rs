//! Round 31 backlog, stop-move/login tail
//! (`parity-audit-2026-12-24-round31-backlog-tail.md`). Deterministic: no
//! roll is drawn, no wall clock.

use super::*;
use crate::model::components::space::{MoveToPawnState, PathWait};
use crate::model::components::stats::{ExpertisePenalty, WeightPenalty};
use crate::model::movement::MoveData;
use crate::network::server_packets::opcodes;

const ME: i32 = 31_101;
const MOB: i32 = 31_301;
const MOB_ID: i32 = 93_001;
const ETC_STATUS_UPDATE: u8 = 0xF9;
const SKILL_LIST: u8 = 0x5F;

// --- §1: `clientStoppedMoving` for players, `clientStopMoving`'s reset -----

/// The last few units of a leg from (300, 0) toward (290, 0).
fn last_leg(world: &World) -> Movement {
    Movement(MoveData {
        start_x: 300,
        dest_x: 290,
        start_tick: world.tick,
        total_ticks: 1,
        speed: 100.0,
        ..Default::default()
    })
}

/// `ME` at (300, 0) on a direct `moveToPawn` leg toward `MOB` (offset 40).
fn player_on_a_chase_leg(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let rx = ingame_caster(world, 1, ME, 300, 0);
    let leg = last_leg(world);
    world.objects.add_components(&ME, leg);
    world.objects.add_components(
        &ME,
        MoveToPawnState {
            target_object_id: MOB,
            offset: 40,
            timeout_tick: 0,
        },
    );
    rx
}

fn run_until_arrived(world: &mut World, oid: i32) {
    for _ in 0..20 {
        world.tick += 1;
        visibility::movement_tick(world);
        if !world.objects.has_component::<Movement>(&oid) {
            return;
        }
    }
    panic!("{oid} never arrived");
}

fn pawn_offset_of_player(world: &World) -> i32 {
    world
        .objects
        .get_component::<MoveToPawnState>(&ME)
        .unwrap()
        .offset
}

/// `PlayerAI` keeps `CreatureAI.onActionArrived`: the end of a direct chase
/// leg zeroes the offset and `StopMove` goes out, to the player too, after
/// `updatePosition`'s arrival `MoveToLocation`.
#[test]
fn a_player_chase_leg_ends_in_stop_move() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = player_on_a_chase_leg(&mut world);
    drain(&mut rx);

    run_until_arrived(&mut world, ME);

    assert_eq!(pawn_offset_of_player(&world), 0);
    let pkts = drain(&mut rx);
    let arrival = pkts
        .iter()
        .position(|p| is_for(p, opcodes::MOVE_TO_LOCATION, ME))
        .expect("arrival MoveToLocation");
    let stop = pkts
        .iter()
        .position(|p| is_for(p, opcodes::STOP_MOVE, ME))
        .expect("StopMove");
    assert!(arrival < stop);
}

/// A plain walk (`moveTo`, offset 0) ends with no `StopMove`.
#[test]
fn a_player_walk_ends_without_stop_move() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = player_on_a_chase_leg(&mut world);
    world
        .objects
        .get_component_mut::<MoveToPawnState>(&ME)
        .unwrap()
        .offset = 0;
    drain(&mut rx);

    run_until_arrived(&mut world, ME);

    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| is_for(p, opcodes::STOP_MOVE, ME))
    );
}

/// `notifyAction(ARRIVED)` skips `onActionArrived` while casting: the offset
/// stays and no `StopMove` goes out.
#[test]
fn a_casting_player_s_arrival_sends_no_stop_move() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = player_on_a_chase_leg(&mut world);
    world.objects.add_components(
        &ME,
        crate::model::components::combat::Casting(crate::model::CastState {
            skill_id: 4001,
            skill_level: 1,
            skill_sub_level: 0,
            target_object_id: MOB,
            seq: 1,
            launched: false,
            cancel_ms: 0,
            cool_ms: 0,
            trigger_item_object_id: 0,
            item_potion: false,
            targets: None,
            shift: false,
        }),
    );
    drain(&mut rx);

    run_until_arrived(&mut world, ME);

    assert_eq!(pawn_offset_of_player(&world), 40);
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| is_for(p, opcodes::STOP_MOVE, ME))
    );
}

/// `clientStopMoving`: the stop zeroes an NPC's `moveToPawn` offset with the
/// move, and a player's.
#[test]
fn stopping_a_chase_zeroes_its_offset() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = player_on_a_chase_leg(&mut world);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    let leg = last_leg(&world);
    world.objects.add_components(&MOB, leg);
    world
        .objects
        .get_component_mut::<NpcAi>(&MOB)
        .unwrap()
        .pawn_offset = 40;
    drain(&mut rx);

    crate::game_loop::space::position::stop_movement(&mut world, MOB);
    crate::game_loop::space::position::stop_movement(&mut world, ME);

    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&MOB)
            .unwrap()
            .pawn_offset,
        0
    );
    assert_eq!(pawn_offset_of_player(&world), 0);
    let pkts = drain(&mut rx);
    assert!(pkts.iter().any(|p| is_for(p, opcodes::STOP_MOVE, MOB)));
    assert!(pkts.iter().any(|p| is_for(p, opcodes::STOP_MOVE, ME)));
}

/// A chase whose path search is still out keeps its offset through a stop,
/// so the reply still announces `MoveToPawn`.
#[test]
fn a_stop_during_a_path_search_keeps_the_offset() {
    let (mut world, _db, _l) = combat_test_world();
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    world.objects.add_components(&MOB, PathWait { seq: 1 });
    world
        .objects
        .get_component_mut::<NpcAi>(&MOB)
        .unwrap()
        .pawn_offset = 40;

    crate::game_loop::space::position::stop_movement(&mut world, MOB);

    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&MOB)
            .unwrap()
            .pawn_offset,
        40
    );
}

// --- §2: the penalty refreshes run silently at load ------------------------

/// A level-1 character (no Expertise) entering the world as client 1 with
/// `items`; the packets of `EnterWorld`.
fn log_in(world: &mut World, items: Vec<crate::db::ItemRow>) -> Vec<Vec<u8>> {
    let mut chr = dummy_char(ME, "Me");
    chr.items = items;
    let bundle = crate::model::Player::from_char(&world.data, &chr);
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel();
    world.clients.insert(
        1,
        ClientSession::Entering(Box::new(entering_session(1, out_tx, vec![chr], bundle))),
    );
    handle_enter_world(world, 1);
    drain(&mut out_rx)
}

fn etc_status_updates(pkts: &[Vec<u8>]) -> Vec<&Vec<u8>> {
    pkts.iter().filter(|p| p[0] == ETC_STATUS_UPDATE).collect()
}

/// Every `UserInfo` of the login is a full one (no `broadcastModifiedStats`).
fn all_user_info_full(pkts: &[Vec<u8>]) -> bool {
    let full = {
        let mut mask = [0u8; 3];
        for t in crate::enums::UserInfoType::VALUES {
            let i = t.mask();
            mask[i / 8] |= 0x80 >> (i % 8);
        }
        mask
    };
    pkts.iter()
        .filter(|p| p[0] == crate::network::user_info::OPCODE_USER_INFO)
        .all(|p| p[11..14] == full)
}

fn skill_list_has(pkt: &[u8], skill_id: i32, level: i16) -> bool {
    let n = i32::from_le_bytes(pkt[1..5].try_into().unwrap()) as usize;
    (0..n).any(|i| {
        let row = &pkt[5 + i * 18..5 + (i + 1) * 18];
        i16::from_le_bytes(row[4..6].try_into().unwrap()) == level
            && i32::from_le_bytes(row[8..12].try_into().unwrap()) == skill_id
    })
}

/// `Player.restore`'s `refreshExpertisePenalty()` has no client to send to:
/// the login's `SkillList` and its one `EtcStatusUpdate` carry the weapon
/// penalty, and no masked `UserInfo` goes out.
#[test]
fn a_grade_penalty_at_login_rides_the_enter_world_burst() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    world.cfg.character.expertise_penalty = true;

    // A D-grade Bastard Sword in the right hand.
    let pkts = log_in(&mut world, vec![paperdoll_row(0x3100_0001, 69, 5)]);

    let ep = *world
        .objects
        .get_component::<ExpertisePenalty>(&ME)
        .unwrap();
    assert_eq!((ep.weapon, ep.armor), (1, 0));
    let etc = etc_status_updates(&pkts);
    assert_eq!(etc.len(), 1, "the burst's EtcStatusUpdate only");
    assert_eq!((etc[0][6], etc[0][7]), (1, 0));
    let lists: Vec<_> = pkts.iter().filter(|p| p[0] == SKILL_LIST).collect();
    assert!(!lists.is_empty());
    assert!(lists.iter().all(|p| skill_list_has(p, 6209, 1)));
    assert!(all_user_info_full(&pkts));
}

/// `refreshOverloaded(false)` at load: the band is in place before the
/// burst, whose one `EtcStatusUpdate` carries it, and no masked `UserInfo`
/// goes out.
#[test]
fn a_weight_band_at_login_rides_the_enter_world_burst() {
    const BRICK: i32 = 9600;
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut t = crate::data::item_data::template::ItemTemplate::default();
    t.item_id = BRICK;
    t.name = "Brick".into();
    t.weight = 1000;
    t.is_stackable = true;
    world.data.item_data.insert_for_test(t);
    world.data.skill_data = dist::skills_owned();
    world.data.stat_bonus = crate::data::StatBonus::load_from(crate::data::DIST_GAME);
    // Past any level-1 limit: band 4.
    let pkts = log_in(
        &mut world,
        vec![item_row_at(0x3100_0002, BRICK, 1_000_000, "INVENTORY", 0)],
    );

    let wp = *world.objects.get_component::<WeightPenalty>(&ME).unwrap();
    assert_eq!((wp.level, wp.overloaded), (4, true));
    let etc = etc_status_updates(&pkts);
    assert_eq!(etc.len(), 1, "the burst's EtcStatusUpdate only");
    assert_eq!(i32::from_le_bytes(etc[0][2..6].try_into().unwrap()), 4);
    assert!(all_user_info_full(&pkts));
}

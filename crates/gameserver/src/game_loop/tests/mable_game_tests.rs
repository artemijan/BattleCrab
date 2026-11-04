//! The mable board game (`MableGameData`, the `mablegame` packets).

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::data::mable_game_data::MableGameData;
use crate::game_loop::character::inventory;
use crate::game_loop::character::mable_game::{
    self, BUFF_ID, COMMON_DICE_ITEM_ID, ENHANCED_DICE_ITEM_ID,
};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

const ME: i32 = 6101;

/// The dist board, switched on.
fn board() -> MableGameData {
    let xml = std::fs::read_to_string(format!(
        "{}{}",
        crate::data::DIST_GAME,
        crate::data::mable_game_data::MABLE_GAME_FILE
    ))
    .unwrap()
    .replace(r#"<list enabled="false""#, r#"<list enabled="true""#);
    MableGameData::parse_for_test(&xml)
}

struct Setup {
    world: World,
    db_rx: db::CmdRx,
    rx: UnboundedReceiver<bytes::Bytes>,
}

fn setup() -> Setup {
    let (mut world, _db_tx, db_rx, _link_rx) = test_world();
    world.data = dist::game_data_owned();
    world.data.mable_game = board();
    world.id_pool = 0x4300_0000..0x4300_0200;
    let rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    inventory::add_inventory_item(&mut world, ME, COMMON_DICE_ITEM_ID, 20).unwrap();
    inventory::add_inventory_item(&mut world, ME, ENHANCED_DICE_ITEM_ID, 5).unwrap();
    Setup { world, db_rx, rx }
}

fn account(world: &World) -> String {
    world
        .objects
        .get_component::<Player>(&ME)
        .unwrap()
        .account
        .clone()
}

fn state(world: &World) -> mable_game::MableState {
    world.mable_states[&account(world)].clone()
}

fn set_cell(world: &mut World, cell: i32) {
    let acc = account(world);
    mable_game::handle_close(world, 1);
    world.mable_states.get_mut(&acc).unwrap().current_cell_id = cell;
}

fn roll(world: &mut World, dice_type: u8, rolls: &[i32]) {
    world
        .forced_rolls
        .borrow_mut()
        .extend(rolls.iter().copied());
    on_packet(
        world,
        1,
        ex_packet(exop::EX_MABLE_GAME_ROLL_DICE, &[dice_type]),
    );
}

fn popup_ok(world: &mut World) {
    on_packet(world, 1, ex_packet(exop::EX_MABLE_GAME_POPUP_OK, &[0]));
}

fn i32_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

fn find(out: &[Vec<u8>], op: i16) -> Option<&Vec<u8>> {
    out.iter().find(|p| is_ex(p, op))
}

/// `ExMableGameDiceResult`'s (dice, cell, type, dice left).
fn dice_result(out: &[Vec<u8>]) -> Option<(i32, i32, u8, i32)> {
    find(out, opcodes::EX_MABLE_GAME_DICE_RESULT)
        .map(|p| (i32_at(p, 3), i32_at(p, 7), p[11], i32_at(p, 12)))
}

#[test]
fn the_dist_board_reads_and_ships_off() {
    let off = MableGameData::load_from(crate::data::DIST_GAME);
    assert!(!off.enabled);
    assert_eq!(off.highest_cell_id(), 0);
    let on = board();
    assert!(on.enabled);
    assert_eq!(on.highest_cell_id(), 40);
    assert_eq!((on.daily_available_rounds, on.common_dice_limit), (70, 10));
    assert_eq!(on.round_reward, Some((96986, 1)));
    assert_eq!(on.reset_items, vec![(ADENA_ID, 10_000)]);
    assert_eq!(on.cell(3).unwrap().params, vec![1, 2]);
    assert_eq!(
        on.cell(1).unwrap().params,
        vec![0],
        "an empty params is one 0"
    );
    assert_eq!(on.cell(7).unwrap().rewards.len(), 3);
}

#[test]
fn opening_shows_the_state_and_makes_it() {
    let Setup {
        mut world,
        mut db_rx,
        mut rx,
    } = setup();
    world.data.mable_game.enabled = false;
    drain(&mut rx);
    on_packet(&mut world, 1, ex_packet(exop::EX_MABLE_GAME_OPEN, &[]));
    assert!(drain(&mut rx).is_empty());
    assert!(world.mable_states.is_empty());
    world.data.mable_game.enabled = true;
    drain_db(&mut db_rx);
    on_packet(&mut world, 1, ex_packet(exop::EX_MABLE_GAME_OPEN, &[]));
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_MABLE_GAME_SHOW_PLAYER_STATE).expect("the state");
    // Round 1, cell 1, 10 of 10 dice, playing, 70 rounds.
    assert_eq!(
        (
            i32_at(p, 3),
            i32_at(p, 7),
            i32_at(p, 11),
            i32_at(p, 15),
            p[19],
            i32_at(p, 20)
        ),
        (1, 1, 10, 10, 0, 70)
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::InsertMableGame { row } if row.round == 1))
    );
    mable_game::on_enter_world(&world, ME);
    assert!(find(&drain(&mut rx), opcodes::EX_MABLE_GAME_UI_LAUNCHER).is_some());
}

#[test]
fn a_move_cell_then_a_buff_cell() {
    let Setup {
        mut world, mut rx, ..
    } = setup();
    drain(&mut rx);
    // A 2 to the move cell 3, then forward (0) by its second step, 2.
    roll(&mut world, 0, &[1, 0, 1]);
    let out = drain(&mut rx);
    assert_eq!(dice_result(&out), Some((2, 3, 2, 9)));
    let mv = find(&out, opcodes::EX_MABLE_GAME_MOVE).expect("a move");
    assert_eq!((i32_at(mv, 3), i32_at(mv, 7), mv[11]), (2, 5, 3));
    assert_eq!(inventory::count_of(&world, ME, COMMON_DICE_ITEM_ID), 19);
    let s = state(&world);
    assert_eq!(
        (s.current_cell_id, s.pending_cell_popup, s.moved),
        (5, 5, true)
    );
    // The pop-up's OK: the buff cell acts, level 1.
    popup_ok(&mut world);
    let info = drain(&mut rx);
    let p = find(&info, opcodes::EX_MABLE_GAME_SKILL_INFO).expect("the buff");
    assert_eq!((i32_at(p, 3), i32_at(p, 7)), (BUFF_ID, 1));
    assert_eq!(
        crate::game_loop::skills::effects::maybe_buff_level(&world, ME, BUFF_ID),
        Some(1)
    );
    assert_eq!(state(&world).pending_cell_popup, -1);
}

#[test]
fn the_boss_duel_pays_double_on_a_lucky_number() {
    let Setup {
        mut world, mut rx, ..
    } = setup();
    set_cell(&mut world, 5);
    drain(&mut rx);
    // A 2 to cell 7; lucky 4, mine 4, the boss's 1: a lucky victory.
    roll(&mut world, 0, &[1, 3, 3, 0]);
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_MABLE_GAME_MINIGAME).expect("the duel");
    assert_eq!(
        (
            i32_at(p, 3),
            i32_at(p, 7),
            i32_at(p, 11),
            i32_at(p, 15),
            p[19],
            p[20]
        ),
        (0, 4, 4, 1, 1, 1)
    );
    assert_eq!(
        (
            i32_at(p, 21),
            i64::from_le_bytes(p[25..33].try_into().unwrap())
        ),
        (96988, 2)
    );
    popup_ok(&mut world);
    assert_eq!(inventory::count_of(&world, ME, 96988), 2);
    assert_eq!(state(&world).pending_reward, None);
}

#[test]
fn the_prison_holds_until_a_five_or_six() {
    let Setup {
        mut world, mut rx, ..
    } = setup();
    let skill = crate::game_loop::skills::skill_by_id(&world, BUFF_ID, 3).unwrap();
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, ME, ME, &skill);
    set_cell(&mut world, 20);
    drain(&mut rx);
    // A 2 to the prison, 22: the buff goes.
    roll(&mut world, 0, &[1]);
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_MABLE_GAME_PRISON).expect("prison");
    assert_eq!((i32_at(p, 3), i32_at(p, 7), i32_at(p, 11)), (5, 6, 3));
    assert_eq!(
        crate::game_loop::skills::effects::maybe_buff_level(&world, ME, BUFF_ID),
        None
    );
    // A 1: still in, two left.
    roll(&mut world, 0, &[0]);
    let out = drain(&mut rx);
    assert_eq!(dice_result(&out), Some((1, 22, 5, 8)));
    assert_eq!(state(&world).remain_prison_rolls, 2);
    // An enhanced 6: out, one cell on.
    roll(&mut world, 1, &[1]);
    let out = drain(&mut rx);
    assert_eq!(dice_result(&out), Some((6, 23, 7, 8)));
    let s = state(&world);
    assert_eq!((s.current_cell_id, s.remain_prison_rolls), (23, 0));
    assert_eq!(inventory::count_of(&world, ME, ENHANCED_DICE_ITEM_ID), 4);
}

#[test]
fn the_last_cell_pays_and_a_reset_starts_the_next_round() {
    let Setup {
        mut world, mut rx, ..
    } = setup();
    set_cell(&mut world, 38);
    // A 6 past the end: the last cell, 40, and its round reward.
    roll(&mut world, 0, &[5]);
    let out = drain(&mut rx);
    assert_eq!(dice_result(&out).map(|d| d.1), Some(40));
    assert!(find(&out, opcodes::EX_MABLE_GAME_REWARD_ITEM).is_some());
    popup_ok(&mut world);
    assert_eq!(inventory::count_of(&world, ME, 96986), 1);
    // No more rolls on the last cell.
    roll(&mut world, 0, &[]);
    assert_eq!(inventory::count_of(&world, ME, COMMON_DICE_ITEM_ID), 19);

    let reset = |world: &mut World| {
        on_packet(
            world,
            1,
            ex_packet(exop::EX_MABLE_GAME_RESET, &1i32.to_le_bytes()),
        );
    };
    drain(&mut rx);
    reset(&mut world);
    assert!(has_sm(&drain(&mut rx), sm_ids::INCORRECT_ITEM_COUNT));
    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 10_000).unwrap();
    reset(&mut world);
    let s = state(&world);
    assert_eq!(
        (s.round, s.current_cell_id, s.remain_common_dice),
        (2, 1, 10)
    );
    assert_eq!(inventory::adena(&world, ME), 0);
}

#[test]
fn a_free_roll_is_spent_even_without_a_die() {
    let Setup {
        mut world, mut rx, ..
    } = setup();
    let all = inventory::count_of(&world, ME, COMMON_DICE_ITEM_ID);
    let client_id = 1;
    inventory::destroy_item_by_item_id(&mut world, client_id, ME, COMMON_DICE_ITEM_ID, all, false);
    drain(&mut rx);
    roll(&mut world, 0, &[]);
    assert_eq!(state(&world).remain_common_dice, 9);
    assert_eq!(state(&world).current_cell_id, 1);
}

#[test]
fn closing_works_with_the_game_off_and_saves_follow_the_switch() {
    let Setup {
        mut world,
        mut db_rx,
        ..
    } = setup();
    world.data.mable_game.enabled = false;
    drain_db(&mut db_rx);
    on_packet(&mut world, 1, ex_packet(exop::EX_MABLE_GAME_CLOSE, &[]));
    assert_eq!(world.mable_states.len(), 1);
    mable_game::save(&world);
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::SaveMableGame { .. }))
    );
    world.data.mable_game.enabled = true;
    crate::game_loop::upkeep::daily_tasks::handle_save(&mut world);
    let saved = drain_db(&mut db_rx)
        .into_iter()
        .find_map(|c| match c {
            db::DbCommand::SaveMableGame { rows } => Some(rows),
            _ => None,
        })
        .expect("saved");
    assert_eq!(saved.len(), 1);
}

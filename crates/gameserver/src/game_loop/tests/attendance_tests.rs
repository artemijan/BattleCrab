//! The attendance check (`Player.getAttendanceInfo`, the `attendance`
//! packets).

use super::*;
use crate::game_loop::character::attendance::{self, ATTENDANCE_DATE, ATTENDANCE_INDEX};
use crate::model::components::player::{AccountVariables, PlayerVariables};
use crate::network::server_packets::{opcodes, sm_ids};

const ME: i32 = 5801;
const OTHER: i32 = 5802;
/// 2026-11-04 10:15:20.123 UTC.
const NOW: i64 = 1_793_787_320_123;
/// 2026-11-05 06:30:20.123 UTC: the next 06:30, NOW's seconds kept.
const NEXT_0630: i64 = 1_793_860_220_123;
/// 2026-11-04 06:30:00 UTC.
const TODAY_0630: i64 = 1_793_773_800_000;
/// 2026-11-01 00:00:00 UTC.
const NOV_1: i64 = 1_793_491_200_000;
const L_COIN: i32 = 91663;

fn attendance_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.cfg.attendance = crate::config::AttendanceRewardsConfig {
        enabled: true,
        ..Default::default()
    };
    world.id_pool = 0x5300_0000..0x5300_4000;
    let rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    (world, rx)
}

fn var(world: &World, oid: i32, key: &str) -> Option<String> {
    world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .and_then(|v| v.0.get(key).cloned())
}

fn set_var(world: &mut World, oid: i32, key: &str, value: impl ToString) {
    crate::game_loop::helpers::set_player_var(world, oid, key, value.to_string());
}

fn reward_body(day: u8) -> Vec<u8> {
    vec![day]
}

/// `ExVipAttendanceList`'s five trailing bytes and its delay.
fn list_tail(pkt: &[u8]) -> (i32, [u8; 5]) {
    let n = pkt.len();
    (
        i32::from_le_bytes(pkt[n - 9..n - 5].try_into().unwrap()),
        pkt[n - 5..].try_into().unwrap(),
    )
}

#[test]
fn the_rewards_load_in_file_order() {
    let data = dist::game_data_owned().attendance_rewards;
    assert_eq!(data.count(), 28);
    let first = data.rewards()[0];
    assert_eq!((first.item_id, first.count, first.highlight), (91840, 6, 0));
    assert_eq!(data.rewards()[1].item_id, 90907);
}

#[test]
fn a_reward_sets_the_next_0630_and_the_day_after_waits() {
    let (mut world, mut rx) = attendance_world();
    let info = attendance::info_at(&mut world, ME, NOW);
    assert!(info.available);
    assert_eq!(info.index, 0);
    drain(&mut rx);

    attendance::handle_reward_at(&mut world, 1, &reward_body(1), NOW);
    assert_eq!(count_of_item(&world, ME, 91840), 6);
    assert_eq!(var(&world, ME, ATTENDANCE_INDEX).as_deref(), Some("1"));
    assert_eq!(
        var(&world, ME, ATTENDANCE_DATE),
        Some(NEXT_0630.to_string())
    );
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_CAN_GET_S1_AS_A_VIP_REWARD_FOR_USING_PA_CLICK_ON_THE_REWARD_ICON
    ));
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_VIP_ATTENDANCE_REWARD))
    );

    // Again before the next 06:30: the abuse line, nothing given.
    attendance::handle_reward_at(&mut world, 1, &reward_body(2), NOW);
    assert_eq!(count_of_item(&world, ME, 90907), 0);
    assert!(has_sm(&drain(&mut rx), sm_ids::S1_TEXT));

    // The stored date keeps NOW's seconds, so the 06:30:00 after it does not
    // pass it: without the daily reset, day 2 waits for the 06:30 after.
    assert!(!attendance::info_at(&mut world, ME, NEXT_0630 + 1).available);
    assert!(attendance::info_at(&mut world, ME, NEXT_0630 + 86_400_000).available);
}

#[test]
fn a_later_day_brings_the_skipped_ones() {
    let (mut world, _rx) = attendance_world();
    attendance::handle_reward_at(&mut world, 1, &reward_body(3), NOW);
    assert_eq!(count_of_item(&world, ME, 91840), 6);
    assert_eq!(count_of_item(&world, ME, 90907), 50);
    assert_eq!(count_of_item(&world, ME, 91690), 6);
    assert_eq!(var(&world, ME, ATTENDANCE_INDEX).as_deref(), Some("3"));

    // A day past the last, or a negative byte, gives nothing.
    let (mut world, _rx) = attendance_world();
    attendance::handle_reward_at(&mut world, 1, &reward_body(29), NOW);
    attendance::handle_reward_at(&mut world, 1, &reward_body(0xFF), NOW);
    assert_eq!(var(&world, ME, ATTENDANCE_INDEX), None);
}

#[test]
fn the_reset_goes_back_a_day_only_under_half_past() {
    let (mut world, _rx) = attendance_world();
    // Taken yesterday afternoon: the next 06:30 is today's, minus a minute
    // to stand between the two.
    set_var(&mut world, ME, ATTENDANCE_DATE, TODAY_0630 - 60_000);
    set_var(&mut world, ME, ATTENDANCE_INDEX, 1);
    // 05:15: yesterday's 06:30, already behind it.
    assert!(!attendance::info_at(&mut world, ME, TODAY_0630 - 75 * 60_000).available);
    // 05:45: today's 06:30, still ahead, yet past the stored date.
    assert!(attendance::info_at(&mut world, ME, TODAY_0630 - 45 * 60_000).available);
}

#[test]
fn past_the_last_day_the_loop_starts_over() {
    let (mut world, mut rx) = attendance_world();
    set_var(&mut world, ME, ATTENDANCE_INDEX, 28);
    assert!(!attendance::info_at(&mut world, ME, NOW).available);

    world.cfg.attendance.rewards_loop = true;
    let info = attendance::info_at(&mut world, ME, NOW);
    assert_eq!((info.index, info.available), (0, true));
    assert_eq!(
        var(&world, ME, attendance::ATTENDANCE_LOOP_RESET).as_deref(),
        Some("true")
    );
    drain(&mut rx);
    attendance::handle_item_list(&mut world, 1);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_VIP_ATTENDANCE_LIST).expect("list");
    assert_eq!(list_tail(&pkt).1, [1, 1, 0, 0, 0], "every day unclaimed");
}

#[test]
fn enter_world_sends_the_lists_and_arms_the_notice() {
    let (mut world, mut rx) = attendance_world();
    drain(&mut rx);
    attendance::on_enter_world_at(&mut world, ME, NOW);
    let out = drain(&mut rx);
    let list = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_VIP_ATTENDANCE_LIST))
        .expect("popup list");
    assert_eq!(list_tail(list), (1800, [1, 0, 0, 0, 0]), "the delay runs");
    let items = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_VIP_ATTENDANCE_ITEMLIST))
        .expect("item list");
    assert_eq!(items[16], 28);
    // Day 7's flag.
    assert_eq!(items[17 + 6 * 14 + 13], 1);
    assert_eq!(items[17 + 5 * 14 + 13], 0);

    // An earlier login's notice does nothing.
    let tick = world.tick;
    attendance::on_notify(&mut world, ME, tick + 1, 1);
    assert!(drain(&mut rx).is_empty());
    attendance::on_notify(&mut world, ME, tick, 1);
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_SHOW_SCREEN_MESSAGE))
    );
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_VIP_ATTENDANCE_NOTIFY))
    );
    assert!(
        !out.iter()
            .any(|p| is_ex(p, opcodes::EX_VIP_ATTENDANCE_LIST)),
        "no popup window by default"
    );
}

#[test]
fn the_normal_check_only_takes_the_fee() {
    let (mut world, mut rx) = attendance_world();
    drain(&mut rx);
    attendance::handle_check_at(&mut world, 1, NOW);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION
    ));
    give_item(&mut world, ME, 0x5300_3000, L_COIN, 150);
    attendance::handle_check_at(&mut world, 1, NOW);
    assert_eq!(count_of_item(&world, ME, L_COIN), 50);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_VIP_ATTENDANCE_CHECK).expect("check");
    assert_eq!(pkt[3], 1);
    assert_eq!(var(&world, ME, ATTENDANCE_INDEX), None, "nothing given");
}

#[test]
fn real_days_free_day_then_bought_ones() {
    let (mut world, mut rx) = attendance_world();
    world.cfg.attendance.match_real_days = true;
    // November 4th: day 4 of the cycle.
    let info = attendance::info_at(&mut world, ME, NOW);
    assert_eq!(
        (info.index, info.available, info.missed, info.cycle_day),
        (0, true, 3, 4)
    );
    // Whatever the client asks, the first day.
    attendance::handle_reward_at(&mut world, 1, &reward_body(4), NOW);
    assert_eq!(count_of_item(&world, ME, 91840), 6);
    assert_eq!(count_of_item(&world, ME, 91690), 0);
    let info = attendance::info_at(&mut world, ME, NOW);
    assert_eq!((info.index, info.available, info.missed), (1, false, 3));

    // The missed days, for the fee, one at a time.
    give_item(&mut world, ME, 0x5300_3000, L_COIN, 100);
    drain(&mut rx);
    attendance::handle_check_at(&mut world, 1, NOW);
    assert_eq!(count_of_item(&world, ME, 90907), 50);
    assert_eq!(count_of_item(&world, ME, L_COIN), 0);
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_VIP_ATTENDANCE_CHECK))
    );
    let list = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_VIP_ATTENDANCE_LIST))
        .expect("list");
    assert_eq!(list_tail(list).1, [4, 2, 2, 0, 1]);
    attendance::handle_check_at(&mut world, 1, NOW);
    assert_eq!(count_of_item(&world, ME, 91690), 0, "no coin left");

    // Next month's cycle starts over.
    let info = attendance::info_at(&mut world, ME, NOW + 30 * 86_400_000);
    assert_eq!((info.index, info.available, info.cycle_day), (0, true, 4));
}

#[test]
fn the_cycle_start_rolls_like_a_lenient_calendar() {
    assert_eq!(attendance::cycle_start(1, NOW), NOV_1);
    // The 5th is still ahead: October's.
    assert_eq!(attendance::cycle_start(5, NOW), NOV_1 - 27 * 86_400_000);
    // November 31st is December 1st, ahead: a month back, November 1st.
    assert_eq!(attendance::cycle_start(31, NOW), NOV_1);
}

#[test]
fn the_gates_refuse_with_their_messages() {
    let (mut world, mut rx) = attendance_world();
    world.cfg.attendance.vip_only = true;
    drain(&mut rx);
    attendance::handle_reward_at(&mut world, 1, &reward_body(1), NOW);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOUR_VIP_RANK_IS_TOO_LOW_TO_RECEIVE_THE_REWARD
    ));
    world.cfg.attendance.enabled = false;
    attendance::handle_item_list(&mut world, 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::DUE_TO_A_SYSTEM_ERROR_THE_ATTENDANCE_REWARD_CANNOT_BE_RECEIVED_PLEASE_TRY_AGAIN_LATER_BY_GOING_TO_MENU_ATTENDANCE_CHECK
    ));
    assert_eq!(count_of_item(&world, ME, 91840), 0);
}

#[test]
fn the_daily_reset_clears_the_date() {
    let (mut world, _rx) = attendance_world();
    attendance::handle_reward_at(&mut world, 1, &reward_body(1), NOW);
    attendance::on_daily_reset(&mut world);
    assert_eq!(var(&world, ME, ATTENDANCE_DATE), None);
    assert_eq!(var(&world, ME, ATTENDANCE_INDEX).as_deref(), Some("1"));
    assert!(attendance::info_at(&mut world, ME, NOW).available);
}

#[test]
fn a_shared_account_moves_every_character() {
    let (mut world, mut rx) = attendance_world();
    world.cfg.attendance.share_account = true;
    let mut rx2 = ingame_player(&mut world, 2, OTHER, 0, 0, 0);
    drain(&mut rx);
    drain(&mut rx2);
    attendance::handle_reward_at(&mut world, 1, &reward_body(1), NOW);
    for oid in [ME, OTHER] {
        let index = world
            .objects
            .get_component::<AccountVariables>(&oid)
            .and_then(|v| v.0.get(ATTENDANCE_INDEX).cloned());
        assert_eq!(index.as_deref(), Some("1"), "{oid}");
    }
    assert!(find_ex_opcode(&mut rx2, opcodes::EX_VIP_ATTENDANCE_LIST).is_some());
    assert_eq!(count_of_item(&world, OTHER, 91840), 0);
}

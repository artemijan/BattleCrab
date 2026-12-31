use super::*;

const PLAYER: i32 = 9811;

fn take_break_hours(out: &[Vec<u8>]) -> Option<i64> {
    out.iter()
        .find(|p| {
            p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::YOU_HAVE_PLAYED_FOR_S1_HR_PLEASE_TAKE_A_BREAK
        })
        .map(|p| {
            assert_eq!((p[3], p[4]), (1, 6), "one long parameter");
            i64::from_le_bytes(p[5..13].try_into().unwrap())
        })
}

#[test]
fn the_take_break_notice_comes_every_hour_online() {
    const HOUR: u64 = 36_000;
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    crate::game_loop::character::take_break::start(&mut world, PLAYER);
    drain(&mut rx);

    advance_ticks(&mut world, HOUR - 1);
    assert_eq!(
        take_break_hours(&drain(&mut rx)),
        None,
        "not before the hour"
    );
    advance_ticks(&mut world, 1);
    assert_eq!(take_break_hours(&drain(&mut rx)), Some(1));
    advance_ticks(&mut world, HOUR);
    assert_eq!(take_break_hours(&drain(&mut rx)), Some(2));
}

#[test]
fn a_previous_sessions_take_break_task_is_stale() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world.tick = 100;
    crate::game_loop::character::take_break::start(&mut world, PLAYER);
    drain(&mut rx);
    crate::game_loop::character::take_break::handle(&mut world, PLAYER, 99);
    assert_eq!(take_break_hours(&drain(&mut rx)), None);
}

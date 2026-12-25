//! Round 23 backlog, second half of "Other"
//! (`docs/salvation/parity-audit-2026-12-24-round23-backlog-other-b.md`).

use super::*;

use crate::data::spawn_data::ZoneForm;
use crate::model::SubClass;

/// `java.awt.Polygon.contains` edge rules: the left/top edges of a square
/// are inside, the right/bottom ones outside, and so are the vertices on
/// them.
#[test]
fn polygon_edges_follow_java_awt() {
    let square = Territory {
        form: ZoneForm::NPoly {
            xs: vec![0, 10, 10, 0],
            ys: vec![0, 0, 10, 10],
        },
        min_z: -100,
        max_z: 100,
    };
    assert!(square.contains_2d(5, 5));
    assert!(square.contains_2d(0, 5), "left edge in");
    assert!(square.contains_2d(5, 0), "top edge in");
    assert!(square.contains_2d(0, 0), "top-left corner in");
    assert!(!square.contains_2d(10, 5), "right edge out");
    assert!(!square.contains_2d(5, 10), "bottom edge out");
    assert!(!square.contains_2d(10, 10));
    assert!(!square.contains_2d(-1, 5));
}

/// `PathFindBuffers` keeps file order, and one bad entry leaves no buffer.
#[test]
fn path_buffers_keep_file_order_and_a_bad_entry_drops_them_all() {
    assert_eq!(
        crate::config::geoengine::parse_buffer_sizes("256x4;100x6;128x6;"),
        vec![256, 100, 128]
    );
    assert!(crate::config::geoengine::parse_buffer_sizes("100x6;oops;128x6").is_empty());
}

/// The drop search prints amounts as Java's `Double.toString`.
#[test]
fn drop_search_amounts_print_like_java_doubles() {
    use crate::game_loop::community_board::drop_search::fmt_amount;
    assert_eq!(fmt_amount(1.0), "1.0");
    assert_eq!(fmt_amount(2.5), "2.5");
    assert_eq!(fmt_amount(10_000_000.0), "1.0E7");
    assert_eq!(fmt_amount(12_500_000.0), "1.25E7");
}

/// Charge and soul decay tokens come from one world-wide counter, so a
/// relogged player's new task never shares a token with the old session's.
#[test]
fn decay_tokens_never_repeat() {
    let (mut world, ..) = test_world();
    let a = world.next_decay_task_seq();
    let b = world.next_decay_task_seq();
    assert_ne!(a, b);
}

/// A Broadcasting Tower spectator has its actions blocked
/// (`setObserving(true)` → `setBlockActions(true)`).
#[test]
fn an_observer_is_blocked_from_actions() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    assert!(!crate::game_loop::skills::abnormal::is_blocked_from_actions(&world, 3001));
    world.objects.add_components(
        &3001,
        crate::model::components::player::Observing {
            return_pos: (0, 0, 0),
        },
    );
    assert!(crate::game_loop::skills::abnormal::is_blocked_from_actions(
        &world, 3001
    ));
}

/// `Clan.restore`: an ally penalty already past and a character penalty
/// more than `DaysBeforeJoinAClan` past its stamp are zeroed; live ones stay.
#[test]
fn expired_clan_penalties_are_zeroed_at_restore() {
    let (mut world, ..) = test_world();
    world.cfg.character.alt_clan_join_days = 1;
    let now = 10_000_000_000;
    let mut old = test_clan(1, 3001);
    old.ally_penalty_expiry_time = now - 1;
    old.ally_penalty_type = 2;
    old.char_penalty_expiry_time = now - 86_400_000 - 1;
    let mut live = test_clan(2, 3002);
    live.ally_penalty_expiry_time = now + 1;
    live.ally_penalty_type = 2;
    live.char_penalty_expiry_time = now - 1000;
    world.clans.insert(1, old);
    world.clans.insert(2, live);
    crate::game_loop::clans::clear_expired_penalties(&mut world, now);
    let (o, l) = (&world.clans[&1], &world.clans[&2]);
    assert_eq!((o.ally_penalty_expiry_time, o.ally_penalty_type), (0, 0));
    assert_eq!(o.char_penalty_expiry_time, 0);
    assert_eq!(l.ally_penalty_expiry_time, now + 1);
    assert_eq!(l.char_penalty_expiry_time, now - 1000);
}

/// `SubClassHolder.setLevel`/`setExp` at restore: a stored row outside
/// `[BaseSubclassLevel, MaxSubclassLevel]` is pulled back; a dual class is
/// only raised to the floor.
#[test]
fn restored_subclass_rows_are_clamped() {
    let (mut world, ..) = test_world();
    world.cfg.character.base_subclass_level = 40;
    world.cfg.character.max_subclass_level = 80;
    world.data.experience =
        crate::data::ExperienceData::from_table((0..=112).map(|l| l * 1000).collect(), 111).into();
    let slot = |level: i32, exp: i64, dual: bool| SubClass {
        class_id: 1,
        class_index: 1,
        level,
        exp,
        sp: 0,
        vitality_points: 0,
        dual,
    };
    let mut subs = vec![
        slot(95, i64::MAX / 2, false),
        slot(20, 0, false),
        slot(95, i64::MAX / 2, true),
    ];
    crate::game_loop::character::subclass::clamp_restored(&world, &mut subs);
    assert_eq!((subs[0].level, subs[0].exp), (80, 80_999));
    assert_eq!(subs[1].level, 40);
    assert_eq!((subs[2].level, subs[2].exp), (95, i64::MAX / 2));
}

/// `NpcTalkBlockingTime`: after a talk, a non-GM's walk is refused with the
/// "one moment" message until the block runs out; with the key at 0 nothing
/// is refused.
#[test]
fn a_talk_blocks_the_next_walk_while_the_key_is_set() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    update_not_move_until(&mut world, 3001);
    assert!(!refuse_move_after_talk(&world, 1, 3001), "key 0: no block");

    world.cfg.character.player_movement_block_time_ms = 60_000;
    update_not_move_until(&mut world, 3001);
    drain(&mut rx);
    assert!(refuse_move_after_talk(&world, 1, 3001));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &server_packets::sm_ids::YOU_CANNOT_MOVE_WHILE_SPEAKING_TO_AN_NPC_ONE_MOMENT_PLEASE
        )
    );
}

/// `//strict_find_dualbox` counts two characters together only when their
/// route traces match as well as their IP.
#[test]
fn strict_dualbox_splits_by_route_trace() {
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    use crate::game_loop::admin::moderation::dualbox_ips;
    world.client_tracerts.insert(1, [[1, 2, 3, 4]; 5]);
    world.client_tracerts.insert(2, [[5, 6, 7, 8]; 5]);
    assert_eq!(dualbox_ips(&world, 2, false).len(), 1);
    assert!(dualbox_ips(&world, 2, true).is_empty());
    world.client_tracerts.insert(2, [[1, 2, 3, 4]; 5]);
    assert_eq!(
        dualbox_ips(&world, 2, true),
        vec![("127.0.0.1".to_string(), 2)]
    );
}

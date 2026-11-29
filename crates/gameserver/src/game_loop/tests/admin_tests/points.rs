//! `admin/points.rs` — `AdminPcCafePoints` and `AdminPrimePoints`.

use super::*;

use crate::model::Player;

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

fn points_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    world.cfg.premium.pc_cafe_max_points = 200_000;
    let mut rx = ingame_player_access(&mut world, 1, 7990, 100);
    drain(&mut rx);
    (world, rx)
}

fn pc(world: &World) -> i32 {
    world
        .objects
        .get_component::<Player>(&7990)
        .unwrap()
        .pccafe_points
}

fn prime(world: &World) -> i32 {
    world
        .objects
        .get_component::<Player>(&7990)
        .unwrap()
        .prime_points
}

/// **`//pccafepoints` does Java's `int` arithmetic**: an `increase` below
/// zero lands on the maximum, a `decrease` floors at zero.
#[test]
fn pccafepoints_follows_java_int_math() {
    let (mut world, mut rx) = points_world();
    on_packet(&mut world, 1, build_admin("pccafepoints set 100"));
    assert_eq!(pc(&world), 100);
    on_packet(&mut world, 1, build_admin("pccafepoints increase -500"));
    assert_eq!(pc(&world), 200_000, "negative → PC_CAFE_MAX_POINTS");
    on_packet(&mut world, 1, build_admin("pccafepoints decrease 300000"));
    assert_eq!(pc(&world), 0);
    on_packet(&mut world, 1, build_admin("pccafepoints decrease 5"));
    let pkts = drain(&mut rx);
    assert!(texts(&pkts).contains(&"P7990 already have min count of PC points!".to_string()));
    assert!(last_admin_html(&pkts).is_some_and(|h| h.contains("P7990")));

    on_packet(&mut world, 1, build_admin("pccafepoints set x"));
    assert_eq!(texts(&drain(&mut rx)), vec!["Invalid Value!"]);
    on_packet(&mut world, 1, build_admin("pccafepoints set"));
    assert!(drain(&mut rx).is_empty(), "no value: nothing at all");
}

/// **`rewardOnline` counts players with a connection** and skips none below
/// `Integer.MAX_VALUE`; a range leaves the GM out.
#[test]
fn reward_online_counts_like_java() {
    let (mut world, mut rx) = points_world();
    let _other = ingame_player_access(&mut world, 2, 7991, 0);
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin("pccafepoints rewardOnline 7"));
    assert!(
        texts(&drain(&mut rx)).contains(
            &"You increased PC Cafe point(s) of all online players (2) by 7.".to_string()
        )
    );
    on_packet(&mut world, 1, build_admin("primepoints rewardOnline 7 x"));
    assert!(
        texts(&drain(&mut rx))
            .contains(&"You increased Prime Point(s) of all online players (2) by 7.".to_string())
    );
    on_packet(&mut world, 1, build_admin("primepoints rewardOnline 7 500"));
    assert!(texts(&drain(&mut rx)).contains(
        &"You increased Prime Point(s) of all players (1) in range 500 by 7.".to_string()
    ));
    assert_eq!(prime(&world), 7, "the GM is not in its own range");
}

/// **`//primepoints set` reports the typed value**, stores at least 0, and
/// `increase` wraps past `Integer.MAX_VALUE` onto it.
#[test]
fn primepoints_follows_java() {
    let (mut world, mut rx) = points_world();
    on_packet(&mut world, 1, build_admin("primepoints set -5"));
    assert_eq!(prime(&world), 0);
    assert!(
        texts(&drain(&mut rx)).contains(&"You set -5 Prime Point(s) to player P7990".to_string())
    );
    on_packet(&mut world, 1, build_admin("primepoints set 2147483000"));
    on_packet(&mut world, 1, build_admin("primepoints increase 1000"));
    assert_eq!(prime(&world), i32::MAX);
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin("primepoints increase 1"));
    assert!(
        texts(&drain(&mut rx))
            .contains(&"P7990 already have max count of Prime Points!".to_string())
    );
}

/// **A missing menu page is `setHtml`'s exception**, and the message that
/// would follow it is never sent.
#[test]
fn a_missing_points_menu_throws() {
    let (mut world, mut rx) = points_world();
    world.data.root = "/nonexistent/".to_string();
    on_packet(&mut world, 1, build_admin("pccafepoints set x"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "Exception during execution of  'admin_pccafepoints set x': java.lang.NullPointerException: Cannot invoke \"String.length()\" because \"html\" is null"
        ]
    );
}

/// Both handlers' `getTarget` is `target.asPlayer()`: a targeted summon
/// resolves to its owner. And `actualCommand.equals(...)` is case-sensitive,
/// so a mixed-case command (routed here by the case-insensitive lookup) does
/// nothing.
#[test]
fn a_targeted_summon_means_its_owner() {
    use crate::model::components::summons::ServitorOf;
    let (mut world, mut rx) = points_world();
    let mut owner_rx = ingame_player_access(&mut world, 2, 7991, 0);
    add_test_npc(&mut world, 7992, 12077, "Pet", 5, 0, 0, 0);
    world.objects.add_components(
        &7992,
        ServitorOf {
            owner_object_id: 7991,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            life_remaining_ms: 0,
            following: false,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
        },
    );
    crate::game_loop::combat::target::set_target(&mut world, 1, 7990, Some(7992));
    drain(&mut rx);
    drain(&mut owner_rx);

    let owner_pc = |world: &World| {
        world
            .objects
            .get_component::<Player>(&7991)
            .unwrap()
            .pccafe_points
    };
    let owner_name = world
        .objects
        .get_component::<Player>(&7991)
        .unwrap()
        .name
        .clone();
    crate::game_loop::admin::use_admin_command(&mut world, 1, "admin_pccafepoints set 50", false);
    assert_eq!(owner_pc(&world), 50);
    assert_eq!(pc(&world), 0);
    assert!(texts(&drain(&mut rx)).contains(&format!(
        "You set 50 PC Cafe point(s) to player {owner_name}"
    )));

    crate::game_loop::admin::use_admin_command(&mut world, 1, "admin_PcCafePoints set 70", false);
    assert_eq!(owner_pc(&world), 50);
    assert!(drain(&mut rx).is_empty());
    crate::game_loop::admin::use_admin_command(&mut world, 1, "admin_PrimePoints set 70", false);
    assert!(drain(&mut rx).is_empty());
}

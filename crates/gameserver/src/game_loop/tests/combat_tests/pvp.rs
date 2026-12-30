//! The PvP flag — when it starts, blinks and expires — and who is
//! auto-attackable.

use super::*;

/// PvP flag lifecycle (`Player.updatePvPStatus` + `PvpFlagTaskManager`): a
/// hostile action flags the player solid (1), the 1 s sweep blinks it (2) in
/// the final 20 s, then clears it (0) past expiry.
#[test]
fn pvp_flag_starts_blinks_and_expires() {
    use crate::game_loop::combat::pvp;
    use model::components::combat::PvpState;
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    let start = world.tick;

    pvp::update_pvp_status(&mut world, 5001);
    let st = *world.objects.get_component::<PvpState>(&5001).unwrap();
    assert_eq!(st.flag, 1, "flagged solid");
    assert_eq!(
        st.expires_tick,
        start + 1200,
        "PVP_NORMAL_TIME = 120 s @ 100 ms ticks"
    );

    // Mid-life (before the last 20 s) stays solid.
    world.tick = start + 900;
    pvp::pvp_flag_tick(&mut world);
    assert_eq!(
        world.objects.get_component::<PvpState>(&5001).unwrap().flag,
        1
    );

    // Final 20 s (200 ticks) → blinking (2).
    world.tick = start + 1100;
    pvp::pvp_flag_tick(&mut world);
    assert_eq!(
        world.objects.get_component::<PvpState>(&5001).unwrap().flag,
        2,
        "blinks in the last 20 s"
    );

    // Past expiry → cleared.
    world.tick = start + 1200;
    pvp::pvp_flag_tick(&mut world);
    assert_eq!(
        world.objects.get_component::<PvpState>(&5001).unwrap().flag,
        0,
        "cleared past expiry"
    );
}

/// `updatePvPStatus(target)`: attacking a PK raises no flag. (The timers
/// against the other targets: `pvp_kill_tests`.)
#[test]
fn attacking_a_pk_raises_no_flag() {
    use crate::game_loop::combat::pvp;
    use model::components::combat::PvpState;
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 5002, 50, 0, 0);
    let flag = |world: &World| world.objects.get_component::<PvpState>(&5001).unwrap().flag;
    let set_reputation = |world: &mut World, reputation: i32| {
        world
            .objects
            .get_component_mut::<Player>(&5002)
            .unwrap()
            .reputation = reputation;
    };

    set_reputation(&mut world, -1);
    pvp::update_pvp_status_target(&mut world, 5001, 5002);
    assert_eq!(flag(&world), 0, "a PK is freely attackable");

    set_reputation(&mut world, 0);
    pvp::update_pvp_status_target(&mut world, 5001, 5002);
    assert_eq!(flag(&world), 1, "the same player, clean");
}

/// `isAutoAttackable` relation for players: a clean player needs Ctrl (not
/// auto-attackable), a flagged or PK one does not.
#[test]
fn flagged_or_pk_player_is_auto_attackable() {
    use crate::game_loop::combat::pvp;
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 5002, 50, 0, 0);

    assert!(
        !pvp::is_player_auto_attackable(&world, 5001, 5002),
        "clean player needs force"
    );

    pvp::update_pvp_status(&mut world, 5002);
    assert!(
        pvp::is_player_auto_attackable(&world, 5001, 5002),
        "flagged player is attackable"
    );

    world
        .objects
        .get_component_mut::<model::components::combat::PvpState>(&5002)
        .unwrap()
        .flag = 0;
    world
        .objects
        .get_component_mut::<Player>(&5002)
        .unwrap()
        .reputation = -1;
    assert!(
        pvp::is_player_auto_attackable(&world, 5001, 5002),
        "PK is attackable"
    );
}

/// Arena (`ArenaZone`/`ZoneId.PVP`): both players in a PVP zone are freely
/// auto-attackable, and hostile actions there don't raise a flag.
#[test]
fn arena_players_attackable_without_flagging() {
    use crate::game_loop::combat::pvp;
    use model::components::combat::PvpState;
    use model::components::space::ZoneFlags;
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 5002, 30, 0, 0);
    let pvp_bit = data::zone_data::ZoneKind::Pvp.bit();
    world
        .objects
        .get_component_mut::<ZoneFlags>(&5001)
        .unwrap()
        .mask = pvp_bit;
    world
        .objects
        .get_component_mut::<ZoneFlags>(&5002)
        .unwrap()
        .mask = pvp_bit;

    // Freely attackable (no Ctrl) while both are in the arena.
    assert!(pvp::is_player_auto_attackable(&world, 5001, 5002));
    // Attacking there does not flag the attacker.
    pvp::update_pvp_status_target(&mut world, 5001, 5002);
    assert_eq!(
        world.objects.get_component::<PvpState>(&5001).unwrap().flag,
        0,
        "no flag inside an arena"
    );
}

/// `Player.setReputation` → `broadcastReputation`: an onlooker gets the
/// `RelationChanged` at once, and the `CharInfo` that `broadcastUserInfo`
/// schedules 100 ms later carries none, because `getKnownRelations()` already
/// holds the new relation. A later `CharInfo` with nothing changed sends none
/// either.
#[test]
fn reputation_change_sends_the_relation_once() {
    use crate::game_loop::combat::pvp;
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, 5002, 0, 0, 0);
    drain(&mut b);

    pvp::set_reputation(&mut world, 5001, -100);
    let now = drain(&mut b);
    assert_eq!(
        now.iter()
            .filter(|p| p[0] == server_packets::opcodes::RELATION_CHANGED)
            .count(),
        1,
        "the relation goes out with the reputation"
    );
    advance_world(&mut world, 2);
    let later = drain(&mut b);
    assert!(
        later
            .iter()
            .any(|p| p[0] == server_packets::opcodes::CHAR_INFO),
        "the coalesced CharInfo"
    );
    assert!(
        !later
            .iter()
            .any(|p| p[0] == server_packets::opcodes::RELATION_CHANGED),
        "no second RelationChanged: the cache holds it"
    );

    crate::game_loop::character::player_info::broadcast_user_info(&mut world, 5001);
    advance_world(&mut world, 2);
    assert!(
        !drain(&mut b)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::RELATION_CHANGED)
    );
}

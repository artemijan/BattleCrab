use super::*;

/// The `PvP` flag is 1 when solid, 2 while blinking in the final 20 s, and 0
/// once expired.
#[test]
fn pvp_flag_starts_blinks_and_expires() {
    use crate::game_loop::combat::pvp;
    use model::components::combat::PvpState;
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    let start = world.tick;

    pvp::update_pvp_status(&mut world, 5001);
    let st = *world.comp::<PvpState>(5001);
    assert_eq!(st.flag, 1, "flagged solid");
    assert_eq!(
        st.expires_tick,
        start + 1200,
        "PVP_NORMAL_TIME = 120 s @ 100 ms ticks"
    );

    world.tick = start + 900;
    pvp::pvp_flag_tick(&mut world);
    assert_eq!(world.comp::<PvpState>(5001).flag, 1);

    world.tick = start + 1100;
    pvp::pvp_flag_tick(&mut world);
    assert_eq!(
        world.comp::<PvpState>(5001).flag,
        2,
        "blinks in the last 20 s"
    );

    world.tick = start + 1200;
    pvp::pvp_flag_tick(&mut world);
    assert_eq!(world.comp::<PvpState>(5001).flag, 0, "cleared past expiry");
}

#[test]
fn attacking_a_pk_raises_no_flag() {
    use crate::game_loop::combat::pvp;
    use model::components::combat::PvpState;
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 5002, 50, 0, 0);
    let flag = |world: &World| world.comp::<PvpState>(5001).flag;
    let set_reputation = |world: &mut World, reputation: i32| {
        world.player_mut(5002).reputation = reputation;
    };

    set_reputation(&mut world, -1);
    pvp::update_pvp_status_target(&mut world, 5001, 5002);
    assert_eq!(flag(&world), 0, "a PK is freely attackable");

    set_reputation(&mut world, 0);
    pvp::update_pvp_status_target(&mut world, 5001, 5002);
    assert_eq!(flag(&world), 1, "the same player, clean");
}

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
        .comp_mut::<model::components::combat::PvpState>(5002)
        .flag = 0;
    world.player_mut(5002).reputation = -1;
    assert!(
        pvp::is_player_auto_attackable(&world, 5001, 5002),
        "PK is attackable"
    );
}

#[test]
fn arena_players_attackable_without_flagging() {
    use crate::game_loop::combat::pvp;
    use model::components::combat::PvpState;
    use model::components::space::ZoneFlags;
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 5002, 30, 0, 0);
    let pvp_bit = data::zone_data::ZoneKind::Pvp.bit();
    world.comp_mut::<ZoneFlags>(5001).mask = pvp_bit;
    world.comp_mut::<ZoneFlags>(5002).mask = pvp_bit;

    assert!(pvp::is_player_auto_attackable(&world, 5001, 5002));
    pvp::update_pvp_status_target(&mut world, 5001, 5002);
    assert_eq!(
        world.comp::<PvpState>(5001).flag,
        0,
        "no flag inside an arena"
    );
}

/// The onlooker gets `RelationChanged` at once; the `CharInfo` 100 ms later
/// carries none, as the relation is already known.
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

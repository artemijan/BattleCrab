use super::*;
use crate::game_loop::npc::ai::refresh_active_regions;
use data::model::region::region_of;
use std::collections::HashMap;

fn player_in_the_grid(turn_on_secs: i32) -> (World, (i32, i32, i32)) {
    let (mut world, ..) = test_world();
    world.cfg.general.grids_always_on = false;
    world.cfg.general.grid_neighbor_turn_on_secs = turn_on_secs;
    world.cfg.general.grid_neighbor_turn_off_secs = 90;
    let (world, _rx) = with_player(world, 100);
    (world, region_of(0, 0, 0))
}

#[test]
fn a_region_stays_active_after_the_last_player_leaves() {
    let (mut world, home) = player_in_the_grid(0);
    assert!(refresh_active_regions(&mut world).contains(&home));

    world.set_player_region(100, region_of(600_000, 600_000, 0));
    world.tick += 10 * 10;
    assert!(
        refresh_active_regions(&mut world).contains(&home),
        "ten seconds later the region is still thinking"
    );

    world.tick += 81 * 10;
    assert!(
        !refresh_active_regions(&mut world).contains(&home),
        "…and sleeps once GridNeighborTurnOffTime has passed"
    );
    assert!(
        !world.region_activation.contains_key(&home),
        "the expired entry is pruned rather than accumulating forever"
    );
}

#[test]
fn the_turn_on_delay_applies_to_neighbours_but_not_the_players_own_region() {
    let (mut world, home) = player_in_the_grid(5);
    let neighbour = (home.0 + 1, home.1, home.2);

    let active = refresh_active_regions(&mut world);
    assert!(
        active.contains(&home),
        "the player's own cell wakes at once"
    );
    assert!(
        !active.contains(&neighbour),
        "a neighbour waits GridNeighborTurnOnTime first"
    );
    assert!(
        world.region_activation.contains_key(&neighbour),
        "…but it is already scheduled, not merely absent"
    );

    world.tick += 5 * 10;
    assert!(
        refresh_active_regions(&mut world).contains(&neighbour),
        "the neighbour joins once the delay elapses"
    );
}

#[test]
fn grids_always_on_activates_every_npc_region() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, 9001, 20001, "Monster", 10, 600_000, 600_000, 0);
    let far = region_of(600_000, 600_000, 0);

    world.cfg.general.grids_always_on = false;
    assert!(
        !refresh_active_regions(&mut world).contains(&far),
        "with the key off an unvisited region never wakes"
    );

    world.cfg.general.grids_always_on = true;
    assert!(
        refresh_active_regions(&mut world).contains(&far),
        "with it on every NPC region is active"
    );
}

#[test]
fn no_spawns_places_nothing() {
    let spawn_world = || {
        let (mut world, ..) = test_world();
        register_npc_kind(&mut world, 20001, "Monster");
        world
            .data
            .spawn_data
            .spawns
            .push(data::spawn_data::SpawnTemplate {
                file: "test/dev.xml".to_string(),
                name: None,
                ai: None,
                parameters: HashMap::default(),
                territories: vec![],
                banned_territories: Vec::new(),
                groups: vec![data::spawn_data::SpawnGroup {
                    name: None,
                    spawn_by_default: true,
                    territories: vec![],
                    banned_territories: Vec::new(),
                    npcs: vec![data::spawn_data::NpcSpawnDef {
                        npc_id: 20001,
                        count: 1,
                        loc: Some(data::spawn_data::FixedLoc {
                            x: 0,
                            y: 0,
                            z: 0,
                            heading: 0,
                        }),
                        respawn_secs: 60,
                        respawn_random_secs: 0,
                        chase_range: 0,
                        db_save: false,
                        locations: Vec::new(),
                        minions: Vec::new(),
                        parameters: HashMap::default(),
                    }],
                }],
            });
        world
    };

    let mut off = spawn_world();
    assert!(
        crate::game_loop::npc::spawn::spawn_all(&mut off) > 0,
        "sanity: the spawn list places an NPC with the key off"
    );

    let mut on = spawn_world();
    on.cfg.general.no_spawns = true;
    assert_eq!(
        crate::game_loop::npc::spawn::spawn_all(&mut on),
        0,
        "NoSpawns places nothing"
    );
    assert!(
        on.npc_regions.is_empty(),
        "and leaves the region index empty, not merely the count at zero"
    );
}

#[test]
fn the_server_news_is_the_alternative_to_a_clan_notice() {
    const CLAN: i32 = 900;
    let (mut world, ..) = test_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    drain(&mut rx);

    let mut popups = |world: &mut World| -> Vec<String> {
        crate::game_loop::client::lobby::enter_world::show_clan_notice_at_login(world, 1, 100);
        drain(&mut rx)
            .iter()
            .filter_map(|p| decode_npc_html(p))
            .collect()
    };
    let news = dist_page("data/html/servnews.htm", 0);

    world.cfg.general.show_server_news = false;
    assert!(popups(&mut world).is_empty(), "no clan, key off: nothing");

    world.cfg.general.show_server_news = true;
    assert_eq!(popups(&mut world), [news.as_str()], "no clan, key on");

    // An enabled clan notice takes precedence over the server news.
    world.player_mut(100).clan_id = CLAN;
    world
        .clan_notices
        .insert(CLAN, (true, "hello\nthere".to_string()));
    let pages = popups(&mut world);
    assert_eq!(pages.len(), 1, "one popup, not the notice plus the news");
    assert!(pages[0].contains("hello<br>there"), "{}", pages[0]);

    world.clan_notices.insert(CLAN, (false, String::new()));
    assert_eq!(
        popups(&mut world),
        [news.as_str()],
        "a disabled notice falls through to the news"
    );
    world.cfg.general.show_server_news = false;
    assert!(
        popups(&mut world).is_empty(),
        "…and with the key off, to nothing"
    );
}

#[test]
fn the_packet_trace_is_gated_per_direction_and_honours_the_exclusion_list() {
    use crate::game_loop::client::dispatch::{client_packet_trace_line, server_packet_trace_line};
    let (mut world, ..) = test_world();

    for key in [
        world.cfg.general.debug_client_packets,
        world.cfg.general.debug_ex_client_packets,
        world.cfg.general.debug_server_packets,
    ] {
        assert!(!key, "the dist ships the trace off");
    }
    assert!(client_packet_trace_line(&world, 0x49, false).is_none());
    assert!(client_packet_trace_line(&world, 0x005F, true).is_none());
    assert!(server_packet_trace_line(&world, 0x32).is_none());

    world.cfg.general.debug_client_packets = true;
    assert_eq!(
        client_packet_trace_line(&world, 0x49, false).as_deref(),
        Some("[C] 0x49")
    );
    assert!(
        client_packet_trace_line(&world, 0x005F, true).is_none(),
        "DebugClientPackets does not turn on the extended half"
    );
    world.cfg.general.debug_ex_client_packets = true;
    assert_eq!(
        client_packet_trace_line(&world, 0x005F, true).as_deref(),
        Some("[C-Ex] 0xD0:0x005F")
    );
    assert!(
        server_packet_trace_line(&world, 0x32).is_none(),
        "…nor the outbound one"
    );
    world.cfg.general.debug_server_packets = true;
    assert_eq!(
        server_packet_trace_line(&world, 0x32).as_deref(),
        Some("[S] 0x32")
    );

    // `ExcludedPacketList` matches the logged opcode text, not a packet name.
    world.cfg.general.excluded_packets = vec!["0x49".into(), "0xd0:0x005f".into()];
    assert!(
        client_packet_trace_line(&world, 0x49, false).is_none(),
        "an excluded inbound opcode is skipped"
    );
    assert!(
        client_packet_trace_line(&world, 0x005F, true).is_none(),
        "matching is case-insensitive, as Java's `equalsIgnoreCase` is"
    );
    assert!(
        client_packet_trace_line(&world, 0x4A, false).is_some(),
        "a neighbouring opcode still traces"
    );
    assert!(
        server_packet_trace_line(&world, 0x32).is_some(),
        "the list is matched against the label, so `0x49` does not mute 0x32"
    );
}

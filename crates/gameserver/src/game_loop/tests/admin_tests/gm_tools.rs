//! The GM tools of `AdminGoto`, `AdminHelp`, `AdminCamera`, `AdminRegions`,
//! `AdminEvents`, `AdminOlympiad`, `AdminZoneBuild` and
//! `AdminFightCalculator`.

use super::*;
use data::enums::AdminTeleportType;

fn gm_in_game(world: &mut World, client_id: u32, oid: i32) -> UnboundedReceiver<bytes::Bytes> {
    let mut rx = ingame_player_access(world, client_id, oid, 100);
    drain(&mut rx);
    rx
}

/// `(name, shape count)` of every `ExServerPrimitive` in `pkts`.
fn primitives(pkts: &[Vec<u8>]) -> Vec<(String, i32)> {
    pkts.iter()
        .filter(|p| {
            p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_SERVER_PRIMITIVE
        })
        .filter_map(|p| {
            let mut r = commons::network::PacketReader::new(&p[3..]);
            let name = r.read_string()?;
            for _ in 0..5 {
                r.read_i32()?;
            }
            Some((name, r.read_i32()?))
        })
        .collect()
}

#[test]
fn goto_takes_an_area_then_a_player() {
    let (mut world, ..) = admin_world();
    let mut rx = gm_in_game(&mut world, 1, 9601);
    let _other = ingame_player_access(&mut world, 2, 9602, 0);
    set_position(&mut world, 9602, (1000, 2000, -300));

    gm(&mut world, 1, "goto Giran");
    let pos = *world.position(9601);
    assert_eq!(
        (pos.x, pos.y),
        (82698, 148638),
        "named area, case and spaces folded"
    );
    assert!(texts(&drain(&mut rx)).contains(&"You have been teleported.".to_string()));

    gm(&mut world, 1, "goto P9602");
    let pos = *world.position(9601);
    assert_eq!((pos.x, pos.y), (1000, 2000), "then an online player");

    drain(&mut rx);
    gm(&mut world, 1, "goto");
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Usage: //goto <area name, player name, npc name or npc id>".to_string()],
        "F161: no argument is the usage line"
    );
}

/// Seven made-up commands, out of alphabetical order, with one access level
/// that may use them all.
fn seven_commands() -> data::AdminData {
    let root = std::env::temp_dir().join(format!("l2r_seven_commands_{}", std::process::id()));
    std::fs::create_dir_all(root.join("config")).unwrap();
    std::fs::write(
        root.join(data::admin_data::ACCESS_LEVELS_FILE),
        r#"<list><access level="100" name="Master" isGM="true"/></list>"#,
    )
    .unwrap();
    let rows: String = ["zeta", "commands", "mid", "alpha", "kappa", "help", "beta"]
        .iter()
        .map(|c| format!(r#"<admin command="{c}" accessLevel="100" description="About {c}."/>"#))
        .collect();
    std::fs::write(
        root.join(data::admin_data::ADMIN_COMMANDS_FILE),
        format!("<list>{rows}</list>"),
    )
    .unwrap();
    let admin = data::AdminData::load_from(&format!("{}/", root.display()));
    let _ = std::fs::remove_dir_all(&root);
    admin
}

/// The `//commands` a page lists, in its order.
fn listed_commands(html: &str) -> Vec<&str> {
    html.split("<font color=\"LEVEL\">//")
        .skip(1)
        .filter_map(|rest| rest.split_once("</font>"))
        .map(|(command, _)| command)
        .collect()
}

#[test]
fn commands_pages_five_rights_in_file_order_from_the_first() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    world.data.admin = seven_commands().into();
    let mut rx = gm_in_game(&mut world, 1, 9603);

    gm(&mut world, 1, "commands");
    let html = last_admin_html(&drain(&mut rx)).unwrap();
    assert_eq!(
        listed_commands(&html),
        ["zeta", "commands", "mid", "alpha", "kappa"],
        "F159: the first page by default"
    );
    assert!(html.contains("About zeta."), "with its description");
    assert!(html.contains("admin_commands page=1"), "a pager");

    gm(&mut world, 1, "commands page=1");
    let html = last_admin_html(&drain(&mut rx)).unwrap();
    assert_eq!(listed_commands(&html), ["help", "beta"]);

    gm(&mut world, 1, "commands page=9");
    let html = last_admin_html(&drain(&mut rx)).unwrap();
    assert_eq!(
        listed_commands(&html),
        ["help", "beta"],
        "past the end is the last page"
    );

    gm(&mut world, 1, "help");
    assert!(last_admin_html(&drain(&mut rx)).is_some());
}

/// `//cam` sends Java's 11-argument constructor: the typed range lands in the
/// duration slot (F160: ten numbers, as its usage says).
#[test]
fn cam_needs_a_creature_target_and_swaps_range_into_duration() {
    let (mut world, ..) = admin_world();
    let mut rx = gm_in_game(&mut world, 1, 9604);
    let _other = ingame_player_access(&mut world, 2, 9605, 0);

    gm(&mut world, 1, "cam 1 2 3 4 5 6 7 8 9 10");
    assert!(has_system_message(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_TARGET_CANNOT_BE_FOUND
    ));

    crate::game_loop::combat::target::set_ref(&mut world, 9604, Some(9605));
    gm(&mut world, 1, "cam 1 2 3 4 5 6 7 8 9 10");
    let pkts = drain(&mut rx);
    let cam = pkts.iter().find(|p| p[0] == 0xD6).expect("SpecialCamera");
    let ints: Vec<i32> = cam[1..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| i32::from_le_bytes(*c))
        .collect();
    assert_eq!(
        &ints[..6],
        &[9605, 1, 2, 3, 4, 5],
        "duration slot carries the range"
    );

    gm(&mut world, 1, "cam 1 2 3");
    assert!(texts(&drain(&mut rx))[0].starts_with("Usage: //cam "));
}

#[test]
fn region_draws_the_surrounding_boxes_and_clear_erases() {
    let (mut world, ..) = admin_world();
    let mut rx = gm_in_game(&mut world, 1, 9606);
    set_position(&mut world, 9606, (1000, 1000, 100));

    gm(&mut world, 1, "region");
    assert_eq!(
        primitives(&drain(&mut rx)),
        vec![("DebugRegion".to_string(), 27 * 12)],
        "27 neighbouring regions, 12 edges each"
    );
    gm(&mut world, 1, "regions_clear");
    assert_eq!(
        primitives(&drain(&mut rx)),
        vec![("DebugRegion".to_string(), 1)]
    );
}

/// One Start and one Stop button for every event the engine registers.
#[test]
fn event_menu_lists_start_and_stop_per_event() {
    use crate::game_loop::events::EVENT_NAMES;
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut rx = gm_in_game(&mut world, 1, 9607);
    gm(&mut world, 1, "event_menu");
    let html = last_admin_html(&drain(&mut rx)).unwrap();
    assert!(!EVENT_NAMES.is_empty());
    for button in ["admin_event_start_menu", "admin_event_stop_menu"] {
        assert_eq!(html.matches(button).count(), EVENT_NAMES.len(), "{button}");
        for name in EVENT_NAMES {
            assert!(html.contains(&format!("{button} {name}\"")), "{name}");
        }
    }
}

/// F164: `//setolypoints N` sets N (Java stored old − N) and refuses above
/// 1000; the commands want a noble target and a number.
#[test]
fn olympiad_points_commands_edit_the_targeted_noble() {
    let (mut world, ..) = admin_world();
    let mut rx = gm_in_game(&mut world, 1, 9608);
    let _other = ingame_player_access(&mut world, 2, 9609, 0);
    crate::game_loop::combat::target::set_ref(&mut world, 9608, Some(9609));
    let points = |w: &World| w.olympiad.nobles.get(&9609).map(|n| n.points);

    gm(&mut world, 1, "setolypoints 40");
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["This player is not noblesse!".to_string()]
    );

    world.player_mut(9609).is_noble = true;
    gm(&mut world, 1, "removeolypoints 5");
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["This player hasn't played on Olympiad yet!".to_string()]
    );
    gm(&mut world, 1, "setolypoints 40");
    assert_eq!(points(&world), Some(40));
    gm(&mut world, 1, "addolypoints 15");
    assert_eq!(points(&world), Some(55));
    gm(&mut world, 1, "removeolypoints 100");
    assert_eq!(points(&world), Some(0), "floored at 0");
    gm(&mut world, 1, "setolypoints 1001");
    assert_eq!(points(&world), Some(0), "refused above 1000");
    drain(&mut rx);
    gm(&mut world, 1, "setolypoints");
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Syntax: //setolypoints <points>".to_string()],
        "F163: no number is the syntax line"
    );

    gm(&mut world, 1, "olympiad_game P9609");
    assert!(
        texts(&drain(&mut rx))[0].ends_with("has not 3rd class."),
        "both fighters need a third class"
    );
}

#[test]
fn zone_build_records_clicks_and_saves_the_polygon() {
    let (mut world, ..) = admin_world();
    let root = std::env::temp_dir().join(format!("zone_build_{}", std::process::id()));
    std::fs::create_dir_all(root.join("data/zones")).unwrap();
    world.data.root = format!("{}/", root.display());
    let mut rx = gm_in_game(&mut world, 1, 9610);

    gm(&mut world, 1, "zone_build_toggle");
    let mode = |w: &World| w.player(9610).tele_mode;
    assert_eq!(mode(&world), AdminTeleportType::ZonePoint);
    drain(&mut rx);
    let start = *world.position(9610);

    for i in 0..12 {
        crate::game_loop::space::position::requests::handle_move_to_location(
            &mut world,
            1,
            &move_body((100 * i, 50, 0), (0, 0, 0), 1),
        );
    }
    let pkts = drain(&mut rx);
    assert!(
        texts(&pkts)
            .iter()
            .any(|t| t.starts_with("Point saved [Location] X: 1100 Y: 50"))
    );
    let last_two: Vec<_> = primitives(&pkts).into_iter().rev().take(2).collect();
    assert_eq!(
        last_two,
        vec![
            ("ZoneBuilder2".to_string(), 4),
            ("ZoneBuilder1".to_string(), 19)
        ],
        "ten points and nine lines, then two points and two lines"
    );
    let pos = *world.position(9610);
    assert_eq!(
        (pos.x, pos.y),
        (start.x, start.y),
        "clicks while drawing don't walk"
    );

    // F162: dropping to ten points erases the second packet.
    gm(&mut world, 1, "zone_build_delete 3");
    gm(&mut world, 1, "zone_build_delete 3");
    let names: Vec<String> = primitives(&drain(&mut rx))
        .into_iter()
        .map(|p| p.0)
        .collect();
    assert!(names.contains(&"ZoneBuilder2".to_string()));

    gm_cmd_confirmed(&mut world, "zone_build_save");
    let said = texts(&drain(&mut rx));
    let saved = said
        .iter()
        .find_map(|t| t.strip_prefix("Zone saved at "))
        .expect("saved")
        .to_string();
    let xml = std::fs::read_to_string(root.join(&saved)).unwrap();
    assert!(xml.contains("type=\"ScriptZone\" shape=\"NPoly\""));
    assert_eq!(xml.matches("<node ").count(), 10);
    assert!(
        world
            .objects
            .get_component::<data::model::components::player::ZoneBuilder>(&9610)
            .is_some_and(|b| b.points.is_empty()),
        "cleared after the save"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn fight_calculator_fights_two_templates_without_spawning_them() {
    let (mut world, ..) = admin_world();
    let mut rx = gm_in_game(&mut world, 1, 9611);
    for (id, name) in [(48101, "Left"), (48102, "Right")] {
        let mut t = data::npc_data::default_template(id);
        t.type_name = "Monster".into();
        t.name = name.into();
        t.level = 20;
        world.data.npc_data.insert_for_test(t);
    }
    let first = world.next_npc_object_id;

    gm(&mut world, 1, "fight_calculator lvl1 20");
    let html = last_admin_html(&drain(&mut rx)).unwrap();
    assert!(html.contains("mid1 48101") && html.contains(">Right</a>"));

    gm(&mut world, 1, "fcs 48101 48102");
    let html = last_admin_html(&drain(&mut rx)).unwrap();
    assert!(html.contains("<td width=70>Left</td><td width=70>Right</td>"));
    assert!(
        html.contains("dmg per hit") && html.contains("admin_fight_calculator_show 48101 48102")
    );
    for oid in first..world.next_npc_object_id {
        assert!(
            world
                .objects
                .get_component::<data::model::npc::Npc>(&oid)
                .is_none(),
            "the paper fighters are gone"
        );
    }
    assert!(world.npcs_by_id.get(&48101).is_none_or(|v| v.is_empty()));
}

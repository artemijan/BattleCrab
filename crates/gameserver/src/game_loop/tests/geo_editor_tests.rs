//! `AdminGeodata`'s editor half — the heading-rotated cell panels
//! (`//geoedit`, `//ge`), the NSWE edits their buttons fire (long forms and
//! Java's `//en`/`//dn`/… aliases), the region export (`//geosave`) and
//! `AdminPathNode`'s `//path_find`. Driven end-to-end through the `//command`
//! bar against the real dist htmls.

use super::*;

use crate::geo::{NSWE_ALL, NSWE_NORTH, synthetic_region};
use crate::model::components::combat::TargetRef;
use crate::model::components::space::Position;

const DIST: &str = crate::data::DIST_GAME;

/// Region 20_18 covers world x,y ∈ [0, 32768): flat-ish ground at z = 0, with
/// local cell column x == 10 walled off (no exits at all), so the panels have
/// both open and blocked cells to render.
fn install_region(world: &mut World) {
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(
            20,
            18,
            synthetic_region(|x, _y| if x == 10 { (0, 0) } else { (0, NSWE_ALL) }),
        );
}

/// A GM with geodata under them and the dist htmls reachable.
fn geo_world(heading: i32) -> (World, UnboundedReceiver<bytes::Bytes>, (i32, i32)) {
    let (mut world, ..) = admin_world();
    world.data.root = DIST.to_string();
    install_region(&mut world);
    let rx = ingame_player_access(&mut world, 1, 7970, 100);
    {
        let pos = world.objects.get_component_mut::<Position>(&7970).unwrap();
        pos.x = 100;
        pos.y = 100;
        pos.z = 0;
        pos.heading = heading;
    }
    let cell = (world.geo.get_geo_x(100), world.geo.get_geo_y(100));
    (world, rx, cell)
}

/// **`//geoedit` resolves every button to a real geo cell.** Java replaces the
/// `xy_dx_dy` / `bg_dx_dy` tokens of `geoedit.htm` in place, so a leftover
/// token means that button would edit nothing.
#[test]
fn geoedit_panel_resolves_every_cell_button() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    drain(&mut rx);

    on_packet(&mut world, 1, build_admin("geoedit"));
    let html = board_html(&drain(&mut rx));

    assert!(
        !html.is_empty(),
        "the panel is sent as a community board html"
    );
    assert!(
        html.contains(&format!("admin_ge {gx} {gy}")),
        "the centre button edits the GM's own cell"
    );
    assert!(
        !html.contains("xy_") && !html.contains("bg_"),
        "no unresolved grid tokens left"
    );
    assert!(
        !html.contains("%N%") && !html.contains("%W%"),
        "compass tokens replaced"
    );
    // The walled column (local x == 10 → geo x 20*2048 + 10) renders blocked,
    // everything else open.
    assert!(
        html.contains("L2UI_CH3.minibar_food"),
        "open cells use the passable background"
    );
}

/// The `(screen dx, dy) → (geoX, geoY)` map of a rendered `//geoedit` panel.
/// The file's buttons carry their `xy_dx_dy` tokens in a fixed document order,
/// so zipping that order with the rendered values says which cell each *slot*
/// addresses — the thing the heading rotation actually decides. (Asserting
/// that a cell appears *somewhere* proves nothing: all 209 buttons resolve to
/// the same set of cells whatever the rotation.)
fn slot_cells(rendered: &str) -> std::collections::HashMap<(i32, i32), (i32, i32)> {
    let raw = crate::data::htm_cache::read_htm(format!("{DIST}data/html/admin/geoedit.htm"))
        .expect("geoedit.htm");
    let pair = |s: &str, sep: char| -> (i32, i32) {
        let (a, b) = s.split_once(sep).expect("two coordinates");
        (a.parse().expect("dx"), b.parse().expect("dy"))
    };
    let slots: Vec<(i32, i32)> = raw
        .split("admin_ge xy_")
        .skip(1)
        .map(|s| pair(&s[..s.find('"').expect("quoted")], '_'))
        .collect();
    let cells: Vec<(i32, i32)> = rendered
        .split("admin_ge ")
        .skip(1)
        .map(|s| pair(&s[..s.find('"').expect("quoted")], ' '))
        .collect();
    assert_eq!(slots.len(), cells.len(), "every button resolved to a cell");
    slots.into_iter().zip(cells).collect()
}

/// **The grid follows the GM's heading.** Java rotates world offsets into
/// screen offsets so "up" is always the way the GM faces; facing east, the
/// button one row up addresses the cell to the *east*, not the north.
#[test]
fn geoedit_panel_rotates_with_heading() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin("geoedit"));
    let facing_north = board_html(&drain(&mut rx));

    // Heading 16384 = due east (Java's `getPlayerDirection` == 1).
    world
        .objects
        .get_component_mut::<Position>(&7970)
        .unwrap()
        .heading = 16384;
    on_packet(&mut world, 1, build_admin("geoedit"));
    let facing_east = board_html(&drain(&mut rx));

    let north = slot_cells(&facing_north);
    let east = slot_cells(&facing_east);
    assert_eq!(north[&(0, 0)], (gx, gy), "the centre slot is the GM's cell");
    assert_eq!(east[&(0, 0)], (gx, gy), "…whichever way they face");
    assert_eq!(
        north[&(0, -1)],
        (gx, gy - 1),
        "facing north, the slot above centre is the cell to the north"
    );
    assert_eq!(
        east[&(0, -1)],
        (gx + 1, gy),
        "facing east, that same slot is the cell to the east"
    );
    assert_eq!(
        east[&(1, 0)],
        (gx, gy + 1),
        "and the slot right of centre is the cell to the south"
    );
    assert!(
        facing_north.contains("> N </font>") && facing_east.contains("> E </font>"),
        "the compass letter at the top of the grid is the way the GM faces"
    );
}

/// **The cell panel offers the inverse of the current state, and its buttons
/// work.** An open side gets the *disable* alias; after firing it the edit is
/// live in the engine and the panel comes back showing the *enable* alias —
/// Java's `admin_ge` re-open at the end of every short-alias edit.
#[test]
fn cell_panel_buttons_edit_and_reopen() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    drain(&mut rx);

    on_packet(&mut world, 1, build_admin(&format!("ge {gx} {gy}")));
    let html = board_html(&drain(&mut rx));
    assert!(
        html.contains(&format!("admin_dn {gx} {gy}")),
        "an open north side offers to disable it"
    );
    assert!(
        !html.contains("%bg_n%") && !html.contains("cmd_n"),
        "tokens resolved"
    );

    // Fire the button the panel just drew.
    on_packet(&mut world, 1, build_admin(&format!("dn {gx} {gy}")));
    let after = drain(&mut rx);
    assert!(
        !world.geo.check_nearest_nswe(gx, gy, 0, NSWE_NORTH),
        "the cell lost its north exit"
    );
    let reopened = board_html(&after);
    assert!(
        reopened.contains(&format!("admin_en {gx} {gy}")),
        "the panel re-opens offering to enable it again"
    );
}

/// **The long forms edit silently, the GM's own cell by default.** Java only
/// re-opens the panel for the short aliases (`!actualCommand.contains("geo")`),
/// and says nothing for the long ones.
#[test]
fn long_form_edits_own_cell_without_the_panel() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    drain(&mut rx);

    on_packet(&mut world, 1, build_admin("geodisablesouth"));
    assert!(
        !world
            .geo
            .check_nearest_nswe(gx, gy, 0, crate::geo::NSWE_SOUTH),
        "the GM's own cell is the default target"
    );
    assert!(drain(&mut rx).is_empty(), "no panel and no message");

    // One number is geoX; geoY stays the GM's own.
    on_packet(
        &mut world,
        1,
        build_admin(&format!("geodisableeast {}", gx + 5)),
    );
    assert!(
        !world
            .geo
            .check_nearest_nswe(gx + 5, gy, 0, crate::geo::NSWE_EAST),
        "a lone number is the geoX"
    );
    drain(&mut rx);

    // A bad number is the handler's line.
    on_packet(&mut world, 1, build_admin("geoenablewest x"));
    assert_eq!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .collect::<Vec<_>>(),
        vec!["Exception during execution of  'admin_geoenablewest x': java.lang.NumberFormatException: For input string: \"x\"".to_string()]
    );
}

/// **`//geodisablenorth` defaults its geoX to `getGeoY(getX())`**, Java's
/// slip: for the GM at x = 100 that is a cell in another region, here one
/// with no geodata, and the GM's own cell keeps its north exit.
#[test]
fn geodisablenorth_defaults_to_the_wrong_column() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin("geodisablenorth"));
    assert_eq!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .collect::<Vec<_>>(),
        vec!["There is no geodata at this position.".to_string()]
    );
    assert!(world.geo.check_nearest_nswe(gx, gy, 0, NSWE_NORTH));
}

/// **`//ge` follows Java's throws**: one number is a
/// `NoSuchElementException`, a bad one a `NumberFormatException`.
#[test]
fn cell_panel_throws_like_java() {
    let (mut world, mut rx, (gx, _)) = geo_world(0);
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin(&format!("ge {gx}")));
    on_packet(&mut world, 1, build_admin("ge a 1"));
    assert_eq!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .collect::<Vec<_>>(),
        vec![
            format!("Exception during execution of  'admin_ge {gx}': java.util.NoSuchElementException"),
            "Exception during execution of  'admin_ge a 1': java.lang.NumberFormatException: For input string: \"a\"".to_string(),
        ]
    );
}

/// **`//geo_can_move` is a sight test with its own words, and
/// `//geo_can_see` refuses with the system message.** A closed fence
/// between the GM and the target blocks the line.
#[test]
fn can_move_and_can_see_answer_like_java() {
    let (mut world, mut rx, _) = geo_world(0);
    let _other = ingame_player_access(&mut world, 2, 7971, 0);
    {
        let pos = world.objects.get_component_mut::<Position>(&7971).unwrap();
        pos.x = 100;
        pos.y = 600;
        pos.z = 0;
    }
    world.objects.add_components(&7970, TargetRef(Some(7971)));
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin("geo_can_move"));
    on_packet(&mut world, 1, build_admin("geo_can_see"));
    assert_eq!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .collect::<Vec<_>>(),
        vec![
            "Can move beeline.".to_string(),
            "Can see target.".to_string()
        ]
    );

    crate::game_loop::space::fences::spawn_fence(
        &mut world,
        (100, 350, 0),
        None,
        (100, 100, 1),
        0,
        crate::model::fence::FenceState::Closed,
    );
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin("geo_can_move"));
    on_packet(&mut world, 1, build_admin("geo_can_see"));
    let pkts = drain(&mut rx);
    assert_eq!(
        pkts.iter()
            .filter_map(|p| system_message_text(p))
            .collect::<Vec<_>>(),
        vec!["Can not move beeline!".to_string()]
    );
    assert!(has_system_message(
        &pkts,
        server_packets::sm_ids::CANNOT_SEE_TARGET
    ));
}

/// **`//geomap_reload` reads the tile again and drops its edits.**
#[test]
fn geomap_reload_rereads_the_tile() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    let dir = std::env::temp_dir().join(format!("l2r-georeload-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    world.geoedit_path = dir.to_string_lossy().to_string();
    on_packet(&mut world, 1, build_admin("geosave"));
    // An engine reading from where the tile was just written.
    let mut engine = crate::geo::GeoEngine::load(&dir);
    engine.set_region(
        20,
        18,
        synthetic_region(|x, _y| if x == 10 { (0, 0) } else { (0, NSWE_ALL) }),
    );
    world.geo = std::sync::Arc::new(engine);
    on_packet(&mut world, 1, build_admin("geodisablesouth"));
    assert!(
        !world
            .geo
            .check_nearest_nswe(gx, gy, 0, crate::geo::NSWE_SOUTH)
    );
    drain(&mut rx);

    on_packet(&mut world, 1, build_admin("geomap_reload"));
    on_packet(&mut world, 1, build_admin("geomap_reload 1_2"));
    on_packet(&mut world, 1, build_admin("geomap_reload 20"));
    assert_eq!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .collect::<Vec<_>>(),
        vec![
            "GeoMap: 20_18 reloaded successfully.".to_string(),
            "Failed to reload GeoMap: 1_2".to_string(),
            "Could not parse geomap_reload command parameters.".to_string(),
        ]
    );
    assert!(
        world
            .geo
            .check_nearest_nswe(gx, gy, 0, crate::geo::NSWE_SOUTH),
        "the edit went with the reload"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// **`//geosave` writes a real region file with the runtime edits in it.**
/// Java mutates its blocks and dumps them; here the edits live in the engine's
/// override map, so the proof is reloading the written file and finding the
/// edit — and finding the untouched cells unchanged.
#[test]
fn geosave_writes_the_edited_region() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    let dir = std::env::temp_dir().join(format!("l2r-geosave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    world.geoedit_path = dir.to_string_lossy().to_string();
    drain(&mut rx);

    on_packet(&mut world, 1, build_admin("geodisablesouth"));
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin("geosave"));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| contains_utf16(p, "Saved region 20_18 at 20_18.l2j")),
        "Java's success line names the tile and file"
    );

    let written = crate::geo::region::Region::load(&dir.join("20_18.l2j"))
        .expect("the exported region reloads");
    let (local_x, local_y) = (gx % 2048, gy % 2048);
    assert!(
        !written.check_nearest_nswe(local_x, local_y, 0, crate::geo::NSWE_SOUTH),
        "the edit survived the round trip through the file"
    );
    assert!(
        written.check_nearest_nswe(local_x, local_y + 1, 0, NSWE_ALL),
        "the neighbouring cell is untouched"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// **`//path_find` dumps the route the cell pathfinder returns**, and answers
/// Java's two refusals: no target, and pathfinding switched off in
/// `GeoEngine.ini`.
#[test]
fn path_find_reports_route_target_and_config() {
    let (mut world, mut rx, _) = geo_world(0);
    drain(&mut rx);

    on_packet(&mut world, 1, build_admin("path_find"));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| contains_utf16(p, "No Target!")),
        "Java refuses without a target"
    );

    // Target a second player a few cells east; the route is a straight walk.
    let _victim = ingame_player(&mut world, 2, 7971, 500, 100, 0);
    world.objects.add_components(&7970, TargetRef(Some(7971)));
    on_packet(&mut world, 1, build_admin("path_find"));
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().any(|p| contains_utf16(p, "x:")),
        "each node of the route is printed"
    );
    assert!(
        !pkts.iter().any(|p| contains_utf16(p, "No Route!")),
        "a clear walk finds a route"
    );

    world.path_finding = 0;
    on_packet(&mut world, 1, build_admin("path_find"));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| contains_utf16(p, "PathFinding is disabled.")),
        "Config.PATHFINDING < 1 short-circuits"
    );
    // Java's `command.equals`: anything after the command is nothing.
    on_packet(&mut world, 1, build_admin("path_find x"));
    assert!(drain(&mut rx).is_empty());
}

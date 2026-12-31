use super::*;

use data::model::components::combat::TargetRef;
use geo::{NSWE_ALL, NSWE_NORTH, synthetic_region};

const DIST: &str = data::DIST_GAME;

/// Flat ground at z = 0 with local cell column x == 10 walled off.
fn install_region(world: &mut World) {
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(
            20,
            18,
            synthetic_region(|x, _y| if x == 10 { (0, 0) } else { (0, NSWE_ALL) }),
        );
}

fn geo_world(heading: i32) -> (World, UnboundedReceiver<bytes::Bytes>, (i32, i32)) {
    let (mut world, ..) = admin_world();
    world.data.root = DIST.to_string();
    install_region(&mut world);
    let rx = ingame_player_access(&mut world, 1, 7970, 100);
    {
        let pos = world.position_mut(7970);
        pos.x = 100;
        pos.y = 100;
        pos.z = 0;
        pos.heading = heading;
    }
    let cell = (world.geo.get_geo_x(100), world.geo.get_geo_y(100));
    (world, rx, cell)
}

/// Each `ShowBoard` carries `<chunk id>\u{8}<part>` after eight nav strings;
/// parts join in 101, 102, 103 order and `null` means unused.
fn board_html(pkts: &[Vec<u8>]) -> String {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SHOW_BOARD)
        .filter_map(|p| {
            let mut r = commons::network::PacketReader::new(&p[2..]);
            for _ in 0..8 {
                r.read_string().unwrap();
            }
            let content = r.read_string().unwrap_or_default();
            let part = content
                .split_once('\u{8}')
                .map(|(_, part)| part.to_string());
            part.filter(|part| part != "null")
        })
        .collect()
}

#[test]
fn geoedit_panel_resolves_every_cell_button() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    drain(&mut rx);

    gm(&mut world, 1, "geoedit");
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
    let background = |x: i32| {
        let button = html
            .find(&format!("admin_ge {x} {gy}\""))
            .expect("the cell's button");
        let (_, value) = html[..button]
            .rsplit_once("background=\"")
            .expect("the cell's background");
        value.split('"').next().unwrap()
    };
    assert_eq!(background(gx + 4), "L2UI_CH3.minibar_arrow", "the wall");
    for x in [gx, gx + 3, gx + 5] {
        assert_eq!(background(x), "L2UI_CH3.minibar_food", "open cell {x}");
    }
}

/// The panel's buttons keep a fixed order, so zipping their `xy_dx_dy` tokens
/// with the rendered values tells which cell each slot addresses.
fn slot_cells(rendered: &str) -> rustc_hash::FxHashMap<(i32, i32), (i32, i32)> {
    let raw = data::htm_cache::read_htm(format!("{DIST}data/html/admin/geoedit.htm"))
        .expect("geoedit.htm");
    let pair = |s: &str, sep: char| -> (i32, i32) {
        let (a, b) = s.split_once(sep).expect("two coordinates");
        (a.parse().expect("dx"), b.parse().expect("dy"))
    };
    let pairs_after = |html: &str, button: &str, sep: char| -> Vec<(i32, i32)> {
        let buttons = html.split(button).skip(1);
        buttons
            .map(|s| pair(&s[..s.find('"').expect("quoted")], sep))
            .collect()
    };
    let slots = pairs_after(&raw, "admin_ge xy_", '_');
    let cells = pairs_after(rendered, "admin_ge ", ' ');
    assert_eq!(slots.len(), cells.len(), "every button resolved to a cell");
    slots.into_iter().zip(cells).collect()
}

#[test]
fn geoedit_panel_rotates_with_heading() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    drain(&mut rx);
    gm(&mut world, 1, "geoedit");
    let facing_north = board_html(&drain(&mut rx));

    world.position_mut(7970).heading = 16384;
    gm(&mut world, 1, "geoedit");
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

#[test]
fn cell_panel_buttons_edit_and_reopen() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    drain(&mut rx);

    gm(&mut world, 1, &format!("ge {gx} {gy}"));
    let html = board_html(&drain(&mut rx));
    assert!(
        html.contains(&format!("admin_dn {gx} {gy}")),
        "an open north side offers to disable it"
    );
    assert!(
        !html.contains("%bg_n%") && !html.contains("cmd_n"),
        "tokens resolved"
    );

    gm(&mut world, 1, &format!("dn {gx} {gy}"));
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

#[test]
fn long_form_edits_own_cell_without_the_panel() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    drain(&mut rx);

    gm(&mut world, 1, "geodisablenorth");
    let pkts = drain(&mut rx);
    assert!(
        !world.geo.check_nearest_nswe(gx, gy, 0, NSWE_NORTH),
        "the GM's own cell is the default target"
    );
    assert!(
        pkts.iter()
            .all(|p| p[0] != server_packets::opcodes::SHOW_BOARD),
        "no panel for the long form"
    );
    assert_eq!(count_system_messages(&pkts), 0, "and no chat line");

    gm(&mut world, 1, &format!("geodisableeast {} {gy}", gx + 5));
    assert!(
        !world.geo.check_nearest_nswe(gx + 5, gy, 0, geo::NSWE_EAST),
        "explicit coordinates are honoured"
    );
}

#[test]
fn geosave_writes_the_edited_region() {
    let (mut world, mut rx, (gx, gy)) = geo_world(0);
    let dir = std::env::temp_dir().join(format!("l2r-geosave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    world.geoedit_path = dir.to_string_lossy().to_string();
    drain(&mut rx);

    gm(&mut world, 1, "geodisablenorth");
    drain(&mut rx);
    gm(&mut world, 1, "geosave");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| contains_utf16(p, "Saved region 20_18 at 20_18.l2j")),
        "Java's success line names the tile and file"
    );

    let written =
        geo::region::Region::load(&dir.join("20_18.l2j")).expect("the exported region reloads");
    let (local_x, local_y) = (gx % 2048, gy % 2048);
    assert!(
        !written.check_nearest_nswe(local_x, local_y, 0, NSWE_NORTH),
        "the edit survived the round trip through the file"
    );
    assert!(
        written.check_nearest_nswe(local_x, local_y + 1, 0, NSWE_ALL),
        "the neighbouring cell is untouched"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn path_find(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<Vec<u8>> {
    gm(world, 1, "path_find");
    drain(rx)
}

fn carries_text(pkts: &[Vec<u8>], text: &str) -> bool {
    pkts.iter().any(|p| contains_utf16(p, text))
}

#[test]
fn path_find_reports_route_target_and_config() {
    let (mut world, mut rx, _) = geo_world(0);
    drain(&mut rx);

    let answer = path_find(&mut world, &mut rx);
    assert!(
        carries_text(&answer, "No Target!"),
        "Java refuses without a target"
    );

    let _victim = ingame_player(&mut world, 2, 7971, 500, 100, 0);
    world.objects.add_components(&7970, TargetRef(Some(7971)));
    let answer = path_find(&mut world, &mut rx);
    assert!(
        carries_text(&answer, "x:"),
        "each node of the route is printed"
    );
    assert!(
        !carries_text(&answer, "No Route!"),
        "a clear walk finds a route"
    );

    world.path_finding = 0;
    let answer = path_find(&mut world, &mut rx);
    assert!(
        carries_text(&answer, "PathFinding is disabled."),
        "Config.PATHFINDING < 1 short-circuits"
    );
}

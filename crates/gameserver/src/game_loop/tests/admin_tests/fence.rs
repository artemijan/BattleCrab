//! `admin/fence.rs` and `space/fences.rs` — `AdminFence` and the fences it
//! places.

use super::*;

use crate::model::components::space::Position;
use crate::network::server_packets::opcodes;

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

/// The `(object id, client state)` of every `ExColosseumFenceInfo`.
fn fence_infos(pkts: &[Vec<u8>]) -> Vec<(i32, i32)> {
    pkts.iter()
        .filter(|p| {
            p.len() >= 31
                && p[0] == opcodes::EX
                && i16::from_le_bytes([p[1], p[2]]) == opcodes::EX_COLOSSEUM_FENCE_INFO
        })
        .map(|p| {
            (
                i32::from_le_bytes(p[3..7].try_into().unwrap()),
                i32::from_le_bytes(p[7..11].try_into().unwrap()),
            )
        })
        .collect()
}

fn deleted(pkts: &[Vec<u8>]) -> Vec<i32> {
    pkts.iter()
        .filter(|p| p[0] == opcodes::DELETE_OBJECT)
        .map(|p| i32::from_le_bytes(p[1..5].try_into().unwrap()))
        .collect()
}

fn fence_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut rx = ingame_player_access(&mut world, 1, 7990, 100);
    {
        let pos = world.objects.get_component_mut::<Position>(&7990).unwrap();
        (pos.x, pos.y, pos.z) = (1000, 1000, 0);
    }
    drain(&mut rx);
    (world, rx)
}

/// **`//addfence` checks like Java and draws one copy per height.**
#[test]
fn addfence_checks_and_draws_each_height() {
    let (mut world, mut rx) = fence_world();
    for cmd in [
        "addfence",
        "addfence 10 10 x",
        "addfence 0 10 1",
        "addfence 10 10 4",
    ] {
        on_packet(&mut world, 1, build_admin(cmd));
    }
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "Format must be: //addfence <width> <length> <height>",
            "Format must be: //addfence <width> <length> <height>",
            "Width and length values must be positive numbers.",
            "The range for height can only be 1-3.",
        ]
    );
    assert!(world.fences.is_empty());

    on_packet(&mut world, 1, build_admin("addfence 200 100 3"));
    let pkts = drain(&mut rx);
    assert_eq!(texts(&pkts), vec!["Fence added successfully."]);
    let id = *world.fences.iter().next().expect("listed");
    let infos = fence_infos(&pkts);
    assert_eq!(infos.len(), 3, "the fence and its two height copies");
    assert_eq!(infos[0], (id, 2), "drawn closed");
    // Closed blocks the line through it.
    assert!(!world.geo.can_see_target(1000, 800, 0, 1000, 1200, 0));
}

/// **`//setfencestate` names the fence, or says why not**, and an open fence
/// stops blocking.
#[test]
fn setfencestate_follows_java() {
    let (mut world, mut rx) = fence_world();
    on_packet(&mut world, 1, build_admin("addfence 200 100 1"));
    let id = *world.fences.iter().next().unwrap();
    drain(&mut rx);
    for cmd in [
        "setfencestate".to_string(),
        format!("setfencestate {id} 4"),
        "setfencestate 5 1".to_string(),
        format!("setfencestate {id} 1"),
    ] {
        on_packet(&mut world, 1, build_admin(&cmd));
    }
    let pkts = drain(&mut rx);
    assert_eq!(
        texts(&pkts),
        vec![
            "Format mustr be: //setfencestate <fenceObjectId> <fenceState>".to_string(),
            "Specified FenceType is out of range. Only 0-3 are permitted.".to_string(),
            "Target is not a fence.".to_string(),
            format!("Fence null[{id}]'s state has been changed to OPENED"),
        ]
    );
    assert_eq!(fence_infos(&pkts), vec![(id, 1)], "redrawn open");
    assert!(world.geo.can_see_target(1000, 800, 0, 1000, 1200, 0));
}

/// **`//removefence` deletes every drawing and always shows the list**;
/// `//listfence` throws on a bad page.
#[test]
fn removefence_and_listfence_follow_java() {
    let (mut world, mut rx) = fence_world();
    on_packet(&mut world, 1, build_admin("addfence 200 100 2"));
    let id = *world.fences.iter().next().unwrap();
    drain(&mut rx);

    on_packet(&mut world, 1, build_admin("listfence"));
    let html = last_admin_html(&drain(&mut rx)).expect("fences.htm");
    assert!(html.contains("Fence List"));
    assert!(
        html.contains(&format!("<tr><td>{id}</td>")),
        "no name: the id"
    );
    assert!(html.contains(&format!("bypass -h admin_setfencestate {id} 2")));
    assert!(!html.contains("%pages%"));

    on_packet(&mut world, 1, build_admin("listfence x"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "Exception during execution of  'admin_listfence x': java.lang.NumberFormatException: For input string: \"x\""
        ]
    );

    on_packet(&mut world, 1, build_admin("removefence 5"));
    let pkts = drain(&mut rx);
    assert_eq!(texts(&pkts), vec!["Target is not a fence."]);
    assert!(last_admin_html(&pkts).is_some());

    on_packet(&mut world, 1, build_admin(&format!("removefence {id}")));
    let pkts = drain(&mut rx);
    assert_eq!(texts(&pkts), vec!["Fence removed successfully."]);
    assert_eq!(
        deleted(&pkts),
        vec![id + 1, id],
        "the height copy, then the fence"
    );
    assert!(last_admin_html(&pkts).is_some_and(|h| !h.contains("admin_gofence")));
    assert!(world.fences.is_empty());
    assert!(world.geo.fences.is_empty());

    on_packet(&mut world, 1, build_admin("removefence"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Invalid object ID or target was not found."]
    );
}

/// **`//gofence` goes to any object**, and says nothing for a missing one.
#[test]
fn gofence_goes_to_any_object() {
    let (mut world, mut rx) = fence_world();
    let _other = ingame_player_access(&mut world, 2, 7991, 0);
    {
        let pos = world.objects.get_component_mut::<Position>(&7991).unwrap();
        (pos.x, pos.y, pos.z) = (5000, 6000, 0);
    }
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin("gofence 7991"));
    let pos = *world.objects.get_component::<Position>(&7990).unwrap();
    assert_eq!((pos.x, pos.y), (5000, 6000));
    on_packet(&mut world, 1, build_admin("gofence 4"));
    on_packet(&mut world, 1, build_admin("gofence x"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Invalid object ID or target was not found."]
    );
}

/// **The boot spawn places `FenceData.xml`'s demo fence**, named, three high.
#[test]
fn boot_spawns_the_demo_fence() {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    crate::game_loop::space::fences::spawn_at_boot(&mut world);
    let id = *world.fences.iter().next().expect("one fence");
    let f = world
        .objects
        .get_component::<crate::model::fence::Fence>(&id)
        .unwrap();
    assert_eq!(f.name.as_deref(), Some("demo"));
    assert_eq!(f.height_ids.len(), 2);
    assert!(
        !world
            .geo
            .can_see_target(-114552, -251500, -2992, -114552, -251000, -2992)
    );
}

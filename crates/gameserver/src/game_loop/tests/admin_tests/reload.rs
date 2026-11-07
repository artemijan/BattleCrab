//! `admin/reload.rs` — `AdminReload`.

use super::*;

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

const WARNING: &str = "WARNING: There are several known issues regarding this feature. Reloading server data during runtime is STRONGLY NOT RECOMMENDED for live servers, just for developing environments.";

fn reload_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut rx = ingame_player_access(&mut world, 1, 7990, 100);
    drain(&mut rx);
    (world, rx)
}

/// `//reload` asks first (`confirmDlg`); answer yes.
fn reload(world: &mut World, args: &str) {
    on_packet(world, 1, build_admin(&format!("reload {args}")));
    on_packet(
        world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
}

/// **The menu pages through `RELOAD_COMMANDS` 16 at a time.**
#[test]
fn reload_menu_pages_like_java() {
    let (mut world, mut rx) = reload_world();
    on_packet(&mut world, 1, build_admin("reload_menu"));
    let html = last_admin_html(&drain(&mut rx)).expect("reload.htm");
    assert!(html.contains("action=\"bypass admin_reload access\""));
    assert!(html.contains("Page 1 / 7"));
    assert!(html.contains("<button value=\"◄ Prev\" action=\"\""));

    on_packet(&mut world, 1, build_admin("reload_menu_page 6"));
    let html = last_admin_html(&drain(&mut rx)).expect("reload.htm");
    assert!(html.contains("admin_reload zone"));
    assert!(
        !html.contains("<td></td></tr>"),
        "98 commands: the last page is two, no padding"
    );
    assert!(html.contains("<button value=\"Next ►\" action=\"\""));

    on_packet(&mut world, 1, build_admin("reload_menu_page x"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "Exception during execution of  'admin_reload_menu_page x': java.lang.NumberFormatException: For input string: \"x\""
        ]
    );
}

/// **A reload tells the GMs and warns; an unknown type is the usage only.**
#[test]
fn reload_types_answer_like_java() {
    let (mut world, mut rx) = reload_world();
    reload(&mut world, "cubic");
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "P7990: Reloaded Cubic data.".to_string(),
            WARNING.to_string()
        ]
    );
    reload(&mut world, "beautyshop");
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "P7990: Reloaded Beauty Shop data.".to_string(),
            WARNING.to_string()
        ]
    );
    reload(&mut world, "nope");
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Usage: //reload <type> [parameters]"]
    );
    reload(&mut world, "html nope/none.htm");
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "File or Directory does not exist.".to_string(),
            WARNING.to_string()
        ]
    );
    reload(&mut world, "quest 99999999999");
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "Exception during execution of  'admin_reload quest 99999999999': java.lang.NumberFormatException: For input string: \"99999999999\""
        ]
    );
    reload(&mut world, "quest Nope");
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "P7990: Reloaded Quest Name:Nope.".to_string(),
            WARNING.to_string()
        ]
    );
}

/// **`//reload fence` takes every fence down and puts the datapack's back.**
#[test]
fn reload_fence_replaces_every_fence() {
    let (mut world, mut rx) = reload_world();
    crate::game_loop::space::fences::spawn_at_boot(&mut world);
    on_packet(&mut world, 1, build_admin("addfence 200 100 1"));
    assert_eq!(world.fences.len(), 2, "the demo fence and the GM's");
    drain(&mut rx);
    reload(&mut world, "fence");
    assert_eq!(world.fences.len(), 1, "only the datapack's comes back");
    let id = *world.fences.iter().next().unwrap();
    assert_eq!(
        world
            .objects
            .get_component::<crate::model::fence::Fence>(&id)
            .and_then(|f| f.name.clone())
            .as_deref(),
        Some("demo")
    );
}

/// **`crest`, `cw` and `instance` reload through the DB thread**, and the
/// answers replace the tables.
#[test]
fn table_reloads_go_through_the_db() {
    let (mut world, _tx, mut db_rx, _link) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut rx = ingame_player_access(&mut world, 1, 7990, 100);
    drain(&mut rx);
    drain_db(&mut db_rx);
    for kind in ["crest", "cw", "instance"] {
        reload(&mut world, kind);
    }
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, crate::db::DbCommand::ReloadCrests))
    );
    assert!(
        cmds.iter()
            .any(|c| matches!(c, crate::db::DbCommand::ReloadCursedWeapons))
    );
    assert!(
        cmds.iter()
            .any(|c| matches!(c, crate::db::DbCommand::ReloadInstanceTimes))
    );

    world.crests.insert(
        7,
        crate::model::clan::Crest {
            id: 7,
            data: vec![],
            kind: 1,
        },
    );
    handle_db_event(
        &mut world,
        crate::db::DbEvent::CrestsReloaded {
            crests: vec![crate::model::clan::Crest {
                id: 3,
                data: vec![1],
                kind: 1,
            }],
        },
    );
    assert_eq!(world.crests.keys().copied().collect::<Vec<_>>(), vec![3]);
    assert_eq!(world.next_crest_id, 4);
}

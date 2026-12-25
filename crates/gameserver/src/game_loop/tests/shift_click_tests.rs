//! `handlers/actions/shiftclick/*` beyond NPCs (round 7): a GM's shift-click on
//! a door, a ground item, a static object, a player or a summon opens that
//! kind's admin window. A non-GM's shift-click is a plain select.

use super::*;
use crate::data::door_data::DoorOpenMethod;
use crate::model::components::commerce::GroundItem;
use crate::model::components::space::Position;

const GM: i32 = 3001;
const OTHER: i32 = 3002;

fn gm_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let rx = ingame_player_access(&mut world, 1, GM, 70);
    (world, rx)
}

fn shift_click(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    oid: i32,
) -> Vec<Vec<u8>> {
    drain(rx);
    handle_action(world, 1, &action_body(oid, 1));
    drain(rx)
}

fn target_of(world: &World, oid: i32) -> Option<i32> {
    world
        .objects
        .get_component::<TargetRef>(&oid)
        .and_then(|t| t.0)
}

/// A `%token%` left in a served page would show raw in the client.
fn leftover_tokens(html: &str) -> Vec<&str> {
    html.match_indices('%')
        .filter(|(i, _)| html[i + 1..].starts_with(|c: char| c.is_ascii_alphabetic()))
        .map(|(i, _)| &html[i..(i + 20).min(html.len())])
        .collect()
}

/// `DoorShiftClick`: target the door, send `StaticObjectInfo(door, true)` —
/// targetable even though the template is not — and fill `doorinfo.htm`.
#[test]
fn gm_shift_click_on_a_door_opens_the_door_info_window() {
    let (mut world, mut rx) = gm_world();
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9001, DoorOpenMethod::None),
    );

    let out = shift_click(&mut world, &mut rx, door);

    assert_eq!(target_of(&world, GM), Some(door), "the door is targeted");
    let info = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::STATIC_OBJECT)
        .expect("StaticObjectInfo");
    assert_eq!(
        i32::from_le_bytes(info[13..17].try_into().unwrap()),
        1,
        "a GM may aim at an untargetable door"
    );
    let html = out
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("doorinfo.htm");
    assert!(html.contains("GM Door Info"), "doorinfo.htm served");
    assert!(html.contains("test_door"), "door name");
    assert!(html.contains(">9001<"), "door id");
    assert!(html.contains("98, -50, -100"), "node 1 at the floor");
    assert!(html.contains("102, 50, 100"), "node 3 at the top");
    assert!(
        html.contains("1000</td>"),
        "the HP gauge reads the door's HP"
    );
    assert!(html.contains("None"), "no residence");
    assert!(
        leftover_tokens(&html).is_empty(),
        "unsubstituted: {:?}",
        leftover_tokens(&html)
    );
}

/// A player's shift-click on a door is `onAction(player, false)`: select only.
#[test]
fn a_players_shift_click_on_a_door_only_selects_it() {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut rx = ingame_player_access(&mut world, 1, GM, 0);
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9001, DoorOpenMethod::None),
    );

    let out = shift_click(&mut world, &mut rx, door);

    assert_eq!(target_of(&world, GM), Some(door));
    assert!(
        out.iter().all(|p| decode_npc_html(p).is_none()),
        "no admin window for a player"
    );
}

/// `ItemShiftClick`: an inline page with the ids, the looter's claim and the
/// place; the GM's target is left alone.
#[test]
fn gm_shift_click_on_a_ground_item_shows_its_ids_and_owner() {
    let (mut world, mut rx) = gm_world();
    const ITEM_OID: i32 = 50001;
    world.objects.spawn(
        ITEM_OID,
        (
            GroundItem {
                object_id: ITEM_OID,
                item_id: 57,
                count: 10,
                enchant: 0,
                owner_id: OTHER,
                owner_until_tick: world.tick + 100,
                protect_owner: 0,
                protect_until_tick: 0,
                drop_time_ms: -1,
                carried: None,
            },
            Position {
                x: 10,
                y: 20,
                z: 3,
                heading: 0,
            },
        ),
    );

    let out = shift_click(&mut world, &mut rx, ITEM_OID);

    assert_eq!(target_of(&world, GM), None, "ItemShiftClick sets no target");
    assert!(
        !world.objects.has_component::<Intent>(&GM),
        "and does not walk to pick it up"
    );
    let html = out
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("item info page");
    assert!(html.contains("Item Info"));
    assert!(html.contains(&format!("Object ID: </td><td>{ITEM_OID}<")));
    assert!(html.contains("Item ID: </td><td>57<"));
    assert!(html.contains(&format!("Owner ID: </td><td>{OTHER}<")));
    assert!(html.contains("[Location] X: 10 Y: 20 Z: 3 Heading: 0"));
    assert!(html.contains("Class: </td><td>Item<"));
}

/// `StaticObjectShiftClick`: target it, send `StaticObjectInfo`, then the ids
/// and the mesh index.
#[test]
fn gm_shift_click_on_a_static_object_shows_its_mesh_index() {
    let (mut world, mut rx) = gm_world();
    const STATIC_OID: i32 = 50002;
    world.objects.spawn(
        STATIC_OID,
        (
            crate::model::static_object::StaticObj {
                object_id: STATIC_OID,
                static_id: 24220001,
                mesh: 1,
            },
            Position {
                x: 40,
                y: 2,
                z: 3,
                heading: 0,
            },
        ),
    );

    let out = shift_click(&mut world, &mut rx, STATIC_OID);

    assert_eq!(target_of(&world, GM), Some(STATIC_OID));
    assert!(has_opcode(&out, server_packets::opcodes::STATIC_OBJECT));
    let html = out
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("static object page");
    assert!(html.contains("Static Object Info"));
    assert!(html.contains("Coords X,Y,Z: </td><td>40, 2, 3<"));
    assert!(html.contains("Static Object ID: </td><td>24220001<"));
    assert!(html.contains("Mesh Index: </td><td>1<"));
}

/// `PlayerShiftClick`: target the player, then `//character_info <name>`.
#[test]
fn gm_shift_click_on_a_player_opens_character_info() {
    let (mut world, mut rx) = gm_world();
    let _other = ingame_player(&mut world, 2, OTHER, 50, 2, 3);

    let out = shift_click(&mut world, &mut rx, OTHER);

    assert_eq!(target_of(&world, GM), Some(OTHER));
    let html = out
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("charinfo.htm");
    assert!(!html.contains("My text is missing"), "charinfo.htm found");
    assert!(
        html.contains(&format!("P{OTHER}")),
        "the clicked player's panel"
    );
}

/// `SummonShiftClick`: target the summon, then `//summon_info`.
#[test]
fn gm_shift_click_on_a_summon_opens_summon_info() {
    const PANTHER: i32 = 14799;
    let (mut world, ..) = combat_test_world();
    world.data.admin = crate::data::AdminData::load_from(crate::data::DIST_GAME).into();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut t = crate::data::npc_data::default_template(PANTHER);
    t.type_name = "Servitor".into();
    t.name = "Panther".into();
    t.level = 20;
    t.base_hp_max = 400.0;
    t.base_mp_max = 200.0;
    world.data.npc_data.insert_for_test(t);
    let mut rx = ingame_player_access(&mut world, 1, GM, 70);
    let _owner = ingame_player(&mut world, 2, OTHER, 50, 2, 3);
    let summon =
        crate::game_loop::servitor::summon_servitor(&mut world, OTHER, PANTHER, 283, 0, 0, 0)
            .expect("summoned");

    let out = shift_click(&mut world, &mut rx, summon);

    assert_eq!(target_of(&world, GM), Some(summon));
    let html = out
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("petinfo.htm");
    assert!(!html.contains("My text is missing"), "petinfo.htm found");
    assert!(html.contains("Panther"), "the summon's name");
    assert!(
        html.contains(&format!("admin_character_info P{OTHER}")),
        "its owner"
    );
    assert!(
        !html.contains("NPC Info"),
        "a summon is not served the NPC window"
    );
}

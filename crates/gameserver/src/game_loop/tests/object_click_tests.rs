//! `Action` on doors, ground items and static objects: `DoorClick`/
//! `DoorShiftClick`, `ItemClick`/`ItemShiftClick`,
//! `StaticObjectClick`/`StaticObjectShiftClick`.

use super::*;
use crate::data::door_data::DoorOpenMethod;
use crate::model::PlayerIntent;
use crate::model::components::combat::Intent;
use crate::network::server_packets::sm_ids;

const ME: i32 = 3101;
const CLAN: i32 = 700;
const HALL_DOOR: i32 = 9101;

fn click(world: &mut World, target: i32) {
    handle_action(world, 1, &action_body(target, 0));
}

fn shift_click(world: &mut World, target: i32) {
    handle_action(world, 1, &action_body(target, 1));
}

fn target_of(world: &World) -> Option<i32> {
    world.objects.get_component::<TargetRef>(&ME).unwrap().0
}

fn intent(world: &World) -> Option<PlayerIntent> {
    world.objects.get_component::<Intent>(&ME).map(|i| i.0)
}

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p[0] == opcode).count()
}

fn confirm_id(pkts: &[Vec<u8>]) -> Option<i32> {
    pkts.iter()
        .find(|p| p[0] == server_packets::opcodes::CONFIRM_DLG)
        .map(|p| i32::from_le_bytes(p[1..5].try_into().unwrap()))
}

/// A targetable clan-hall door at x=100 owned by `CLAN`, and `ME` in that
/// clan at `x`.
fn hall_world(x: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = test_world();
    let door = crate::model::door::spawn_door_for_test(
        &mut world,
        test_door(HALL_DOOR, DoorOpenMethod::None),
    );
    let mut h = hall(187, CLAN, (0, 0, 0));
    h.doors = vec![HALL_DOOR];
    world.clan_halls.insert(187, h);
    let rx = ingame_player(&mut world, 1, ME, x, 0, -100);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .clan_id = CLAN;
    (world, rx, door)
}

/// The owning clan's second click asks to open the gate; "yes" opens it.
/// A closed door asks 1140, an open one 1141.
#[test]
fn a_clan_hall_owner_opens_and_closes_the_gate() {
    let (mut world, mut rx, door) = hall_world(0);
    click(&mut world, door);
    drain(&mut rx);
    click(&mut world, door);
    let pkts = drain(&mut rx);
    assert_eq!(confirm_id(&pkts), Some(1140));
    assert_eq!(count(&pkts, server_packets::opcodes::ACTION_FAIL), 1);

    on_packet(
        &mut world,
        1,
        [vec![cop::DLG_ANSWER], dlg_answer_body(1140, 1, 0)].concat(),
    );
    assert!(world.geo.doors.is_open(HALL_DOOR));
    assert!(
        !world
            .objects
            .has_component::<crate::model::components::player::DoorRequest>(&ME)
    );

    drain(&mut rx);
    click(&mut world, door);
    assert_eq!(confirm_id(&drain(&mut rx)), Some(1141));
    on_packet(
        &mut world,
        1,
        [vec![cop::DLG_ANSWER], dlg_answer_body(1141, 0, 0)].concat(),
    );
    assert!(world.geo.doors.is_open(HALL_DOOR), "a no keeps it open");
}

/// A stranger's click only selects; a far owner walks over first and is
/// asked on arrival.
#[test]
fn a_far_owner_walks_to_the_gate() {
    let (mut world, mut rx, door) = hall_world(-600);
    click(&mut world, door);
    click(&mut world, door);
    assert_eq!(
        intent(&world),
        Some(PlayerIntent::Interact {
            target_object_id: door
        })
    );
    drain(&mut rx);
    advance_world(&mut world, 300);
    assert_eq!(confirm_id(&drain(&mut rx)), Some(1140));

    let (mut world, mut rx, door) = hall_world(0);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .clan_id = 0;
    click(&mut world, door);
    click(&mut world, door);
    assert_eq!(confirm_id(&drain(&mut rx)), None);
    assert_eq!(target_of(&world), Some(door));
}

/// A door template that is not targetable refuses everyone but a GM, and a
/// GM's shift-click selects it and opens `doorinfo.htm` after a targetable
/// `StaticObjectInfo`.
#[test]
fn a_gm_shift_click_on_a_door() {
    let (mut world, ..) = admin_world();
    let mut t = test_door(HALL_DOOR, DoorOpenMethod::None);
    t.targetable = false;
    let door = crate::model::door::spawn_door_for_test(&mut world, t);
    let _p = ingame_player_access(&mut world, 2, ME + 1, 0);
    handle_action(&mut world, 2, &action_body(door, 0));
    assert_eq!(
        world
            .objects
            .get_component::<TargetRef>(&(ME + 1))
            .unwrap()
            .0,
        None,
        "not targetable"
    );

    let mut rx = ingame_player_access(&mut world, 1, ME, 100);
    drain(&mut rx);
    shift_click(&mut world, door);
    assert_eq!(target_of(&world), Some(door));
    let pkts = drain(&mut rx);
    let info = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::STATIC_OBJECT)
        .expect("StaticObjectInfo");
    assert_eq!(
        i32::from_le_bytes(info[13..17].try_into().unwrap()),
        1,
        "targetable for the GM"
    );
    assert_eq!(count(&pkts, server_packets::opcodes::NPC_HTML_MESSAGE), 1);
}

fn ground_item(world: &mut World) -> i32 {
    crate::game_loop::items::ground_items::spawn_ground_item(
        world,
        57,
        5,
        0,
        100,
        0,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    )
}

/// A GM's shift-click on a ground item shows its info and neither selects
/// nor picks it up; anyone else's shift-click picks it up like a click.
#[test]
fn a_shift_click_on_a_ground_item() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, ME, 100);
    let item = ground_item(&mut world);
    drain(&mut rx);
    shift_click(&mut world, item);
    assert_eq!(
        count(&drain(&mut rx), server_packets::opcodes::NPC_HTML_MESSAGE),
        1
    );
    assert_eq!(target_of(&world), None);
    assert_eq!(intent(&world), None);

    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let item = ground_item(&mut world);
    shift_click(&mut world, item);
    assert!(matches!(intent(&world), Some(PlayerIntent::PickUp { .. })));
}

fn static_world(kind: i32, x: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = test_world();
    world.data.static_object_data.objects.push(
        crate::data::static_object_data::StaticObjectTemplate {
            id: 17250001,
            name: "town_map".into(),
            kind,
            x: 100,
            y: 0,
            z: 0,
            texture: "town_map_talking_t00".into(),
            map_x: 365,
            map_y: 152,
        },
    );
    crate::model::static_object::spawn_static_objects(&mut world);
    let oid = world.next_npc_object_id - 1;
    let rx = ingame_player(&mut world, 1, ME, x, 0, 0);
    (world, rx, oid)
}

/// The second click on a town map in reach shows the map; a signboard opens
/// its page; out of reach the player walks over, and arriving shows nothing.
#[test]
fn a_town_map_and_a_signboard() {
    let (mut world, mut rx, map) = static_world(0, 0);
    click(&mut world, map);
    assert_eq!(target_of(&world), Some(map));
    drain(&mut rx);
    click(&mut world, map);
    let pkts = drain(&mut rx);
    let town = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::SHOW_TOWN_MAP)
        .expect("ShowTownMap");
    assert_eq!(&town[town.len() - 8..town.len() - 4], &365i32.to_le_bytes());

    let (mut world, mut rx, sign) = static_world(2, 0);
    click(&mut world, sign);
    drain(&mut rx);
    click(&mut world, sign);
    assert_eq!(
        count(&drain(&mut rx), server_packets::opcodes::NPC_HTML_MESSAGE),
        1
    );

    let (mut world, mut rx, map) = static_world(0, -600);
    click(&mut world, map);
    click(&mut world, map);
    assert_eq!(
        intent(&world),
        Some(PlayerIntent::Interact {
            target_object_id: map
        })
    );
    drain(&mut rx);
    advance_world(&mut world, 300);
    assert_eq!(
        count(&drain(&mut rx), server_packets::opcodes::SHOW_TOWN_MAP),
        0
    );
    assert_eq!(intent(&world), None);
}

/// A GM's shift-click on a static object selects it and opens its info page.
#[test]
fn a_gm_shift_click_on_a_static_object() {
    let (mut world, ..) = admin_world();
    world.data.static_object_data.objects.push(
        crate::data::static_object_data::StaticObjectTemplate {
            id: 17250001,
            name: "town_map".into(),
            kind: 0,
            x: 100,
            y: 0,
            z: 0,
            texture: "none".into(),
            map_x: 0,
            map_y: 0,
        },
    );
    crate::model::static_object::spawn_static_objects(&mut world);
    let map = world.next_npc_object_id - 1;
    let mut rx = ingame_player_access(&mut world, 1, ME, 100);
    drain(&mut rx);
    shift_click(&mut world, map);
    assert_eq!(target_of(&world), Some(map));
    let pkts = drain(&mut rx);
    assert_eq!(count(&pkts, server_packets::opcodes::STATIC_OBJECT), 1);
    assert_eq!(count(&pkts, server_packets::opcodes::NPC_HTML_MESSAGE), 1);
    assert!(!has_sm(
        &pkts,
        sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_CHANGE_MERCENARY_POSITIONS
    ));
}

/// `useSit` on a targeted throne within 150 sends `ChairSit` (to the player
/// and again in the broadcast, which includes the player) and sits down;
/// out of reach it is the ordinary sit.
#[test]
fn sitting_on_a_targeted_throne() {
    use crate::game_loop::character::sit_stand;
    let chair_sit = server_packets::chair_sit(ME, 17250001);

    let (mut world, mut rx, throne) = static_world(1, 0);
    click(&mut world, throne);
    assert_eq!(target_of(&world), Some(throne));
    drain(&mut rx);
    sit_stand::handle_sit_stand(&mut world, ME);
    let pkts = drain(&mut rx);
    assert_eq!(pkts.iter().filter(|p| **p == chair_sit).count(), 2);
    assert!(sit_stand::is_sitting(&world, ME));

    let (mut world, mut rx, throne) = static_world(1, -600);
    click(&mut world, throne);
    drain(&mut rx);
    sit_stand::handle_sit_stand(&mut world, ME);
    let pkts = drain(&mut rx);
    assert_eq!(count(&pkts, server_packets::opcodes::CHAIR_SIT), 0);
    assert!(sit_stand::is_sitting(&world, ME));
}

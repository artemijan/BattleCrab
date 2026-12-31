use super::*;
use crate::game_loop::character::inventory;

use crate::game_loop::space::observation;
use data::model::components::player::Observing;

const TOWER_ID: i32 = 31031;
const TOWER_OID: i32 = 5301;
const PLAYER: i32 = 9801;
const CID: u32 = 1;
const COLISEUM_A: (i32, i32, i32) = (148_416, 46724, -3000);
const SEAT_COST: i64 = 80;

fn tower_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4900_0000..0x4900_0200;
    let mut t = data::npc_data::default_template(TOWER_ID);
    t.type_name = "BroadcastingTower".into();
    t.name = "Broadcasting Tower".into();
    world.data.npc_data.insert_for_test(t);
    add_test_npc(
        &mut world,
        TOWER_OID,
        TOWER_ID,
        "BroadcastingTower",
        70,
        0,
        0,
        0,
    );
    let rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    (world, rx)
}

fn observe(world: &mut World, param: &str) {
    bypass(world, CID, &format!("npc_{TOWER_OID}_observe {param}"));
}

#[test]
fn a_tower_seat_is_bought_entered_and_left() {
    let (mut world, mut rx) = tower_world();
    inventory::add_inventory_item(&mut world, PLAYER, 57, 1000).unwrap();
    let home = at(&world, PLAYER);
    drain(&mut rx);

    observe(&mut world, "18");

    assert_eq!(
        adena_of(&world, PLAYER),
        1000 - SEAT_COST,
        "the seat is paid for"
    );
    assert!(
        world.objects.has_component::<Observing>(&PLAYER),
        "and the viewer is observing"
    );
    // Z is compared loosely because a teleport snaps the arrival to the geodata
    // surface.
    let seat = at(&world, PLAYER);
    assert_eq!((seat.0, seat.1), (COLISEUM_A.0, COLISEUM_A.1), "the seat");
    assert!(
        (seat.2 - COLISEUM_A.2).abs() <= 32,
        "and at its height, geo-snapped: {seat:?}"
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::OBSERVER_START),
        "the client is told to enter free-look"
    );

    observation::handle_observer_return(&mut world, CID, PLAYER);

    assert!(
        !world.objects.has_component::<Observing>(&PLAYER),
        "no longer observing"
    );
    let back = at(&world, PLAYER);
    assert_eq!(
        (back.0, back.1),
        (home.0, home.1),
        "back where they started"
    );
    assert!(
        (back.2 - home.2).abs() <= 32,
        "at the same height: {back:?}"
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::OBSERVER_END),
        "with the matching packet"
    );
}

#[test]
fn a_seat_that_cannot_be_paid_for_is_not_entered() {
    let (mut world, mut rx) = tower_world();
    inventory::add_inventory_item(&mut world, PLAYER, 57, SEAT_COST - 1).unwrap();
    let home = at(&world, PLAYER);
    drain(&mut rx);

    observe(&mut world, "18");

    assert!(!world.objects.has_component::<Observing>(&PLAYER));
    assert_eq!(at(&world, PLAYER), home, "nobody moved");
    assert_eq!(
        adena_of(&world, PLAYER),
        SEAT_COST - 1,
        "and nothing was taken"
    );
}

#[test]
fn a_player_with_a_summon_is_refused() {
    let (mut world, mut rx) = tower_world();
    inventory::add_inventory_item(&mut world, PLAYER, 57, 1000).unwrap();
    register_npc_kind(&mut world, 14799, "Servitor");
    crate::game_loop::servitor::summon_servitor(&mut world, PLAYER, 14799, 283, 0, 0, 0).unwrap();
    drain(&mut rx);

    observe(&mut world, "18");

    assert!(
        !world.objects.has_component::<Observing>(&PLAYER),
        "refused while a summon is out"
    );
    assert_eq!(adena_of(&world, PLAYER), 1000, "and nothing was charged");
}

#[test]
fn a_bad_index_or_a_non_tower_buys_nothing() {
    let (mut world, _rx) = tower_world();
    inventory::add_inventory_item(&mut world, PLAYER, 57, 1000).unwrap();

    observe(&mut world, "99");
    assert!(
        !world.objects.has_component::<Observing>(&PLAYER),
        "no row 99"
    );
    observe(&mut world, "not-a-number");
    assert!(
        !world.objects.has_component::<Observing>(&PLAYER),
        "no index"
    );
    assert_eq!(adena_of(&world, PLAYER), 1000);

    let other = TOWER_OID + 1;
    add_test_npc(&mut world, other, 30001, "Merchant", 70, 0, 0, 0);
    bypass(&mut world, CID, &format!("npc_{other}_observe 18"));
    assert!(
        !world.objects.has_component::<Observing>(&PLAYER),
        "only a BroadcastingTower sells seats"
    );
    assert_eq!(adena_of(&world, PLAYER), 1000);
}

#[test]
fn a_spectator_cannot_click_anything() {
    let (mut world, mut rx) = tower_world();
    inventory::add_inventory_item(&mut world, PLAYER, 57, 1000).unwrap();
    observe(&mut world, "18");
    assert!(world.objects.has_component::<Observing>(&PLAYER));
    let seat = at(&world, PLAYER);
    let neighbour = TOWER_OID + 5;
    add_test_npc(
        &mut world,
        neighbour,
        30001,
        "Merchant",
        70,
        seat.0 + 20,
        seat.1,
        seat.2,
    );
    drain(&mut rx);

    handle_action(&mut world, CID, &action_body(neighbour, 0));
    assert!(
        world
            .objects
            .get_component::<TargetRef>(&PLAYER)
            .and_then(|t| t.0)
            .is_none(),
        "a spectator's click selects nothing"
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| sysmsg_id(p)
                == Some(network::server_packets::sm_ids::OBSERVERS_CANNOT_PARTICIPATE)),
        "and is told \"Observers cannot participate.\""
    );

    observation::handle_observer_return(&mut world, CID, PLAYER);
    crate::game_loop::death::teleport_player(&mut world, PLAYER, seat.0, seat.1, seat.2);
    handle_action(&mut world, CID, &action_body(neighbour, 0));
    assert_eq!(
        world
            .objects
            .get_component::<TargetRef>(&PLAYER)
            .and_then(|t| t.0),
        Some(neighbour),
        "the same click works when not observing"
    );
}

//! Cruma Tower's floor chain (`data/teleporters/others/CrumaTower.xml`), as
//! the Essence dist ships it.
//!
//! Carsus (30483) at the tower entrance serves the 2nd (index 0) and 3rd
//! (index 1) basement floors. The 1st floor is not his to give: his page
//! points at Ivory Tower Wizard Ian (30486), the sole holder of that
//! destination, on the 2nd floor. Rombel (30487) runs the 3rd floor back up to
//! the 2nd.
//!
//! The html buttons address destinations by list index, so these tests walk
//! the real page end to end.

use super::*;
use crate::data::spawn_data::NpcSpawnDef;

const DIST: &str = crate::data::DIST_GAME;

const CARSUS_ID: i32 = 30483;
const IAN_ID: i32 = 30486;
const ROMBEL_ID: i32 = 30487;
const IAN_OID: i32 = NPC_OID + 1;
const CARSUS_OID: i32 = NPC_OID + 2;

/// 1st basement floor — Ian's only destination.
const FIRST_FLOOR: (i32, i32, i32) = (17616, 115436, -6584);
/// The 2nd floor as Rombel's only destination.
const SECOND_FLOOR: (i32, i32, i32) = (17708, 108308, -9056);
/// The 3rd floor, Carsus' second entrance destination.
const THIRD_FLOOR: (i32, i32, i32) = (17726, 114838, -11696);
/// The 2nd floor as Carsus' first entrance destination.
const ENTRANCE_SECOND_FLOOR: (i32, i32, i32) = (17664, 108288, -9056);

/// `teleporter_world` + the real dist html root and teleport lists, with Ian
/// and Carsus spawned alongside the fixture gatekeeper.
fn cruma_world(adena: i64) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, mut rx) = teleporter_world(adena);
    world.data.root = DIST.to_string();
    world.data.teleporters = crate::data::teleporter_data::TeleporterData::load_from(DIST);
    add_test_npc(&mut world, IAN_OID, IAN_ID, "Teleporter", 70, 100, 0, 0);
    add_test_npc(
        &mut world,
        CARSUS_OID,
        CARSUS_ID,
        "Teleporter",
        70,
        110,
        0,
        0,
    );
    drain(&mut rx);
    (world, rx)
}

/// Talking to Ian serves his own page (not the "text is missing" stub) with a
/// working 1st-floor button, and pressing it puts the player on the 1st
/// basement floor free of charge — the `OTHER` list carries no fee.
#[test]
fn ian_talk_and_teleport_reach_the_first_basement_floor() {
    let (mut world, mut rx) = cruma_world(1_000);

    // First click selects the target, the second one talks (Java `onAction`).
    handle_action(&mut world, 1, &action_body(IAN_OID, 0));
    drain(&mut rx);
    handle_action(&mut world, 1, &action_body(IAN_OID, 0));
    let pkts = drain(&mut rx);
    let html = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
        .expect("Ian's chat window");
    assert!(
        !contains_utf16(html, "My Text is missing"),
        "html/teleporter/30486.htm must be served"
    );
    assert!(
        contains_utf16(html, "1st floor"),
        "Ian's page offers the 1st floor"
    );
    assert!(
        contains_utf16(html, &format!("npc_{IAN_OID}_teleport OTHER 0")),
        "the button carries the OTHER-list bypass with the npc's object id"
    );

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{IAN_OID}_teleport OTHER 0")),
    );
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::TELEPORT_TO_LOCATION),
        "teleport packet sent"
    );
    let pos = world.objects.get_component::<Position>(&3001).unwrap();
    // `teleport_player` grounds z on the geodata and lifts it 5 like Java's
    // `teleToLocation`; the test world has no geo loaded, so z passes through.
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (FIRST_FLOOR.0, FIRST_FLOOR.1, FIRST_FLOOR.2 + 5)
    );
    assert_eq!(
        adena_of(&world, 3001),
        1_000,
        "the OTHER list charges no fee"
    );
}

/// The entrance list is the 2nd and 3rd floors, in that order; the 1st floor
/// is Ian's alone.
#[test]
fn the_entrance_list_is_the_second_then_third_floor() {
    let data = crate::data::teleporter_data::TeleporterData::load_from(DIST);

    let carsus = data.holder(CARSUS_ID, "OTHER").expect("Carsus OTHER list");
    let dests: Vec<_> = carsus
        .locations
        .iter()
        .map(|l| (l.x, l.y, l.z))
        .collect::<Vec<_>>();
    assert_eq!(
        dests,
        vec![ENTRANCE_SECOND_FLOOR, THIRD_FLOOR],
        "the entrance serves the 2nd and 3rd floors"
    );

    let ian = data.holder(IAN_ID, "OTHER").expect("Ian OTHER list");
    assert_eq!(
        ian.locations
            .iter()
            .map(|l| (l.x, l.y, l.z))
            .collect::<Vec<_>>(),
        vec![FIRST_FLOOR],
        "Ian is the 1st-floor elevator"
    );

    let rombel = data.holder(ROMBEL_ID, "OTHER").expect("Rombel OTHER list");
    assert_eq!(
        rombel
            .locations
            .iter()
            .map(|l| (l.x, l.y, l.z))
            .collect::<Vec<_>>(),
        vec![SECOND_FLOOR],
        "Rombel carries the 2nd floor"
    );
}

/// Carsus' page offers the 2nd and 3rd floor buttons, and the 3rd-floor one
/// (`OTHER 1`) lands on the 3rd floor.
#[test]
fn carsus_offers_the_second_and_third_floors() {
    let (mut world, mut rx) = cruma_world(1_000);

    // First click selects the target, the second one talks (Java `onAction`).
    handle_action(&mut world, 1, &action_body(CARSUS_OID, 0));
    drain(&mut rx);
    handle_action(&mut world, 1, &action_body(CARSUS_OID, 0));
    let pkts = drain(&mut rx);
    let html = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
        .expect("Carsus' chat window");
    assert!(
        !contains_utf16(html, "My Text is missing"),
        "html/teleporter/30483.htm must be served"
    );
    assert!(
        contains_utf16(html, "Dungeon: 2nd Floor") && contains_utf16(html, "Dungeon: 3rd Floor"),
        "his page offers the 2nd and 3rd floors"
    );
    assert!(
        contains_utf16(html, &format!("npc_{CARSUS_OID}_teleport OTHER 0"))
            && contains_utf16(html, &format!("npc_{CARSUS_OID}_teleport OTHER 1")),
        "one button per list index"
    );

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{CARSUS_OID}_teleport OTHER 1")),
    );
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::TELEPORT_TO_LOCATION),
        "teleport packet sent"
    );
    let pos = world.objects.get_component::<Position>(&3001).unwrap();
    // z passes through +5 like Ian's route above: no geodata in the test world.
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (THIRD_FLOOR.0, THIRD_FLOOR.1, THIRD_FLOOR.2 + 5),
        "index 1 lands on the 3rd floor"
    );
    assert_eq!(
        adena_of(&world, 3001),
        1_000,
        "the OTHER list charges no fee"
    );
}
fn get_npc(npc_id: i32) -> Option<NpcSpawnDef> {
    let data = dist::spawns();
    data.spawns
        .iter()
        .flat_map(|s| s.groups.iter())
        .flat_map(|g| g.npcs.iter())
        .find(|n| n.npc_id == npc_id)
        .cloned()
}
/// Ian is actually placed on the map — his spawn line lives in
/// `spawns/Dion/Dion.xml`, a subdirectory file, so this also guards the
/// recursive spawn walk that makes him reachable at all.
#[test]
fn ian_is_spawned_on_the_second_floor() {
    let ian = get_npc(IAN_ID).expect("Ian must be spawned");
    let loc = ian.loc.expect("fixed loc");
    assert_eq!((loc.x, loc.y, loc.z), (17722, 119749, -9068));
}

/// Rombel is actually placed on the 3rd floor.
#[test]
fn rombel_is_spawned_on_the_third_floor() {
    let rombel = get_npc(ROMBEL_ID).expect("Rombel must be spawned");
    let loc = rombel.loc.expect("fixed loc");
    assert_eq!((loc.x, loc.y, loc.z), (17811, 114750, -11680));
}

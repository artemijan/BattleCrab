//! Instance re-entry penalties (`character_instance_time`): the Training
//! Zone's stamp, the gates that read it, `/instancezone`, and the timed
//! hunting window's instanced zones.

use super::*;
use crate::data::timed_hunting_zone_data::TimedHuntingZoneData;
use crate::game_loop::character::inventory;
use crate::game_loop::client::user_commands;
use crate::game_loop::combat::death::handle_appearing;
use crate::game_loop::helpers::{instance_of, player_var};
use crate::game_loop::space::{instances, timed_hunting};
use crate::network::server_packets::{opcodes, sm_ids};

const PLAYER: i32 = 4001;
/// Inside `giran_town_peace1`.
const GIRAN: (i32, i32, i32) = (78000, 148000, -3500);
/// The Training Zone's timed hunting zone and its instance template.
const TRAINING_ZONE: i32 = 108;
const TEMPLATE: i32 = 228;

fn setup() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, db_rx, _l) = combat_test_world();
    world.data.zone_data = crate::data::zone_data::ZoneData::load_from(crate::data::DIST_GAME);
    world.data.map_region = crate::data::MapRegionData::load_from(crate::data::DIST_GAME);
    world.data.timed_hunting_zones = TimedHuntingZoneData::load_from(crate::data::DIST_GAME);
    world.data.instance_templates =
        crate::data::instance_data::InstanceData::load_from(crate::data::DIST_GAME);
    let (x, y, z) = GIRAN;
    let rx = ingame_player(&mut world, 1, PLAYER, x, y, z);
    set_level_class(&mut world, PLAYER, 80, 0);
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 1_000_000);
    zones::revalidate_zone(&mut world, PLAYER, true);
    (world, db_rx, rx)
}

fn enter_zone(world: &mut World, zone_id: i32) {
    timed_hunting::handle_enter(world, 1, &zone_id.to_le_bytes());
    handle_appearing(world, 1);
}

fn pos(world: &World) -> (i32, i32, i32) {
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    (p.x, p.y, p.z)
}

fn texts(out: &[Vec<u8>]) -> Vec<String> {
    out.iter().filter_map(|p| system_message_text(p)).collect()
}

fn i32_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

#[test]
fn the_window_enters_the_training_zone_instance() {
    let (mut world, _db, mut rx) = setup();
    drain(&mut rx);
    enter_zone(&mut world, TRAINING_ZONE);
    let inst = instance_of(&world, PLAYER);
    assert_ne!(inst, 0);
    assert_eq!(world.instances.get(inst).unwrap().template_id, TEMPLATE);
    let (x, y, _) = pos(&world);
    assert_eq!((x, y), (-49375, 17352), "the template's entrance");
    assert_eq!(inventory::adena(&world, PLAYER), 900_000);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_TIME_RESTRICT_FIELD_USER_ENTER))
    );
}

#[test]
fn destroying_the_training_zone_stamps_the_next_morning_reset() {
    let (mut world, mut db, mut rx) = setup();
    enter_zone(&mut world, TRAINING_ZONE);
    let inst = instance_of(&world, PLAYER);
    drain(&mut rx);
    drain_db(&mut db);
    let now = commons::util::now_millis();
    instances::destroy(&mut world, inst);

    // `empty="3"` with `apply="ON_FINISH"`: destroy stamps every day's 06:30.
    let time = world.instances.reenter_penalty(PLAYER, TEMPLATE).unwrap();
    assert!(time > now && time - now <= 86_400_000);
    assert_eq!(time % 86_400_000, 6 * 3_600_000 + 30 * 60_000);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::StoreInstanceTime { char_id: PLAYER, template_id: TEMPLATE, time: t }
            if *t == time
    )));
    let out = drain(&mut rx);
    let sm = out
        .iter()
        .find(|p| sysmsg_id(p) == Some(sm_ids::INSTANCE_ZONE_S1_S_ENTRY_HAS_BEEN_RESTRICTED_YOU_CAN_CHECK_THE_NEXT_POSSIBLE_ENTRY_TIME_WITH_INSTANCEZONE))
        .expect("restriction message");
    // One `InstanceName` parameter, its id a short.
    assert_eq!(&sm[3..], &[1, 10, 228, 0]);
}

#[test]
fn a_pending_penalty_stops_the_window_before_the_fee() {
    let (mut world, _db, mut rx) = setup();
    let now = commons::util::now_millis();
    world
        .instances
        .set_reenter_penalty(PLAYER, TEMPLATE, now + 60_000);
    drain(&mut rx);
    timed_hunting::handle_enter(&mut world, 1, &TRAINING_ZONE.to_le_bytes());
    assert_eq!(
        texts(&drain(&mut rx)),
        ["The training zone has not reset yet."]
    );
    assert_eq!(inventory::adena(&world, PLAYER), 1_000_000);
    assert_eq!(instance_of(&world, PLAYER), 0);

    // Straight through `enterInstance`, the `Reenter` condition names them.
    assert_eq!(
        instances::enter_instance(&mut world, PLAYER, TEMPLATE),
        None
    );
    assert!(has_sm(&drain(&mut rx), sm_ids::C1_CANNOT_ENTER_YET));
}

#[test]
fn an_expired_penalty_is_deleted_and_lets_them_in() {
    let (mut world, mut db, _rx) = setup();
    let now = commons::util::now_millis();
    world
        .instances
        .set_reenter_penalty(PLAYER, TEMPLATE, now - 1);
    enter_zone(&mut world, TRAINING_ZONE);
    assert_ne!(instance_of(&world, PLAYER), 0);
    assert_eq!(world.instances.reenter_penalty(PLAYER, TEMPLATE), None);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteInstanceTime {
            char_id: PLAYER,
            template_id: TEMPLATE
        }
    )));
}

#[test]
fn the_training_zone_refuses_a_party_member_silently() {
    let (mut world, _db, mut rx) = setup();
    let _other = ingame_player(&mut world, 2, 4002, GIRAN.0, GIRAN.1, GIRAN.2);
    put_in_party(&mut world, PLAYER, 4002);
    drain(&mut rx);
    assert_eq!(
        instances::enter_instance(&mut world, PLAYER, TEMPLATE),
        None
    );
    assert!(drain(&mut rx).iter().all(|p| sysmsg_id(p).is_none()));
}

#[test]
fn instancezone_lists_the_live_penalties_and_drops_the_expired() {
    let (mut world, mut db, mut rx) = setup();
    let now = commons::util::now_millis();
    world
        .instances
        .set_reenter_penalty(PLAYER, TEMPLATE, now + 3_600_500);
    world.instances.set_reenter_penalty(PLAYER, 136, now - 1);
    drain(&mut rx);
    user_commands::handle_bypass_user_cmd(&mut world, 1, &user_cmd_body(90));
    let p = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, opcodes::EX_INZONE_WAITING_INFO))
        .expect("ExInzoneWaiting");
    assert_eq!(p[3], 1, "shown");
    assert_eq!(i32_at(&p, 4), -1, "not inside an instance");
    assert_eq!(i32_at(&p, 8), 1);
    assert_eq!(i32_at(&p, 12), TEMPLATE);
    assert!((3599..=3600).contains(&i32_at(&p, 16)));
    assert_eq!(world.instances.reenter_penalty(PLAYER, 136), None);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteInstanceTime {
            char_id: PLAYER,
            template_id: 136
        }
    )));
}

#[test]
fn the_shared_zones_wait_for_their_managers() {
    // Kelbim's Fortress (27): nothing charged.
    let (mut world, _db, mut rx) = setup();
    set_level_class(&mut world, PLAYER, 90, 0);
    drain(&mut rx);
    enter_zone(&mut world, 27);
    assert_eq!(instance_of(&world, PLAYER), 0);
    assert_eq!(inventory::adena(&world, PLAYER), 1_000_000);
    assert_eq!(player_var(&world, PLAYER, "LAST_HUNTING_ZONE_ID"), None);
}

#[test]
fn re_entering_ironheart_finishes_it() {
    // `startEvent` on a re-entry: no duration, so the finish runs at once.
    let (mut world, _db, mut rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    set_level_class(&mut world, PLAYER, 90, 0);
    drain(&mut rx);
    enter_zone(&mut world, 35);
    let inst = instance_of(&world, PLAYER);
    assert_eq!(world.instances.get(inst).unwrap().template_id, 1032);
    assert_eq!(instances::remaining_ms(&world, inst), -1);
    instances::exit(&mut world, PLAYER);
    handle_appearing(&mut world, 1);
    enter_zone(&mut world, 35);
    assert_eq!(instance_of(&world, PLAYER), inst);
    advance_ticks(&mut world, 1);
    assert_eq!(instances::remaining_ms(&world, inst), 300_000);
}

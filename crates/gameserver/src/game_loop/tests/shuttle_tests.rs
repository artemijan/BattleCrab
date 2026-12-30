//! The lifts (`Shuttle`, `ShuttleEngine`), the fences (`Fence`, `AdminFence`)
//! and what a servitor can be ordered to use (`PetSkillData`), from
//! Salvation's Java.

use super::*;
use crate::game_loop::client::dispatch::on_packet;
use crate::game_loop::space::fences::Fence;
use crate::game_loop::space::shuttles;
use data::DIST_GAME;
use data::fence_data::FenceState;
use data::model::boat::InVehicle;
use network::client_packets::ex_opcodes as exop;

const RIDER: i32 = 3001;
const WATCHER: i32 = 3002;
/// The lift of Cruma Tower, at its entrance and in its depths.
const CRUMA: (i32, i32, i32) = (17728, 114176, -3502);
const CRUMA_DEPTHS: i32 = -11712;
const ENTRANCE_DOOR: i32 = 20210004;
const DEPTHS_DOOR: i32 = 20210005;
const INFO: i16 = 0xCB;
const GET_ON: i16 = 0xCC;
const GET_OFF: i16 = 0xCD;
const MOVE: i16 = 0xCE;

fn fixture() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = combat_test_world();
    world.data.shuttles = data::shuttle_data::ShuttleData::load_from(DIST_GAME).into();
    let doors = data::DoorData::load_from(DIST_GAME);
    for id in [ENTRANCE_DOOR, DEPTHS_DOOR] {
        let t = doors.get(id).unwrap().clone();
        let (low, high) = (t.z_min(), t.z_max());
        std::sync::Arc::get_mut(&mut world.geo)
            .unwrap()
            .doors
            .register(id, t.node_x, t.node_y, low, high, t.open_by_default);
        world.data.door_data.insert_for_test(t);
    }
    crate::game_loop::npc::doors::spawn_doors(&mut world);
    let rider = ingame_caster(&mut world, 1, RIDER, CRUMA.0 - 200, CRUMA.1);
    place(&mut world, RIDER, (CRUMA.0 - 200, CRUMA.1, -3440));
    shuttles::spawn_all(&mut world);
    let lift = *world.shuttles.last().unwrap();
    (world, rider, lift)
}

fn place(world: &mut World, oid: i32, to: (i32, i32, i32)) {
    crate::game_loop::space::position::set_position(world, oid, to);
    crate::game_loop::space::visibility::update_region(world, oid);
}

fn ex(op: u16, ints: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::EX_PACKET);
    w.write_i16(op as i16);
    for &v in ints {
        w.write_i32(v);
    }
    w.into_bytes()
}

fn get_on(world: &mut World, client: u32) {
    let body = ex(exop::REQUEST_SHUTTLE_GET_ON, &[0, -50, 10, 0]);
    on_packet(world, client, body);
}

fn aboard(world: &World, oid: i32) -> bool {
    world.objects.has_component::<InVehicle>(&oid)
}

fn ex_packets(out: &[Vec<u8>], op: i16) -> Vec<Vec<i32>> {
    out.iter()
        .filter(|p| p[0] == 0xFE && p[1..3] == op.to_le_bytes())
        .map(|p| {
            p[3..]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| i32::from_le_bytes(*b))
                .collect()
        })
        .collect()
}

fn door_open(world: &World, id: i32) -> bool {
    let oid = crate::game_loop::npc::doors::find_shared_door(world, id).unwrap();
    crate::game_loop::npc::doors::door_open_state(world, oid, id)
}

fn run_until(world: &mut World, what: &str, done: impl Fn(&World) -> bool) {
    for _ in 0..2_000 {
        if done(world) {
            return;
        }
        advance_ticks(world, 1);
    }
    panic!("never: {what}");
}

#[test]
fn the_cruma_lift_goes_down_and_takes_its_rider_along() {
    let (mut world, mut rx, lift) = fixture();
    assert_eq!(world.shuttles.len(), 3, "Magmeld's two and Cruma's");
    run_until(&mut world, "the first door", |w| !door_open(w, DEPTHS_DOOR));
    advance_ticks(&mut world, 15);
    assert!(door_open(&world, ENTRANCE_DOOR), "the entrance is open");
    let seen = drain(&mut rx);
    let infos = ex_packets(&seen, INFO);
    let info = infos
        .iter()
        .rfind(|i| i[0] == lift)
        .expect("the lift is shown");
    assert_eq!(&info[1..7], &[CRUMA.0, CRUMA.1, CRUMA.2, 0, 3, 2]);
    assert_eq!(info.len(), 7 + 2 * 12, "two landings of twelve numbers");

    get_on(&mut world, 1);
    assert!(aboard(&world, RIDER));
    assert_eq!(at(&world, RIDER), CRUMA);
    let seen = drain(&mut rx);
    assert_eq!(
        ex_packets(&seen, GET_ON),
        [vec![RIDER, lift, -50, 10, 0]],
        "F266: at the place in the lift"
    );

    run_until(&mut world, "the start", |w| {
        at(w, lift).2 < CRUMA.2 && at(w, lift).2 > CRUMA_DEPTHS
    });
    assert!(!door_open(&world, ENTRANCE_DOOR) && !door_open(&world, DEPTHS_DOOR));
    assert_eq!(at(&world, RIDER), at(&world, lift), "on the way together");
    let seen = drain(&mut rx);
    assert_eq!(
        ex_packets(&seen, MOVE),
        [vec![lift, 350, 4000, CRUMA.0, CRUMA.1, CRUMA_DEPTHS]]
    );

    run_until(&mut world, "the depths", |w| door_open(w, DEPTHS_DOOR));
    assert_eq!(at(&world, RIDER), (CRUMA.0, CRUMA.1, CRUMA_DEPTHS));
    let out = [0, 17727, 114500, -11660];
    on_packet(&mut world, 1, ex(exop::REQUEST_SHUTTLE_GET_OFF, &out));
    assert!(!aboard(&world, RIDER));
    assert_eq!(at(&world, RIDER), (17727, 114500, -11660));
    assert_eq!(ex_packets(&drain(&mut rx), GET_OFF).len(), 1);

    run_until(&mut world, "the way back", |w| door_open(w, ENTRANCE_DOOR));
    assert_eq!(at(&world, lift), CRUMA);
    assert_eq!(at(&world, RIDER).2, -11660, "they stayed below");
}

/// F266: the way off is near the lift, not wherever the client says.
#[test]
fn nobody_steps_off_a_lift_in_aden() {
    let (mut world, _rx, _) = fixture();
    get_on(&mut world, 1);
    let aden = [0, 147450, 26741, -2204];
    on_packet(&mut world, 1, ex(exop::REQUEST_SHUTTLE_GET_OFF, &aden));
    assert!(aboard(&world, RIDER));
    assert_eq!(at(&world, RIDER), CRUMA);
}

/// F266: who teleports off a lift can get on again.
#[test]
fn a_scroll_of_escape_does_not_bar_the_lift() {
    let (mut world, _rx, _) = fixture();
    get_on(&mut world, 1);
    crate::game_loop::death::teleport_player(&mut world, RIDER, 0, 0, 0);
    assert!(!aboard(&world, RIDER));
    place(&mut world, RIDER, (CRUMA.0 - 200, CRUMA.1, -3440));
    get_on(&mut world, 1);
    assert!(aboard(&world, RIDER));
}

/// F266: no falling down the shaft after a relog.
#[test]
fn logging_out_on_the_way_wakes_outside_the_next_door() {
    let (mut world, _rx, lift) = fixture();
    get_on(&mut world, 1);
    run_until(&mut world, "the start", |w| at(w, lift).2 < CRUMA.2 - 1000);
    shuttles::on_logout(&mut world, RIDER);
    assert!(!aboard(&world, RIDER));
    let (x, y, z) = at(&world, RIDER);
    assert!((x - CRUMA.0).abs() < 5, "{x}");
    assert!(y > 114410 + 50, "beyond the door: {y}");
    assert!((z - -11668).abs() < 50, "{z}");
}

/// F266: who comes by while it moves sees it move.
#[test]
fn a_lift_on_its_way_is_seen_moving() {
    let (mut world, _rx, lift) = fixture();
    run_until(&mut world, "the start", |w| at(w, lift).2 < CRUMA.2);
    let mut watcher = ingame_caster(&mut world, 2, WATCHER, 0, 0);
    drain(&mut watcher);
    place(&mut world, WATCHER, CRUMA);
    crate::game_loop::space::visibility::update_region(&mut world, WATCHER);
    let seen = drain(&mut watcher);
    assert_eq!(ex_packets(&seen, INFO).len(), 1);
    assert_eq!(ex_packets(&seen, MOVE).len(), 1);
}

// --- Fences -------------------------------------------------------------------

const FENCE_INFO: i16 = 0x03;

fn gm_says(world: &mut World, command: &str) {
    let body = [vec![cop::SEND_BYPASS_BUILD_CMD], build_cmd_body(command)].concat();
    on_packet(world, 1, body);
}

fn html(out: &[Vec<u8>]) -> String {
    out.iter()
        .rfind(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
        .and_then(|p| commons::network::PacketReader::new(&p[5..]).read_string())
        .unwrap_or_default()
}

#[test]
fn a_gms_fence_shows_bars_the_way_and_goes() {
    let (mut world, ..) = admin_world();
    world.data.root = DIST_GAME.to_string();
    let mut gm = ingame_player_access(&mut world, 1, RIDER, 100);
    place(&mut world, RIDER, (1000, 1000, 0));
    crate::game_loop::space::visibility::update_region(&mut world, RIDER);
    drain(&mut gm);

    gm_says(&mut world, "addfence 100 200 3");
    let shown = ex_packets(&drain(&mut gm), FENCE_INFO);
    assert_eq!(shown.len(), 3, "three on top of each other");
    assert_eq!(&shown[0][1..], &[2, 1000, 1000, 0, 100, 200]);
    let fence = world.fences[0];
    let barred = |w: &World| !w.geo.can_move_to_target(1000, 1000, 0, 1000, 1300, 0);
    assert!(barred(&world));
    assert!(!world.geo.can_see_target(1000, 1000, 0, 1000, 1300, 0));

    gm_says(&mut world, &format!("setfencestate {fence} 1"));
    assert!(!barred(&world), "open");
    gm_says(&mut world, &format!("setfencestate {fence} 9"));
    let state = |w: &World| w.objects.get_component::<Fence>(&fence).unwrap().state;
    assert_eq!(state(&world), FenceState::Opened, "no such state");
    gm_says(&mut world, &format!("setfencestate {fence} 3"));
    assert!(barred(&world), "unseen, but there");

    // F267: all three are forgotten on leaving, and shown again on return.
    drain(&mut gm);
    let deleted = |out: &[Vec<u8>]| {
        out.iter()
            .filter(|p| p[0] == server_packets::opcodes::DELETE_OBJECT)
            .count()
    };
    place(&mut world, RIDER, (90_000, 1000, 0));
    crate::game_loop::space::visibility::update_region(&mut world, RIDER);
    assert_eq!(deleted(&drain(&mut gm)), 3);
    place(&mut world, RIDER, (1000, 1000, 0));
    crate::game_loop::space::visibility::update_region(&mut world, RIDER);
    assert_eq!(ex_packets(&drain(&mut gm), FENCE_INFO).len(), 3);

    gm_says(&mut world, &format!("removefence {fence}"));
    assert_eq!(deleted(&drain(&mut gm)), 3);
    assert!(!barred(&world) && world.fences.is_empty());
}

/// F267: the eleventh fence has a page, and the list a link to it.
#[test]
fn the_fence_list_reaches_its_last_page() {
    let (mut world, ..) = admin_world();
    world.data.root = DIST_GAME.to_string();
    world.data.fences = data::fence_data::FenceData::load_from(DIST_GAME).into();
    crate::game_loop::space::fences::spawn_all(&mut world);
    let mut gm = ingame_player_access(&mut world, 1, RIDER, 100);
    for _ in 0..10 {
        gm_says(&mut world, "addfence 10 10 1");
    }
    drain(&mut gm);
    gm_says(&mut world, "listfence");
    let first = html(&drain(&mut gm));
    assert!(first.contains("demo["), "{first}");
    assert!(first.contains("admin_listfence 1"), "{first}");
    assert_eq!(first.matches("admin_gofence").count(), 10);
    gm_says(&mut world, "listfence 1");
    let second = html(&drain(&mut gm));
    assert_eq!(second.matches("admin_gofence").count(), 1);
}

// --- PetSkillData ---------------------------------------------------------------

/// `getAvailableLevel`: a row with a level is served at the highest one listed,
/// whatever the servitor's; a row of level 0 grows with it, a level for every
/// ten up to 70 and for every five after, and no further than the skill goes.
#[test]
fn a_servitors_orders_have_the_levels_of_pet_skill_data() {
    const SERVITOR: i32 = 500;
    const FIXED: i32 = 10;
    const GROWING: i32 = 20;
    let mut data = data::pet_skill_data::PetSkillData::default();
    for (skill, level) in [(FIXED, 3), (FIXED, 7), (FIXED, 5), (GROWING, 0)] {
        data.insert_for_test(SERVITOR, skill, level);
    }
    let level =
        |skill, servitor_level, max| data.available_level(SERVITOR, servitor_level, skill, max);
    assert_eq!(level(FIXED, 1, 99), 7, "a fixed one");

    for (servitor_level, want) in [
        (5, 1),
        (19, 1),
        (20, 2),
        (69, 6),
        (70, 7),
        (74, 7),
        (75, 8),
        (80, 9),
    ] {
        assert_eq!(level(GROWING, servitor_level, 99), want, "{servitor_level}");
    }
    assert_eq!(level(GROWING, 80, 8), 8, "no further");

    assert_eq!(level(30, 80, 99), 0, "not its own");
    assert_eq!(data.available_level(501, 80, GROWING, 99), 0, "another's");
}

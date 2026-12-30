//! Sailren — the dinosaur wave ladder.

use super::*;
use crate::game_loop::npc::bosses::sailren;

use data::model::components::combat::Immobilized;
use data::model::components::player::AdminFlags;
use data::model::components::space::Position;
use data::model::components::summons::SailrenWaveMob;

const SAILREN: i32 = 29065;
const VELOCIRAPTOR: i32 = 22218;
const PTEROSAUR: i32 = 22199;
const TREX: i32 = 22217;
const CUBIC: i32 = 32107;
/// A stand-in killer id — only used as an aggro key.
const KILLER: i32 = 500;
const STATUE_OID: i32 = NPC_OID + 90;
const MOVIE: i32 = 32110;

/// Shilen's Stone Statue beside the party's meeting point.
fn statue(world: &mut World) -> i32 {
    add_test_npc(
        world,
        STATUE_OID,
        sailren::STATUE,
        "Folk",
        1,
        26_000,
        -6_000,
        -2_000,
    );
    STATUE_OID
}

fn sailren_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    for id in [SAILREN, VELOCIRAPTOR, PTEROSAUR, TREX, CUBIC] {
        register_npc_hp(&mut world, id, "Monster", 80, 10_000.0);
    }
    (world, db, l)
}

/// The object ids of tagged wave mobs of `npc_id`.
fn tagged(world: &mut World, npc_id: i32) -> Vec<i32> {
    let mut v = Vec::new();
    world
        .objects
        .for_each_mut::<(&model::npc::Npc, &SailrenWaveMob)>(|(n, _)| {
            if n.npc_id == npc_id {
                v.push(n.object_id);
            }
        });
    v
}

#[test]
fn the_wave_climbs_from_raptors_up_to_sailren() {
    let (mut world, _db, _l) = sailren_world();
    world.sailren.in_fight = true;
    sailren::begin_fight(&mut world);
    let raptors = tagged(&mut world, VELOCIRAPTOR);
    assert_eq!(raptors.len(), 3, "three velociraptors enter");

    // The first two deaths leave raptors standing → no Pterosaur yet.
    for &r in &raptors[..2] {
        mark_dead(&mut world, r);
        sailren::on_wave_kill(&mut world, KILLER, VELOCIRAPTOR);
    }
    assert_eq!(npc_count(&mut world, PTEROSAUR), 0, "raptors remain");

    // The third clears them → the Pterosaur enters.
    mark_dead(&mut world, raptors[2]);
    sailren::on_wave_kill(&mut world, KILLER, VELOCIRAPTOR);
    assert_eq!(npc_count(&mut world, PTEROSAUR), 1, "pterosaur summoned");

    // Pterosaur → Tyrannosaurus.
    let ptero = tagged(&mut world, PTEROSAUR)[0];
    mark_dead(&mut world, ptero);
    sailren::on_wave_kill(&mut world, KILLER, PTEROSAUR);
    assert_eq!(npc_count(&mut world, TREX), 1, "trex summoned");

    // Trex falling arms Sailren's entrance (on a timer, not immediate).
    let trex = tagged(&mut world, TREX)[0];
    mark_dead(&mut world, trex);
    sailren::on_wave_kill(&mut world, KILLER, TREX);
    assert_eq!(
        npc_count(&mut world, SAILREN),
        0,
        "not until the timer fires"
    );
    sailren::handle_spawn_sailren(&mut world);
    assert_eq!(npc_count(&mut world, SAILREN), 1, "Sailren enters");
}

#[test]
fn sailren_enters_invulnerable_then_the_fight_begins() {
    let (mut world, _db, _l) = sailren_world();
    sailren::handle_spawn_sailren(&mut world);
    let sailren = tagged(&mut world, SAILREN)[0];

    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&sailren)
            .unwrap()
            .invul,
        "invulnerable during the intro"
    );
    assert!(
        world.objects.has_component::<Immobilized>(&sailren),
        "rooted during the intro"
    );

    sailren::handle_attack_enable(&mut world, sailren);
    assert!(
        !world
            .objects
            .get_component::<AdminFlags>(&sailren)
            .map(|f| f.invul)
            .unwrap_or(true),
        "vulnerable once the fight begins"
    );
    assert!(
        !world.objects.has_component::<Immobilized>(&sailren),
        "free to move once the fight begins"
    );
}

#[test]
fn felling_sailren_drops_the_exit_cube() {
    let (mut world, _db, _l) = sailren_world();
    sailren::on_wave_kill(&mut world, KILLER, SAILREN);
    assert_eq!(npc_count(&mut world, CUBIC), 1, "the teleport cube appears");
}

/// A solo player can't start the fight — Java shows `32109-01.html`.
#[test]
fn a_solo_player_cannot_start_the_fight() {
    let (mut world, _db, _l) = sailren_world();
    let _rx = ingame_player(&mut world, 1, 100, 100, 100, 0);
    assert_eq!(
        sailren::entry_refusal(&mut world, 100),
        Some("32109-01.html"),
        "no party, no fight"
    );
}

/// Admitting a party teleports the leader's nearby members to the nest, and
/// the three Velociraptors enter a minute later.
#[test]
fn admitting_a_party_teleports_members_and_arms_the_wave() {
    let (mut world, _db, _l) = sailren_world();
    let _a = ingame_player(&mut world, 1, 100, 26_000, -6_000, -2_000);
    let _b = ingame_player(&mut world, 2, 200, 26_050, -6_000, -2_000);
    make_party(&mut world, &[100, 200], LootRule::FindersKeepers);

    let statue = statue(&mut world);
    sailren::enter_party(&mut world, 100, statue);

    let pos = world.objects.get_component::<Position>(&200).unwrap();
    assert_eq!(
        (pos.x, pos.y),
        (27549, -6638),
        "the member is teleported in"
    );
    advance_ticks(&mut world, 599);
    assert_eq!(npc_count(&mut world, VELOCIRAPTOR), 0, "not before 60 s");
    advance_ticks(&mut world, 1);
    assert_eq!(tagged(&mut world, VELOCIRAPTOR).len(), 3, "the first wave");
}

/// While a party is inside, a second one is told the fight is on, even
/// before the first wave (Java's IN_FIGHT is set at the entry).
#[test]
fn a_second_party_is_refused_before_the_first_wave() {
    let (mut world, _db, _l) = sailren_world();
    let _a = ingame_player(&mut world, 1, 100, 26_000, -6_000, -2_000);
    let _b = ingame_player(&mut world, 2, 200, 26_050, -6_000, -2_000);
    let _c = ingame_player(&mut world, 3, 300, 26_100, -6_000, -2_000);
    let _d = ingame_player(&mut world, 4, 400, 26_150, -6_000, -2_000);
    make_party(&mut world, &[100, 200], LootRule::FindersKeepers);
    make_party(&mut world, &[300, 400], LootRule::FindersKeepers);
    give_item(&mut world, 300, 700_004, 8784, 1);
    assert_eq!(
        sailren::entry_refusal(&mut world, 300),
        None,
        "with its Gazkh the second party could go in"
    );

    let statue = statue(&mut world);
    sailren::enter_party(&mut world, 100, statue);
    assert_eq!(npc_count(&mut world, VELOCIRAPTOR), 0, "no wave yet");
    assert_eq!(
        sailren::entry_refusal(&mut world, 300),
        Some("32109-05.html")
    );
}

/// Sailren's death locks him for an hour (`32109-04.html`), the cube goes
/// after five minutes, and the fight's clock ends with the zone emptied.
#[test]
fn sailren_dead_locks_the_statue_and_the_cube_is_gone_in_five_minutes() {
    let (mut world, _db, _l) = sailren_world();
    let _a = ingame_player(&mut world, 1, 100, 26_000, -6_000, -2_000);
    let _b = ingame_player(&mut world, 2, 200, 26_050, -6_000, -2_000);
    make_party(&mut world, &[100, 200], LootRule::FindersKeepers);
    let statue = statue(&mut world);
    sailren::enter_party(&mut world, 100, statue);

    give_item(&mut world, 100, 700_003, 8784, 1);
    sailren::on_wave_kill(&mut world, KILLER, SAILREN);
    assert!(!world.sailren.in_fight);
    assert_eq!(
        sailren::entry_refusal(&mut world, 100),
        Some("32109-04.html")
    );
    advance_ticks(&mut world, 3000);
    assert_eq!(
        npc_count(&mut world, CUBIC),
        0,
        "the cube lasts five minutes"
    );

    // The hour has passed.
    crate::game_loop::upkeep::global_vars::set(&mut world, sailren::RESPAWN_VAR, 0);
    assert_eq!(sailren::entry_refusal(&mut world, 100), None);
}

/// Ten minutes without a blow end the fight: IN_FIGHT is dropped.
#[test]
fn an_idle_fight_times_out() {
    let (mut world, _db, _l) = sailren_world();
    let _a = ingame_player(&mut world, 1, 100, 26_000, -6_000, -2_000);
    let _b = ingame_player(&mut world, 2, 200, 26_050, -6_000, -2_000);
    make_party(&mut world, &[100, 200], LootRule::FindersKeepers);
    give_item(&mut world, 100, 700_002, 8784, 1);
    let statue = statue(&mut world);
    sailren::enter_party(&mut world, 100, statue);
    assert!(world.sailren.in_fight);
    // A blow at four minutes keeps it going past the first check at ten...
    advance_ticks(&mut world, 2400);
    sailren::on_wave_mob_attacked(&mut world, 100);
    advance_ticks(&mut world, 3600);
    assert!(world.sailren.in_fight, "the blow counted");
    // ...and the check after the tenth idle minute ends it.
    advance_ticks(&mut world, 3600);
    assert!(!world.sailren.in_fight, "timed out");
}

/// Round 6: Java gathers whoever stands within 1000 of the **statue** (3D),
/// not of the leader: a member beside the leader but far from the statue
/// stays behind.
#[test]
fn the_statue_gathers_who_stands_near_it() {
    let (mut world, _db, _l) = sailren_world();
    let _a = ingame_player(&mut world, 1, 100, 26_000, -6_000, -2_000);
    let _b = ingame_player(&mut world, 2, 200, 26_000, -4_500, -2_000);
    make_party(&mut world, &[100, 200], LootRule::FindersKeepers);
    let statue = statue(&mut world);
    sailren::enter_party(&mut world, 100, statue);
    let at = |world: &World, oid: i32| {
        let p = world.objects.get_component::<Position>(&oid).unwrap();
        (p.x, p.y)
    };
    assert_eq!(
        at(&world, 100),
        (27549, -6638),
        "the leader by the statue goes in"
    );
    assert_eq!(
        at(&world, 200),
        (26_000, -4_500),
        "1500 from the statue: left behind"
    );
}

/// Round 6: only the four pages Java lists are events; another `.html` name
/// is not served.
#[test]
fn the_statue_serves_only_its_own_pages() {
    let (mut world, _db, _l) = sailren_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut rx = ingame_player(&mut world, 1, 100, 26_000, -6_000, -2_000);
    let statue = statue(&mut world);
    drain(&mut rx);
    event(&mut world, statue, "Sailren", "32109-01a.html");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE),
        "a listed page is shown"
    );
    event(&mut world, statue, "Sailren", "32109-04.html");
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE),
        "an unlisted page is not"
    );
}

/// Round 6: the cube's `EXIT` is `TeleportWhereType.TOWN` — the town the map
/// region names for where the player stands, not a fixed point.
#[test]
fn the_cube_sends_survivors_to_the_nearest_town() {
    let (mut world, _db, _l) = sailren_world();
    let region =
        |name: &str, tile: (i32, i32), town: (i32, i32, i32)| data::map_region::MapRegion {
            name: name.into(),
            loc_id: 0,
            bbs: 0,
            respawn_points: vec![town],
            tiles: vec![tile],
        };
    // The nest's own map tile, and the one north of it.
    let (x, y) = data::MapRegionData::tile_of(27_549, -6_638);
    world.data.map_region = data::MapRegionData::from_regions(vec![
        region("elsewhere", (x, y - 1), (1_000, 2_000, -30)),
        region("nest", (x, y), (5_000, 6_000, -30)),
    ])
    .into();
    let _rx = ingame_player(&mut world, 1, 100, 27_549, -6_638, -2_008);
    add_test_npc(
        &mut world, STATUE_OID, CUBIC, "Folk", 1, 27_644, -6_638, -2_008,
    );
    event(&mut world, STATUE_OID, "Sailren", "EXIT");
    let p = world.objects.get_component::<Position>(&100).unwrap();
    assert_eq!((p.x, p.y), (5_000, 6_000), "the town of the nest's region");
}

/// Round 6: Sailren's intro — the pivot 32110 30 above him, the opening shot,
/// `CAMERA_1` 4.1 s later, then every 3 s, the last 7 s after the fifth; the
/// pivot keeps casting 5090 every 2 s and is gone after 26 s.
#[test]
fn sailren_enters_with_his_cinematic() {
    let (mut world, _db, _l) = sailren_world();
    register_npc_hp(&mut world, MOVIE, "Folk", 1, 100.0);
    let mut rx = ingame_player(&mut world, 1, 100, 27_549, -6_638, -2_008);
    drain(&mut rx);
    sailren::handle_spawn_sailren(&mut world);
    let movie = find_npc_object_id(&mut world, MOVIE).expect("the camera pivot");
    {
        let p = world.objects.get_component::<Position>(&movie).unwrap();
        assert_eq!((p.x, p.y, p.z), (27_549, -6_638, -2_008 + 30));
    }
    let int = |p: &[u8], at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    let shots = |rx: &mut UnboundedReceiver<bytes::Bytes>| -> Vec<(i32, i32)> {
        drain(rx)
            .iter()
            .filter(|p| p[0] == 0xD6)
            .map(|p| (int(p, 1), int(p, 5)))
            .collect()
    };
    assert_eq!(shots(&mut rx), vec![(movie, 60)], "the opening shot");
    for (ticks, force) in [
        (41, 100),
        (30, 150),
        (30, 160),
        (30, 160),
        (30, 160),
        (70, 70),
    ] {
        advance_world(&mut world, ticks - 1);
        assert!(shots(&mut rx).is_empty(), "not before its time");
        advance_world(&mut world, 1);
        assert_eq!(shots(&mut rx), vec![(movie, force)]);
    }
    let animation_armed = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .any(|(_, t)| {
            matches!(t, crate::game_loop::scheduler::ScheduledTask::ScriptTimer { event, npc, .. }
            if event == "ANIMATION" && npc == movie)
        });
    assert!(animation_armed, "the pivot keeps casting");
    advance_world(&mut world, 260 - 231);
    assert!(
        find_npc_object_id(&mut world, MOVIE).is_none(),
        "the pivot goes after 26 s"
    );
}

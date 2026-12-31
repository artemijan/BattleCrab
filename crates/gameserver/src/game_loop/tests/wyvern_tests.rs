use super::*;
use network::server_packets::CharInfoState;

use data::model::Player;
use data::model::inventory::{Inventory, PaperdollSlot};
use network::server_packets::sm_ids;

const CRYSTAL_B: i32 = 1460;

fn register_wyvern(world: &mut World) {
    let row = data::pet_data::PetLevel {
        max_meal: 100,
        consume_meal_in_normal: 1,
        consume_meal_in_battle: 1,
        ride_run_spd: 150.0,
        ..Default::default()
    };
    let wyvern = data::pet_data::PetTemplate {
        npc_id: 12621,
        levels: [(1, row)].into_iter().collect(),
        ..Default::default()
    };
    world.data.pet_data.insert_for_test(wyvern);
    world.data.combat_caps.run_spd_boost = 10.0;
}

#[test]
fn admin_ride_wyvern_flies_at_ride_speed_and_gates_dismount() {
    let (mut world, ..) = admin_world();
    register_wyvern(&mut world);
    let mut gm_rx = ingame_player_access(&mut world, 1, 8920, 100);
    drain(&mut gm_rx);

    gm(&mut world, 1, "ride_wyvern");
    {
        let p = world.player(8920);
        assert_eq!(p.mount_type, 2, "wyvern = MountType 2");
        assert_eq!(p.mount_npc_id, 12621);
        assert!(p.is_flying(), "a wyvern rider is flying");
    }
    assert_eq!(
        world.comp::<Speeds>(8920).run_spd,
        160.0,
        "speed_on_ride 150 + RunSpdBoost 10 replaces the class run speed"
    );
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|pk| pk[0] == server_packets::opcodes::RIDE),
        "Ride broadcast sent"
    );

    world
        .objects
        .get_component_mut::<Position>(&8920)
        .unwrap()
        .z = 15000;
    gm(&mut world, 1, "unride");
    assert!(
        world.player(8920).is_flying(),
        "mid-air dismount is refused"
    );
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|pk| pk[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && i16::from_le_bytes(pk[1..3].try_into().unwrap())
                    == sm_ids::YOU_ARE_NOT_ALLOWED_TO_DISMOUNT_IN_THIS_LOCATION),
        "the Java refusal SM is sent"
    );

    world
        .objects
        .get_component_mut::<Position>(&8920)
        .unwrap()
        .z = 0;
    gm(&mut world, 1, "unride");
    let p = world.player(8920);
    assert_eq!(p.mount_type, 0, "dismounted on the ground");
    assert_ne!(
        world.comp::<Speeds>(8920).run_spd,
        160.0,
        "class speed restored"
    );
}

#[test]
fn mounting_disarms_the_weapon_and_cursed_refuses() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.pet_data = dist::pets_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8920, 100);

    world
        .objects
        .get_component_mut::<Inventory>(&8920)
        .unwrap()
        .add_item(&world.data.item_data, 991_001, 2369, 1);
    let changed = world
        .objects
        .get_component_mut::<Inventory>(&8920)
        .unwrap()
        .equip_item(
            &world.data.item_data,
            991_001,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    assert!(!changed.is_empty(), "the sword equips");
    drain(&mut gm_rx);

    world.player_mut(8920).cursed_weapon_equipped_id = 8190;
    gm(&mut world, 1, "ride_wyvern");
    assert_eq!(
        world.player(8920).mount_type,
        0,
        "cursed weapon refuses the mount"
    );
    world.player_mut(8920).cursed_weapon_equipped_id = 0;
    drain(&mut gm_rx);

    gm(&mut world, 1, "ride_wyvern");
    assert_eq!(
        world.bag(8920).paperdoll_item_id(PaperdollSlot::RHand),
        0,
        "the weapon is disarmed by the mount"
    );
    assert_eq!(world.player(8920).mount_type, 2, "mounted after the disarm");
    let pkts = drain(&mut gm_rx);
    assert!(
        pkts.iter()
            .any(|pk| pk[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && i16::from_le_bytes(pk[1..3].try_into().unwrap())
                    == sm_ids::S1_HAS_BEEN_UNEQUIPPED),
        "the unequip SM reaches the rider"
    );
    assert!(
        pkts.iter().any(|pk| pk[0] == server_packets::opcodes::RIDE),
        "Ride still broadcast after the disarm"
    );
}

fn wyvern_rider(world: &mut World, at: i32, speed: f64) -> UnboundedReceiver<bytes::Bytes> {
    let rx = ingame_player(world, 1, 4001, at, at, 0);
    set_running(world, 4001, speed);
    let p = world.player_mut(4001);
    p.mount_type = 2;
    p.mount_npc_id = 12621;
    rx
}

#[test]
fn flying_move_ignores_geodata_and_allows_vertical_flight() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = wyvern_rider(&mut world, 8, 100.0);
    drain(&mut rx);

    handle_move_to_location(&mut world, 1, &move_body((328, 8, 0), (8, 8, 0), 1));
    let md = move_of(&world, 4001);
    assert_eq!(
        (md.dest_x, md.dest_y),
        (328, 8),
        "no geodata clamp while flying"
    );
    assert!(
        !world
            .objects
            .has_component::<model::components::space::PathWait>(&4001),
        "no path-worker handoff while flying"
    );
    assert_eq!(
        drain_count(&mut rx, server_packets::opcodes::MOVE_TO_LOCATION),
        1,
        "MoveToLocation broadcast to the mover"
    );

    world.objects.remove_component::<Movement>(&4001);
    handle_move_to_location(&mut world, 1, &move_body((8, 8, 500), (8, 8, 0), 1));
    let md = move_of(&world, 4001);
    assert!(md.dest_z >= 500, "climbing to the requested z (head level)");
}

#[test]
fn validate_position_trusts_flying_client_z() {
    let (mut world, ..) = test_world();
    let mut rx = wyvern_rider(&mut world, 1000, 600.0);
    zones::revalidate_zone(&mut world, 4001, true);
    drain(&mut rx);

    handle_validate_position(&mut world, 1, &validate_position_body(1000, 1000, 3000, 0));
    assert_eq!(
        at(&world, 4001),
        (1000, 1000, 3000),
        "the flying client's z is adopted verbatim"
    );
    assert!(
        rx.try_recv().is_err(),
        "no ValidateLocation pushback for a climbing wyvern"
    );
}

fn wyvern_manager_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (world, rx, _db) = castle_staff_world(35101);
    (world, rx)
}

#[test]
fn wyvern_manager_gates_on_ownership_and_seal_of_strife() {
    let (mut world, mut rx) = wyvern_manager_world();

    bypass(&mut world, 1, "npc_701_Script WyvernManager Return");
    let html = served_html(&mut rx).expect("a page for the non-owner");
    assert!(
        html.contains("Only you, my lord"),
        "non-owner sees wyvernmanager-02, got: {html}"
    );

    own_castle(&mut world, 1);
    bypass(&mut world, 1, "npc_701_Script WyvernManager Return");
    let html = served_html(&mut rx).expect("a page for the lord");
    assert!(
        html.contains("Seal of Strife"),
        "castle lord on default config sees the Dusk block, got: {html}"
    );

    world.clans.get_mut(&500).unwrap().castle_id = 2;
    bypass(&mut world, 1, "npc_701_Script WyvernManager Return");
    let html = served_html(&mut rx).expect("a page for the wrong lord");
    assert!(
        html.contains("Only you, my lord"),
        "Dion's lord is refused at Gludio, got: {html}"
    );
}

#[test]
fn wyvern_manager_exchanges_strider_and_crystals_for_wyvern() {
    let (mut world, mut rx) = wyvern_manager_world();
    world.cfg.feature.allow_ride_wyvern_always = true;
    register_wyvern(&mut world);
    own_castle(&mut world, 1);

    bypass(&mut world, 1, "npc_701_Script WyvernManager RideWyvern");
    let page = |file: &str| dist_page(&format!("data/scripts/ai/others/WyvernManager/{file}"), 701);
    assert_eq!(
        served_html(&mut rx),
        Some(
            page("wyvernmanager-05.html")
                .replace("%strider_level%", "55")
                .replace("%wyvern_fee%", "25")
        )
    );

    {
        let p = world.player_mut(100);
        p.mount_type = 1;
        p.mount_npc_id = 12526;
        p.mount_level = 55;
    }
    bypass(&mut world, 1, "npc_701_Script WyvernManager RideWyvern");
    assert!(
        world.player(100).mount_type == 1,
        "no crystals, still on the strider"
    );
    drain(&mut rx);

    world
        .objects
        .get_component_mut::<Inventory>(&100)
        .unwrap()
        .add_item(&world.data.item_data, 999_001, CRYSTAL_B, 25);
    bypass(&mut world, 1, "npc_701_Script WyvernManager RideWyvern");
    {
        let p = world.player(100);
        assert_eq!(p.mount_type, 2, "now on the wyvern");
        assert_eq!(p.mount_npc_id, 12621);
        assert!(p.is_flying());
    }
    assert_eq!(
        world.bag(100).count_of(CRYSTAL_B),
        0,
        "the 25-crystal fee was taken"
    );
    assert_eq!(
        world.comp::<Speeds>(100).run_spd,
        160.0,
        "wyvern ride speed applied (150 + 10 boost)"
    );
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().any(|pk| pk[0] == server_packets::opcodes::RIDE),
        "Ride broadcast"
    );
    assert!(
        pkts.iter()
            .filter_map(|p| decode_npc_html(p))
            .any(|h| h == page("wyvernmanager-04.html")),
        "wyvernmanager-04 (success) served"
    );
}

fn glow_offsets(world: &mut World, oid: i32) -> (usize, usize) {
    let build = |world: &World| {
        let v = model::PlayerView::of(&world.objects, oid).unwrap();
        let relation = crate::game_loop::character::player_info::calculate_relation(world, v.p);
        (
            network::user_info::user_info(&v, &world.data, &world.cfg.character, relation),
            server_packets::char_info(&v, &[], &[], &CharInfoState::default()),
        )
    };
    let was = world.player(oid).hero_aura;
    world.player_mut(oid).hero_aura = true;
    let (ui_on, ci_on) = build(world);
    world.player_mut(oid).hero_aura = false;
    let (ui_off, ci_off) = build(world);
    world.player_mut(oid).hero_aura = was;
    let only_diff = |a: &[u8], b: &[u8]| {
        let d: Vec<usize> = moved_bytes(a, b);
        assert_eq!(d.len(), 1, "the glow flag moves exactly one byte");
        d[0]
    };
    (only_diff(&ui_on, &ui_off), only_diff(&ci_on, &ci_off))
}

fn glow(
    world: &mut World,
    (in_user_info, in_char_info): (usize, usize),
    own_rx: &mut UnboundedReceiver<bytes::Bytes>,
    onlooker_rx: &mut UnboundedReceiver<bytes::Bytes>,
) -> (u8, u8) {
    advance_ticks(world, 1);
    let newest = |rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: u8| {
        drain(rx).into_iter().rfind(|p| p[0] == opcode).unwrap()
    };
    let user_info = newest(own_rx, 0x32);
    let char_info = newest(onlooker_rx, server_packets::opcodes::CHAR_INFO);
    (user_info[in_user_info], char_info[in_char_info])
}

#[test]
fn hero_glow_survives_mount_for_gm_and_hero() {
    use crate::game_loop::admin::{hero, mounts};
    const RIDER: i32 = 8940;
    for (who, access) in [("GM", 100), ("hero", 0)] {
        let (mut world, ..) = admin_world();
        world.data.pet_data = dist::pets_owned();
        world.data.npc_data = dist::npcs_owned();
        world.data.gm.hero_aura = true;
        let mut own_rx = ingame_player_access(&mut world, 1, RIDER, access);
        let mut onlooker_rx = ingame_player_access(&mut world, 2, 8942, 0);
        let is_gm = who == "GM";
        if !is_gm {
            hero::set_hero(&mut world, RIDER, true);
        }
        assert!(world.player(RIDER).hero_aura, "the {who} glows");
        let at = glow_offsets(&mut world, RIDER);

        crate::game_loop::character::player_info::broadcast_user_info(&mut world, RIDER);
        let on_foot = glow(&mut world, at, &mut own_rx, &mut onlooker_rx);
        assert_eq!(on_foot, (1, 1), "{who}: on foot");

        if is_gm {
            gm(&mut world, 1, "ride_wyvern");
        } else {
            mounts::mount_player(&mut world, RIDER, 12621, 2);
        }
        assert!(world.player(RIDER).is_flying(), "{who}: on the wyvern");
        let mounted = glow(&mut world, at, &mut own_rx, &mut onlooker_rx);
        assert_eq!(mounted, (1, 1), "{who}: while mounted");

        if is_gm {
            gm(&mut world, 1, "unride");
        } else {
            mounts::dismount(&mut world, RIDER);
        }
        assert_eq!(world.player(RIDER).mount_type, 0, "{who}: dismounted");
        let landed = glow(&mut world, at, &mut own_rx, &mut onlooker_rx);
        assert_eq!(landed, (1, 1), "{who}: after the dismount");
    }
}

#[test]
fn settruehero_is_a_separate_flag_from_sethero() {
    let (mut world, _gm_rx, mut ob_rx) = with_gm_and_other(8950, 8951);
    world.objects.add_components(&8950, TargetRef(Some(8950)));

    let true_hero_byte = |pk: &[u8]| pk[pk.len() - 3]; // The packet ends ..., trueHero, hairAccessory, abilityPoints.
    crate::game_loop::character::player_info::broadcast_user_info(&mut world, 8950);
    advance_ticks(&mut world, 1);
    let before = drain(&mut ob_rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::CHAR_INFO)
        .unwrap();
    assert_eq!(true_hero_byte(&before), 0, "off by default, as in Java");

    gm(&mut world, 1, "settruehero");
    {
        let p = world.player(8950);
        assert!(p.true_hero, "the flag flipped");
        assert!(!p.is_hero, "and it did NOT touch isHero()");
    }
    advance_ticks(&mut world, 1);
    let after = drain(&mut ob_rx)
        .into_iter()
        .rev()
        .find(|p| p[0] == server_packets::opcodes::CHAR_INFO)
        .unwrap();
    assert_eq!(true_hero_byte(&after), 100, "Java writes 100, not 1");

    gm(&mut world, 1, "settruehero");
    assert!(!world.player(8950).true_hero);
}
fn moved_bytes(base: &[u8], sitting: &[u8]) -> Vec<usize> {
    base.iter()
        .zip(sitting)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, _)| i)
        .collect()
}
#[test]
fn char_info_reflects_live_player_state() {
    let (mut world, ..) = admin_world();
    let _gm = ingame_player_access(&mut world, 1, 8960, 100);
    let mut ob_rx = ingame_player_access(&mut world, 2, 8961, 0);
    drain(&mut ob_rx);

    let snapshot = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        crate::game_loop::character::player_info::broadcast_char_info_now(world, 8960);
        drain(rx)
            .into_iter()
            .rev()
            .find(|p| p[0] == server_packets::opcodes::CHAR_INFO)
            .expect("CharInfo")
    };
    let base = snapshot(&mut world, &mut ob_rx);

    {
        let p = world.player_mut(8960);
        p.sitting = true;
        p.is_noble = true;
    }
    world.objects.add_components(
        &8960,
        model::components::combat::PvpState {
            flag: 1,
            ..Default::default()
        },
    );
    let sitting = snapshot(&mut world, &mut ob_rx);
    let moved: Vec<usize> = moved_bytes(&base, &sitting);
    assert_eq!(
        moved.len(),
        3,
        "exactly the sitting, pvp-flag and noble bytes changed"
    );
    assert!(
        moved.iter().all(|&i| sitting[i] == 1 || base[i] == 1),
        "each flipped between 0 and 1"
    );

    world.vitals_mut(8960).dead = true;
    let dead = snapshot(&mut world, &mut ob_rx);
    let dead_moved: Vec<usize> = moved_bytes(&sitting, &dead);
    assert_eq!(dead_moved.len(), 1, "only the alike-dead byte changed");
    assert_eq!(dead[dead_moved[0]], 1);
}

#[test]
fn mounting_and_dismounting_resend_the_visual_effects() {
    use data::model::skill::abnormal::STEALTH_CLIENT_ID;
    let (mut world, ..) = admin_world();
    world.data.pet_data = dist::pets_owned();
    world.data.npc_data = dist::npcs_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8980, 100);

    gm(&mut world, 1, "hide on");
    drain(&mut gm_rx);

    let stealth_packet = |pkts: &[Vec<u8>]| {
        pkts.iter().any(|p| {
            p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes(p[1..3].try_into().unwrap())
                    == server_packets::opcodes::EX_USER_INFO_ABNORMAL_VISUAL_EFFECT
                && p.windows(2).any(|w| w == STEALTH_CLIENT_ID.to_le_bytes())
        })
    };

    for step in ["ride_strider", "unride"] {
        gm(&mut world, 1, step);
        // The effects must not go in the same batch as the model swap: they
        // would apply to the actor the client is tearing down.
        let immediate = drain(&mut gm_rx);
        assert!(
            !stealth_packet(&immediate),
            "{step}: the visual list must not ride along with the swap"
        );
        advance_ticks(&mut world, 1);
        assert!(
            stealth_packet(&drain(&mut gm_rx)),
            "{step}: the visual list is re-sent after the actor is rebuilt"
        );
        assert!(
            world
                .objects
                .get_component::<AdminFlags>(&8980)
                .is_some_and(|f| f.hidden),
            "{step}: still invisible throughout"
        );
    }
}

#[test]
fn a_siege_zone_refuses_and_strips_mounts() {
    use data::model::components::space::ZoneFlags;

    let (mut world, _tx, _db, _l) = test_world();
    world.cfg.feature.allow_ride_mounts_during_siege = false;
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    register_npc(&mut world, 12526, "Npc", 55);

    world
        .objects
        .get_component_mut::<ZoneFlags>(&3001)
        .unwrap()
        .in_active_siege = true;
    assert!(
        !crate::game_loop::admin::mounts::mount_player(&mut world, 3001, 12526, 1),
        "no mounting inside a siege"
    );
    assert!(!world.player(3001).is_mounted(), "and nothing was applied");

    world.comp_mut::<ZoneFlags>(3001).in_active_siege = false;
    assert!(crate::game_loop::admin::mounts::mount_player(
        &mut world, 3001, 12526, 1
    ));
    assert!(world.player(3001).is_mounted());

    zones::dismount_for_siege(&mut world, 3001, 0);
    assert!(
        !world.player(3001).is_mounted(),
        "SiegeZone.onEnter dismounts"
    );
}

fn register_strider_with_feed(world: &mut World, max_meal: i32, normal: i32, battle: i32) {
    register_npc(world, 12526, "Npc", 55);

    let mut levels = rustc_hash::FxHashMap::default();
    levels.insert(
        55,
        data::pet_data::PetLevel {
            max_meal,
            consume_meal_in_normal: normal,
            consume_meal_in_battle: battle,
            ride_run_spd: 180.0,
            ride_walk_spd: 90.0,
            ..Default::default()
        },
    );
    world
        .data
        .pet_data
        .insert_for_test(data::pet_data::PetTemplate {
            npc_id: 12526,
            hungry_limit: 55,
            levels,
            ..Default::default()
        });
}

#[test]
fn the_mount_feed_gauge_drains_and_force_dismounts() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 55;
    // 25 meal at 10 a tick: 15, then 5, then out of feed on the third tick.
    register_strider_with_feed(&mut world, 25, 10, 20);

    assert!(crate::game_loop::admin::mounts::mount_player(
        &mut world, 3001, 12526, 1
    ));
    let feed = |w: &World| w.player(3001).mount_feed;
    assert_eq!(feed(&world), 25, "the bar starts full with no pet out");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SETUP_GAUGE),
        "SetupGauge sent on mounting"
    );

    {
        let due = world.player(3001).mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    assert_eq!(feed(&world), 15, "one tick burns the normal rate");
    {
        let due = world.player(3001).mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    assert_eq!(feed(&world), 5);

    drain(&mut rx);
    {
        let due = world.player(3001).mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    assert!(!world.player(3001).is_mounted(), "out of feed → dismounted");
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&sm_ids::YOU_ARE_OUT_OF_FEED_MOUNT_STATUS_CANCELED),
        "the cancellation message is sent"
    );
}

#[test]
fn mount_food_refills_the_riders_gauge() {
    let (mut world, _tx, _db, _l) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.player_mut(3001).level = 55;
    register_strider_with_feed(&mut world, 25, 10, 20);
    crate::game_loop::admin::mounts::mount_player(&mut world, 3001, 12526, 1);
    {
        let due = world.player(3001).mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    {
        let due = world.player(3001).mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    let feed = |w: &World| w.player(3001).mount_feed;
    assert_eq!(feed(&world), 5, "two ticks burned");

    let food = Skill {
        id: 9100,
        level: 1,
        effects: vec![model::skill::effects::SkillEffect::Feed {
            normal: 100,
            ride: 12,
            wyvern: 99,
        }],
        ..Default::default()
    };
    effects::apply_skill_effects(&mut world, 3001, 3001, &food);
    assert_eq!(feed(&world), 17, "the `ride` param, not `normal`");

    effects::apply_skill_effects(&mut world, 3001, 3001, &food);
    assert_eq!(feed(&world), 25, "clamped to max_meal");
}

#[test]
fn a_flying_rider_keeps_its_height_on_a_teleport() {
    let (mut world, ..) = test_world();
    let mut engine = geo::GeoEngine::empty();
    engine.set_region(11, 10, geo::synthetic_region(|_, _| (0, geo::NSWE_ALL)));
    let (x, y) = (
        engine.get_world_x(11 * geo::region::REGION_CELLS_X + 5),
        engine.get_world_y(10 * geo::region::REGION_CELLS_Y + 5),
    );
    world.geo = std::sync::Arc::new(engine);
    let _rx = ingame_player(&mut world, 1, 8921, 0, 0, 0);
    let z_after = |world: &mut World, mount_type: u8| {
        world.player_mut(8921).mount_type = mount_type;
        crate::game_loop::death::teleport_player(world, 8921, x, y, 3000);
        crate::game_loop::death::handle_appearing(world, 1);
        world.position(8921).z
    };
    assert_eq!(z_after(&mut world, 2), 3005, "the wyvern stays aloft");
    assert_eq!(z_after(&mut world, 0), 5, "on foot it lands");
}

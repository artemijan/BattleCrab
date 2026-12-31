use super::*;
use crate::game_loop::combat::death;
use crate::game_loop::space::water;
use data::model::components::space::WaterTask;
use data::model::components::stats::Speeds;
use data::zone_data::ZoneKind;

fn swim_speeds() -> Speeds {
    Speeds {
        swamp_multiplier: 1.0,
        run_spd: 120.0,
        walk_spd: 80.0,
        swim_run_spd: 50.0,
        swim_walk_spd: 30.0,
        move_multiplier: 1.0,
        base_run_spd: 120.0,
        base_walk_spd: 80.0,
        base_swim_run_spd: 50.0,
        base_swim_walk_spd: 50.0,
        running: true,
        swimming: false,
    }
}

#[test]
fn client_speed_fields_switch_to_swim_speeds_underwater() {
    let mut s = swim_speeds();
    assert!((s.client_move_multiplier() - 1.0).abs() < 1e-9);
    assert_eq!(
        s.client_speed_fields(),
        [120, 80, 50, 30],
        "on land: run/walk slots are the ground speeds"
    );

    s.swimming = true;
    assert!((s.client_move_multiplier() - 1.0).abs() < 1e-9);
    assert_eq!(
        s.client_speed_fields(),
        [50, 30, 50, 30],
        "underwater the run/walk slots carry the swim speeds (Java's \
         getRunSpeed()/getWalkSpeed() are water-aware); slots 3/4 are the raw \
         swim stats, which is why they duplicate 1/2 here"
    );

    s.base_swim_run_spd = 100.0;
    assert!((s.client_move_multiplier() - 0.5).abs() < 1e-9);
    s.swimming = false;
    assert!(
        (s.client_move_multiplier() - 1.0).abs() < 1e-9,
        "the swim base does not count on land"
    );
}

#[test]
fn breath_runs_out_then_drowning_damage_ticks_every_second() {
    let (mut world, ..) = cast_test_world();
    world.cfg.general.allow_water = true;
    insert_zone(&mut world, ZoneKind::Water, 5000, 6000, -500, 500);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    {
        let v = world.vitals_mut(3001);
        v.max_hp = 500;
        v.cur_hp = 500.0;
    }
    zones::revalidate_zone(&mut world, 3001, true);
    drain(&mut rx);
    assert!(
        !world.objects.has_component::<WaterTask>(&3001),
        "dry land: no drowning clock"
    );

    world.position_mut(3001).x = 5500;
    zones::revalidate_zone(&mut world, 3001, true);
    assert!(world.objects.has_component::<WaterTask>(&3001));
    let gauge = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == 0x6b)
        .expect("SetupGauge for the breath bar");
    assert_eq!(
        i32s(&gauge[5..13]),
        [2, 60_000],
        "cyan, and Stat.BREATH's 60 s default"
    );

    for _ in 0..590 {
        world.tick += 1;
        water::drown_tick(&mut world);
    }
    assert_eq!(
        world.vitals(3001).cur_hp,
        500.0,
        "no damage before the gauge empties"
    );

    for _ in 0..30 {
        world.tick += 1;
        water::drown_tick(&mut world);
    }
    let v = *world.vitals(3001);
    assert_eq!(v.cur_hp, 485.0, "3 beats × (500/100) HP");
    assert_eq!(
        world.comp::<PlayerVitals>(3001).cur_cp,
        100.0,
        "`directlyToHp` — CP does not soak drowning damage, or a full CP bar \
         would let you hold your breath forever"
    );
    let pkts = drain(&mut rx);
    let msgs = ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE);
    assert_eq!(
        msgs.iter()
            .filter(|&&id| id
                == server_packets::sm_ids::YOU_HAVE_TAKEN_S1_DAMAGE_BECAUSE_YOU_WERE_UNABLE_TO_BREATHE)
            .count(),
        3
    );
    // Drowning names the victim as its own attacker, so no "received damage
    // from" line may appear.
    assert!(
        !msgs.contains(&server_packets::sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2),
        "drowning is announced once, by its own message"
    );

    world.position_mut(3001).x = 0;
    zones::revalidate_zone(&mut world, 3001, true);
    assert!(!world.objects.has_component::<WaterTask>(&3001));
    let gauge = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == 0x6b)
        .expect("SetupGauge blanking the breath bar");
    assert_eq!(i32::from_le_bytes(gauge[9..13].try_into().unwrap()), 0);
    let hp = world.vitals(3001).cur_hp;
    for _ in 0..30 {
        world.tick += 1;
        water::drown_tick(&mut world);
    }
    assert_eq!(world.vitals(3001).cur_hp, hp, "no beats after surfacing");
}

#[test]
fn death_stops_the_drowning_clock() {
    let (mut world, ..) = cast_test_world();
    world.cfg.general.allow_water = true;
    insert_zone(&mut world, ZoneKind::Water, -1000, 1000, -1000, 1000);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    zones::revalidate_zone(&mut world, 3001, true);
    assert!(world.objects.has_component::<WaterTask>(&3001));
    drain(&mut rx);

    death::player_do_die(&mut world, 3001, 3001);
    assert!(
        !world.objects.has_component::<WaterTask>(&3001),
        "the drowning clock is cancelled on death"
    );
    zones::revalidate_zone(&mut world, 3001, true);
    assert!(!world.objects.has_component::<WaterTask>(&3001));
}

#[test]
fn allow_water_off_still_slows_you_down() {
    let (mut world, ..) = cast_test_world();
    world.cfg.general.allow_water = false;
    insert_zone(&mut world, ZoneKind::Water, -1000, 1000, -1000, 1000);
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    {
        let s = world.comp_mut::<Speeds>(3001);
        s.run_spd = 120.0;
        s.swim_run_spd = 50.0;
    }
    zones::revalidate_zone(&mut world, 3001, true);
    let speeds = *world.comp::<Speeds>(3001);
    assert!(speeds.swimming);
    assert_eq!(speeds.move_speed(), 50.0);
    assert!(
        !world.objects.has_component::<WaterTask>(&3001),
        "no drowning with AllowWater off"
    );
}

#[test]
fn castle_zone_is_the_exception_to_the_water_movement_branch() {
    let (mut world, ..) = cast_test_world();
    insert_zone(&mut world, ZoneKind::Water, -1000, 1000, -1000, 1000);
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    zones::revalidate_zone(&mut world, 3001, true);
    assert!(
        is_in_water(&world, 3001),
        "open water: the movement branch is on"
    );

    insert_zone(&mut world, ZoneKind::Castle, -1000, 1000, -1000, 1000);
    assert!(
        world.comp::<Speeds>(3001).swimming,
        "the speed branch has no castle exception"
    );
    assert!(
        !is_in_water(&world, 3001),
        "inside a castle the moat does not disable geodata"
    );
}

#[test]
fn a_long_swim_click_is_clamped_to_700_units() {
    let (mut world, ..) = cast_test_world();
    insert_zone(
        &mut world,
        ZoneKind::Water,
        -10_000,
        10_000,
        -10_000,
        10_000,
    );
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    zones::revalidate_zone(&mut world, 3001, true);

    handle_move_to_location(&mut world, 1, &move_body((3500, 0, -700), (0, 0, 0), 1));
    let mv = world.comp::<Movement>(3001);
    assert_eq!(
        (mv.0.dest_x, mv.0.dest_y, mv.0.dest_z),
        (700, 0, -140),
        "clamped to 700/3500 of the requested vector, z included"
    );
}

#[test]
fn the_breath_stat_and_the_class_base_set_the_gauge() {
    use data::model::stats::Stat;
    let (mut world, ..) = test_world();
    let oid = 6201;
    let _rx = ingame_player_access(&mut world, 1, oid, 0);

    assert_eq!(
        water::breath_ms(&world, oid),
        water::BREATH_BASE_MS,
        "60 s unbuffed"
    );

    let mut mods = world
        .objects
        .get_component::<model::components::stats::StatModifiers>(&oid)
        .cloned()
        .expect("stat modifiers");
    let unbuffed = mods.clone();
    mods.mul.insert(Stat::Breath, 7.0);
    world.objects.add_components(&oid, mods.clone());
    assert_eq!(
        water::breath_ms(&world, oid),
        420_000,
        "a PER source multiplies the whole gauge"
    );

    // The order is `(mul * base) + add`: 7 * 100 % + 300 % = 1000 % of 60 s,
    // not (100 + 300) * 7.
    mods.add.insert(Stat::Breath, 300.0);
    world.objects.add_components(&oid, mods);
    assert_eq!(
        water::breath_ms(&world, oid),
        600_000,
        "(7 × 100 + 300) % of 60 s"
    );

    water::start_water_task(&mut world, oid);
    let due = world.comp::<WaterTask>(oid).next_damage_tick;
    assert_eq!(
        due - world.tick,
        600_000 / 100,
        "the first drown tick is the buffed gauge, not the 60 s base"
    );

    world.objects.add_components(&oid, unbuffed);
    world.data.player_templates =
        data::PlayerTemplateData::from_vec(vec![data::player_template::PlayerTemplate {
            class_id: 0,
            base_breath: 80,
            ..Default::default()
        }])
        .into();
    assert_eq!(water::breath_ms(&world, oid), 48_000);
}

#[test]
fn the_movement_byte_reports_a_player_in_water() {
    use data::model::PlayerView;

    let (mut world, ..) = cast_test_world();
    insert_zone(&mut world, ZoneKind::Water, -1000, 1000, -1000, 1000);
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    stand(&mut world, 3001, (50_000, 50_000, 0));
    zones::revalidate_zone(&mut world, 3001, true);
    assert!(
        !crate::game_loop::character::player_info::player_view(&world, 3001)
            .unwrap()
            .in_water,
        "out of the zone the movement byte is 0"
    );

    stand(&mut world, 3001, (0, 0, 0));
    zones::revalidate_zone(&mut world, 3001, true);
    assert!(
        is_in_water(&world, 3001),
        "fixture check: the player really is in water"
    );
    assert!(
        crate::game_loop::character::player_info::player_view(&world, 3001)
            .unwrap()
            .in_water,
        "and the movement byte now says so"
    );

    assert!(
        !PlayerView::of(&world.objects, 3001).unwrap().in_water,
        "the entity-store-only builder cannot answer a zone question"
    );
}

use super::*;
use crate::game_loop::npc::bosses::baium;
use crate::game_loop::skills::abnormal::has_buff;

use crate::game_loop::npc::bosses::baium::{ARCHANGEL, BAIUM};

const BAIUM_OID: i32 = NPC_OID + 110;
const PLAYER: i32 = 9995;
const CID: u32 = 1;
const ANTI_STRIDER: i32 = 4258;
const MOUNT_STRIDER: u8 = 1;

fn baium_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    for (id, kind) in [
        (BAIUM, "GrandBoss"),
        (ARCHANGEL, "Monster"),
        (BAIUM_STONE, "Folk"),
        (TELE_CUBE, "Folk"),
    ] {
        register_npc_vitals(&mut world, id, kind, 75, 100_000.0, 10_000.0);
    }
    world.data.skill_data.insert_for_test(Skill {
        id: ANTI_STRIDER,
        level: 1,
        abnormal_time: 60,
        // A monster's non-negative skill never lands on a playable.
        effect_point: -1,
        effects: vec![model::skill::effects::SkillEffect::StatModifier(
            model::skill::effects::StatModifierEffect {
                stat: Stat::RunSpeed,
                mode: model::stats::StatModifierType::Diff,
                amount: -50.0,
                ..Default::default()
            },
        )],
        ..Default::default()
    });
    (world, db, l)
}

const STONE_SPOT: (i32, i32, i32) = (116_033, 17_447, 10_107);

fn place_baium(world: &mut World, (x, y, z): (i32, i32, i32)) {
    add_test_npc(world, BAIUM_OID, BAIUM, "GrandBoss", 75, x, y, z);
}

fn baium_status(world: &World) -> i32 {
    world.grand_bosses.get(&BAIUM).unwrap().status
}

#[test]
fn baium_spawns_five_archangels() {
    let (mut world, _db, _l) = baium_world();
    baium::spawn_archangels(&mut world);
    assert_eq!(npc_count(&mut world, ARCHANGEL), 5);
}

#[test]
fn only_a_strider_rider_is_hindered_and_only_once() {
    let (mut world, _db, _l) = baium_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    place_baium(&mut world, (20, 0, 0));
    set_mp_pool(&mut world, BAIUM_OID, 10_000.0, 10_000);

    anti_strider(&mut world, BAIUM_OID, PLAYER);
    advance_ticks(&mut world, 60);
    assert!(!has_buff(&world, PLAYER, ANTI_STRIDER), "on foot");

    world.player_mut(PLAYER).mount_type = MOUNT_STRIDER;
    anti_strider(&mut world, BAIUM_OID, PLAYER);
    advance_ticks(&mut world, 60);
    assert!(has_buff(&world, PLAYER, ANTI_STRIDER), "mounted");
    drain(&mut rx);

    anti_strider(&mut world, BAIUM_OID, PLAYER);
    let casts = drain_count(&mut rx, 0x48);
    assert_eq!(casts, 0, "already hindered, nothing recast");
}

use crate::game_loop::npc::bosses::boss_threat::BossThreat;

fn threat(world: &World, oid: i32) -> [(i32, i32); 3] {
    let threat = world.comp_opt::<BossThreat>(oid);
    threat.map_or_default(|t| t.slots)
}

fn wound_baium_to(world: &mut World, fraction: f64) {
    let v = world.vitals_mut(BAIUM_OID);
    v.cur_hp = f64::from(v.max_hp) * fraction;
}

/// Weighted through `on_boss_damage`, not `onAttack`: the hook goes on to pick
/// a target, which usually cuts the top threat to 500.
#[test]
fn melee_threat_dwarfs_caster_threat_at_full_health() {
    let (mut world, _db, _l) = baium_world();
    place_baium(&mut world, (20, 0, 0));
    let melee = PLAYER;
    let caster = PLAYER + 1;
    world.force_roll(0);
    boss_threat::on_boss_damage(&mut world, BAIUM_OID, melee, 300, true);
    world.force_roll(0);
    boss_threat::on_boss_damage(&mut world, BAIUM_OID, caster, 300, false);

    let t = threat(&world, BAIUM_OID);
    let melee_v = t.iter().find(|(id, _)| *id == melee).unwrap().1;
    let caster_v = t.iter().find(|(id, _)| *id == caster).unwrap().1;
    assert_eq!(melee_v, 300 * 1000);
    assert_eq!(caster_v, (300 / 3) * 20);
    assert_eq!(
        melee_v / caster_v,
        150,
        "melee is worth 150x this caster hit"
    );
}

#[test]
fn caster_threat_climbs_as_baium_weakens() {
    let weighted_at = |fraction: f64| {
        let (mut world, _db, _l) = baium_world();
        place_baium(&mut world, (20, 0, 0));
        wound_baium_to(&mut world, fraction);
        world.force_roll(0);
        boss_threat::on_boss_damage(&mut world, BAIUM_OID, PLAYER, 300, false);
        threat(&world, BAIUM_OID)
            .iter()
            .find(|(id, _)| *id == PLAYER)
            .unwrap()
            .1
    };

    let full = weighted_at(1.0); // (300/3)*20 = 2000
    let three_quarters = weighted_at(0.6); // *10 = 3000
    let half = weighted_at(0.4); // *20 = 6000
    let quarter = weighted_at(0.1); // (300/3)*100 = 10000

    assert_eq!(
        (full, three_quarters, half, quarter),
        (2000, 3000, 6000, 10000)
    );
    assert!(
        quarter > full * 4,
        "a caster matters five times more once Baium is nearly dead"
    );
}

#[test]
fn a_fourth_attacker_displaces_the_weakest() {
    let (mut world, _db, _l) = baium_world();
    place_baium(&mut world, (20, 0, 0));
    for (oid, dmg) in [(101, 500), (102, 100), (103, 400)] {
        world.force_roll(0);
        boss_threat::refresh_threat(&mut world, BAIUM_OID, oid, dmg, dmg);
    }
    world.force_roll(0);
    boss_threat::refresh_threat(&mut world, BAIUM_OID, 104, 300, 300);

    let ids: Vec<i32> = threat(&world, BAIUM_OID)
        .iter()
        .map(|(id, _)| *id)
        .collect();
    assert!(ids.contains(&104), "the newcomer got on the table");
    assert!(
        !ids.contains(&102),
        "by displacing the weakest, not the oldest"
    );
    assert!(
        ids.contains(&101) && ids.contains(&103),
        "the stronger two stayed"
    );
}

#[test]
fn an_existing_entry_is_not_ratcheted_by_small_hits() {
    let (mut world, _db, _l) = baium_world();
    place_baium(&mut world, (20, 0, 0));
    world.force_roll(0);
    boss_threat::refresh_threat(&mut world, BAIUM_OID, PLAYER, 10_000, 10_000);
    let after_big = threat(&world, BAIUM_OID)[0].1;

    // The follow-up's floor (50 + 1000) is below the stored value, so nothing
    // changes.
    world.force_roll(0);
    boss_threat::refresh_threat(&mut world, BAIUM_OID, PLAYER, 50, 50);
    assert_eq!(
        threat(&world, BAIUM_OID)[0].1,
        after_big,
        "a small hit does not move a large threat"
    );
}

const BAIUM_ATTACK: i32 = 4127;
const ENERGY_WAVE: i32 = 4128;
const EARTH_QUAKE: i32 = 4129;
const THUNDERBOLT: i32 = 4130;
const GROUP_HOLD: i32 = 4131;

fn seed_threat(world: &mut World, oid: i32, value: i32) {
    add_test_npc(world, oid, ARCHANGEL, "Monster", 75, 20, 0, 0);
    world.force_roll(0);
    boss_threat::refresh_threat(world, BAIUM_OID, oid, value, value);
}

#[test]
fn baium_targets_the_highest_threat() {
    let (mut world, _db, _l) = baium_world();
    place_baium(&mut world, (0, 0, 0));
    seed_threat(&mut world, 201, 100);
    seed_threat(&mut world, 202, 9_000);
    seed_threat(&mut world, 203, 500);

    world.force_roll(99);
    world.force_roll(99);
    world.force_roll(99);
    let (target, _) = baium::manage_skills(&mut world, BAIUM_OID).expect("a target");
    assert_eq!(target, 202, "the biggest threat");
}

#[test]
fn the_top_threat_is_knocked_down_so_others_get_a_turn() {
    let (mut world, _db, _l) = baium_world();
    place_baium(&mut world, (0, 0, 0));
    seed_threat(&mut world, 201, 9_000);
    seed_threat(&mut world, 202, 4_000);

    world.force_roll(10); // Under 70 the top threat is knocked down.
    for _ in 0..4 {
        world.force_roll(99);
    }
    baium::manage_skills(&mut world, BAIUM_OID);

    let slots = threat(&world, BAIUM_OID);
    let top = slots.iter().find(|(id, _)| *id == 201).unwrap().1;
    assert_eq!(top, 500, "knocked down");
    let other = slots.iter().find(|(id, _)| *id == 202).unwrap().1;
    assert!(other > top, "so the next player is now the biggest threat");
}

#[test]
fn dead_and_distant_attackers_are_pruned() {
    let (mut world, _db, _l) = baium_world();
    place_baium(&mut world, (0, 0, 0));
    seed_threat(&mut world, 201, 9_000);
    seed_threat(&mut world, 202, 4_000);
    world.vitals_mut(201).dead = true;
    world.position_mut(202).x = 999_999;
    seed_threat(&mut world, 203, 100);

    world.force_roll(99);
    for _ in 0..4 {
        world.force_roll(99);
    }
    let (target, _) = baium::manage_skills(&mut world, BAIUM_OID).expect("a target");
    assert_eq!(
        target, 203,
        "the only live, nearby attacker — despite the lowest raw threat"
    );
}

/// The skills are tried in order at 10 % each, so missing the first `n` rolls
/// and hitting the next shows the `n`th.
#[test]
fn the_skill_pool_widens_as_baium_weakens() {
    let option_at = |fraction: f64, misses: usize| {
        let (mut world, _db, _l) = baium_world();
        place_baium(&mut world, (0, 0, 0));
        seed_threat(&mut world, 201, 9_000);
        wound_baium_to(&mut world, fraction);
        world.force_roll(99);
        world.force_rolls(std::iter::repeat_n(10, misses));
        world.force_roll(9);
        baium::manage_skills(&mut world, BAIUM_OID).unwrap().1
    };

    let above_75 = [ENERGY_WAVE, EARTH_QUAKE, BAIUM_ATTACK, BAIUM_ATTACK];
    let above_50 = [GROUP_HOLD, ENERGY_WAVE, EARTH_QUAKE, BAIUM_ATTACK];
    let below_50 = [THUNDERBOLT, GROUP_HOLD, ENERGY_WAVE, EARTH_QUAKE];
    for (fraction, pool) in [
        (1.0, above_75),
        (0.76, above_75),
        (0.75, above_50),
        (0.51, above_50),
        (0.5, below_50),
        (0.1, below_50),
    ] {
        assert_eq!(
            [0, 1, 2, 3].map(|misses| option_at(fraction, misses)),
            pool,
            "at {fraction} of his health"
        );
    }
}

#[test]
fn all_rolls_missing_falls_back_to_the_basic_attack() {
    let (mut world, _db, _l) = baium_world();
    place_baium(&mut world, (0, 0, 0));
    seed_threat(&mut world, 201, 9_000);

    world.force_roll(99);
    for _ in 0..4 {
        world.force_roll(99);
    }
    let (_, skill) = baium::manage_skills(&mut world, BAIUM_OID).unwrap();
    assert_eq!(skill, BAIUM_ATTACK);
}

#[test]
fn an_empty_threat_table_yields_no_action() {
    let (mut world, _db, _l) = baium_world();
    place_baium(&mut world, (0, 0, 0));
    assert!(baium::manage_skills(&mut world, BAIUM_OID).is_none());
}

#[test]
fn a_hit_makes_baium_cast() {
    let (mut world, _db, _l) = baium_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 20, 0);
    place_baium(&mut world, (0, 0, 0));
    set_mp_pool(&mut world, BAIUM_OID, 10_000.0, 10_000);
    stub_skill(&mut world, 4127, 1);
    add_hate(&mut world, BAIUM_OID, PLAYER, 1.0, 0.0);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, BAIUM_OID);
    drain(&mut rx);

    world.force_roll(0);
    world.force_roll(99);
    for _ in 0..6 {
        world.force_roll(99);
    }
    baium::on_baium_damage(&mut world, BAIUM_OID, PLAYER, 500, true);

    let casts = drain_count(&mut rx, 0x48);
    assert_eq!(casts, 1, "the damage hook chose a skill and cast it");
}

#[test]
fn the_archangels_outlast_a_killed_baium_only() {
    for (label, killed, left) in [("killed", true, 1), ("gone", false, 0)] {
        let (mut world, _db, _l) = baium_world();
        if killed {
            insert_baium(&mut world, 3); // DEAD
        }
        place_baium(&mut world, (0, 0, 0));
        mark_dead(&mut world, BAIUM_OID);
        add_test_npc(&mut world, 601, ARCHANGEL, "Monster", 75, 150, 150, 0);
        assert_eq!(npc_count(&mut world, ARCHANGEL), 1);
        let before = world.scheduler.len();

        baium::handle_select_target(&mut world);

        assert_eq!(npc_count(&mut world, ARCHANGEL), left, "{label}");
        assert_eq!(world.scheduler.len(), before, "{label}: the beat stopped");
    }
}

use crate::game_loop::npc::bosses::baium::{BAIUM_STONE, BaiumWaker};

fn insert_baium(world: &mut World, status: i32) {
    world.grand_bosses.insert(
        BAIUM,
        model::grand_boss::GrandBoss {
            loc_x: 116_033,
            loc_y: 17_447,
            loc_z: 10_107,
            heading: 40_188,
            status,
            ..test_grand_boss(BAIUM)
        },
    );
}

#[test]
fn at_rest_or_waiting_baium_is_a_stone() {
    for status in [0, 1] {
        let (mut world, _db, _l) = baium_world();
        insert_baium(&mut world, status);
        let b = world.grand_bosses.get(&BAIUM).unwrap().clone();

        baium::spawn_from_record(&mut world, &b);

        assert_eq!(npc_count(&mut world, BAIUM_STONE), 1, "status {status}");
        assert_eq!(npc_count(&mut world, BAIUM), 0, "status {status}: no boss");
        assert_eq!(baium_status(&world), 0, "status {status}: ALIVE now");
    }
}

#[test]
fn waking_the_stone_raises_baium() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 0); // ALIVE
    add_test_npc(
        &mut world,
        700,
        BAIUM_STONE,
        "Folk",
        75,
        116_033,
        17_447,
        10_107,
    );
    let before = world.scheduler.len();

    let raised = baium::wake_up(&mut world, 700, PLAYER);

    assert!(raised.is_some(), "the wake took");
    assert_eq!(baium_status(&world), 2, "IN_FIGHT — entry is now locked");
    assert_eq!(npc_count(&mut world, BAIUM_STONE), 0, "the statue is gone");
    assert_eq!(npc_count(&mut world, BAIUM), 1, "the boss is up");
    assert!(world.scheduler.len() > before, "the cinematic is armed");
}

#[test]
fn a_woken_baium_cannot_be_woken_again() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2); // IN_FIGHT
    add_test_npc(&mut world, 700, BAIUM_STONE, "Folk", 75, 0, 0, 0);

    let raised = baium::wake_up(&mut world, 700, PLAYER);

    assert!(raised.is_none(), "the second wake was refused");
    assert_eq!(npc_count(&mut world, BAIUM), 0, "no second boss spawned");
}

#[test]
fn the_final_beat_spawns_archangels_and_engages() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2); // IN_FIGHT
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    place_baium(&mut world, STONE_SPOT);
    world
        .objects
        .add_components(&BAIUM_OID, model::components::combat::Immobilized);
    world
        .objects
        .add_components(&BAIUM_OID, BaiumWaker { player_oid: PLAYER });

    // Step 5 is SPAWN_ARCHANGEL.
    baium::handle_cinematic_step(&mut world, 5);

    assert_eq!(npc_count(&mut world, ARCHANGEL), 5, "the guardians arrived");
    assert!(
        !world
            .objects
            .has_component::<model::components::combat::Immobilized>(&BAIUM_OID),
        "Baium is free to move — his AI is back"
    );
    let hate = hate_on(&world, BAIUM_OID, PLAYER);
    assert!(hate > 0.0, "Baium engaged the waker");
}

#[test]
fn in_fight_status_recovers_the_live_boss() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2); // IN_FIGHT
    {
        let record = world.grand_bosses.get_mut(&BAIUM).unwrap();
        record.current_hp = 40_000.0;
        record.current_mp = 1_234.0;
    }
    let b = world.grand_bosses.get(&BAIUM).unwrap().clone();

    baium::spawn_from_record(&mut world, &b);

    assert_eq!(npc_count(&mut world, BAIUM), 1, "the live boss is back");
    assert_eq!(npc_count(&mut world, BAIUM_STONE), 0, "no statue");
    assert_eq!(npc_count(&mut world, ARCHANGEL), 5, "his guardians too");
    let boss = npcs_of(&mut world, BAIUM)[0];
    let v = nvit(&world, boss);
    assert!(v.max_hp > 40_000, "the stored HP is a wounded boss's");
    assert_eq!((v.cur_hp, v.cur_mp), (40_000.0, 1_234.0), "as wounded");
}

fn archangel_on_post() -> World {
    let (mut world, _db, _l) = baium_world();
    insert_lair_zone(&mut world);
    place_baium(&mut world, STONE_SPOT);
    add_test_npc(
        &mut world, 601, ARCHANGEL, "Monster", 75, 114_880, 16_236, 10_136,
    );
    world
}

/// Archangels pick targets only inside the boss zone and measure the 1000 reach
/// in 3D, so a player on the floor below is invisible to them.
#[test]
fn an_archangel_ignores_a_player_on_the_floor_below_the_zone() {
    let mut world = archangel_on_post();
    let _below = ingame_player(&mut world, 1, 500, 114_804, 16_197, 9_208);

    baium::handle_select_target(&mut world);
    let hate_below = hate_on(&world, 601, 500);
    assert_eq!(
        hate_below, 0.0,
        "a player below the boss zone must not be engaged through the floor"
    );

    let _inside = ingame_player(&mut world, 2, 501, 114_900, 16_240, 10_100);
    baium::handle_select_target(&mut world);
    let hate_inside = hate_on(&world, 601, 501);
    assert!(hate_inside > 0.0, "the in-zone player is still engaged");
}

#[test]
fn an_archangel_abandons_a_target_that_left_the_zone() {
    let mut world = archangel_on_post();
    // Checks the entry itself: `hate_on` reads 0 with or without one.
    let hates = |world: &World| world.comp::<AggroList>(601).0.contains_key(&500);
    let _rx = ingame_player(&mut world, 1, 500, 114_900, 16_240, 10_100);
    baium::handle_select_target(&mut world);
    assert!(hates(&world), "engaged while inside");

    set_position(&mut world, 500, (114_804, 16_197, 9_208));
    baium::handle_select_target(&mut world);
    assert!(
        !hates(&world),
        "the departed player's hate entry is dropped"
    );
}

use crate::game_loop::npc::bosses::baium::{EntryOutcome, TELE_CUBE};

#[test]
fn the_vortex_reads_the_fight_before_the_fabric() {
    let (mut world, _db, _l) = baium_world();
    for (label, status, fabric, expected) in [
        ("asleep, a fabric", 0, true, EntryOutcome::Admitted),
        ("asleep, no fabric", 0, false, EntryOutcome::NoFabric),
        ("in the fight, no fabric", 2, false, EntryOutcome::InFight),
        ("dead, no fabric", 3, false, EntryOutcome::Dead),
    ] {
        insert_baium(&mut world, status);
        assert_eq!(baium::entry_outcome(&world, fabric), expected, "{label}");
    }
}

#[test]
fn the_exit_scatters_to_a_surface_point() {
    let (mut world, _db, _l) = baium_world();
    world.force_roll(1);
    world.force_roll(40);
    world.force_roll(60);

    let (x, y, z) = baium::random_exit(&mut world);

    assert_eq!((x, y, z), (113_824 + 40, 10_448 + 60, -5_164));
}

use crate::game_loop::npc::bosses::boss_threat;
use crate::game_loop::npc::bosses::combat::{BossCombat, anti_strider};

#[test]
fn a_thirty_minute_idle_reverts_baium_to_stone() {
    let (mut world, _db, _l) = lair_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    let outsider = PLAYER + 1;
    let _rx2 = ingame_player(&mut world, 2, outsider, 0, 0, 0);
    world.objects.add_components(
        &BAIUM_OID,
        BossCombat {
            last_attack_tick: 0,
            ..Default::default()
        },
    );
    world.tick = 18_001;

    world.force_rolls([0, 0, 0]);
    baium::handle_check_attack(&mut world, BAIUM_OID);

    assert_eq!(baium_status(&world), 0, "reverted to ALIVE");
    assert_eq!(npc_count(&mut world, BAIUM_STONE), 1, "the statue is back");
    assert_eq!(npc_count(&mut world, BAIUM), 0, "the live boss was cleared");
    assert_eq!(pos(&world, PLAYER), (108_784, 16_000), "sent out");
    assert_eq!(pos(&world, outsider), (0, 0), "not in the lair, left alone");
}

#[test]
fn a_recently_hit_baium_keeps_fighting() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2); // IN_FIGHT
    place_baium(&mut world, STONE_SPOT);
    world.tick = 10_000;
    world.objects.add_components(
        &BAIUM_OID,
        BossCombat {
            last_attack_tick: world.tick,
            ..Default::default()
        },
    );
    let before = world.scheduler.len();

    baium::handle_check_attack(&mut world, BAIUM_OID);

    assert_eq!(baium_status(&world), 2, "still IN_FIGHT");
    assert_eq!(npc_count(&mut world, BAIUM), 1, "still up");
    assert!(world.scheduler.len() > before, "the beat re-armed");
}

#[test]
fn a_wounded_idle_baium_heals_itself() {
    let (mut world, _db, _l) = baium_world();
    stub_skill(&mut world, 4135, 1);
    insert_baium(&mut world, 2); // IN_FIGHT
    place_baium(&mut world, STONE_SPOT);
    set_mp_pool(&mut world, BAIUM_OID, 10_000.0, 10_000);
    wound_baium_to(&mut world, 0.5);
    world.tick = 5_000;
    world.objects.add_components(
        &BAIUM_OID,
        BossCombat {
            last_attack_tick: 2_000,
            ..Default::default()
        },
    );

    baium::handle_check_attack(&mut world, BAIUM_OID);

    assert!(
        world.objects.has_component::<Casting>(&BAIUM_OID),
        "Baium began healing himself"
    );
    assert_eq!(
        baium_status(&world),
        2,
        "the heal window does not reset the fight"
    );
}

#[test]
fn the_lair_is_emptied_after_the_kill() {
    let (mut world, _db, _l) = baium_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    let before = world.scheduler.len();
    assert_eq!(npc_count(&mut world, TELE_CUBE), 0);

    baium::on_baium_killed(&mut world);
    assert_eq!(npc_count(&mut world, TELE_CUBE), 1, "the cube dropped");
    assert!(world.scheduler.len() > before, "CLEAR_ZONE is armed");

    world.force_roll(0);
    world.force_roll(0);
    world.force_roll(0);
    baium::clear_zone(&mut world);

    assert_eq!(npc_count(&mut world, TELE_CUBE), 0, "the cube despawned");
    assert_eq!(
        pos(&world, PLAYER),
        (108_784, 16_000),
        "the straggler was sent out"
    );
}
fn insert_lair_zone(world: &mut World) {
    world.data.zone_data.insert(data::zone_data::Zone {
        id: 70051,
        name: "baium_no_restart".into(),
        sayune_map_id: -1,
        ..test_zone(
            data::zone_data::ZoneKind::NoRestart,
            Territory {
                form: data::spawn_data::ZoneForm::Cuboid {
                    x1: 113_000,
                    x2: 118_000,
                    y1: 14_000,
                    y2: 19_000,
                },
                min_z: 10_061,
                max_z: 11_061,
            },
        )
    });
}

#[test]
fn baium_names_his_waker_when_he_strikes() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    place_baium(&mut world, STONE_SPOT);
    world
        .objects
        .add_components(&BAIUM_OID, BaiumWaker { player_oid: PLAYER });
    drain(&mut rx);

    // Step 4 is PLAYER_KILL.
    baium::handle_cinematic_step(&mut world, 4);

    let says: Vec<Vec<u8>> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == 0x30)
        .collect();
    assert!(
        says.iter()
            .any(|p| p.windows(4).any(|w| w == 22_937i32.to_le_bytes())),
        "NpcString 22937 said"
    );
}

#[test]
fn a_skill_hit_on_baium_is_not_weighted_as_melee() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2);
    place_baium(&mut world, (20, 0, 0));
    {
        let v = world.vitals_mut(BAIUM_OID);
        v.max_hp = 1_000_000;
        v.cur_hp = 1_000_000.0;
    }
    let _rx = ingame_player(&mut world, 1, PLAYER, 40, 0, 0);
    // A bigger threat holds the top, so the decay never touches this entry.
    seed_threat(&mut world, 201, 9_000_000);
    crate::game_loop::combat::npc_receive_damage(
        &mut world,
        BAIUM_OID,
        PLAYER,
        300.0,
        crate::game_loop::combat::DamageHit {
            skill: true,
            ..Default::default()
        },
    );
    let t = threat(&world, BAIUM_OID);
    let v = t.iter().find(|(id, _)| *id == PLAYER).map_or(0, |s| s.1);
    // The top band adds up to 3000 of random threat.
    assert!(
        ((300 / 3) * 20..(300 / 3) * 20 + 3000).contains(&v),
        "the ladder's (300/3)*20 plus up to 3000, not 300*1000: {v}"
    );
}

#[test]
fn the_cube_exit_bypass_reaches_the_script() {
    let (mut world, _db, _l) = baium_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    add_test_npc(
        &mut world,
        NPC_OID + 120,
        TELE_CUBE,
        "Folk",
        75,
        116_010,
        17_400,
        10_107,
    );
    world
        .objects
        .add_components(&PLAYER, LastFolkNpc(NPC_OID + 120));
    bypass(&mut world, 1, "Script Baium EXIT");
    let pos = *world.position(PLAYER);
    assert!(pos.z < 5_000, "sent down to the surface: {pos:?}");
}

use crate::game_loop::scheduler::ScheduledTask;
use data::model::components::combat::CoreAiDisabled;

fn lair_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = baium_world();
    insert_lair_zone(&mut world);
    insert_baium(&mut world, 2); // IN_FIGHT
    place_baium(&mut world, STONE_SPOT);
    (world, db, l)
}

#[test]
fn baium_seats_whoever_he_sees_and_holds_clerics_harder() {
    let (mut world, _db, _l) = lair_world();
    wound_baium_to(&mut world, 0.2);
    let cleric = PLAYER;
    let fighter = PLAYER + 1;
    let _rx = ingame_player(&mut world, 1, cleric, 116_000, 17_400, 10_107);
    let _rx2 = ingame_player(&mut world, 2, fighter, 116_050, 17_400, 10_107);
    world.player_mut(cleric).class_id = 16;
    world.data.categories.insert_for_test("CLERIC_GROUP", &[16]);

    world.force_rolls([0, 0]);
    baium::on_creature_see(&mut world, BAIUM_OID, cleric);
    baium::on_creature_see(&mut world, BAIUM_OID, fighter);
    let slots = threat(&world, BAIUM_OID);
    assert!(slots.contains(&(cleric, 10_000)) && slots.contains(&(fighter, 10_000)));

    world.objects.add_components(
        &BAIUM_OID,
        BossThreat {
            slots: [(cleric, 5_000), (fighter, 5_000), (0, 0)],
        },
    );
    world.force_rolls([7, 9]);
    baium::on_creature_see(&mut world, BAIUM_OID, cleric);
    baium::on_creature_see(&mut world, BAIUM_OID, fighter);
    assert_eq!(
        threat(&world, BAIUM_OID),
        [(cleric, 10_007), (fighter, 5_000), (0, 0)],
        "the cleric (below 11000) is raised again, the fighter (above 2000) is not"
    );
}

#[test]
fn baium_seats_no_one_outside_the_lair_and_no_npc() {
    let (mut world, _db, _l) = lair_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 9_208);
    add_test_npc(
        &mut world, 601, ARCHANGEL, "Monster", 75, 115_792, 16_608, 10_136,
    );

    baium::on_creature_see(&mut world, BAIUM_OID, PLAYER);
    baium::on_creature_see(&mut world, BAIUM_OID, 601);

    assert_eq!(threat(&world, BAIUM_OID), [(0, 0); 3]);
}

#[test]
fn after_a_spell_baium_chooses_again_and_is_put_back() {
    let (mut world, _db, _l) = baium_world();
    insert_lair_zone(&mut world);
    insert_baium(&mut world, 2);
    place_baium(&mut world, (112_000, 17_447, 10_107));

    crate::game_loop::quests::notify_spell_finished(&mut world, BAIUM_OID, BAIUM, 4127, 0);

    let at = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .find(|(_, t)| {
            *t == ScheduledTask::BaiumManageSkills {
                baium_oid: BAIUM_OID,
            }
        })
        .map(|(tick, _)| tick);
    assert_eq!(at, Some(world.tick + 10), "MANAGE_SKILLS in 1 s");
    let p = *world.position(BAIUM_OID);
    assert_eq!(
        (p.x, p.y, p.z),
        (116_033, 17_447, 10_112),
        "back on his spot (teleToLocation's z + 5)"
    );
}

#[test]
fn baium_chooses_no_skill_with_his_ai_off_or_out_of_combat() {
    let (mut world, _db, _l) = lair_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    set_mp_pool(&mut world, BAIUM_OID, 10_000.0, 10_000);
    stub_skill(&mut world, 4127, 1);
    world.force_roll(0);
    boss_threat::refresh_threat(&mut world, BAIUM_OID, PLAYER, 9_000, 9_000);

    baium::manage_and_cast(&mut world, BAIUM_OID);
    assert_eq!(casting_skill(&world, BAIUM_OID), None, "out of combat");

    add_hate(&mut world, BAIUM_OID, PLAYER, 1.0, 0.0);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, BAIUM_OID);
    world.objects.add_components(&BAIUM_OID, CoreAiDisabled);
    baium::manage_and_cast(&mut world, BAIUM_OID);
    assert_eq!(casting_skill(&world, BAIUM_OID), None, "AI off");

    world.objects.remove_component::<CoreAiDisabled>(&BAIUM_OID);
    world.force_rolls([99, 99, 99]);
    baium::manage_and_cast(&mut world, BAIUM_OID);
    assert_eq!(casting_skill(&world, BAIUM_OID), Some(4127));
}

fn archangel_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = lair_world();
    add_test_npc(
        &mut world, 601, ARCHANGEL, "Monster", 75, 115_792, 16_608, 10_136,
    );
    set_mp_pool(&mut world, 601, 10_000.0, 10_000);
    for id in [4132, 4133] {
        stub_skill(&mut world, id, 1);
    }
    world.objects.add_components(
        &BAIUM_OID,
        BossCombat {
            last_attack_tick: 0,
            ..Default::default()
        },
    );
    (world, db, l)
}

#[test]
fn a_struck_archangel_spears_back() {
    let (mut world, _db, _l) = archangel_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 115_800, 16_650, 10_136);
    world.tick = 5_000;

    world.force_rolls([9, 99]);
    crate::game_loop::quests::notify_attack(&mut world, PLAYER, 601, ARCHANGEL, None, false, 10.0);

    assert_eq!(casting_skill(&world, 601), Some(4132));
    assert_eq!(
        world.comp::<BossCombat>(BAIUM_OID).last_attack_tick,
        5_000,
        "Baium's inactivity clock was reset"
    );
}

#[test]
fn a_hurt_archangel_heals_itself() {
    let (mut world, _db, _l) = archangel_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 115_800, 16_650, 10_136);

    world.force_rolls([99, 0]);
    baium::on_archangel_attacked(&mut world, 601, PLAYER);
    assert_eq!(casting_skill(&world, 601), None, "healthy: no heal");

    {
        let v = world.vitals_mut(601);
        v.cur_hp = f64::from(v.max_hp) * 0.4;
    }
    world.force_rolls([99, 4]);
    baium::on_archangel_attacked(&mut world, 601, PLAYER);
    assert_eq!(casting_skill(&world, 601), Some(4133));
}

#[test]
fn a_strayed_waker_is_replaced_by_a_player_in_the_lair() {
    let (mut world, _db, _l) = lair_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let other = PLAYER + 1;
    let _rx2 = ingame_player(&mut world, 2, other, 115_000, 16_000, 10_100);
    world
        .objects
        .add_components(&BAIUM_OID, BaiumWaker { player_oid: PLAYER });

    // Step 3 is PLAYER_PORT.
    baium::handle_cinematic_step(&mut world, 3);

    assert_eq!(
        pos(&world, other),
        (115_910, 17_337),
        "the stand-in was fetched"
    );
    assert_eq!(pos(&world, PLAYER), (0, 0), "the strayed waker was not");
    assert_eq!(
        world
            .objects
            .get_component::<BaiumWaker>(&BAIUM_OID)
            .map(|w| w.player_oid),
        Some(other)
    );
}

#[test]
fn a_strayed_waker_is_not_struck() {
    const GIFT: i32 = 4136;
    for (spot, struck) in [((116_000, 17_400, 10_107), true), ((0, 0, 0), false)] {
        let (mut world, _db, _l) = lair_world();
        stub_skill(&mut world, GIFT, 1);
        let mut rx = ingame_player(&mut world, 1, PLAYER, spot.0, spot.1, spot.2);
        let mut rx2 = ingame_player(&mut world, 2, PLAYER + 1, 115_900, 17_400, 10_107);
        world
            .objects
            .add_components(&BAIUM_OID, BaiumWaker { player_oid: PLAYER });
        drain(&mut rx);
        drain(&mut rx2);

        baium::handle_cinematic_step(&mut world, 4);

        assert_eq!(casting_skill(&world, BAIUM_OID), struck.then_some(GIFT));
        assert_eq!(says(&drain(&mut rx2), 22_937), struck, "heard in the lair");
        assert_eq!(says(&drain(&mut rx), 22_937), struck, "by the waker");
    }
}

#[test]
fn the_archangels_come_only_to_a_live_fight_and_baium_takes_a_living_target() {
    let (mut world, _db, _l) = lair_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    let other = PLAYER + 1;
    let _rx2 = ingame_player(&mut world, 2, other, 116_050, 17_400, 10_107);
    world.objects.add_components(
        &BAIUM_OID,
        (BaiumWaker { player_oid: PLAYER }, CoreAiDisabled),
    );
    world.vitals_mut(PLAYER).dead = true;

    world.grand_bosses.get_mut(&BAIUM).unwrap().status = 0;
    baium::handle_cinematic_step(&mut world, 5);
    assert_eq!(
        npc_count(&mut world, ARCHANGEL),
        0,
        "no fight, no archangels"
    );
    assert!(world.objects.has_component::<CoreAiDisabled>(&BAIUM_OID));

    world.grand_bosses.get_mut(&BAIUM).unwrap().status = 2;
    baium::handle_cinematic_step(&mut world, 5);
    assert_eq!(npc_count(&mut world, ARCHANGEL), 5);
    assert!(!world.objects.has_component::<CoreAiDisabled>(&BAIUM_OID));
    assert_eq!(
        hate_on(&world, BAIUM_OID, PLAYER),
        0.0,
        "not the dead waker"
    );
    assert!(hate_on(&world, BAIUM_OID, other) > 0.0, "the living player");
}

#[test]
fn an_archangel_switching_targets_forgets_the_old_one() {
    let (mut world, _db, _l) = lair_world();
    add_test_npc(
        &mut world, 601, ARCHANGEL, "Monster", 75, 114_880, 16_236, 10_136,
    );
    let gone = PLAYER;
    let near = PLAYER + 1;
    let _rx = ingame_player(&mut world, 1, gone, 114_900, 16_240, 9_000);
    let _rx2 = ingame_player(&mut world, 2, near, 114_900, 16_240, 10_100);
    add_hate(&mut world, 601, gone, 5_000.0, 0.0);

    baium::handle_select_target(&mut world);

    assert_eq!(
        hate_on(&world, 601, gone),
        0.0,
        "the departed one is forgotten"
    );
    assert!(
        hate_on(&world, 601, near) > 0.0,
        "the one in the lair is engaged"
    );
}

#[test]
fn a_huge_melee_hit_keeps_its_threat() {
    let (mut world, _db, _l) = baium_world();
    place_baium(&mut world, (20, 0, 0));
    let value = boss_threat::weighted_damage(&world, BAIUM_OID, 3_000_000, true).unwrap();
    assert_eq!(value, i32::MAX);
    world.force_roll(0);
    boss_threat::refresh_threat(&mut world, BAIUM_OID, PLAYER, value, value);
    assert_eq!(threat(&world, BAIUM_OID)[0], (PLAYER, i32::MAX));
}

//! Baium — archangels and the strider debuff.

use super::*;
use crate::game_loop::npc::bosses::baium;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::space::position::set_position;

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
        // As the dist: a monster's non-negative skill never lands on a
        // playable (`Skill.getTargetsAffected`).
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

fn has_debuff(world: &World, oid: i32) -> bool {
    has_buff(world, oid, ANTI_STRIDER)
}

/// Baium brings out five archangels. They are **not** in a minion table, so
/// nothing but the script would place them.
#[test]
fn baium_spawns_five_archangels() {
    let (mut world, _db, _l) = baium_world();
    baium::spawn_archangels(&mut world);
    assert_eq!(npc_count(&mut world, ARCHANGEL), 5);
}

/// A strider-mounted attacker is hindered.
#[test]
fn a_strider_rider_is_hindered() {
    let (mut world, _db, _l) = baium_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 20, 0, 0);
    {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&BAIUM_OID)
            .unwrap();
        v.max_mp = 10_000;
        v.cur_mp = 10_000.0;
    }
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .mount_type = MOUNT_STRIDER;

    crate::game_loop::npc::bosses::combat::anti_strider(&mut world, BAIUM_OID, PLAYER);
    for _ in 0..60 {
        advance_ticks(&mut world, 1);
    }
    assert!(has_debuff(&world, PLAYER), "the rider was hindered");
}

/// An unmounted attacker is left alone — the debuff is aimed at striders
/// specifically, not at everyone.
#[test]
fn an_unmounted_attacker_is_not_hindered() {
    let (mut world, _db, _l) = baium_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 20, 0, 0);

    crate::game_loop::npc::bosses::combat::anti_strider(&mut world, BAIUM_OID, PLAYER);
    for _ in 0..60 {
        advance_ticks(&mut world, 1);
    }
    assert!(!has_debuff(&world, PLAYER), "on foot, no debuff");
}

/// The debuff is cast **once**, not on every swing — Java guards on
/// `!isAffectedBySkill(4258)`.
#[test]
fn the_strider_debuff_is_not_recast_while_it_holds() {
    let (mut world, _db, _l) = baium_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 20, 0, 0);
    {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&BAIUM_OID)
            .unwrap();
        v.max_mp = 10_000;
        v.cur_mp = 10_000.0;
    }
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .mount_type = MOUNT_STRIDER;

    crate::game_loop::npc::bosses::combat::anti_strider(&mut world, BAIUM_OID, PLAYER);
    for _ in 0..60 {
        advance_ticks(&mut world, 1);
    }
    assert!(has_debuff(&world, PLAYER));
    while rx.try_recv().is_ok() {}

    // A second hit while it still holds must start no new cast.
    crate::game_loop::npc::bosses::combat::anti_strider(&mut world, BAIUM_OID, PLAYER);
    let casts = drain_count(&mut rx, 0x48); // MagicSkillUse
    assert_eq!(casts, 0, "already hindered, nothing recast");
}

// ---------------------------------------------------------------------------
// The threat table (slice 12)
// ---------------------------------------------------------------------------

use crate::game_loop::npc::bosses::boss_threat::BossThreat;

fn threat(world: &World, oid: i32) -> [(i32, i32); 3] {
    world
        .objects
        .get_component::<BossThreat>(&oid)
        .map(|t| t.slots)
        .unwrap_or_default()
}

fn wound_baium_to(world: &mut World, fraction: f64) {
    let v = world
        .objects
        .get_component_mut::<Vitals>(&BAIUM_OID)
        .unwrap();
    v.cur_hp = v.max_hp as f64 * fraction;
}

/// These two read the table straight after weighting, via `on_boss_damage`
/// rather than the `onAttack` hook — because the hook goes on to *choose* a
/// target, and choosing knocks the top threat down to 500 seven times out of
/// ten. That is Java's order (`refreshAiParams` then `manageSkills`), so the
/// weighting has to be observed where it is written, not after the boss has
/// acted on it.
///
/// **Melee threat is worth fifty times a caster's at full health** — `×1000`
/// against `(damage/3) × 20`. That asymmetry is the fight, so it is asserted
/// as a ratio rather than two independent numbers.
#[test]
fn melee_threat_dwarfs_caster_threat_at_full_health() {
    let (mut world, _db, _l) = baium_world();
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 20, 0, 0);
    let melee = PLAYER;
    let caster = PLAYER + 1;
    // No jitter, so the ladder alone decides.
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

/// **The caster weighting climbs as Baium weakens** — a caster who is beneath
/// notice at full health becomes a real threat below 25%.
#[test]
fn caster_threat_climbs_as_baium_weakens() {
    let weighted_at = |fraction: f64| {
        let (mut world, _db, _l) = baium_world();
        add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 20, 0, 0);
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

/// The table holds **three** attackers, and a fourth displaces the weakest —
/// not the oldest, and not nobody.
#[test]
fn a_fourth_attacker_displaces_the_weakest() {
    let (mut world, _db, _l) = baium_world();
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 20, 0, 0);
    for (oid, dmg) in [(101, 500), (102, 100), (103, 400)] {
        world.force_roll(0);
        boss_threat::refresh_threat(&mut world, BAIUM_OID, oid, dmg, dmg);
    }
    // 102 is the weakest at 100.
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

/// An attacker already on the table is **only raised when it is below the
/// floor** — repeated small hits don't ratchet a threat upward forever.
#[test]
fn an_existing_entry_is_not_ratcheted_by_small_hits() {
    let (mut world, _db, _l) = baium_world();
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 20, 0, 0);
    world.force_roll(0);
    boss_threat::refresh_threat(&mut world, BAIUM_OID, PLAYER, 10_000, 10_000);
    let after_big = threat(&world, BAIUM_OID)[0].1;

    // A small follow-up: its floor (50 + 1000) is far below the stored value,
    // so nothing changes.
    world.force_roll(0);
    boss_threat::refresh_threat(&mut world, BAIUM_OID, PLAYER, 50, 50);
    assert_eq!(
        threat(&world, BAIUM_OID)[0].1,
        after_big,
        "a small hit does not move a large threat"
    );
}

// ---------------------------------------------------------------------------
// Skill selection (slice 13)
// ---------------------------------------------------------------------------

const BAIUM_ATTACK: i32 = 4127;
const ENERGY_WAVE: i32 = 4128;
const EARTH_QUAKE: i32 = 4129;
const THUNDERBOLT: i32 = 4130;
const GROUP_HOLD: i32 = 4131;

/// Put an attacker on the table next to Baium so it survives pruning.
fn seed_threat(world: &mut World, oid: i32, value: i32) {
    add_test_npc(world, oid, ARCHANGEL, "Monster", 75, 20, 0, 0);
    world.force_roll(0);
    boss_threat::refresh_threat(world, BAIUM_OID, oid, value, value);
}

/// Baium acts on the **highest** threat.
#[test]
fn baium_targets_the_highest_threat() {
    let (mut world, _db, _l) = baium_world();
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 0, 0, 0);
    seed_threat(&mut world, 201, 100);
    seed_threat(&mut world, 202, 9_000);
    seed_threat(&mut world, 203, 500);

    world.force_roll(99); // skip the decay
    world.force_roll(99); // and the skill rolls
    world.force_roll(99);
    let (target, _) = baium::manage_skills(&mut world, BAIUM_OID).expect("a target");
    assert_eq!(target, 202, "the biggest threat");
}

/// **The rotation**: 70% of the time the chosen threat is knocked down to 500,
/// so Baium doesn't tunnel one player for the whole fight.
#[test]
fn the_top_threat_is_knocked_down_so_others_get_a_turn() {
    let (mut world, _db, _l) = baium_world();
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 0, 0, 0);
    seed_threat(&mut world, 201, 9_000);
    seed_threat(&mut world, 202, 4_000);

    world.force_roll(10); // < 70: the decay fires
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

/// A dead or fled attacker stops holding a slot.
#[test]
fn dead_and_distant_attackers_are_pruned() {
    let (mut world, _db, _l) = baium_world();
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 0, 0, 0);
    seed_threat(&mut world, 201, 9_000);
    seed_threat(&mut world, 202, 4_000);
    world
        .objects
        .get_component_mut::<Vitals>(&201)
        .unwrap()
        .dead = true;
    world.objects.get_component_mut::<Position>(&202).unwrap().x = 999_999;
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

/// **The skill pool widens as Baium weakens**: two options beyond his basic
/// attack above 75 %, three above 50 %, four below. Each is tried in its order
/// at 10 %, so missing the first `n` rolls and hitting the next shows the
/// `n`th. The last two bands of Java's ladder hold the same four.
#[test]
fn the_skill_pool_widens_as_baium_weakens() {
    let option_at = |fraction: f64, misses: usize| {
        let (mut world, _db, _l) = baium_world();
        add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 0, 0, 0);
        seed_threat(&mut world, 201, 9_000);
        wound_baium_to(&mut world, fraction);
        world.force_roll(99); // skip the decay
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

/// Every roll missing falls back to the basic attack — the common case.
#[test]
fn all_rolls_missing_falls_back_to_the_basic_attack() {
    let (mut world, _db, _l) = baium_world();
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 0, 0, 0);
    seed_threat(&mut world, 201, 9_000);

    world.force_roll(99); // no decay
    for _ in 0..4 {
        world.force_roll(99); // every skill roll misses
    }
    let (_, skill) = baium::manage_skills(&mut world, BAIUM_OID).unwrap();
    assert_eq!(skill, BAIUM_ATTACK);
    let _ = (EARTH_QUAKE,);
}

/// An empty table means nothing to act on.
#[test]
fn an_empty_threat_table_yields_no_action() {
    let (mut world, _db, _l) = baium_world();
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 0, 0, 0);
    assert!(baium::manage_skills(&mut world, BAIUM_OID).is_none());
}

/// **Baium casts too.** His `manage_skills` had existed since the threat slice
/// with no caller anywhere in the crate — he chose skills into the void and
/// only ever swung. The chooser being correct and tested is exactly what made
/// it invisible: nothing about it looked unfinished.
///
/// This asserts through the real damage hook, so it fails against the previous
/// commit for both bosses.
#[test]
fn a_hit_makes_baium_cast() {
    let (mut world, _db, _l) = baium_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 20, 0);
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 0, 0, 0);
    {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&BAIUM_OID)
            .unwrap();
        v.max_mp = 10_000;
        v.cur_mp = 10_000.0;
    }
    // BAIUM_ATTACK, the fallback every band ends on.
    world.data.skill_data.insert_for_test(Skill {
        id: 4127,
        level: 1,
        ..Default::default()
    });
    // In combat: the hit's own `addDamageHate` and stance already ran.
    add_hate(&mut world, BAIUM_OID, PLAYER, 1.0, 0.0);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, BAIUM_OID);
    while rx.try_recv().is_ok() {}

    // Jitter 0, no decay, then every ladder roll missing -> the basic attack.
    world.force_roll(0);
    world.force_roll(99);
    for _ in 0..6 {
        world.force_roll(99);
    }
    baium::on_baium_damage(&mut world, BAIUM_OID, PLAYER, 500, true);

    let casts = drain_count(&mut rx, 0x48); // MagicSkillUse
    assert_eq!(casts, 1, "the damage hook chose a skill and cast it");
}

/// A passive Archangel engages the nearest player when it re-picks its target
/// (Java `SELECT_TARGET`) — without this the archangels never fight.
#[test]
fn an_archangel_engages_a_nearby_player() {
    let (mut world, _db, _l) = baium_world();
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 0, 0, 0);
    let _rx = ingame_player(&mut world, 1, 500, 100, 100, 0);
    add_test_npc(&mut world, 601, ARCHANGEL, "Monster", 75, 150, 150, 0);
    baium::handle_select_target(&mut world);
    let hate = hate_of(&world, 601, 500);
    assert!(hate > 0.0, "the archangel engaged the intruder");
}

/// Baium gone without a kill (no DEAD record), his archangels leave with him.
#[test]
fn archangels_despawn_when_baium_dies() {
    let (mut world, _db, _l) = baium_world();
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&BAIUM_OID)
        .unwrap()
        .dead = true;
    add_test_npc(&mut world, 601, ARCHANGEL, "Monster", 75, 150, 150, 0);
    assert_eq!(npc_count(&mut world, ARCHANGEL), 1);

    baium::handle_select_target(&mut world);
    assert_eq!(
        npc_count(&mut world, ARCHANGEL),
        0,
        "the archangels left with Baium"
    );
}

// ---------------------------------------------------------------------------
// The sleeping stone + the wakeUp awakening
// ---------------------------------------------------------------------------

use crate::game_loop::npc::bosses::baium::{BAIUM_STONE, BaiumWaker};

/// Give Baium a grand-boss record at the given status.
fn insert_baium(world: &mut World, status: i32) {
    world.grand_bosses.insert(
        BAIUM,
        model::grand_boss::GrandBoss {
            boss_id: BAIUM,
            loc_x: 116_033,
            loc_y: 17_447,
            loc_z: 10_107,
            heading: 40_188,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status,
        },
    );
}

/// **At rest Baium is a stone statue, not the boss.** ALIVE spawns 29025, and no
/// live Baium (29020) — the old code spawned a fully-aggressive boss at boot.
#[test]
fn baium_rests_as_a_stone_when_alive() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 0); // ALIVE
    let b = world.grand_bosses.get(&BAIUM).unwrap().clone();

    baium::spawn_from_record(&mut world, &b);

    assert_eq!(
        npc_count(&mut world, BAIUM_STONE),
        1,
        "the statue is placed"
    );
    assert_eq!(npc_count(&mut world, BAIUM), 0, "the live boss is not");
}

/// WAITING (server died during the entry window) folds down to ALIVE and still
/// comes back as the statue.
#[test]
fn waiting_folds_to_a_stone() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 1); // WAITING
    let b = world.grand_bosses.get(&BAIUM).unwrap().clone();

    baium::spawn_from_record(&mut world, &b);

    assert_eq!(npc_count(&mut world, BAIUM_STONE), 1);
    assert_eq!(
        world.grand_bosses.get(&BAIUM).unwrap().status,
        0,
        "WAITING was folded to ALIVE"
    );
}

/// **Waking the stone raises Baium.** The status flips ALIVE→IN_FIGHT (locking
/// entry), the statue is removed, the live boss appears, and the cinematic is
/// armed.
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
    assert_eq!(
        world.grand_bosses.get(&BAIUM).unwrap().status,
        2,
        "IN_FIGHT — entry is now locked"
    );
    assert_eq!(npc_count(&mut world, BAIUM_STONE), 0, "the statue is gone");
    assert_eq!(npc_count(&mut world, BAIUM), 1, "the boss is up");
    assert!(world.scheduler.len() > before, "the cinematic is armed");
}

/// A second raid cannot wake an already-woken Baium — `wake_up` is a no-op
/// unless he is ALIVE, so two parties can't spawn two bosses.
#[test]
fn a_woken_baium_cannot_be_woken_again() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2); // IN_FIGHT already
    add_test_npc(&mut world, 700, BAIUM_STONE, "Folk", 75, 0, 0, 0);

    let raised = baium::wake_up(&mut world, 700, PLAYER);

    assert!(raised.is_none(), "the second wake was refused");
    assert_eq!(npc_count(&mut world, BAIUM), 0, "no second boss spawned");
}

/// **The cinematic's final beat starts the fight:** the archangels arrive,
/// Baium takes his AI back (the movement pin lifts) and he engages the waker.
#[test]
fn the_final_beat_spawns_archangels_and_engages() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2); // IN_FIGHT
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    add_test_npc(
        &mut world,
        BAIUM_OID,
        BAIUM,
        "GrandBoss",
        75,
        116_033,
        17_447,
        10_107,
    );
    world
        .objects
        .add_components(&BAIUM_OID, model::components::combat::Immobilized);
    world
        .objects
        .add_components(&BAIUM_OID, BaiumWaker { player_oid: PLAYER });

    // Step 5 is SPAWN_ARCHANGEL (the last beat).
    baium::handle_cinematic_step(&mut world, 5);

    assert_eq!(npc_count(&mut world, ARCHANGEL), 5, "the guardians arrived");
    assert!(
        !world
            .objects
            .has_component::<model::components::combat::Immobilized>(&BAIUM_OID),
        "Baium is free to move — his AI is back"
    );
    let hate = hate_of(&world, BAIUM_OID, PLAYER);
    assert!(hate > 0.0, "Baium engaged the waker");
}

/// A crash mid-fight recovers the **live** boss (not the statue) with his
/// archangels, at his stored HP and MP.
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

/// The 13F report: an archangel in the lobby (z 10 136) stood ~85 *2D* units
/// from a player on the tower floor below (z 9 208) and locked on straight
/// through the geometry. Java gates every pick on the boss zone
/// (`zone.isInsideZone(creature)`, `baium_no_restart` z 10 061 – 11 061) and
/// measures the 1000 reach in 3D — the player below must be invisible to it,
/// while a player actually in the lobby still gets engaged.
#[test]
fn an_archangel_ignores_a_player_on_the_floor_below_the_zone() {
    let (mut world, _db, _l) = baium_world();
    // `baium_no_restart` (70051), simplified to a cuboid over the lobby.
    insert_zone(&mut world);
    add_test_npc(
        &mut world,
        BAIUM_OID,
        BAIUM,
        "GrandBoss",
        75,
        116_033,
        17_447,
        10_107,
    );
    // The reported spot on 13F, right under archangel post 4.
    let _below = ingame_player(&mut world, 1, 500, 114_804, 16_197, 9_208);
    add_test_npc(
        &mut world, 601, ARCHANGEL, "Monster", 75, 114_880, 16_236, 10_136,
    );

    baium::handle_select_target(&mut world);
    let hate_below = hate_of(&world, 601, 500);
    assert_eq!(
        hate_below, 0.0,
        "a player below the boss zone must not be engaged through the floor"
    );

    // Control: a player actually inside the lobby zone is engaged.
    let _inside = ingame_player(&mut world, 2, 501, 114_900, 16_240, 10_100);
    baium::handle_select_target(&mut world);
    let hate_inside = hate_of(&world, 601, 501);
    assert!(hate_inside > 0.0, "the in-zone player is still engaged");
}

/// A hated player who leaves the boss zone is abandoned on the next re-pick
/// (Java's keep-branch requires `zone.isInsideZone(mostHated)`): the hate
/// entry goes away, so the generic attack loop stops chasing them out of the
/// room.
#[test]
fn an_archangel_abandons_a_target_that_left_the_zone() {
    let (mut world, _db, _l) = baium_world();
    insert_zone(&mut world);
    add_test_npc(
        &mut world,
        BAIUM_OID,
        BAIUM,
        "GrandBoss",
        75,
        116_033,
        17_447,
        10_107,
    );
    let _rx = ingame_player(&mut world, 1, 500, 114_900, 16_240, 10_100);
    add_test_npc(
        &mut world, 601, ARCHANGEL, "Monster", 75, 114_880, 16_236, 10_136,
    );
    baium::handle_select_target(&mut world);
    assert!(
        world
            .objects
            .get_component::<AggroList>(&601)
            .and_then(|a| a.0.get(&500))
            .is_some(),
        "engaged while inside"
    );

    // The player jumps down to 13F.
    set_position(&mut world, 500, (114_804, 16_197, 9_208));
    baium::handle_select_target(&mut world);
    assert!(
        world
            .objects
            .get_component::<AggroList>(&601)
            .and_then(|a| a.0.get(&500))
            .is_none(),
        "the departed player's hate entry is dropped"
    );
}

// ---------------------------------------------------------------------------
// Entry (Angelic Vortex), exit (teleport cube) and the death cube
// ---------------------------------------------------------------------------

use crate::game_loop::npc::bosses::baium::{EntryOutcome, TELE_CUBE};

/// A fabric-bearer is admitted while Baium sleeps.
#[test]
fn the_vortex_admits_a_fabric_bearer() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 0); // ALIVE
    assert_eq!(baium::entry_outcome(&world, true), EntryOutcome::Admitted);
}

/// No fabric, no crossing — the vortex is inert.
#[test]
fn the_vortex_is_inert_without_a_fabric() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 0); // ALIVE
    assert_eq!(baium::entry_outcome(&world, false), EntryOutcome::NoFabric);
}

/// **The fight's state is read before the fabric.** A player without a fabric
/// still sees "it's busy" mid-fight and "it's over" once Baium is dead — Java's
/// order, which a reordering would silently lose (they'd get NoFabric instead).
#[test]
fn state_is_reported_before_the_fabric_check() {
    let (mut world, _db, _l) = baium_world();

    insert_baium(&mut world, 2); // IN_FIGHT
    assert_eq!(
        baium::entry_outcome(&world, false),
        EntryOutcome::InFight,
        "busy beats no-fabric"
    );

    world.grand_bosses.get_mut(&BAIUM).unwrap().status = 3; // DEAD
    assert_eq!(
        baium::entry_outcome(&world, false),
        EntryOutcome::Dead,
        "over beats no-fabric"
    );
}

/// Killing Baium drops the exit cube where the raid can find it.
#[test]
fn killing_baium_drops_the_exit_cube() {
    let (mut world, _db, _l) = baium_world();
    assert_eq!(npc_count(&mut world, TELE_CUBE), 0);

    baium::on_baium_killed(&mut world);

    assert_eq!(npc_count(&mut world, TELE_CUBE), 1, "the way out appeared");
}

/// The cube scatters people to one of three surface points, jittered — never
/// dropping them back at a fixed, campable spot.
#[test]
fn the_exit_scatters_to_a_surface_point() {
    let (mut world, _db, _l) = baium_world();
    // roll(3) -> point 1, then the two +100 jitters.
    world.force_roll(1);
    world.force_roll(40);
    world.force_roll(60);

    let (x, y, z) = baium::random_exit(&mut world);

    assert_eq!((x, y, z), (113_824 + 40, 10_448 + 60, -5_164));
}

// ---------------------------------------------------------------------------
// CHECK_ATTACK — the idle reset and the self-heal
// ---------------------------------------------------------------------------

use crate::game_loop::npc::bosses::boss_threat;
use crate::game_loop::npc::bosses::combat::BossCombat;

/// **Thirty minutes with nobody landing a hit resets the fight:** the zone is
/// emptied, the sleeping stone goes back and Baium reverts to ALIVE (Java's
/// CHECK_ATTACK reset). `18_000` ticks = 30 min at 10 ticks/s.
#[test]
fn a_thirty_minute_idle_reverts_baium_to_stone() {
    let (mut world, _db, _l) = baium_world();
    lair_baium(&mut world); // IN_FIGHT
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
    world.tick = 18_001; // > 30 min since last_attack 0

    world.force_rolls([0, 0, 0]); // the first exit, no jitter
    baium::handle_check_attack(&mut world, BAIUM_OID);

    assert_eq!(
        world.grand_bosses.get(&BAIUM).unwrap().status,
        0,
        "reverted to ALIVE"
    );
    assert_eq!(npc_count(&mut world, BAIUM_STONE), 1, "the statue is back");
    assert_eq!(npc_count(&mut world, BAIUM), 0, "the live boss was cleared");
    assert_eq!(pos(&world, PLAYER), (108_784, 16_000), "sent out");
    assert_eq!(pos(&world, outsider), (0, 0), "not in the lair, left alone");
}

/// A hit within the window keeps Baium fighting and the beat re-arms.
#[test]
fn a_recently_hit_baium_keeps_fighting() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2); // IN_FIGHT
    add_test_npc(
        &mut world,
        BAIUM_OID,
        BAIUM,
        "GrandBoss",
        75,
        116_033,
        17_447,
        10_107,
    );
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

    assert_eq!(
        world.grand_bosses.get(&BAIUM).unwrap().status,
        2,
        "still IN_FIGHT"
    );
    assert_eq!(npc_count(&mut world, BAIUM), 1, "still up");
    assert!(world.scheduler.len() > before, "the beat re-armed");
}

/// Five idle minutes and below 75% HP → Baium heals himself (`HEAL_OF_BAIUM`),
/// rather than resetting — the window that lets a stalled raid recover is not
/// the same one that abandons the fight.
#[test]
fn a_wounded_idle_baium_heals_itself() {
    let (mut world, _db, _l) = baium_world();
    world.data.skill_data.insert_for_test(Skill {
        id: 4135,
        level: 1,
        ..Default::default()
    });
    insert_baium(&mut world, 2); // IN_FIGHT
    add_test_npc(
        &mut world,
        BAIUM_OID,
        BAIUM,
        "GrandBoss",
        75,
        116_033,
        17_447,
        10_107,
    );
    {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&BAIUM_OID)
            .unwrap();
        v.max_mp = 10_000;
        v.cur_mp = 10_000.0;
        v.cur_hp = v.max_hp as f64 * 0.5; // wounded, below 75%
    }
    world.tick = 5_000;
    world.objects.add_components(
        &BAIUM_OID,
        BossCombat {
            last_attack_tick: 2_000, // 3_000 ticks (5 min) idle — heal, not reset
            ..Default::default()
        },
    );

    baium::handle_check_attack(&mut world, BAIUM_OID);

    assert!(
        world.objects.has_component::<Casting>(&BAIUM_OID),
        "Baium began healing himself"
    );
    assert_eq!(
        world.grand_bosses.get(&BAIUM).unwrap().status,
        2,
        "the heal window does not reset the fight"
    );
}

/// Fifteen minutes after the kill the lair is force-emptied: the exit cube
/// despawns and any straggler is sent to the surface (Java's post-kill
/// `CLEAR_ZONE`).
#[test]
fn the_lair_is_emptied_after_the_kill() {
    let (mut world, _db, _l) = baium_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    let before = world.scheduler.len();

    baium::on_baium_killed(&mut world);
    assert_eq!(npc_count(&mut world, TELE_CUBE), 1, "the cube dropped");
    assert!(world.scheduler.len() > before, "CLEAR_ZONE is armed");

    // The 900 s timer fires: cube gone, straggler ousted to the first exit.
    world.force_roll(0); // exit point 0
    world.force_roll(0); // x jitter
    world.force_roll(0); // y jitter
    baium::clear_zone(&mut world);

    assert_eq!(npc_count(&mut world, TELE_CUBE), 0, "the cube despawned");
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    assert_eq!((p.x, p.y), (108_784, 16_000), "the straggler was sent out");
}
fn hate_of(world: &World, of: i32, to: i32) -> f64 {
    world
        .objects
        .get_component::<AggroList>(&of)
        .and_then(|a| a.0.get(&to))
        .map(|h| h.hate)
        .unwrap_or(0.0)
}

fn insert_zone(world: &mut World) {
    world.data.zone_data.insert(data::zone_data::Zone {
        id: 70051,
        name: "baium_no_restart".into(),
        kind: data::zone_data::ZoneKind::NoRestart,
        territory: Territory {
            form: data::spawn_data::ZoneForm::Cuboid {
                x1: 113_000,
                x2: 118_000,
                y1: 14_000,
                y2: 19_000,
            },
            min_z: 10_061,
            max_z: 11_061,
        },
        castle_id: 0,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        sayune_shut: false,
        rules: Default::default(),
        teleport: None,
    });
}

/// `PLAYER_KILL` greets the waker by name ("How dare you wake me!") as the
/// gift skill lands.
#[test]
fn baium_names_his_waker_when_he_strikes() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    add_test_npc(
        &mut world,
        BAIUM_OID,
        BAIUM,
        "GrandBoss",
        75,
        116_033,
        17_447,
        10_107,
    );
    world
        .objects
        .add_components(&BAIUM_OID, BaiumWaker { player_oid: PLAYER });
    while rx.try_recv().is_ok() {}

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

/// A skill hit is not weighted as a melee swing: Java's ×1000 is only for
/// `skill == null`; at full health a skill goes by `(damage / 3) × 20`.
#[test]
fn a_skill_hit_on_baium_is_not_weighted_as_melee() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 2);
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 20, 0, 0);
    // Healthy, so the hit stays in the top band of the ladder.
    {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&BAIUM_OID)
            .unwrap();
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
    let v = t
        .iter()
        .find(|(id, _)| *id == PLAYER)
        .map(|s| s.1)
        .unwrap_or(0);
    // `refreshAiParams` adds `Rnd.get(3000)` to the ladder's top band.
    assert!(
        ((300 / 3) * 20..(300 / 3) * 20 + 3000).contains(&v),
        "the ladder's (300/3)*20 plus up to 3000, not 300*1000: {v}"
    );
}

/// The dist pages' buttons are `Script Baium ENTER` / `WAKE_UP` / `EXIT`; the
/// cube's `EXIT` sends the player to the surface through the real router.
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
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script Baium EXIT"));
    let pos = world
        .objects
        .get_component::<Position>(&PLAYER)
        .copied()
        .unwrap();
    assert!(pos.z < 5_000, "sent down to the surface: {pos:?}");
}

// ---------------------------------------------------------------------------
// Round 6: creature-see threat, the follow-up after a spell, the archangels'
// skills, and the cinematic's fallbacks
// ---------------------------------------------------------------------------

use crate::game_loop::scheduler::ScheduledTask;
use data::model::components::combat::CoreAiDisabled;

/// Baium on his spot inside the (simplified) lair zone, with the zone loaded.
fn lair_baium(world: &mut World) {
    insert_zone(world);
    insert_baium(world, 2); // IN_FIGHT
    add_test_npc(
        world,
        BAIUM_OID,
        BAIUM,
        "GrandBoss",
        75,
        116_033,
        17_447,
        10_107,
    );
}

fn casting(world: &World, oid: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Casting>(&oid)
        .map(|c| c.0.skill_id)
}

/// `onCreatureSee`: a player Baium sees in the lair takes a slot before any
/// blow; a cleric is refreshed against `aggro + 1000` with the aggro rising as
/// he weakens (10000 below a quarter), anyone else against 2000.
#[test]
fn baium_seats_whoever_he_sees_and_holds_clerics_harder() {
    let (mut world, _db, _l) = baium_world();
    lair_baium(&mut world);
    wound_baium_to(&mut world, 0.2);
    let cleric = PLAYER;
    let fighter = PLAYER + 1;
    let _rx = ingame_player(&mut world, 1, cleric, 116_000, 17_400, 10_107);
    let _rx2 = ingame_player(&mut world, 2, fighter, 116_050, 17_400, 10_107);
    world
        .objects
        .get_component_mut::<Player>(&cleric)
        .unwrap()
        .class_id = 16; // Bishop
    world.data.categories.insert_for_test("CLERIC_GROUP", &[16]);

    // First sight: both seated at 10000 + jitter.
    world.force_rolls([0, 0]);
    baium::on_creature_see(&mut world, BAIUM_OID, cleric);
    baium::on_creature_see(&mut world, BAIUM_OID, fighter);
    let slots = threat(&world, BAIUM_OID);
    assert!(slots.contains(&(cleric, 10_000)) && slots.contains(&(fighter, 10_000)));

    // Both knocked down to 5000, then seen again.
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

/// Only players (and their summons) in the lair are seated: not someone
/// outside the zone, not an NPC — not even his own archangels.
#[test]
fn baium_seats_no_one_outside_the_lair_and_no_npc() {
    let (mut world, _db, _l) = baium_world();
    lair_baium(&mut world);
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 9_208);
    add_test_npc(
        &mut world, 601, ARCHANGEL, "Monster", 75, 115_792, 16_608, 10_136,
    );

    baium::on_creature_see(&mut world, BAIUM_OID, PLAYER);
    baium::on_creature_see(&mut world, BAIUM_OID, 601);

    assert_eq!(threat(&world, BAIUM_OID), [(0, 0); 3]);
}

/// `onSpellFinished` through the real hook: Baium chooses again a second
/// later, and, dragged out of the lair, is put back on his spot.
#[test]
fn after_a_spell_baium_chooses_again_and_is_put_back() {
    let (mut world, _db, _l) = baium_world();
    insert_zone(&mut world);
    insert_baium(&mut world, 2);
    add_test_npc(
        &mut world,
        BAIUM_OID,
        BAIUM,
        "GrandBoss",
        75,
        112_000,
        17_447,
        10_107,
    );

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
    let p = *world.objects.get_component::<Position>(&BAIUM_OID).unwrap();
    assert_eq!(
        (p.x, p.y, p.z),
        (116_033, 17_447, 10_112),
        "back on his spot (teleToLocation's z + 5)"
    );
}

/// `manageSkills` returns at once during the cinematic (`isCoreAIDisabled`)
/// and out of combat (`!isInCombat`).
#[test]
fn baium_chooses_no_skill_with_his_ai_off_or_out_of_combat() {
    let (mut world, _db, _l) = baium_world();
    lair_baium(&mut world);
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&BAIUM_OID)
            .unwrap();
        v.max_mp = 10_000;
        v.cur_mp = 10_000.0;
    }
    world.data.skill_data.insert_for_test(Skill {
        id: 4127,
        level: 1,
        ..Default::default()
    });
    world.force_roll(0);
    boss_threat::refresh_threat(&mut world, BAIUM_OID, PLAYER, 9_000, 9_000);

    baium::manage_and_cast(&mut world, BAIUM_OID);
    assert_eq!(casting(&world, BAIUM_OID), None, "out of combat");

    add_hate(&mut world, BAIUM_OID, PLAYER, 1.0, 0.0);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, BAIUM_OID);
    world.objects.add_components(&BAIUM_OID, CoreAiDisabled);
    baium::manage_and_cast(&mut world, BAIUM_OID);
    assert_eq!(casting(&world, BAIUM_OID), None, "AI off");

    world.objects.remove_component::<CoreAiDisabled>(&BAIUM_OID);
    world.force_rolls([99, 99, 99]);
    baium::manage_and_cast(&mut world, BAIUM_OID);
    assert_eq!(casting(&world, BAIUM_OID), Some(4127));
}

fn archangel_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = baium_world();
    lair_baium(&mut world);
    add_test_npc(
        &mut world, 601, ARCHANGEL, "Monster", 75, 115_792, 16_608, 10_136,
    );
    {
        let v = world.objects.get_component_mut::<Vitals>(&601).unwrap();
        v.max_mp = 10_000;
        v.cur_mp = 10_000.0;
    }
    for id in [4132, 4133] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            level: 1,
            ..Default::default()
        });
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

/// `onAttack(ARCHANGEL)` through the real hook: one time in ten it drives its
/// spear (4132) — here at the attacker, the only one in the lair — and the
/// blow counts as activity in Baium's fight.
#[test]
fn a_struck_archangel_spears_back() {
    let (mut world, _db, _l) = archangel_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 115_800, 16_650, 10_136);
    world.tick = 5_000;

    world.force_rolls([9, 99]); // spear yes, heal no
    crate::game_loop::quests::notify_attack(&mut world, PLAYER, 601, ARCHANGEL, None, false, 10.0);

    assert_eq!(casting(&world, 601), Some(4132));
    assert_eq!(
        world
            .objects
            .get_component::<BossCombat>(&BAIUM_OID)
            .unwrap()
            .last_attack_tick,
        5_000,
        "Baium's inactivity clock was reset"
    );
}

/// One time in twenty, below half health, the archangel heals itself (4133);
/// above half it never does.
#[test]
fn a_hurt_archangel_heals_itself() {
    let (mut world, _db, _l) = archangel_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 115_800, 16_650, 10_136);

    world.force_rolls([99, 0]);
    baium::on_archangel_attacked(&mut world, 601, PLAYER);
    assert_eq!(casting(&world, 601), None, "healthy: no heal");

    {
        let v = world.objects.get_component_mut::<Vitals>(&601).unwrap();
        v.cur_hp = v.max_hp as f64 * 0.4;
    }
    world.force_rolls([99, 4]);
    baium::on_archangel_attacked(&mut world, 601, PLAYER);
    assert_eq!(casting(&world, 601), Some(4133));
}

/// `PLAYER_PORT`: a waker who wandered beyond 16000 is not fetched — a living
/// player near Baium in the lair is taken in their place and becomes the one
/// he greets.
#[test]
fn a_strayed_waker_is_replaced_by_a_player_in_the_lair() {
    let (mut world, _db, _l) = baium_world();
    lair_baium(&mut world);
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let other = PLAYER + 1;
    let _rx2 = ingame_player(&mut world, 2, other, 115_000, 16_000, 10_100);
    world
        .objects
        .add_components(&BAIUM_OID, BaiumWaker { player_oid: PLAYER });

    // Step 3 is PLAYER_PORT.
    baium::handle_cinematic_step(&mut world, 3);

    let p = *world.objects.get_component::<Position>(&other).unwrap();
    assert_eq!((p.x, p.y), (115_910, 17_337), "the stand-in was fetched");
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    assert_eq!((p.x, p.y), (0, 0), "the strayed waker was not");
    assert_eq!(
        world
            .objects
            .get_component::<BaiumWaker>(&BAIUM_OID)
            .map(|w| w.player_oid),
        Some(other)
    );
}

/// `PLAYER_KILL`: a waker beyond 16000 is neither named nor struck; one within
/// reach is both.
#[test]
fn a_strayed_waker_is_not_struck() {
    /// `BAIUM_PRESENT`.
    const GIFT: i32 = 4136;
    for (spot, struck) in [((116_000, 17_400, 10_107), true), ((0, 0, 0), false)] {
        let (mut world, _db, _l) = baium_world();
        world.data.skill_data.insert_for_test(Skill {
            id: GIFT,
            level: 1,
            ..Default::default()
        });
        lair_baium(&mut world);
        let mut rx = ingame_player(&mut world, 1, PLAYER, spot.0, spot.1, spot.2);
        let mut rx2 = ingame_player(&mut world, 2, PLAYER + 1, 115_900, 17_400, 10_107);
        world
            .objects
            .add_components(&BAIUM_OID, BaiumWaker { player_oid: PLAYER });
        drain(&mut rx);
        drain(&mut rx2);

        baium::handle_cinematic_step(&mut world, 4);

        assert_eq!(casting(&world, BAIUM_OID), struck.then_some(GIFT));
        // "$s1! How dare you wake me! Now you shall die!"
        assert_eq!(says(&drain(&mut rx2), 22_937), struck, "heard in the lair");
        assert_eq!(says(&drain(&mut rx), 22_937), struck, "by the waker");
    }
}

/// `SPAWN_ARCHANGEL` needs a fight still on, and with the waker dead Baium
/// turns on a living player near him instead.
#[test]
fn the_archangels_come_only_to_a_live_fight_and_baium_takes_a_living_target() {
    let (mut world, _db, _l) = baium_world();
    lair_baium(&mut world);
    let _rx = ingame_player(&mut world, 1, PLAYER, 116_000, 17_400, 10_107);
    let other = PLAYER + 1;
    let _rx2 = ingame_player(&mut world, 2, other, 116_050, 17_400, 10_107);
    world.objects.add_components(
        &BAIUM_OID,
        (BaiumWaker { player_oid: PLAYER }, CoreAiDisabled),
    );
    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .dead = true;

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
        hate_of(&world, BAIUM_OID, PLAYER),
        0.0,
        "not the dead waker"
    );
    assert!(hate_of(&world, BAIUM_OID, other) > 0.0, "the living player");
}

/// Java's `onKill` cancels `SELECT_TARGET`: after the kill the archangels stay
/// (until `CLEAR_ZONE` empties the lair) and their beat stops.
#[test]
fn archangels_stay_after_the_kill_until_the_lair_is_cleared() {
    let (mut world, _db, _l) = baium_world();
    insert_baium(&mut world, 3); // DEAD
    add_test_npc(&mut world, BAIUM_OID, BAIUM, "GrandBoss", 75, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&BAIUM_OID)
        .unwrap()
        .dead = true;
    add_test_npc(&mut world, 601, ARCHANGEL, "Monster", 75, 150, 150, 0);
    let before = world.scheduler.len();

    baium::handle_select_target(&mut world);

    assert_eq!(npc_count(&mut world, ARCHANGEL), 1, "still there");
    assert_eq!(world.scheduler.len(), before, "the beat stopped");
}

/// `SELECT_TARGET`: switching to a new player wipes the archangel's old hate
/// first (`clearAggroList`), so it does not drift back to a stale target.
#[test]
fn an_archangel_switching_targets_forgets_the_old_one() {
    let (mut world, _db, _l) = baium_world();
    lair_baium(&mut world);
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
        hate_of(&world, 601, gone),
        0.0,
        "the departed one is forgotten"
    );
    assert!(
        hate_of(&world, 601, near) > 0.0,
        "the one in the lair is engaged"
    );
}

//! Round 18, scripts batch 5: the raid bosses round 5 skipped (Kekropus and
//! Helios, Anakim and Lilith, Balok, Teredor, Tiat stage 1), the Energy Seeds,
//! SeeThroughSilentMove, Valakas's target choice and the Frintezza song roll.

use super::*;

// --- Balok and Teredor ---

/// Java's Balok drains the warden that reached him once; the port had kept
/// the walk going and drained it again after every ten-second reuse.
#[test]
fn balok_drains_a_warden_only_once() {
    use super::balok_tests::{balok, inside, next_warden};
    use super::tauti_tests::strike;
    let (mut world, _rx, id) = inside();
    let balok = balok(&mut world, id);
    strike(&mut world, balok, 0.84);
    strike(&mut world, balok, 0.49);
    let warden = next_warden(&mut world, id);
    let max = |world: &World, npc: i32| {
        f64::from(world.objects.get_component::<Vitals>(&npc).unwrap().max_hp)
    };
    let share = max(&world, warden) / max(&world, balok);
    let before = health(&world, balok);
    pass(&mut world, 12);
    assert!(
        health(&world, balok) > before + share * 0.5,
        "he drew on it"
    );
    assert!(!world.objects.get_component::<Vitals>(&warden).unwrap().dead);
    // Lower him again: the warden still stands beside him, but he has fed.
    world
        .objects
        .get_component_mut::<Vitals>(&balok)
        .unwrap()
        .cur_hp = max(&world, balok) * 0.3;
    // Past the ten-second reuse and an eight-second cast; his own regen
    // stays well under one warden's worth in that time.
    pass(&mut world, 20);
    assert!(health(&world, balok) < 0.3 + share * 0.9, "once");
}

/// Java's bands go by whole percent, tried from the top: at 60 % he is still
/// in the first band, and only 59 % sends him off the second time.
#[test]
fn teredor_sixty_percent_is_still_the_first_band() {
    use super::tauti_tests::{RAID, alive, raid, strike};
    use super::teredor_tests::{clear, enter, walk_in};
    use crate::game_loop::combat::target::is_targetable;
    let (mut world, _rx, _) = raid();
    let id = enter(&mut world);
    walk_in(&mut world, (180490, -185147, -3505));
    let teredor = alive(&world, id, 25785)[0];
    walk_in(&mut world, (176192, -185232, -3792));
    clear(&mut world, id, 25801);
    let beside = crate::game_loop::space::position::pos_of(&world, teredor).unwrap();
    for member in &RAID[..7] {
        crate::game_loop::space::position::set_position(&mut world, *member, beside);
    }
    // `strike` lands one more point, so start a hair above 60 % for the
    // truncated percent to read 60 when the script sees it.
    world.force_rolls([99; 4]);
    strike(&mut world, teredor, 0.605);
    world.clear_forced_rolls();
    assert!(!is_targetable(&world, teredor), "first walk at 60 %");
    pass(&mut world, 31);
    assert!(is_targetable(&world, teredor));
    let beside = crate::game_loop::space::position::pos_of(&world, teredor).unwrap();
    for member in &RAID[..7] {
        crate::game_loop::space::position::set_position(&mut world, *member, beside);
    }
    world.force_rolls([99; 4]);
    strike(&mut world, teredor, 0.595);
    world.clear_forced_rolls();
    assert!(!is_targetable(&world, teredor), "second walk at 59 %");
}

/// The far poison is rolled on every blow, the one that sends him off too.
#[test]
fn teredor_far_poison_on_the_blow_that_sends_him_off() {
    use super::talking_island_tests::PLAYER;
    use super::tauti_tests::{RAID, alive, raid, strike};
    use super::teredor_tests::{clear, enter, walk_in};
    use crate::game_loop::combat::target::is_targetable;
    use crate::game_loop::space::position::{pos_of, set_position};
    let (mut world, _rx, _) = raid();
    let id = enter(&mut world);
    walk_in(&mut world, (180490, -185147, -3505));
    let teredor = alive(&world, id, 25785)[0];
    walk_in(&mut world, (176192, -185232, -3792));
    clear(&mut world, id, 25801);
    let at = pos_of(&world, teredor).unwrap();
    for member in &RAID[..7] {
        set_position(&mut world, *member, at);
    }
    let far = (at.0 + 1000, at.1, at.2);
    set_position(&mut world, PLAYER, far);
    clear(&mut world, id, 18998);
    // The hit's real-target break roll comes first, then the struck boss's
    // think in the blow takes one, then the far poison.
    world.force_rolls([99, 99, 0]);
    strike(&mut world, teredor, 0.75);
    world.clear_forced_rolls();
    assert!(!is_targetable(&world, teredor), "he walks off");
    let clouds = alive(&world, id, 18998);
    assert_eq!(clouds.len(), 1, "a cloud under the far one");
    let cloud = pos_of(&world, clouds[0]).unwrap();
    assert_eq!((cloud.0, cloud.1), (far.0, far.1));
}

// ---- Tiat stage 1 and the Energy Seeds (the Seed of Destruction's state) ----

/// An administrator shuts the open seed early; the half day's closing timer
/// must not run later and wipe the Tiat kills counted since (Java's stale
/// `ThreadPool` task did: J, fixed).
#[test]
fn energy_seeds_early_close_drops_the_pending_end() {
    use crate::game_loop::upkeep::global_vars;
    use crate::scripts::ai::others::energy_seeds;
    let (mut world, _rx) = super::talking_island_tests::ti_world(95);
    world.cfg.gracia_seeds.stage_2_minutes = 1;
    energy_seeds::start(&mut world);
    energy_seeds::set_sod_state(&mut world, 2);
    energy_seeds::set_sod_state(&mut world, 1);
    energy_seeds::tiat_killed(&mut world);
    energy_seeds::tiat_killed(&mut world);
    pass(&mut world, 70);
    assert_eq!(energy_seeds::sod_state(&world), 1);
    assert_eq!(
        global_vars::get_i64(&world, energy_seeds::TIAT_KILLS_VAR, 0),
        2,
        "the kills since the early close stay counted"
    );
}

/// A seed whose half day ran out while the server was down starts closed:
/// no teleporters, no Destruction seeds, kills back to zero.
#[test]
fn energy_seeds_an_expired_open_seed_starts_closed() {
    use crate::game_loop::upkeep::global_vars;
    use crate::scripts::ai::others::energy_seeds;
    let (mut world, _rx) = super::talking_island_tests::ti_world(95);
    global_vars::set(&mut world, "SoDState", 2);
    global_vars::set(&mut world, "SoDLSCDate", 0);
    global_vars::set(&mut world, energy_seeds::TIAT_KILLS_VAR, 10);
    energy_seeds::start(&mut world);
    assert_eq!(energy_seeds::sod_state(&world), 1);
    assert!(world.npcs_with_id(32602).is_empty());
    assert!(world.npcs_with_id(18683).iter().all(|&o| {
        crate::game_loop::space::position::pos_of(&world, o).is_some_and(|(x, ..)| x > -230_000)
    }));
    assert_eq!(
        global_vars::get_i64(&world, energy_seeds::TIAT_KILLS_VAR, 0),
        0
    );
}

// ---- Anakim and Lilith ----

/// Anakim's minions turn on a healer half the time (Java `getRandomBoolean`),
/// not when they already fight him, nor when they guard their master.
#[test]
fn anakim_escort_turns_on_a_healer() {
    use super::anakim_and_lilith_tests::{CASES, at_the_gate, to_the_boss};
    use data::model::components::combat::TargetRef;
    let case = &CASES[0];
    let (mut world, _rx, gate) = at_the_gate(case);
    let boss = to_the_boss(&mut world, case, gate);
    let escort_id = case.escort[0].0;
    let escort = living(&world, escort_id)[0];
    let healer = super::tauti_tests::RAID[5];
    let other = super::tauti_tests::RAID[6];
    let see = |world: &mut World, target: i32, roll: i32| {
        world.clear_forced_rolls();
        world
            .objects
            .add_components(&escort, TargetRef(Some(target)));
        add_hate(world, escort, other, 10.0, 10.0);
        world.force_rolls([roll]);
        crate::game_loop::quests::dispatch::notify_skill_see(
            world,
            healer,
            escort,
            escort_id,
            2001,
            1,
            &[healer],
            false,
        );
        world.clear_forced_rolls();
    };
    // The coin falls the other way.
    see(&mut world, other, 0);
    assert!(hate_on(&world, escort, healer) < 99_999.0);
    // He guards his master.
    see(&mut world, boss, 1);
    assert!(hate_on(&world, escort, healer) < 99_999.0);
    // Now he leaves everyone else for the healer.
    see(&mut world, other, 1);
    assert!(hate_on(&world, escort, healer) >= 99_999.0);
    assert_eq!(hate_on(&world, escort, other), 0.0);
}

/// Lilith's minions do the same; Anakim's script does not answer for them.
#[test]
fn lilith_escort_turns_on_a_healer() {
    use super::anakim_and_lilith_tests::{CASES, at_the_gate, to_the_boss};
    use data::model::components::combat::TargetRef;
    let case = &CASES[1];
    let (mut world, _rx, gate) = at_the_gate(case);
    to_the_boss(&mut world, case, gate);
    let escort_id = case.escort[1].0;
    let escort = living(&world, escort_id)[0];
    let healer = super::tauti_tests::RAID[5];
    let other = super::tauti_tests::RAID[6];
    world
        .objects
        .add_components(&escort, TargetRef(Some(other)));
    world.clear_forced_rolls();
    world.force_rolls([1]);
    crate::game_loop::quests::dispatch::notify_skill_see(
        &mut world,
        healer,
        escort,
        escort_id,
        2001,
        1,
        &[healer],
        false,
    );
    world.clear_forced_rolls();
    assert!(hate_on(&world, escort, healer) >= 99_999.0);
    // A skill that heals by no HP_RECOVER abnormal leaves him be.
    let other_escort = living(&world, escort_id)[1];
    world
        .objects
        .add_components(&other_escort, TargetRef(Some(other)));
    world.force_rolls([1]);
    crate::game_loop::quests::dispatch::notify_skill_see(
        &mut world,
        healer,
        other_escort,
        escort_id,
        1,
        1,
        &[healer],
        false,
    );
    world.clear_forced_rolls();
    assert!(hate_on(&world, other_escort, healer) < 99_999.0);
}

// ---------------------------------------------------------------------------
// Helios, Valakas, the Frintezza crawl's suicidal soldier.

/// `manageSkills` returns while he is out of the fight (`!npc.isInCombat()`):
/// the timer his last spell left starts nothing once nobody is on his hate
/// list.
#[test]
fn helios_strikes_no_more_once_out_of_the_fight() {
    use data::model::components::combat::Casting;
    let (mut world, _rx, kekropus) = super::helios_tests::superion();
    // His skill choice is rolled: seeded (unseeded, the old three-second
    // window failed now and then under load).
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    let boss = super::helios_tests::begin(&mut world, kekropus);
    super::helios_tests::hold_court(&mut world);
    // The raid steps back out of his aggro range (1000), within his reach.
    let (x, y, z) = crate::game_loop::space::position::pos_of(&world, boss).unwrap();
    for member in super::tauti_tests::RAID {
        let at = (x - 1500, y, z);
        crate::game_loop::space::position::set_position(&mut world, member, at);
        world.set_player_region(member, data::model::region::region_of(at.0, at.1, at.2));
    }
    super::tauti_tests::strike(&mut world, boss, 0.9);
    // Each blow is a chance roll per skill timer: wait, second by second, for
    // the first one (deterministic with the seed above).
    let struck = (0..60).any(|_| {
        super::tauti_tests::strike(&mut world, boss, 0.9);
        pass(&mut world, 1);
        world.objects.has_component::<Casting>(&boss)
            || !super::tauti_tests::casts(&mut world, boss, None, 1).is_empty()
    });
    assert!(struck, "in the fight he strikes");
    world
        .objects
        .remove_component::<data::model::npc::AggroList>(&boss);
    pass(&mut world, 15);
    assert!(!world.objects.has_component::<Casting>(&boss));
    assert!(
        super::tauti_tests::casts(&mut world, boss, None, 5).is_empty(),
        "out of the fight the last spell's timer starts nothing"
    );
}

/// Valakas's victim is any living playable he can see, not only who stands in
/// the lair zone (`getRandomTarget` over `forEachVisibleObject`).
#[test]
fn valakas_picks_a_visible_player_outside_the_lair() {
    use super::valakas_tests::{VALAKAS_OID, full_hp, insert_valakas_skill, valakas_world};
    use crate::game_loop::npc::bosses::combat::BossCombat;
    use crate::game_loop::npc::bosses::valakas::VALAKAS;
    use data::model::components::combat::Casting;
    let (mut world, _db, _l) = valakas_world();
    // Far from zone 12010.
    let spot = (10_000, 10_000, 0);
    add_test_npc(
        &mut world,
        VALAKAS_OID,
        VALAKAS,
        "GrandBoss",
        85,
        spot.0,
        spot.1,
        spot.2,
    );
    full_hp(&mut world, VALAKAS_OID);
    world.objects.add_components(
        &VALAKAS_OID,
        BossCombat {
            last_attack_tick: 0,
            actual_victim: 0,
        },
    );
    let player = 9990;
    let _rx = ingame_player(&mut world, 7, player, spot.0 + 50, spot.1, spot.2);
    insert_valakas_skill(&mut world, 4681, 40);
    world.force_rolls([0, 0]); // the one candidate; the regular pool's first

    crate::game_loop::npc::bosses::valakas::handle_skill_task(&mut world, VALAKAS_OID);

    let victim = world
        .objects
        .get_component::<BossCombat>(&VALAKAS_OID)
        .unwrap()
        .actual_victim;
    assert_eq!(victim, player);
    assert!(world.objects.has_component::<Casting>(&VALAKAS_OID));
}

/// A servitor is a playable too; a hidden GM is not a candidate.
#[test]
fn valakas_takes_a_servitor_and_skips_a_hidden_gm() {
    use super::valakas_tests::{VALAKAS_OID, full_hp, insert_valakas_skill, valakas_world};
    use crate::game_loop::npc::bosses::combat::BossCombat;
    use crate::game_loop::npc::bosses::valakas::VALAKAS;
    use data::model::components::summons::ServitorOf;
    let (mut world, _db, _l) = valakas_world();
    let spot = (10_000, 10_000, 0);
    add_test_npc(
        &mut world,
        VALAKAS_OID,
        VALAKAS,
        "GrandBoss",
        85,
        spot.0,
        spot.1,
        spot.2,
    );
    full_hp(&mut world, VALAKAS_OID);
    world.objects.add_components(
        &VALAKAS_OID,
        BossCombat {
            last_attack_tick: 0,
            actual_victim: 0,
        },
    );
    let gm = 9990;
    let _rx = ingame_player(&mut world, 7, gm, spot.0 + 50, spot.1, spot.2);
    let flags = data::model::components::player::AdminFlags {
        hidden: true,
        ..Default::default()
    };
    world.objects.add_components(&gm, flags);
    let summon = 9_100;
    add_test_npc(
        &mut world,
        summon,
        12077,
        "Servitor",
        5,
        spot.0 + 80,
        spot.1,
        spot.2,
    );
    world.objects.add_components(
        &summon,
        ServitorOf {
            owner_object_id: gm,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: false,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
    insert_valakas_skill(&mut world, 4681, 40);
    world.force_rolls([0, 0]);

    crate::game_loop::npc::bosses::valakas::handle_skill_task(&mut world, VALAKAS_OID);

    let victim = world
        .objects
        .get_component::<BossCombat>(&VALAKAS_OID)
        .unwrap()
        .actual_victim;
    assert_eq!(victim, summon, "the only visible candidate is the servitor");
}

/// `if (_isSuicideAttack) caster.doDie(caster)`: a bomber dies by its blast.
#[test]
fn a_bomber_dies_by_its_own_blast() {
    use super::npc_cast_tests as nc;
    let mut bomb = nc::nuke();
    bomb.is_suicide_attack = true;
    let (mut world, _db, _l) = nc::mob_world(&[bomb]);
    {
        let mut t = world.data.npc_data.get(nc::MAGE_NPC).unwrap().clone();
        t.min_skill_chance = 100;
        t.max_skill_chance = 100;
        world.data.npc_data.insert_for_test(t);
    }
    let _rx = ingame_caster(&mut world, nc::CID, nc::PLAYER, 60, 0);
    let npc = nc::engage(&mut world);
    {
        let v = world.objects.get_component_mut::<Vitals>(&npc).unwrap();
        v.cur_hp = v.max_hp as f64 * 0.2;
    }
    assert!(crate::game_loop::npc::cast::try_suicide(
        &mut world,
        npc,
        nc::PLAYER
    ));
    advance_world(&mut world, 3);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&npc)
            .is_none_or(|v| v.dead),
        "the bomber is dead"
    );
}

/// The Imperial Tomb's suicidal soldier that blows itself up counts as felled
/// in the crawl (Java's `onKill(npc, null, …)` throws on the null killer).
#[test]
fn a_suicidal_soldier_that_blows_up_counts_in_the_crawl() {
    use crate::game_loop::helpers::instance_of;
    use crate::game_loop::npc::bosses::frintezza;
    const SOLDIER: i32 = 18333;
    const DEATH_BOMB: i32 = 4614;
    let (mut world, _tx, _db, _l) = test_world();
    super::frintezza_tests::seed_frintezza(&mut world);
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(SOLDIER));
    world.data.skill_data.insert_for_test(Skill {
        id: DEATH_BOMB,
        level: 1,
        is_suicide_attack: true,
        ..Default::default()
    });
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    assert!(frintezza::try_enter(&mut world, 100));
    let iid = instance_of(&world, 100);
    frintezza::on_monster_killed(&mut world, 100, 0, 18328);
    assert_eq!(world.instances.status(iid), 1);
    // The room's one guard plus the soldier: two to fell.
    world.instances.set_var(iid, "monstersCount", 1);
    let soldier = crate::game_loop::space::instances::spawn_npc(
        &mut world, iid, SOLDIER, -87000, -141000, -9168, 0,
    )
    .unwrap();

    crate::game_loop::quests::dispatch::notify_spell_finished(
        &mut world, soldier, SOLDIER, DEATH_BOMB, 100,
    );
    assert_eq!(world.instances.status(iid), 1, "one of two");
    frintezza::on_monster_killed(&mut world, 100, 0, 18329);
    assert_eq!(world.instances.status(iid), 2, "the soldier counted");
}

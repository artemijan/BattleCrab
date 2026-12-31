//! The Seed of Annihilation, the Enchanted Megaliths, the Atelia Fortress,
//! Fantasy Isle, Venom and the last small areas. F257.

use super::*;
use crate::game_loop::npc::{minions, npc_id_of, spawn::spawn_npc_at};
use crate::game_loop::quests::dispatch::{notify_attack, notify_enter_zone, notify_kill};
use crate::game_loop::quests::{self, timers};
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::skills::{effects::apply_skill_effects, skill_by_id};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::testutils::story::{
    PLAYER, SPOT, npc_here, open_chat, page_after, strike, ti_world, unhurt_world,
};
use crate::game_loop::upkeep::global_vars;
use crate::scripts::{
    ai::areas::area_scenes, ai::areas::fantasy_isle,
    ai::areas::hellbound_island::beleths_magic_circle::enchanted_megaliths,
    ai::areas::rune::rune_castle::venom, ai::areas::seed_of_annihilation,
};
use data::model::components::skills::DisabledSkills;
use data::model::components::stats::Vitals;
use data::model::npc::Npc;

type Rx = UnboundedReceiver<bytes::Bytes>;

fn near(world: &World, a: i32, at: (i32, i32, i32), range: f64) -> bool {
    let (x, y, _) = pos_of(world, a).unwrap();
    f64::from(x - at.0).hypot(f64::from(y - at.1)) <= range
}

fn cast_on(world: &mut World, oid: i32, skill: (i32, i32)) {
    let skill = skill_by_id(world, skill.0, skill.1).unwrap();
    apply_skill_effects(world, oid, oid, &skill);
}

#[test]
fn the_energies_of_the_seed_change_places() {
    let (mut world, _rx) = unhurt_world(85);
    seed_of_annihilation::start(&mut world);
    let furnaces = living(&world, 18928);
    assert_eq!(furnaces.len(), 6);
    let shown = |world: &World| -> Vec<i32> {
        furnaces
            .iter()
            .map(|f| world.comp::<Npc>(*f).display_effect)
            .collect()
    };
    for order in [0, 4] {
        world.force_roll(order);
        timers::add(
            &mut world,
            "SeedOfAnnihilation",
            "ChangeSeedsStatus",
            0,
            0,
            0,
            false,
        );
        pass(&mut world, 1);
        world.clear_forced_rolls();
        let now = shown(&world);
        let mut sorted = now.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [1, 1, 2, 2, 3, 3]);
        for zone in [60006, 60007, 60008] {
            assert!(seed_of_annihilation::energy_of_zone(&world, zone).is_some());
        }
    }
    let next = global_vars::get_i64(&world, "SeedNextStatusChange", 0);
    let wait = next - commons::util::now_millis();
    assert!((1..=7 * 86_400_000).contains(&wait), "{wait}");

    // The energy comes to whoever stands in the region.
    let zone = world.data.zone_data.by_id(60006).unwrap();
    let inside = (-180_000..-172_000)
        .step_by(200)
        .flat_map(|x| {
            (183_000..190_000)
                .step_by(200)
                .map(move |y| (x, y, -10_400))
        })
        .find(|&(x, y, z)| zone.contains(x, y, z))
        .unwrap();
    let energy = seed_of_annihilation::energy_of_zone(&world, 60006).unwrap();
    stand(&mut world, PLAYER, inside);
    game_loop::space::zones::revalidate_zone(&mut world, PLAYER, true);
    for _ in 0..20 {
        game_loop::space::effect_zones::effect_zone_tick(&mut world);
        pass(&mut world, 1);
    }
    assert!(has_buff(&world, PLAYER, energy.0));
}

#[test]
fn the_elites_of_the_seed_have_their_escorts() {
    let (mut world, _rx) = unhurt_world(85);
    for elite in [22750, 22757, 22763] {
        let elite = npc_here(&mut world, elite);
        assert_eq!(minions::live_pack(&world, elite).len(), 3);
    }
}

/// The way out takes the soldier who follows along, not the idle one.
#[test]
fn a_soldier_goes_along_through_the_seeds_ways() {
    let (mut world, _rx) = unhurt_world(85);
    let soldier = npc_here(&mut world, 32738);
    let idle = npc_here(&mut world, 32738);
    game_loop::npc::ai::follow::start_follow(&mut world, soldier, PLAYER);
    notify_enter_zone(&mut world, PLAYER, 60003);
    assert!(near(&world, PLAYER, (-181_217, 186_711, 0), 100.0));
    assert!(near(&world, soldier, (-181_217, 186_711, 0), 300.0));
    assert!(near(&world, idle, SPOT, 300.0));
}

#[test]
fn bomona_makes_a_treykan_of_a_player_once() {
    // Not `unhurt_world`: Soul Weakness is a debuff, which an invulnerable
    // player blocks.
    let (mut world, mut rx) = ti_world(85);
    let bomona = npc_here(&mut world, 32739);
    drain(&mut rx);
    event(&mut world, bomona, "SeedOfAnnihilation", "transform");
    let first = any_html(&mut rx);
    pass(&mut world, 5);
    assert!(has_buff(&world, PLAYER, 6649), "a Treykan");
    drain(&mut rx);
    event(&mut world, bomona, "SeedOfAnnihilation", "transform");
    let second = any_html(&mut rx);
    assert!(!first.is_empty() && !second.is_empty() && first != second);
}

/// Waits until the Maguen shows `colour` and uses the collector.
fn collect(world: &mut World, maguen: i32) -> i32 {
    for _ in 0..40 {
        pass(world, 1);
        let shows = world.comp::<Npc>(maguen);
        let colour = shows.display_effect;
        if (1..=3).contains(&colour) {
            quests::notify_skill_see(world, PLAYER, maguen, 18839, 9060, 1, &[], false);
            return colour;
        }
    }
    panic!("it shows no colour");
}

#[test]
fn nemo_lends_a_maguen_for_a_trial() {
    let (mut world, mut rx) = unhurt_world(85);
    // The colour and the plasma's landing are rolled: seeded (unseeded, the
    // plasma missed now and then under load).
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    let nemo = npc_here(&mut world, 32735);
    event(&mut world, nemo, "Nemo", "giveCollector");
    event(&mut world, nemo, "Nemo", "giveCollector");
    assert_eq!(item_count(&world, PLAYER, 15487), 1);
    for _ in 0..2 {
        event(&mut world, nemo, "Nemo", "summonMaguen");
    }
    let out = living(&world, 18839);
    assert_eq!(out.len(), 1, "one at a time");
    drain(&mut rx);
    let colour = collect(&mut world, out[0]);
    let plasma = 6366 + colour;
    let mut had = false;
    for _ in 0..120 {
        advance_ticks(&mut world, 1);
        had |= has_buff(&world, PLAYER, plasma);
    }
    assert!(had, "the plasma came");
    assert!(!has_buff(&world, PLAYER, plasma), "and went with the trial");
    assert!(living(&world, 18839).is_empty());
    event(&mut world, nemo, "Nemo", "summonMaguen");
    assert_eq!(living(&world, 18839).len(), 1, "and another");
}

/// Nemo's Maguen comes as one summoned (`isSummonSpawn`).
#[test]
fn a_maguen_appears_as_one_summoned() {
    let (mut world, _rx) = ti_world(85);
    let nemo = npc_here(&mut world, 32735);
    event(&mut world, nemo, "Nemo", "summonMaguen");
    let maguen = living(&world, 18839)[0];
    let npc = world.comp::<Npc>(maguen);
    assert!(npc.show_summon_animation);
}

#[test]
fn plasmas_become_powers_or_explode() {
    for (has, explodes) in [
        (vec![(0, 2)], false),
        (vec![(1, 1), (2, 1)], false),
        (vec![(1, 2)], true),
    ] {
        let (mut world, mut rx) = unhurt_world(85);
        // The Maguen's colour and its plasma rolls are random; a fixed seed
        // keeps the draw the same every run.
        *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
        let nemo = npc_here(&mut world, 32735);
        event(&mut world, nemo, "Nemo", "summonMaguen");
        let maguen = living(&world, 18839)[0];
        pass(&mut world, 1);
        let npc = world.comp_mut::<Npc>(maguen);
        npc.vars.insert("TEST_MAGUEN".to_string(), 0);
        // Whatever it shows is the one to collect, and the others follow it.
        let mut colour = 0;
        for _ in 0..20 {
            pass(&mut world, 1);
            colour = world.comp::<Npc>(maguen).display_effect;
            if colour != 0 {
                break;
            }
        }
        for &(further, level) in &has {
            let plasma = 6367 + (colour - 1 + further) % 3;
            cast_on(&mut world, PLAYER, (plasma, level));
        }
        drain(&mut rx);
        quests::notify_skill_see(&mut world, PLAYER, maguen, 18839, 9060, 1, &[], false);
        pass(&mut world, 7);
        let powers = [6343, 6365, 6366];
        let power = powers.into_iter().any(|p| has_buff(&world, PLAYER, p));
        let out = drain(&mut rx);
        assert_eq!(power, !explodes, "{has:?}");
        assert_eq!(says(&out, 1_801_154), explodes);
        let left = (6367..=6369).any(|p| has_buff(&world, PLAYER, p));
        assert!(!left);
        assert!(living(&world, 18839).is_empty());
    }
}

#[test]
fn the_megaliths_go_from_stage_to_stage() {
    let (mut world, mut rx) = unhurt_world(99);
    enchanted_megaliths::start(&mut world);
    let guards = living(&world, 23363).len();
    assert!(guards > 0);
    assert!(living(&world, 23367).is_empty());
    let title = |world: &World| {
        let npc = living(world, 23363)[0];
        world.comp::<Npc>(npc).title_string
    };
    assert_ne!(title(&world), 1_802_416);

    let next_stage = |world: &mut World| {
        world.megalith_kills = 300;
        let victim = npc_here(world, 23354);
        slay(world, PLAYER, victim);
        pass(world, 61);
    };
    next_stage(&mut world);
    assert_eq!(living(&world, 23363).len(), guards);
    assert_eq!(title(&world), 1_802_416);

    // Those killed now do not come back at the third stage. They are the
    // ones Operation Rescue (10456) asks for.
    let quest = "Q10456_OperationRescue";
    let held = world.comp_mut::<data::model::components::social::Quests>(PLAYER);
    let state = held.0.entry(quest.to_string()).or_default();
    state.state = data::model::quest::state::STARTED;
    state.vars.insert("cond".into(), "1".into());
    let guard = living(&world, 23363)[0];
    world.force_rolls([0; 40]);
    slay(&mut world, PLAYER, guard);
    world.clear_forced_rolls();
    assert_eq!(quest_cond(&world, PLAYER, quest), Some(2));
    next_stage(&mut world);
    pass(&mut world, 90);
    assert!(living(&world, 23363).is_empty());
    assert!(!living(&world, 23367).is_empty());
    drain(&mut rx);
    notify_enter_zone(&mut world, PLAYER, 40101);
    let out = drain(&mut rx);
    let light = |id: i32, on: u8| {
        let id = id.to_le_bytes();
        out.iter()
            .any(|p| p.windows(5).any(|w| w[..4] == id && w[4] == on))
    };
    assert!(light(19_250_036, 1) && light(19_250_034, 0) && light(19_250_032, 0));

    next_stage(&mut world);
    assert_eq!(living(&world, 23363).len(), guards);
    assert!(living(&world, 23367).is_empty());
}

#[test]
fn the_strongholds_are_taken_and_held() {
    let (mut world, mut rx) = unhurt_world(101);
    for (infuser, at, people, device) in [
        (23537, (-45_673, 59_241, -2904), &[34059, 34063][..], 46146),
        (23537, (-41_839, 50_506, -2032), &[34060, 34064], 46147),
        (
            23538,
            (-44_337, 40_246, -1416),
            &[34061, 34065, 34074, 34076],
            46148,
        ),
        (
            23538,
            (-58_443, 44_039, -1552),
            &[34062, 34066, 34075, 34077],
            46149,
        ),
    ] {
        for _ in 0..2 {
            let infuser = spawn_npc_at(&mut world, infuser, at.0, at.1, at.2, 0).unwrap();
            slay(&mut world, PLAYER, infuser);
        }
        for &person in people {
            assert_eq!(living(&world, person).len(), 1, "{person}");
        }
        assert_eq!(living(&world, 19594).len(), 2, "flags");
        let who = living(&world, people[0])[0];
        let beside = pos_of(&world, who).unwrap();
        stand(&mut world, PLAYER, beside);
        drain(&mut rx);
        open_chat(&mut world, who);
        let button = format!("give_tp_st_{}", device - 46145);
        assert!(any_html(&mut rx).contains(&button));
        for _ in 0..2 {
            event(&mut world, who, "AteliaManager", &button);
        }
        assert_eq!(item_count(&world, PLAYER, device), 1);
        pass(&mut world, 1801);
        assert!(living(&world, people[0]).is_empty(), "lost again");
    }
}

#[test]
fn burnsteins_spies_go_with_him() {
    let (mut world, _rx) = unhurt_world(101);
    let burnstein = npc_here(&mut world, 23587);
    assert_eq!(living(&world, 23589).len(), 18);
    slay(&mut world, PLAYER, burnstein);
    assert!(living(&world, 23589).is_empty());
}

/// A raider shouts one of four lines at a blow in eleven, and in seven deaths
/// of a hundred three or four of those on alert come upon the killer.
#[test]
fn the_raiders_of_the_atelia_fortress_shout_and_raise_the_alert() {
    const RAIDER: i32 = 23505;
    let (mut world, mut rx) = unhurt_world(101);
    let raider = npc_here(&mut world, RAIDER);
    drain(&mut rx);
    let mut struck = |world: &mut World, rolls: &[i32]| -> Vec<i32> {
        world.force_rolls(rolls.iter().copied());
        notify_attack(world, PLAYER, raider, RAIDER, None, false, 1.0);
        world.clear_forced_rolls();
        let out = drain(&mut rx);
        (1_802_952..=1_802_955)
            .filter(|&line| says(&out, line))
            .collect()
    };
    for line in 0..4 {
        assert_eq!(struck(&mut world, &[90, line]), [1_802_952 + line]);
    }
    assert!(struck(&mut world, &[91]).is_empty());

    for (rolls, on_alert) in [
        (&[7][..], [0, 0, 0, 0]),
        (&[6, 0], [1, 1, 1, 0]),
        (&[6, 1], [2, 2, 2, 1]),
    ] {
        world.force_rolls(rolls.iter().copied());
        notify_kill(&mut world, PLAYER, raider, RAIDER, false);
        world.clear_forced_rolls();
        let came = [23595, 23596, 23597, 23598].map(|id| living(&world, id).len());
        assert_eq!(came, on_alert, "{rolls:?}");
    }
    assert!(hate_on(&world, living(&world, 23595)[0], PLAYER) > 0.0);
}

/// The doors behind the Trial Guardian Captain: his second death opens them,
/// for an hour.
#[test]
fn the_captains_second_death_opens_his_doors() {
    let (mut world, _rx) = unhurt_world(101);
    for door in [18_190_002, 18_190_004] {
        let door = world.data.door_data.get(door).cloned().unwrap();
        crate::game_loop::npc::doors::spawn_door_for_test(&mut world, door);
    }
    let open = |world: &World| world.geo.doors.is_open(18_190_002);
    for opens in [false, true] {
        let captain = npc_here(&mut world, 23539);
        slay(&mut world, PLAYER, captain);
        assert_eq!(open(&world), opens);
    }
    pass(&mut world, 3601);
    assert!(!open(&world));
}

#[test]
fn the_parade_walks_and_goes() {
    let (mut world, _rx) = unhurt_world(80);
    stand(&mut world, PLAYER, (-54_860, -57_400, -2015));
    timers::add(&mut world, "Parade", "START", 0, 0, 0, false);
    pass(&mut world, 2);
    assert_eq!(living(&world, 32379).len(), 10, "two on each leg");
    let first = living(&world, 32379)[0];
    let (x, y, _) = pos_of(&world, first).unwrap();
    pass(&mut world, 2);
    assert_ne!(pos_of(&world, first).map(|p| (p.0, p.1)), Some((x, y)));
    pass(&mut world, 60);
    assert!(pos_of(&world, first).is_none(), "it has arrived");
    pass(&mut world, 360);
    let left = (32379..=32450).map(|id| living(&world, id).len());
    assert_eq!(left.sum::<usize>(), 0);
}

#[test]
fn the_evening_with_leyla_mira() {
    let (mut world, mut rx) = unhurt_world(80);
    stand(&mut world, PLAYER, (-56_600, -56_400, -2008));
    timers::add(&mut world, "TalentShow", "Start", 0, 0, 0, false);
    let mut heard = Vec::new();
    let mut seen = rustc_hash::FxHashSet::default();
    for _ in 0..620 {
        pass(&mut world, 1);
        let out = drain(&mut rx);
        heard.extend((1_800_082..=1_800_105).filter(|&line| says(&out, line)));
        for id in 32424..=32446 {
            if !living(&world, id).is_empty() {
                seen.insert(id);
            }
        }
    }
    assert_eq!(seen.len(), 5 + 2 + 1 + 3 + 5, "{seen:?}");
    heard.sort_unstable();
    heard.dedup();
    assert_eq!(heard.len(), 24, "every line of it: {heard:?}");
    assert!(living(&world, 32433).is_empty(), "the show is over");
}

#[test]
fn venom_breaks_out_during_the_siege() {
    let (mut world, mut rx) = unhurt_world(80);
    let mut siege = data::model::siege::Siege::new(8);
    siege.control_tower_count = 5;
    world.sieges.insert(8, siege);
    let siege_in = |world: &mut World, hours: i64| {
        let siege_date = commons::util::now_millis() + hours * 3_600_000;
        world.castles = vec![data::model::castle::Castle {
            siege_date,
            ..castle_row(8, "Rune")
        }];
    };
    siege_in(&mut world, 72);
    venom::start(&mut world);
    let keeper = npc_here(&mut world, 35506);
    let prisoner = living(&world, 29054)[0];
    let prison = (11_882, -49_216, -3008);
    let throne = (11_025, -49_152, -537);
    assert!(near(&world, prisoner, prison, 10.0));
    drain(&mut rx);
    talk(&mut world, keeper, "Venom");
    assert!(any_html(&mut rx).contains("paralyzed"), "not now");
    siege_in(&mut world, 5);
    talk(&mut world, keeper, "Venom");
    assert!(near(&world, PLAYER, prison, 1000.0), "down to the prison");
    stand(&mut world, PLAYER, SPOT);

    world.sieges.get_mut(&8).unwrap().in_progress = true;
    venom::on_siege_start(&mut world, 8);
    pass(&mut world, 31);
    assert!(near(&world, prisoner, prison, 10.0), "the towers stand");
    world.sieges.get_mut(&8).unwrap().control_tower_count = 1;
    drain(&mut rx);
    pass(&mut world, 31);
    assert!(near(&world, prisoner, throne, 10.0));
    assert!(says(&drain(&mut rx), 1_010_632));

    stand(&mut world, PLAYER, (11_100, -49_152, -537));
    quests::notify_spell_finished(&mut world, prisoner, 29054, 4995, PLAYER);
    assert!(!near(&world, PLAYER, throne, 300.0), "sent away");
    assert!(hate_on(&world, prisoner, PLAYER) <= 0.0);

    slay(&mut world, PLAYER, prisoner);
    assert_eq!(global_vars::get_i64(&world, "VenomStatus", 0), 1);
    assert!(living(&world, 29055).is_empty(), "no way out in battle");
    world.sieges.get_mut(&8).unwrap().in_progress = false;
    venom::on_siege_finish(&mut world, 8);
    let again = living(&world, 29054);
    assert_eq!(again.len(), 1);
    slay(&mut world, PLAYER, again[0]);
    let cube = living(&world, 29055)[0];
    stand(&mut world, PLAYER, (12_047, -49_211, -3009));
    talk(&mut world, cube, "Venom");
    assert!(!near(&world, PLAYER, prison, 1000.0), "in town");
}

fn venom_world() -> (World, i32) {
    let (mut world, _rx) = ti_world(80);
    let mut siege = data::model::siege::Siege::new(8);
    siege.control_tower_count = 5;
    world.sieges.insert(8, siege);
    venom::start(&mut world);
    let prisoner = living(&world, 29054)[0];
    (world, prisoner)
}

fn locked(world: &World, venom: i32, skill: i32) -> bool {
    let key = skill_by_id(world, skill, 1).unwrap().reuse_key();
    world
        .objects
        .get_component::<DisabledSkills>(&venom)
        .is_some_and(|d| d.0.get(&key).is_some_and(|&until| until > world.tick))
}

/// His teleports are his only in a siege, and after it he goes back to his
/// prison as he is.
#[test]
fn venom_teleports_only_in_a_siege_and_goes_back_wounded() {
    let (mut world, prisoner) = venom_world();
    assert!(locked(&world, prisoner, 4995) && locked(&world, prisoner, 4996));
    world.sieges.get_mut(&8).unwrap().in_progress = true;
    venom::on_siege_start(&mut world, 8);
    assert!(!locked(&world, prisoner, 4995) && !locked(&world, prisoner, 4996));

    let max = world.vitals(prisoner).max_hp;
    world.vitals_mut(prisoner).cur_hp = f64::from(max) / 2.0;
    world.sieges.get_mut(&8).unwrap().in_progress = false;
    venom::on_siege_finish(&mut world, 8);
    assert_eq!(living(&world, 29054), vec![prisoner], "the same Venom");
    let hp = world.vitals(prisoner).cur_hp;
    assert!(hp < f64::from(max), "still wounded");
    assert!(locked(&world, prisoner, 4995));
}

/// Those marked as they came into his sight go with the target of the mass
/// teleport when they stand by him.
#[test]
fn venoms_mass_teleport_takes_the_marked_along() {
    let (mut world, prisoner) = venom_world();
    world.sieges.get_mut(&8).unwrap().in_progress = true;
    venom::on_siege_start(&mut world, 8);
    let other = PLAYER + 1;
    let _rx = ingame_player(&mut world, 2, other, SPOT.0 + 100, SPOT.1, SPOT.2);
    world.force_rolls([0]);
    quests::dispatch::notify_aggro_range_enter(&mut world, prisoner, 29054, other);
    quests::notify_spell_finished(&mut world, prisoner, 29054, 4996, PLAYER);
    let far = |world: &World, oid: i32| {
        let (x, y, _) = pos_of(world, oid).unwrap();
        f64::from(x - SPOT.0).hypot(f64::from(y - SPOT.1)) > 1000.0
    };
    assert!(far(&world, PLAYER), "the target is sent away");
    assert!(far(&world, other), "and the marked one beside him");
}

#[test]
fn the_dark_water_dragon_and_the_kindred() {
    let (mut world, _rx) = unhurt_world(83);
    let dragon = npc_here(&mut world, 22267);
    let shades = |world: &World| living(world, 22268).len() + living(world, 22269).len();
    for (ratio, expected) in [(0.9, 5), (0.8, 5), (0.4, 10), (0.3, 10)] {
        strike(&mut world, dragon, ratio);
        assert_eq!(shades(&world), expected);
    }
    slay(&mut world, PLAYER, dragon);
    let kindred = living(&world, 18482)[0];
    let full = world.vitals(kindred).cur_hp;
    assert_eq!(living(&world, 22270).len() + living(&world, 22271).len(), 4);
    pass(&mut world, 4);
    let now = world.vitals(kindred);
    assert!(now.cur_hp < full, "poisoned");
    // Healed all the time, he is saved.
    for _ in 0..120 {
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&kindred) {
            v.cur_hp = f64::from(v.max_hp);
        }
        pass(&mut world, 1);
    }
    assert!(pos_of(&world, kindred).is_none());
}

#[test]
fn the_succubi_speak() {
    for succubus in [23185, 23191, 23192, 23197, 23198] {
        let (mut world, mut rx) = unhurt_world(83);
        let npc = npc_here(&mut world, succubus);
        let spoke = |rx: &mut Rx| {
            let out = drain(rx);
            (1_801_235..=1_801_279)
                .chain([1_802_521, 1_800_095])
                .any(|line| says(&out, line))
        };
        pass(&mut world, 8);
        assert!(!spoke(&mut rx));
        hit(&mut world, PLAYER, npc);
        pass(&mut world, 8);
        assert!(spoke(&mut rx), "{succubus}");
        slay(&mut world, PLAYER, npc);
        assert!(spoke(&mut rx));
        pass(&mut world, 8);
        assert!(!spoke(&mut rx));
    }
}

#[test]
fn theorn_pays_or_does_not() {
    let (mut world, mut rx) = unhurt_world(99);
    let theorn = npc_here(&mut world, 33897);
    let sp = |world: &World| world.player(PLAYER).sp;
    event(&mut world, theorn, "Theorn", "light_1");
    assert!(any_html(&mut rx).contains("basic funding"));
    give_item(&mut world, PLAYER, 999_300, 57, 1_000_000);
    world.player_mut(PLAYER).sp = 2_000_000;
    event(&mut world, theorn, "Theorn", "light_5");
    assert_eq!(sp(&world), 2_000_000, "one after the other");
    world.force_roll(9);
    event(&mut world, theorn, "Theorn", "light_1");
    pass(&mut world, 7);
    assert!(has_buff(&world, PLAYER, 16136));
    world.force_roll(0);
    event(&mut world, theorn, "Theorn", "darkness_2");
    pass(&mut world, 7);
    assert!(has_buff(&world, PLAYER, 16137));
    assert_eq!(sp(&world), 1_000_000);
    event(&mut world, theorn, "Theorn", "stop_1");
    assert_eq!(sp(&world), 1_000_000);
    event(&mut world, theorn, "Theorn", "stop_2");
    assert_eq!(sp(&world), 3_000_000);
    assert!(!has_buff(&world, PLAYER, 16137));
    world.force_roll(0);
    event(&mut world, theorn, "Theorn", "light_1");
    event(&mut world, theorn, "Theorn", "stop_1");
    assert_eq!(sp(&world), 2_500_000, "lost");
    assert_eq!(item_count(&world, PLAYER, 57), 700_000);
}

/// Java: light wins on `getRandom(10) > 4`, darkness on `< 5`.
#[test]
fn theorns_light_wins_high_and_darkness_low() {
    for (button, roll, wins) in [
        ("light_1", 5, true),
        ("light_1", 4, false),
        ("darkness_1", 4, true),
        ("darkness_1", 5, false),
    ] {
        let (mut world, _rx) = unhurt_world(99);
        give_item(&mut world, PLAYER, 999_502, 57, 100_000);
        world.player_mut(PLAYER).sp = 500_000;
        let theorn = npc_here(&mut world, 33897);
        world.force_rolls([roll]);
        event(&mut world, theorn, "Theorn", button);
        pass(&mut world, 7);
        assert_eq!(has_buff(&world, PLAYER, 16136), wins, "{button} {roll}");
    }
}

#[test]
fn rignos_runs_his_race_and_pays() {
    let (mut world, mut rx) = unhurt_world(80);
    let rignos = npc_here(&mut world, 32349);
    let mut page = |world: &mut World, npc: i32| page_after(world, &mut rx, |w| open_chat(w, npc));
    let free = page(&mut world, rignos);
    event(&mut world, rignos, "Rignos", "startRace");
    assert!(has_buff(&world, PLAYER, 5239));
    let busy = page(&mut world, rignos);
    assert_ne!(free, busy);
    give_item(&mut world, PLAYER, 999_301, 10013, 4);
    assert_ne!(page(&mut world, rignos), busy);
    event(&mut world, rignos, "Rignos", "exchange");
    assert_eq!(item_count(&world, PLAYER, 9694), 3);
    assert_eq!(item_count(&world, PLAYER, 10013), 0);
    pass(&mut world, 1801);
    assert_eq!(page(&mut world, rignos), free);
}

#[test]
fn lailly_asks_for_patience() {
    let (mut world, mut rx) = unhurt_world(80);
    let lailly = npc_here(&mut world, 34181);
    let asks = page_after(&mut world, &mut rx, |w| open_chat(w, lailly));
    assert!(asks.contains("Lailly okay"));
    let answers = page_after(&mut world, &mut rx, |w| event(w, lailly, "Lailly", "okay"));
    assert!(answers.contains("patience"));
}

#[test]
fn a_portal_zone_takes_one_elsewhere() {
    let (mut world, _rx) = unhurt_world(80);
    notify_enter_zone(&mut world, PLAYER, 200217);
    assert!(near(&world, PLAYER, (-34_900, 83_422, 0), 10.0));
}

#[test]
fn lindvior_flies_from_tuesday_to_friday() {
    let hour = 3_600_000;
    let day = 24 * hour;
    let at = 18 * hour + 58 * 60_000;
    // 1970-01-01 was a Thursday.
    for (now, days) in [(0, 0), (at, 1), (day, 1), (day + at, 5), (2 * day, 5)] {
        assert_eq!(area_scenes::next_visit_for_test(now), days * day + at);
    }
}

#[test]
fn the_base_is_warned_of_lindvior_and_sees_him() {
    let (mut world, mut rx) = unhurt_world(80);
    for id in [18669, 32552, 32559] {
        npc_here(&mut world, id);
    }
    timers::add(&mut world, "LindviorScene", "start", 0, 0, 0, false);
    drain(&mut rx);
    pass(&mut world, 119);
    let out = drain(&mut rx);
    assert!(
        [1_800_225, 1_800_226, 1_800_227]
            .into_iter()
            .all(|line| says(&out, line))
    );
    pass(&mut world, 3);
    assert!(!drain(&mut rx).is_empty(), "the film");
}

#[test]
fn the_isle_sets_its_parade_and_its_evening() {
    let (mut world, _rx) = unhurt_world(80);
    fantasy_isle::start(&mut world);
    for (name, event) in [("Parade", "START"), ("TalentShow", "Start")] {
        let script = world.quests.by_name(name).unwrap().clone();
        let ctx = quests::QuestCtx::outside_event(&mut world, 1, 0, script);
        assert!(ctx.has_timer(event, 0, 0), "{name}");
    }
}

#[test]
fn the_improved_pets_buff_and_heal() {
    let (mut world, _rx) = ti_world(80);
    let template = world.data.pet_data.get(16034).cloned().unwrap();
    give_item(&mut world, PLAYER, 999_302, template.item_id, 1);
    let collar = world
        .bag(PLAYER)
        .items()
        .iter()
        .find(|i| i.item_id == template.item_id)
        .unwrap()
        .object_id;
    world.player_mut(PLAYER).pending_pet_collar = Some(collar);
    let pet = game_loop::servitor::summon_pet(&mut world, PLAYER).expect("summoned");
    assert_eq!(npc_id_of(&world, pet), Some(16034));
    pass(&mut world, 25);
    assert!(has_buff(&world, PLAYER, 5189), "a buff");
    assert!(has_buff(&world, PLAYER, 5586), "and the next");
}

//! The Seed of Annihilation, the Enchanted Megaliths, the Atelia Fortress,
//! Fantasy Isle, Venom and the last small areas. F257.

use super::ai_others_tests::first_talk;
use super::crystal_caverns_tests::stand;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::tauti_tests::strike;
use super::*;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::{death::npc_do_die, minions, npc_id_of, spawn::spawn_npc_at};
use crate::game_loop::quests::dispatch::notify_enter_zone;
use crate::game_loop::quests::{self, timers};
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::skills::{effects::apply_skill_effects, skill_by_id};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::upkeep::global_vars;
use crate::scripts::{
    ai::areas::area_scenes, ai::areas::fantasy_isle,
    ai::areas::hellbound_island::beleths_magic_circle::enchanted_megaliths,
    ai::areas::rune::rune_castle::venom, ai::areas::seed_of_annihilation,
};
use data::model::components::player::AdminFlags;
use data::model::components::stats::Vitals;
use data::model::npc::{AggroList, Npc};

type Rx = UnboundedReceiver<bytes::Bytes>;

pub(crate) fn world_of(level: i32) -> (World, Rx) {
    let (mut world, rx) = ti_world(level);
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&PLAYER, flags);
    (world, rx)
}

fn alive(world: &World, id: i32) -> Vec<i32> {
    let all = world.npcs_with_id(id).iter().copied();
    all.filter(|&oid| !is_dead(world, oid)).collect()
}

fn near(world: &World, a: i32, at: (i32, i32, i32), range: f64) -> bool {
    let (x, y, _) = pos_of(world, a).unwrap();
    f64::from(x - at.0).hypot(f64::from(y - at.1)) <= range
}

fn cast_on(world: &mut World, oid: i32, skill: (i32, i32)) {
    let skill = skill_by_id(world, skill.0, skill.1).unwrap();
    apply_skill_effects(world, oid, oid, &skill);
}

fn hates(world: &World, npc: i32, whom: i32) -> bool {
    let aggro = world.objects.get_component::<AggroList>(&npc);
    aggro.is_some_and(|a| a.0.get(&whom).is_some_and(|i| i.hate > 0.0))
}

#[test]
fn the_energies_of_the_seed_change_places() {
    let (mut world, _rx) = world_of(85);
    seed_of_annihilation::start(&mut world);
    let furnaces = alive(&world, 18928);
    assert_eq!(furnaces.len(), 6);
    let shown = |world: &World| -> Vec<i32> {
        furnaces
            .iter()
            .map(|f| {
                world
                    .objects
                    .get_component::<Npc>(f)
                    .unwrap()
                    .display_effect
            })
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
fn the_seed_has_its_escorts_ways_and_bomona() {
    let (mut world, mut rx) = world_of(85);
    for elite in [22750, 22757, 22763] {
        let elite = npc_here(&mut world, elite);
        assert_eq!(minions::live_pack(&world, elite).len(), 3);
    }
    let soldier = npc_here(&mut world, 32738);
    let idle = npc_here(&mut world, 32738);
    game_loop::npc::ai::follow::start_follow(&mut world, soldier, PLAYER);
    notify_enter_zone(&mut world, PLAYER, 60003);
    assert!(near(&world, PLAYER, (-181_217, 186_711, 0), 100.0));
    assert!(near(&world, soldier, (-181_217, 186_711, 0), 300.0));
    assert!(near(&world, idle, SPOT, 300.0));

    stand(&mut world, PLAYER, SPOT);
    // Soul Weakness is a debuff, which an invulnerable player blocks — and a
    // player whose teleport has not landed is invulnerable too.
    world.objects.remove_component::<AdminFlags>(&PLAYER);
    game_loop::death::handle_appearing(&mut world, 1);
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
        let shows = world.objects.get_component::<Npc>(&maguen).unwrap();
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
    let (mut world, mut rx) = world_of(85);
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
    let out = alive(&world, 18839);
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
    assert!(alive(&world, 18839).is_empty());
    event(&mut world, nemo, "Nemo", "summonMaguen");
    assert_eq!(alive(&world, 18839).len(), 1, "and another");
}

#[test]
fn plasmas_become_powers_or_explode() {
    for (has, explodes) in [
        (vec![(0, 2)], false),
        (vec![(1, 1), (2, 1)], false),
        (vec![(1, 2)], true),
    ] {
        let (mut world, mut rx) = world_of(85);
        // The Maguen's colour and its plasma rolls are random; a fixed seed
        // keeps the draw the same every run.
        *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
        let nemo = npc_here(&mut world, 32735);
        event(&mut world, nemo, "Nemo", "summonMaguen");
        let maguen = alive(&world, 18839)[0];
        pass(&mut world, 1);
        let npc = world.objects.get_component_mut::<Npc>(&maguen).unwrap();
        npc.vars.insert("TEST_MAGUEN".to_string(), 0);
        // Whatever it shows is the one to collect, and the others follow it.
        let mut colour = 0;
        for _ in 0..20 {
            pass(&mut world, 1);
            colour = world
                .objects
                .get_component::<Npc>(&maguen)
                .unwrap()
                .display_effect;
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
        assert!(alive(&world, 18839).is_empty());
    }
}

#[test]
fn the_megaliths_go_from_stage_to_stage() {
    let (mut world, mut rx) = world_of(99);
    enchanted_megaliths::start(&mut world);
    let guards = alive(&world, 23363).len();
    assert!(guards > 0);
    assert!(alive(&world, 23367).is_empty());
    let title = |world: &World| {
        let npc = alive(world, 23363)[0];
        world
            .objects
            .get_component::<Npc>(&npc)
            .unwrap()
            .title_string
    };
    assert_ne!(title(&world), 1_802_416);

    let next_stage = |world: &mut World| {
        world.megalith_kills = 300;
        let victim = npc_here(world, 23354);
        npc_do_die(world, victim, PLAYER);
        pass(world, 61);
    };
    next_stage(&mut world);
    assert_eq!(alive(&world, 23363).len(), guards);
    assert_eq!(title(&world), 1_802_416);

    // Those killed now do not come back at the third stage. They are the
    // ones Operation Rescue (10456) asks for.
    let quest = "Q10456_OperationRescue";
    let held = world
        .objects
        .get_component_mut::<data::model::components::social::Quests>(&PLAYER)
        .unwrap();
    let state = held.0.entry(quest.to_string()).or_default();
    state.state = data::model::quest::state::STARTED;
    state.vars.insert("cond".into(), "1".into());
    let guard = alive(&world, 23363)[0];
    world.force_rolls([0; 40]);
    npc_do_die(&mut world, guard, PLAYER);
    world.clear_forced_rolls();
    assert_eq!(quest_cond(&world, PLAYER, quest), Some(2));
    next_stage(&mut world);
    pass(&mut world, 90);
    assert!(alive(&world, 23363).is_empty());
    assert!(!alive(&world, 23367).is_empty());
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
    assert_eq!(alive(&world, 23363).len(), guards);
    assert!(alive(&world, 23367).is_empty());
}

#[test]
fn the_strongholds_are_taken_and_held() {
    let (mut world, mut rx) = world_of(101);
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
            npc_do_die(&mut world, infuser, PLAYER);
        }
        for &person in people {
            assert_eq!(alive(&world, person).len(), 1, "{person}");
        }
        assert_eq!(alive(&world, 19594).len(), 2, "flags");
        let who = alive(&world, people[0])[0];
        let beside = pos_of(&world, who).unwrap();
        stand(&mut world, PLAYER, beside);
        drain(&mut rx);
        first_talk(&mut world, who);
        let button = format!("give_tp_st_{}", device - 46145);
        assert!(any_html(&mut rx).contains(&button));
        for _ in 0..2 {
            event(&mut world, who, "AteliaManager", &button);
        }
        assert_eq!(item_count(&world, PLAYER, device), 1);
        pass(&mut world, 1801);
        assert!(alive(&world, people[0]).is_empty(), "lost again");
    }
}

#[test]
fn the_commanders_of_the_atelia_fortress() {
    let (mut world, mut rx) = world_of(101);
    let burnstein = npc_here(&mut world, 23587);
    assert_eq!(alive(&world, 23589).len(), 18);
    npc_do_die(&mut world, burnstein, PLAYER);
    assert!(alive(&world, 23589).is_empty());

    let raider = npc_here(&mut world, 23505);
    drain(&mut rx);
    for _ in 0..600 {
        hit(&mut world, PLAYER, raider);
    }
    let out = drain(&mut rx);
    assert!((1_802_952..=1_802_955).all(|line| says(&out, line)));
    for _ in 0..300 {
        let raider = npc_here(&mut world, 23505);
        npc_do_die(&mut world, raider, PLAYER);
        if !alive(&world, 23595).is_empty() {
            break;
        }
    }
    assert_eq!(alive(&world, 23595).len(), 1);
    assert_eq!(alive(&world, 23597).len(), 1);
    assert!(hates(&world, alive(&world, 23595)[0], PLAYER));

    for door in [18_190_002, 18_190_004] {
        let door = world.data.door_data.get(door).cloned().unwrap();
        crate::game_loop::npc::doors::spawn_door_for_test(&mut world, door);
    }
    let open = |world: &World| world.geo.doors.is_open(18_190_002);
    for opens in [false, true] {
        let captain = npc_here(&mut world, 23539);
        npc_do_die(&mut world, captain, PLAYER);
        assert_eq!(open(&world), opens);
    }
    pass(&mut world, 3601);
    assert!(!open(&world));
}

#[test]
fn the_parade_walks_and_goes() {
    let (mut world, _rx) = world_of(80);
    stand(&mut world, PLAYER, (-54_860, -57_400, -2015));
    timers::add(&mut world, "Parade", "START", 0, 0, 0, false);
    pass(&mut world, 2);
    assert_eq!(alive(&world, 32379).len(), 10, "two on each leg");
    let first = alive(&world, 32379)[0];
    let (x, y, _) = pos_of(&world, first).unwrap();
    pass(&mut world, 2);
    assert_ne!(pos_of(&world, first).map(|p| (p.0, p.1)), Some((x, y)));
    pass(&mut world, 60);
    assert!(pos_of(&world, first).is_none(), "it has arrived");
    pass(&mut world, 360);
    let left = (32379..=32450).map(|id| alive(&world, id).len());
    assert_eq!(left.sum::<usize>(), 0);
}

#[test]
fn the_evening_with_leyla_mira() {
    let (mut world, mut rx) = world_of(80);
    stand(&mut world, PLAYER, (-56_600, -56_400, -2008));
    timers::add(&mut world, "TalentShow", "Start", 0, 0, 0, false);
    let mut heard = Vec::new();
    let mut seen = rustc_hash::FxHashSet::default();
    for _ in 0..620 {
        pass(&mut world, 1);
        let out = drain(&mut rx);
        heard.extend((1_800_082..=1_800_105).filter(|&line| says(&out, line)));
        for id in 32424..=32446 {
            if !alive(&world, id).is_empty() {
                seen.insert(id);
            }
        }
    }
    assert_eq!(seen.len(), 5 + 2 + 1 + 3 + 5, "{seen:?}");
    heard.sort_unstable();
    heard.dedup();
    assert_eq!(heard.len(), 24, "every line of it: {heard:?}");
    assert!(alive(&world, 32433).is_empty(), "the show is over");
}

#[test]
fn venom_breaks_out_during_the_siege() {
    let (mut world, mut rx) = world_of(80);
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
    let prisoner = alive(&world, 29054)[0];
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
    assert!(!hates(&world, prisoner, PLAYER));

    npc_do_die(&mut world, prisoner, PLAYER);
    assert_eq!(global_vars::get_i64(&world, "VenomStatus", 0), 1);
    assert!(alive(&world, 29055).is_empty(), "no way out in battle");
    world.sieges.get_mut(&8).unwrap().in_progress = false;
    venom::on_siege_finish(&mut world, 8);
    let again = alive(&world, 29054);
    assert_eq!(again.len(), 1);
    npc_do_die(&mut world, again[0], PLAYER);
    let cube = alive(&world, 29055)[0];
    stand(&mut world, PLAYER, (12_047, -49_211, -3009));
    talk(&mut world, cube, "Venom");
    assert!(!near(&world, PLAYER, prison, 1000.0), "in town");
}

#[test]
fn the_dark_water_dragon_and_the_kindred() {
    let (mut world, _rx) = world_of(83);
    let dragon = npc_here(&mut world, 22267);
    let shades = |world: &World| alive(world, 22268).len() + alive(world, 22269).len();
    for (ratio, expected) in [(0.9, 5), (0.8, 5), (0.4, 10), (0.3, 10)] {
        strike(&mut world, dragon, ratio);
        assert_eq!(shades(&world), expected);
    }
    npc_do_die(&mut world, dragon, PLAYER);
    let kindred = alive(&world, 18482)[0];
    let full = world
        .objects
        .get_component::<Vitals>(&kindred)
        .unwrap()
        .cur_hp;
    assert_eq!(alive(&world, 22270).len() + alive(&world, 22271).len(), 4);
    pass(&mut world, 4);
    let now = world.objects.get_component::<Vitals>(&kindred).unwrap();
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
        let (mut world, mut rx) = world_of(83);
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
        npc_do_die(&mut world, npc, PLAYER);
        assert!(spoke(&mut rx));
        pass(&mut world, 8);
        assert!(!spoke(&mut rx));
    }
}

#[test]
fn theorn_pays_or_does_not() {
    let (mut world, mut rx) = world_of(99);
    let theorn = npc_here(&mut world, 33897);
    let sp = |world: &World| world.objects.get_component::<Player>(&PLAYER).unwrap().sp;
    event(&mut world, theorn, "Theorn", "light_1");
    assert!(any_html(&mut rx).contains("basic funding"));
    give_item(&mut world, PLAYER, 999_300, 57, 1_000_000);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .sp = 2_000_000;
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

#[test]
fn rignos_lailly_and_the_portals() {
    let (mut world, mut rx) = world_of(80);
    let rignos = npc_here(&mut world, 32349);
    let mut page = |world: &mut World, npc: i32| {
        drain(&mut rx);
        first_talk(world, npc);
        any_html(&mut rx)
    };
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

    let lailly = npc_here(&mut world, 34181);
    assert!(page(&mut world, lailly).contains("Lailly okay"));
    event(&mut world, lailly, "Lailly", "okay");
    assert!(any_html(&mut rx).contains("patience"));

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
    let (mut world, mut rx) = world_of(80);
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
    fantasy_isle::start(&mut world);
}

#[test]
fn the_improved_pets_buff_and_heal() {
    let (mut world, _rx) = ti_world(80);
    let template = world.data.pet_data.get(16034).cloned().unwrap();
    give_item(&mut world, PLAYER, 999_302, template.item_id, 1);
    let collar = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == template.item_id)
        .unwrap()
        .object_id;
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .pending_pet_collar = Some(collar);
    let pet = game_loop::servitor::summon_pet(&mut world, PLAYER).expect("summoned");
    assert_eq!(npc_id_of(&world, pet), Some(16034));
    pass(&mut world, 25);
    assert!(has_buff(&world, PLAYER, 5189), "a buff");
    assert!(has_buff(&world, PLAYER, 5586), "and the next");
}

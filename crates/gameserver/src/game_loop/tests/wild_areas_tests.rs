//! The outposts, the Sel Mahum camps, the wild areas, Nerva's prisons and the
//! small scenes. F256.

use super::*;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests::{
    self,
    dispatch::{notify_attack, notify_kill},
};
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::testutils::story::{
    PLAYER, SPOT, npc_here, open_chat, strike, ti_world, unhurt_world,
};
use data::model::components::commerce::GroundItem;
use data::model::components::player::AdminFlags;
use data::model::npc::Npc;

type Rx = UnboundedReceiver<bytes::Bytes>;

fn ground_items(world: &mut World, item: i32) -> usize {
    let mut n = 0;
    world
        .objects
        .for_each_mut::<&GroundItem>(|i| n += usize::from(i.item_id == item));
    n
}

#[test]
fn the_outposts_serve_their_allies() {
    for (npcs, script, marks, price, gatekeeper) in [
        ([31370, 31372], "KetraOrcSupport", 7211, 7186, 31376),
        ([31377, 31379], "VarkaSilenosSupport", 7221, 7187, 31383),
    ] {
        let (mut world, mut rx) = unhurt_world(80);
        let guide = npc_here(&mut world, npcs[1]);
        let hierarch = npc_here(&mut world, npcs[0]);
        let keeper = npc_here(&mut world, gatekeeper);
        let mut page = |world: &mut World, npc: i32| {
            drain(&mut rx);
            open_chat(world, npc);
            any_html(&mut rx)
        };
        let stranger = page(&mut world, hierarch);
        give_item(&mut world, PLAYER, 999_200, marks + 3, 1);
        assert_ne!(page(&mut world, hierarch), stranger);
        assert!(page(&mut world, guide).contains(&format!("{script} 8")));
        assert!(page(&mut world, keeper).contains(&format!("{script} TELEPORT")));
        drain(&mut rx);
        event(&mut world, keeper, script, "TELEPORT");
        assert!(any_html(&mut rx).contains("_teleport"), "the list opens");
        event(&mut world, guide, script, "8");
        assert!(!any_html(&mut rx).is_empty(), "nothing to pay with");
        give_item(&mut world, PLAYER, 999_201, price, 6);
        event(&mut world, guide, script, "8");
        pass(&mut world, 5);
        assert_eq!(item_count(&world, PLAYER, price), 0);
        assert!(has_buff(&world, PLAYER, 4357));
    }
}

/// The camps of the training grounds, with a few of those who live there.
fn camp(world: &mut World, name: &str) -> Vec<i32> {
    let spawn = world
        .data
        .spawn_data
        .spawns
        .iter()
        .position(|s| s.name.as_deref() == Some(name))
        .unwrap();
    let groups = world.data.spawn_data.spawns[spawn].groups.len();
    (0..groups)
        .flat_map(|g| game_loop::npc::spawn_scripts::spawn_group(world, spawn, g))
        .collect()
}

#[test]
fn the_recruits_drill_and_scatter() {
    let (mut world, mut rx) = unhurt_world(85);
    let squad = camp(&mut world, "smtg_drill_group_01");
    let id = |world: &World, oid: i32| npc_id_of(world, oid).unwrap();
    let chiefs = [22775, 22776, 22778];
    let chief = squad.iter().copied();
    let chief = chief.clone().find(|&o| chiefs.contains(&id(&world, o)));
    let chief = chief.unwrap();
    let soldiers: Vec<i32> = squad.iter().copied().filter(|&o| o != chief).collect();
    assert!(soldiers.len() > 4);
    let at = pos_of(&world, chief).unwrap();
    stand(&mut world, PLAYER, at);
    drain(&mut rx);
    let gestures = |world: &mut World, rx: &mut Rx| {
        let mut social = 0;
        for _ in 0..8 {
            pass(world, 15);
            social += drain(rx).iter().filter(|p| p[0] == 0x27).count();
        }
        social
    };
    assert!(gestures(&mut world, &mut rx) > soldiers.len());
    slay(&mut world, PLAYER, chief);
    pass(&mut world, 3);
    let home = |world: &World, oid: i32| {
        let npc = world.comp::<Npc>(oid);
        let (x, y, _) = pos_of(world, oid).unwrap();
        (x, y) == (npc.spawn_loc.0, npc.spawn_loc.1)
    };
    let strayed = |world: &World| soldiers.iter().filter(|&&o| !home(world, o)).count();
    assert!(strayed(&world) > soldiers.len() / 2, "{}", strayed(&world));
    stand(&mut world, PLAYER, SPOT);
    pass(&mut world, 250);
    assert_eq!(strayed(&world), 0, "in their rows again");
}

#[test]
fn dinner_is_served_at_the_campfire() {
    let (mut world, mut rx) = unhurt_world(85);
    let fire = npc_here(&mut world, 18927);
    let leader = npc_here(&mut world, 22786);
    let cook = npc_here(&mut world, 18908);
    stand(&mut world, PLAYER, (SPOT.0 + 1100, SPOT.1, SPOT.2));
    drain(&mut rx);
    for _ in 0..3 {
        quests::dispatch::notify_node_arrived(&mut world, cook, 18908);
    }
    let cauldrons = living(&world, 18933);
    assert_eq!(cauldrons.len(), 1, "one cauldron");
    let mut dined = false;
    for _ in 0..20 {
        pass(&mut world, 1);
        dined |= has_buff(&world, leader, 6332);
    }
    assert!(dined, "full");
    assert!(!has_buff(&world, leader, 6331), "not tired");
    let at = pos_of(&world, leader).unwrap();
    let by = pos_of(&world, fire).unwrap();
    assert!((at.0 - by.0).abs() <= 210 && (at.1 - by.1).abs() <= 210);
    pass(&mut world, 400);
    assert!(living(&world, 18933).is_empty(), "the fire went out");
    hit(&mut world, PLAYER, cook);
    slay(&mut world, PLAYER, cook);
    assert_eq!(ground_items(&mut world, 15492), 1);
    let cook = npc_here(&mut world, 18908);
    hit(&mut world, PLAYER, cook);
    pass(&mut world, 61);
    slay(&mut world, PLAYER, cook);
    assert_eq!(ground_items(&mut world, 15492), 1, "too late");
}

/// F271: an attacked cook feeds the attacker porridge, turns invulnerable
/// after a minute and fights back after three.
#[test]
fn a_cook_under_attack_serves_porridge() {
    let (mut world, mut rx) = unhurt_world(85);
    let cook = npc_here(&mut world, 18908);
    let at = pos_of(&world, cook).unwrap();
    stand(&mut world, PLAYER, (at.0 + 30, at.1, at.2));
    drain(&mut rx);
    hit(&mut world, PLAYER, cook);
    pass(&mut world, 5);
    assert!(
        super::frintezza_tests::cast_ids(&drain(&mut rx)).contains(&6330),
        "porridge"
    );
    let invul = |w: &World| {
        w.objects
            .get_component::<AdminFlags>(&cook)
            .is_some_and(|f| f.invul)
    };
    assert!(!invul(&world));
    pass(&mut world, 60);
    assert!(invul(&world), "a minute on");
    pass(&mut world, 120);
    assert!(!invul(&world), "three minutes on");
}

#[test]
fn the_stakatos_avenge_their_own() {
    for (leader, minion, avenger, angry) in
        [(22630, 22632, 22629, 22631), (22621, 22620, 22619, 22622)]
    {
        let (mut world, _rx) = unhurt_world(100);
        let oid = npc_here(&mut world, leader);
        game_loop::npc::minions::spawn_minions(&mut world, oid);
        let young = living(&world, minion);
        assert!(!young.is_empty(), "{leader}");
        slay(&mut world, PLAYER, oid);
        let avengers = living(&world, avenger);
        assert_eq!(avengers.len(), 3, "{leader}");
        assert!(avengers.iter().all(|&o| hate_on(&world, o, PLAYER) > 0.0));

        let oid = npc_here(&mut world, leader);
        game_loop::npc::minions::spawn_minions(&mut world, oid);
        let pack = game_loop::npc::minions::live_pack(&world, oid);
        slay(&mut world, PLAYER, pack[0]);
        pass(&mut world, 6);
        assert_eq!(living(&world, angry).len(), 1, "{leader}");
        assert!(pos_of(&world, oid).is_none());
    }
}

#[test]
fn the_stakato_leader_feeds_on_its_pack() {
    let (mut world, _rx) = unhurt_world(100);
    let leader = npc_here(&mut world, 22625);
    game_loop::npc::minions::spawn_minions(&mut world, leader);
    let pack = game_loop::npc::minions::live_pack(&world, leader).len();
    assert!(pack > 0);
    let mut fed = false;
    for _ in 0..200 {
        strike(&mut world, leader, 0.1);
        let v = world.vitals(leader);
        if v.cur_hp > f64::from(v.max_hp) * 0.15 {
            fed = true;
            break;
        }
    }
    assert!(fed);
    let left = game_loop::npc::minions::live_pack(&world, leader).len();
    assert_eq!(left, pack - 1);
}

#[test]
fn the_cocoon_hatches_a_chief() {
    let (mut world, _rx) = unhurt_world(100);
    let cocoon = npc_here(&mut world, 18793);
    quests::dispatch::notify_skill_see(
        &mut world,
        PLAYER,
        cocoon,
        18793,
        2905,
        1,
        &[cocoon],
        false,
    );
    assert!(is_dead(&world, cocoon));
    let chief = living(&world, 25667)[0];
    assert!(hate_on(&world, chief, PLAYER) > 0.0);
    slay(&mut world, PLAYER, chief);
    let cocoons = item_count(&world, PLAYER, 14833) + item_count(&world, PLAYER, 14834);
    assert_eq!(cocoons, 1);
}

#[test]
fn the_treasure_of_the_silent_valley() {
    let (mut world, mut rx) = unhurt_world(85);
    let captain = npc_here(&mut world, 18695);
    pass(&mut world, 11);
    let chest = living(&world, 18693)[0];
    drain(&mut rx);
    hit(&mut world, PLAYER, chest);
    assert!(says(&drain(&mut rx), 1_800_218));
    for _ in 0..400 {
        hit(&mut world, PLAYER, chest);
    }
    assert!(is_dead(&world, chest));
    assert_eq!(ground_items(&mut world, 13799), 1);
    pass(&mut world, 61);
    assert!(is_dead(&world, captain));
}

/// A lizardman's death gives by one roll of a hundred: at the very least
/// nothing, at best everything at once.
#[test]
fn the_lizardmens_plain_is_generous() {
    const GIFTS: [i32; 8] = [6631, 6633, 6635, 6636, 6638, 6639, 6640, 6674];
    // First the guard's 1 in 1000, which does not come here; then the luck.
    let unlucky = vec![43; 20];
    let mut lucky = vec![0; 20];
    lucky[0] = 1;
    for (rolls, given) in [
        (unlucky, vec![]),
        // Power, speed and criticals, the third aura, and the range.
        (lucky, vec![6631, 6633, 6635, 6640, 6674]),
    ] {
        let (mut world, _rx) = ti_world(85);
        let lizardman = npc_here(&mut world, 22769);
        world.force_rolls(rolls);
        notify_kill(&mut world, PLAYER, lizardman, 22769, false);
        world.clear_forced_rolls();
        pass(&mut world, 2);
        let mut had = GIFTS.to_vec();
        had.retain(|&gift| has_buff(&world, PLAYER, gift));
        assert_eq!(had, given);
    }
}

#[test]
fn the_frog_and_the_mushroom_burst() {
    let (mut world, _rx) = ti_world(85);
    // The mushroom's stuns are rolled; a fixed seed keeps the draw the same
    // every run.
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    let frog = npc_here(&mut world, 18866);
    hit(&mut world, PLAYER, frog);
    assert!(is_dead(&world, frog) && has_buff(&world, PLAYER, 6429));
    let mushroom = npc_here(&mut world, 18864);
    let near = [(); 8].map(|()| npc_here(&mut world, 22769));
    hit(&mut world, PLAYER, mushroom);
    pass(&mut world, 5);
    assert!(is_dead(&world, mushroom));
    let stunned = near.iter().filter(|&&o| has_buff(&world, o, 6622)).count();
    assert!(stunned > 4, "all around it: {stunned}");
}

/// A Tanta guard comes on the very spot of the lizardman, not beside it.
#[test]
fn the_tanta_guard_comes_on_the_spot() {
    let (mut world, _rx) = unhurt_world(85);
    let scout = npc_here(&mut world, 22768);
    let at = pos_of(&world, scout).unwrap();
    // The guard's 1 in 1000, then no gift at all.
    world.force_rolls([0, 99]);
    notify_kill(&mut world, PLAYER, scout, 22768, false);
    world.clear_forced_rolls();
    let guards = living(&world, 18862);
    assert_eq!(guards.len(), 1);
    let there = pos_of(&world, guards[0]).unwrap();
    assert_eq!((there.0, there.1), (at.0, at.1));
    assert!(hate_on(&world, guards[0], PLAYER) > 0.0);
}

#[test]
fn a_struck_yin_fragment_calls_its_guards() {
    let (mut world, _rx) = unhurt_world(95);
    let yin = npc_here(&mut world, 19308);
    hit(&mut world, PLAYER, yin);
    let guards = living(&world, 23303);
    assert_eq!(guards.len(), 4);
    assert!(guards.iter().all(|&g| hate_on(&world, g, PLAYER) > 0.0));
}

#[test]
fn a_spicula_goes_for_the_golem_at_work() {
    let (mut world, _rx) = unhurt_world(95);
    let golem = npc_here(&mut world, 19309);
    let spicula = npc_here(&mut world, 23246);
    pass(&mut world, 6);
    assert!(hate_on(&world, spicula, golem) > 0.0);
}

#[test]
fn a_struck_statue_of_the_orbis_temple_takes_up_its_weapon() {
    let (mut world, _rx) = unhurt_world(95);
    let statue = npc_here(&mut world, 22917);
    let rhand = |world: &World| world.comp::<Npc>(statue).rhand_override;
    assert_eq!(rhand(&world), None);
    hit(&mut world, PLAYER, statue);
    assert_eq!(rhand(&world), Some(17372));
}

/// The dead of the cemetery speak at a blow in five, and a magician's death
/// brings six raiders five times in a hundred.
#[test]
fn the_cemetery_speaks_and_calls_its_raiders() {
    const KNIGHT: i32 = 23290;
    const MAGICIAN: i32 = 23291;
    let (mut world, mut rx) = unhurt_world(95);
    let knight = npc_here(&mut world, KNIGHT);
    for (rolls, speaks) in [(vec![5], false), (vec![4, 0], true)] {
        drain(&mut rx);
        world.force_rolls(rolls);
        notify_attack(&mut world, PLAYER, knight, KNIGHT, None, false, 1.0);
        world.clear_forced_rolls();
        let said = drain(&mut rx);
        let spoke = (1_802_195..=1_802_244).any(|line| says(&said, line));
        assert_eq!(spoke, speaks);
    }
    let magician = npc_here(&mut world, MAGICIAN);
    for (roll, raiders) in [(5, 0), (4, 6)] {
        world.force_roll(roll);
        notify_kill(&mut world, PLAYER, magician, MAGICIAN, false);
        world.clear_forced_rolls();
        assert_eq!(living(&world, 19455).len(), raiders, "a roll of {roll}");
    }
}

/// His button at another NPC neither pays nor takes that NPC away.
#[test]
fn kaysens_button_does_nothing_at_another_npc() {
    let (mut world, _rx) = unhurt_world(95);
    let other = npc_here(&mut world, 30006);
    event(&mut world, other, "Kaysen", "KAYSEN_OKAY");
    pass(&mut world, 4);
    assert!(pos_of(&world, other).is_some());
    assert_eq!(item_count(&world, PLAYER, 57), 0);
    assert!(living(&world, 23329).is_empty());
}

#[test]
fn kaysen_is_let_out() {
    let (mut world, mut rx) = unhurt_world(95);
    for door in [20_130_002, 20_130_004] {
        let template = world.data.door_data.get(door).unwrap().clone();
        crate::game_loop::npc::doors::spawn_door_for_test(&mut world, template);
    }
    crate::scripts::ai::areas::raiders_crossroads::nerva_prison::spawn_at_boot(&mut world);
    let prisons = living(&world, 19459);
    let kaysens = living(&world, 19458);
    assert_eq!((prisons.len(), kaysens.len()), (8, 8));
    let prison = prisons[6];
    let at = pos_of(&world, prison).unwrap();
    stand(&mut world, PLAYER, at);
    let kaysen = kaysens[0];
    drain(&mut rx);
    pass(&mut world, 16);
    assert!(says(&drain(&mut rx), 1_802_300), "a call for help");
    event(&mut world, kaysen, "Kaysen", "KAYSEN_OKAY");
    assert!(!says(&drain(&mut rx), 1_802_301), "through the bars");
    event(&mut world, prison, "NervasTemporaryPrison", "OPEN");
    assert!(pos_of(&world, prison).is_some(), "no key");
    give_item(&mut world, PLAYER, 999_202, 36665, 1);
    drain(&mut rx);
    event(&mut world, prison, "NervasTemporaryPrison", "OPEN");
    assert!(says(&drain(&mut rx), 1_802_328));
    assert!(pos_of(&world, prison).is_none());
    assert!(world.geo.doors.is_open(20_130_002) && world.geo.doors.is_open(20_130_004));
    event(&mut world, kaysen, "Kaysen", "KAYSEN_OKAY");
    pass(&mut world, 4);
    assert!(pos_of(&world, kaysen).is_none());
    let nerva = living(&world, 23329).len();
    assert_eq!(nerva == 0, item_count(&world, PLAYER, 57) == 1_000_000);
    pass(&mut world, 3600);
    assert_eq!(living(&world, 19459).len(), 8);
    assert_eq!(living(&world, 19458).len(), 8);
    assert!(!world.geo.doors.is_open(20_130_002), "shut again");
}

#[test]
fn dilios_and_his_soldiers_speak() {
    let (mut world, mut rx) = unhurt_world(95);
    npc_here(&mut world, 32549);
    npc_here(&mut world, 32619);
    drain(&mut rx);
    pass(&mut world, 61);
    assert!(says(&drain(&mut rx), 1_800_704));
    pass(&mut world, 365);
    let heard = drain(&mut rx);
    let words = [1_800_695, 1_800_698, 1_800_700];
    assert!(words.iter().any(|&w| says(&heard, w)));
}

#[test]
fn the_scene_at_the_altar_plays_to_its_end() {
    let (mut world, mut rx) = unhurt_world(95);
    for npc in [19478, 33812, 33887] {
        npc_here(&mut world, npc);
    }
    pass(&mut world, 135);
    let heard = drain(&mut rx);
    for line in (1_802_348..=1_802_358).chain([1_802_379]) {
        assert!(says(&heard, line), "{line}");
    }
}

#[test]
fn the_patrol_attacks_a_monster() {
    let (mut world, _rx) = unhurt_world(95);
    let patrol = npc_here(&mut world, 32628);
    let monster = npc_here(&mut world, 22769);
    pass(&mut world, 11);
    assert!(hate_on(&world, patrol, monster) > 0.0);
}

/// The Altar of Souls: each boss for its stone, one at a time, appearing as
/// one summoned.
#[test]
fn the_altar_of_souls_calls_one_of_each() {
    let (mut world, mut rx) = unhurt_world(95);
    let altar = npc_here(&mut world, 33920);
    for (button, boss, stone) in [
        ("request_boss_88", 25944, 38572),
        ("request_boss_93", 25943, 38573),
    ] {
        drain(&mut rx);
        event(&mut world, altar, "AltarOfSouls", button);
        assert!(living(&world, boss).is_empty(), "{boss}: no stone");
        assert!(!any_html(&mut rx).is_empty(), "{boss}: he is told so");

        give_item(&mut world, PLAYER, 990_000 + stone, stone, 2);
        for _ in 0..2 {
            event(&mut world, altar, "AltarOfSouls", button);
            let called = living(&world, boss);
            assert_eq!(called.len(), 1, "{boss}: one at a time");
            assert!(world.comp::<Npc>(called[0]).show_summon_animation);
            assert_eq!(item_count(&world, PLAYER, stone), 1, "{boss}");
        }
    }
}

#[test]
fn seyo_takes_a_wager_every_five_seconds() {
    let (mut world, _rx) = unhurt_world(85);
    let seyo = npc_here(&mut world, 32737);
    give_item(&mut world, PLAYER, 999_204, 15486, 100);
    event(&mut world, seyo, "Seyo", "give20");
    let left = item_count(&world, PLAYER, 15486);
    assert!(left > 80);
    event(&mut world, seyo, "Seyo", "give20");
    assert_eq!(item_count(&world, PLAYER, 15486), left);
    pass(&mut world, 6);
    event(&mut world, seyo, "Seyo", "give5");
    assert_ne!(item_count(&world, PLAYER, 15486), left);
}

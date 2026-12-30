//! The outposts, the Sel Mahum camps, the wild areas, Nerva's prisons and the
//! small scenes. F256.

use super::ai_others_tests::first_talk;
use super::crystal_caverns_tests::stand;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::tauti_tests::strike;
use super::*;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::{death::npc_do_die, npc_id_of};
use crate::game_loop::quests;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::space::position::pos_of;
use data::model::components::commerce::GroundItem;
use data::model::components::player::AdminFlags;
use data::model::components::stats::Vitals;
use data::model::npc::{AggroList, Npc};

type Rx = UnboundedReceiver<bytes::Bytes>;

fn all(world: &World, ids: &[i32]) -> Vec<i32> {
    ids.iter()
        .flat_map(|&id| world.npcs_with_id(id).iter().copied())
        .filter(|&oid| !is_dead(world, oid))
        .collect()
}

fn world_of(level: i32) -> (World, Rx) {
    let (mut world, rx) = ti_world(level);
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&PLAYER, flags);
    quests::handle_creature_see_sweep(&mut world);
    (world, rx)
}

pub(crate) fn hates(world: &World, npc: i32, whom: i32) -> bool {
    world
        .objects
        .get_component::<AggroList>(&npc)
        .is_some_and(|a| a.0.get(&whom).is_some_and(|i| i.hate > 0.0))
}

fn dropped(world: &mut World, item: i32) -> usize {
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
        let (mut world, mut rx) = world_of(80);
        let guide = npc_here(&mut world, npcs[1]);
        let hierarch = npc_here(&mut world, npcs[0]);
        let keeper = npc_here(&mut world, gatekeeper);
        let mut page = |world: &mut World, npc: i32| {
            drain(&mut rx);
            first_talk(world, npc);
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
    let (mut world, mut rx) = world_of(85);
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
    npc_do_die(&mut world, chief, PLAYER);
    pass(&mut world, 3);
    let home = |world: &World, oid: i32| {
        let npc = world.objects.get_component::<Npc>(&oid).unwrap();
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
    let (mut world, mut rx) = world_of(85);
    let fire = npc_here(&mut world, 18927);
    let leader = npc_here(&mut world, 22786);
    let cook = npc_here(&mut world, 18908);
    stand(&mut world, PLAYER, (SPOT.0 + 1100, SPOT.1, SPOT.2));
    drain(&mut rx);
    for _ in 0..3 {
        quests::dispatch::notify_node_arrived(&mut world, cook, 18908);
    }
    let cauldrons = all(&world, &[18933]);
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
    assert!(all(&world, &[18933]).is_empty(), "the fire went out");
    hit(&mut world, PLAYER, cook);
    npc_do_die(&mut world, cook, PLAYER);
    assert_eq!(dropped(&mut world, 15492), 1);
    let cook = npc_here(&mut world, 18908);
    hit(&mut world, PLAYER, cook);
    pass(&mut world, 61);
    npc_do_die(&mut world, cook, PLAYER);
    assert_eq!(dropped(&mut world, 15492), 1, "too late");
}

/// F271: an attacked cook feeds the attacker porridge, turns invulnerable
/// after a minute and fights back after three.
#[test]
fn a_cook_under_attack_serves_porridge() {
    let (mut world, mut rx) = world_of(85);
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
        let (mut world, _rx) = world_of(100);
        let oid = npc_here(&mut world, leader);
        game_loop::npc::minions::spawn_minions(&mut world, oid);
        let young = all(&world, &[minion]);
        assert!(!young.is_empty(), "{leader}");
        npc_do_die(&mut world, oid, PLAYER);
        let avengers = all(&world, &[avenger]);
        assert_eq!(avengers.len(), 3, "{leader}");
        assert!(avengers.iter().all(|&o| hates(&world, o, PLAYER)));

        let oid = npc_here(&mut world, leader);
        game_loop::npc::minions::spawn_minions(&mut world, oid);
        let pack = game_loop::npc::minions::live_pack(&world, oid);
        npc_do_die(&mut world, pack[0], PLAYER);
        pass(&mut world, 6);
        assert_eq!(all(&world, &[angry]).len(), 1, "{leader}");
        assert!(pos_of(&world, oid).is_none());
    }
}

#[test]
fn the_stakato_leader_feeds_on_its_pack() {
    let (mut world, _rx) = world_of(100);
    let leader = npc_here(&mut world, 22625);
    game_loop::npc::minions::spawn_minions(&mut world, leader);
    let pack = game_loop::npc::minions::live_pack(&world, leader).len();
    assert!(pack > 0);
    let mut fed = false;
    for _ in 0..200 {
        strike(&mut world, leader, 0.1);
        let v = world.objects.get_component::<Vitals>(&leader).unwrap();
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
    let (mut world, _rx) = world_of(100);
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
    let chief = all(&world, &[25667])[0];
    assert!(hates(&world, chief, PLAYER));
    npc_do_die(&mut world, chief, PLAYER);
    let cocoons = item_count(&world, PLAYER, 14833) + item_count(&world, PLAYER, 14834);
    assert_eq!(cocoons, 1);
}

#[test]
fn the_treasure_of_the_silent_valley() {
    let (mut world, mut rx) = world_of(85);
    let captain = npc_here(&mut world, 18695);
    pass(&mut world, 11);
    let chest = all(&world, &[18693])[0];
    drain(&mut rx);
    hit(&mut world, PLAYER, chest);
    assert!(says(&drain(&mut rx), 1_800_218));
    for _ in 0..400 {
        hit(&mut world, PLAYER, chest);
    }
    assert!(is_dead(&world, chest));
    assert_eq!(dropped(&mut world, 13799), 1);
    pass(&mut world, 61);
    assert!(is_dead(&world, captain));
}

#[test]
fn the_lizardmens_plain_is_generous() {
    let (mut world, _rx) = world_of(85);
    // The gifts and the mushroom's stuns are rolled; a fixed seed keeps the
    // draw the same every run.
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    world.objects.remove_component::<AdminFlags>(&PLAYER);
    for _ in 0..60 {
        let lizardman = npc_here(&mut world, 22769);
        npc_do_die(&mut world, lizardman, PLAYER);
    }
    pass(&mut world, 2);
    let gifts = [6631, 6633, 6635, 6636, 6638, 6639, 6640, 6674];
    let had = gifts
        .iter()
        .filter(|&&g| has_buff(&world, PLAYER, g))
        .count();
    assert!(had >= 2, "{had}");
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

#[test]
fn golems_statues_and_graves() {
    let (mut world, mut rx) = world_of(95);
    // The cemetery ambush is a 5% roll per magician: pinned, so 120 kills
    // always see one (unseeded, about one run in 500 saw none).
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    let yin = npc_here(&mut world, 19308);
    hit(&mut world, PLAYER, yin);
    let guards = all(&world, &[23303]);
    assert_eq!(guards.len(), 4);
    assert!(guards.iter().all(|&g| hates(&world, g, PLAYER)));
    let golem = npc_here(&mut world, 19309);
    let spicula = npc_here(&mut world, 23246);
    pass(&mut world, 6);
    assert!(hates(&world, spicula, golem));

    let statue = npc_here(&mut world, 22917);
    let rhand = |world: &World| {
        let npc = world.objects.get_component::<Npc>(&statue).unwrap();
        npc.rhand_override
    };
    assert_eq!(rhand(&world), None);
    hit(&mut world, PLAYER, statue);
    assert_eq!(rhand(&world), Some(17372));

    let knight = npc_here(&mut world, 23290);
    drain(&mut rx);
    for _ in 0..60 {
        hit(&mut world, PLAYER, knight);
    }
    let said = drain(&mut rx);
    assert!((1_802_195..=1_802_244).any(|line| says(&said, line)));
    for _ in 0..120 {
        let magician = npc_here(&mut world, 23291);
        npc_do_die(&mut world, magician, PLAYER);
    }
    let raiders = all(&world, &[19455]).len();
    assert!(raiders > 0 && raiders.is_multiple_of(6), "{raiders}");
}

/// His button at another NPC neither pays nor takes that NPC away.
#[test]
fn kaysens_button_does_nothing_at_another_npc() {
    let (mut world, _rx) = world_of(95);
    let other = npc_here(&mut world, 30006);
    event(&mut world, other, "Kaysen", "KAYSEN_OKAY");
    pass(&mut world, 4);
    assert!(pos_of(&world, other).is_some());
    assert_eq!(item_count(&world, PLAYER, 57), 0);
    assert!(all(&world, &[23329]).is_empty());
}

#[test]
fn kaysen_is_let_out() {
    let (mut world, mut rx) = world_of(95);
    for door in [20_130_002, 20_130_004] {
        let template = world.data.door_data.get(door).unwrap().clone();
        crate::game_loop::npc::doors::spawn_door_for_test(&mut world, template);
    }
    crate::scripts::ai::areas::raiders_crossroads::nerva_prison::spawn_at_boot(&mut world);
    let prisons = all(&world, &[19459]);
    let kaysens = all(&world, &[19458]);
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
    let nerva = all(&world, &[23329]).len();
    assert_eq!(nerva == 0, item_count(&world, PLAYER, 57) == 1_000_000);
    pass(&mut world, 3600);
    assert_eq!(all(&world, &[19459]).len(), 8);
    assert_eq!(all(&world, &[19458]).len(), 8);
    assert!(!world.geo.doors.is_open(20_130_002), "shut again");
}

#[test]
fn dilios_the_altar_and_the_patrol() {
    let (mut world, mut rx) = world_of(95);
    npc_here(&mut world, 32549);
    npc_here(&mut world, 32619);
    drain(&mut rx);
    pass(&mut world, 61);
    assert!(says(&drain(&mut rx), 1_800_704));
    pass(&mut world, 365);
    let heard = drain(&mut rx);
    let words = [1_800_695, 1_800_698, 1_800_700];
    assert!(words.iter().any(|&w| says(&heard, w)));

    for npc in [19478, 33812, 33887] {
        npc_here(&mut world, npc);
    }
    pass(&mut world, 135);
    let heard = drain(&mut rx);
    for line in (1_802_348..=1_802_358).chain([1_802_379]) {
        assert!(says(&heard, line), "{line}");
    }

    let patrol = npc_here(&mut world, 32628);
    let monster = npc_here(&mut world, 22769);
    pass(&mut world, 11);
    assert!(hates(&world, patrol, monster));
}

#[test]
fn the_altar_of_souls_calls_one_of_each() {
    let (mut world, mut rx) = world_of(95);
    let altar = npc_here(&mut world, 33920);
    event(&mut world, altar, "AltarOfSouls", "request_boss_93");
    assert!(all(&world, &[25943]).is_empty() && !any_html(&mut rx).is_empty());
    give_item(&mut world, PLAYER, 999_203, 38573, 2);
    event(&mut world, altar, "AltarOfSouls", "request_boss_93");
    event(&mut world, altar, "AltarOfSouls", "request_boss_93");
    assert_eq!(all(&world, &[25943]).len(), 1);
    assert_eq!(item_count(&world, PLAYER, 38573), 1);
}

#[test]
fn seyo_takes_a_wager_every_five_seconds() {
    let (mut world, _rx) = world_of(85);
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

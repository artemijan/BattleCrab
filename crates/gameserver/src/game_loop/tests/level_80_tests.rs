//! Levels 78–80: the soul cloaks of Zaken and Frintezza (10501, 10503),
//! Gilmore's dragons (254), the Dragon Valley and Hellbound dailies (450,
//! 451, 455, 492, 645, 902).

use super::affect_tests::put_in_party;
use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;
use crate::model::components::social::Quests;
use crate::model::components::space::Position;

const MATE: i32 = 7402;

/// A party mate holding `quest` at `cond`, standing `offset` from the player.
fn mate_on(world: &mut World, quest: &str, cond: i32, offset: i32) {
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    let (x, y, z) = (p.x + offset, p.y, p.z);
    let _rx = ingame_player(world, 2, MATE, x, y, z);
    set_level(world, MATE, 80);
    let mut quests = Quests::default();
    let qs = quests.0.entry(quest.to_string()).or_default();
    qs.state = model::quest::state::STARTED;
    qs.vars.insert("cond".into(), cond.to_string());
    world.objects.add_components(&MATE, quests);
    put_in_party(world, PLAYER, MATE);
}

/// Kills `npc_id` until the quest leaves `cond` (the drops are rolled).
pub(super) fn kill_until(world: &mut World, quest: &str, npc_id: i32, cond: i32) {
    for _ in 0..2000 {
        if quest_cond(world, PLAYER, quest) != Some(cond) {
            return;
        }
        kill(world, npc_id);
    }
    panic!("{quest} stuck at cond {cond}");
}

pub(super) fn new_day(world: &mut World, quest: &str) {
    world
        .objects
        .get_component_mut::<Quests>(&PLAYER)
        .unwrap()
        .0
        .get_mut(quest)
        .unwrap()
        .vars
        .insert(model::quest::RESTART_VAR.into(), "0".into());
}

const Q10501: &str = "Q10501_ZakenEmbroideredSoulCloak";
const Q10503: &str = "Q10503_FrintezzaEmbroideredSoulCloak";

/// 10501: Zaken's fragments for the whole party in range; twenty buy the
/// cloak. 10503 the same at Scarlet van Halisha.
#[test]
fn q10501_and_q10503_soul_cloaks() {
    let (mut world, _rx) = ti_world(80);
    let olf = npc_here(&mut world, 32612);
    mate_on(&mut world, Q10501, 1, 100);
    for quest in [Q10501, Q10503] {
        talk(&mut world, olf, quest);
        event(&mut world, olf, quest, "32612-04.html");
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1));
    }
    kill_until(&mut world, Q10501, 29181, 1);
    assert_eq!(item_count(&world, PLAYER, 21722), 20);
    assert!(item_count(&world, MATE, 21722) > 0, "the mate shares it");
    talk(&mut world, olf, Q10501);
    assert!(quest_completed(&world, PLAYER, Q10501));
    assert_eq!(item_count(&world, PLAYER, 21719), 1);
    kill_until(&mut world, Q10503, 29047, 1);
    talk(&mut world, olf, Q10503);
    assert_eq!(item_count(&world, PLAYER, 21721), 1);
}

const Q254: &str = "Q00254_LegendaryTales";

/// 254: one skull a dragon, seven for a Vesper. F202: a mate out of range
/// gets nothing.
#[test]
fn q254_legendary_tales() {
    let (mut world, _rx) = ti_world(80);
    let gilmore = npc_here(&mut world, 30754);
    talk(&mut world, gilmore, Q254);
    event(&mut world, gilmore, Q254, "30754-05.html");
    mate_on(&mut world, Q254, 1, 20_000);
    kill(&mut world, 25718);
    kill(&mut world, 25718);
    assert_eq!(item_count(&world, PLAYER, 17249), 1, "once a dragon");
    assert_eq!(item_count(&world, MATE, 17249), 0, "F202: out of range");
    for boss in 25719..=25724 {
        kill(&mut world, boss);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q254), Some(2));
    event(&mut world, gilmore, Q254, "57");
    assert_eq!(quest_cond(&world, PLAYER, Q254), Some(2), "not a Vesper");
    event(&mut world, gilmore, Q254, "13457");
    assert!(quest_completed(&world, PLAYER, Q254));
    assert_eq!(item_count(&world, PLAYER, 13457), 1);
}

const Q450: &str = "Q00450_GraveRobberRescue";

/// 450: the warriors give evidence or turn hostile; ten pieces pay.
#[test]
fn q450_grave_robber_rescue() {
    let (mut world, _rx) = ti_world(80);
    let kanemika = npc_here(&mut world, 32650);
    talk(&mut world, kanemika, Q450);
    event(&mut world, kanemika, Q450, "32650-07.htm");
    // The first of them turns hostile; the rest as chance has it.
    world.force_rolls([99, 0]);
    for _ in 0..500 {
        if quest_cond(&world, PLAYER, Q450) == Some(2) {
            break;
        }
        let warrior = npc_here(&mut world, 32651);
        talk(&mut world, warrior, Q450);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q450), Some(2));
    assert!(npc_count(&mut world, 22741) > 0, "some turned hostile");
    talk(&mut world, kanemika, Q450);
    assert!(quest_completed(&world, PLAYER, Q450));
}

const Q451: &str = "Q00451_LuciensAltar";

/// 451: five altars, one bead each. F176: the start gives five beads once.
#[test]
fn q451_luciens_altar() {
    let (mut world, _rx) = ti_world(80);
    let daichir = npc_here(&mut world, 30537);
    talk(&mut world, daichir, Q451);
    event(&mut world, daichir, Q451, "30537-05.htm");
    event(&mut world, daichir, Q451, "30537-05.htm");
    assert_eq!(item_count(&world, PLAYER, 14877), 5, "F176");
    let first = npc_here(&mut world, 32706);
    talk(&mut world, first, Q451);
    talk(&mut world, first, Q451);
    assert_eq!(item_count(&world, PLAYER, 14878), 1, "one bead an altar");
    for altar in 32707..=32710 {
        let altar = npc_here(&mut world, altar);
        talk(&mut world, altar, Q451);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q451), Some(2));
    talk(&mut world, daichir, Q451);
    assert!(quest_completed(&world, PLAYER, Q451));
}

const Q455: &str = "Q00455_WingsOfSand";

/// 455: two baby dragons buy two rolls. F202: a finished quest gets none.
#[test]
fn q455_wings_of_sand() {
    let (mut world, _rx) = ti_world(80);
    let soul = npc_here(&mut world, 32864);
    talk(&mut world, soul, Q455);
    event(&mut world, soul, Q455, "32864-05.htm");
    kill_until(&mut world, Q455, 25718, 1);
    kill_until(&mut world, Q455, 25718, 2);
    assert_eq!(item_count(&world, PLAYER, 17250), 2);
    talk(&mut world, soul, Q455);
    assert!(quest_completed(&world, PLAYER, Q455));
    for _ in 0..30 {
        kill(&mut world, 25719);
    }
    assert_eq!(item_count(&world, PLAYER, 17250), 0, "F202");
}

const Q492: &str = "Q00492_TombRaiders";

/// 492: fifty relics a day. F202: it comes back the next day.
#[test]
fn q492_tomb_raiders() {
    let (mut world, _rx) = ti_world(80);
    let zenya = npc_here(&mut world, 32140);
    talk(&mut world, zenya, Q492);
    event(&mut world, zenya, Q492, "32140-03.htm");
    kill_until(&mut world, Q492, 23193, 1);
    talk(&mut world, zenya, Q492);
    assert!(quest_completed(&world, PLAYER, Q492));
    new_day(&mut world, Q492);
    set_level(&mut world, PLAYER, 80);
    talk(&mut world, zenya, Q492);
    event(&mut world, zenya, Q492, "32140-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q492), Some(1), "F202");
}

const Q645: &str = "Q00645_GhostsOfBatur";

/// 645: the burial items go to the member on the quest. F202: not to a
/// killer without it.
#[test]
fn q645_ghosts_of_batur() {
    let (mut world, _rx) = ti_world(80);
    mate_on(&mut world, Q645, 1, 100);
    for _ in 0..50 {
        kill(&mut world, 22705);
    }
    assert_eq!(item_count(&world, PLAYER, 46434), 0, "F202: the killer");
    assert!(item_count(&world, MATE, 46434) > 0, "the member");
}

const Q902: &str = "Q00902_ReclaimOurEra";

/// 902: the route picked decides the boss. F202: Anais does not count on
/// the bones route.
#[test]
fn q902_reclaim_our_era() {
    let (mut world, _rx) = ti_world(80);
    let mathias = npc_here(&mut world, 31340);
    talk(&mut world, mathias, Q902);
    event(&mut world, mathias, Q902, "31340-05.html");
    kill(&mut world, 25701);
    assert_eq!(quest_cond(&world, PLAYER, Q902), Some(1), "F202: no route");
    event(&mut world, mathias, Q902, "31340-06.html");
    kill(&mut world, 25701);
    assert_eq!(quest_cond(&world, PLAYER, Q902), Some(2), "F202: not Anais");
    kill(&mut world, 25309);
    assert_eq!(quest_cond(&world, PLAYER, Q902), Some(5));
    talk(&mut world, mathias, Q902);
    assert!(quest_completed(&world, PLAYER, Q902));
    assert_eq!(item_count(&world, PLAYER, 21750), 1);
}

//! Teredor's dwelling (instance 160) and Filaur's quests about it (459, 460).

use super::level_80_tests::new_day;
use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, npc_here};
use super::tauti_tests::{RAID, alive, appear, give_quest, raid, strike};
use super::*;
use crate::game_loop::combat::target::{current, is_targetable};
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::npc::walkers::walker_tick;
use crate::game_loop::quests::handle_creature_see_sweep;
use crate::game_loop::space::position::{pos_of, set_position};

const SCRIPT: &str = "TeredorWarzone";
const FILAUR: i32 = 30535;
const AMER: i32 = 33092;
const TEREDOR: i32 = 25785;
const FAKE_TEREDOR: i32 = 25801;
const EGG: i32 = 18997;
const BEETLE: i32 = 19024;
const CLOUD: i32 = 18998;
const AWAKENED: i32 = 18995;
const PROOF: i32 = 19450;
const FRAGMENT: i32 = 17735;
const Q459: &str = "Q00459_TheVillainOfTheUndergroundMineTeredor";
const Q460: &str = "Q00460_PreciousResearchMaterial";

/// The party of seven in front of Filaur, in through his page.
pub(super) fn enter(world: &mut World) -> i32 {
    let filaur = npc_here(world, FILAUR);
    event(world, filaur, SCRIPT, "enterInstance");
    let id = instance_of(world, PLAYER);
    assert_ne!(id, 0);
    appear(world);
    for member in &RAID[..7] {
        assert_eq!(instance_of(world, *member), id);
    }
    pass(world, 1);
    id
}

/// The party comes by, and is seen.
pub(super) fn walk_in(world: &mut World, at: (i32, i32, i32)) {
    for member in &RAID[..7] {
        let (x, y, z) = at;
        game_loop::combat::death::teleport_player(world, *member, x, y, z);
    }
    appear(world);
    handle_creature_see_sweep(world);
    pass(world, 1);
}

/// Everything that is dangerous in itself but not what is being tested.
pub(super) fn clear(world: &mut World, id: i32, npc: i32) {
    for oid in alive(world, id, npc) {
        let region = game_loop::space::position::region_cell_of(world, oid).unwrap();
        game_loop::npc::death::despawn_npc(world, oid, region);
    }
}

fn eggs_near(world: &World, id: i32, at: (i32, i32, i32), range: i32) -> Vec<i32> {
    alive(world, id, EGG)
        .into_iter()
        .filter(|&egg| {
            let p = pos_of(world, egg).unwrap();
            let (dx, dy, dz) = (p.0 - at.0, p.1 - at.1, p.2 - at.2);
            dx * dx + dy * dy + dz * dz < range * range
        })
        .collect()
}

#[test]
fn teredor_and_q459() {
    let (mut world, mut rx, _) = raid();
    let filaur = npc_here(&mut world, FILAUR);
    drain(&mut rx);
    event(&mut world, filaur, SCRIPT, "checkConditions");
    assert!(any_html(&mut rx).contains("Elder Filaur is awesome!!"));
    set_level(&mut world, PLAYER, 84);
    assert!(page(&mut world, &mut rx, filaur, Q459).contains("85+"));
    set_level(&mut world, PLAYER, 85);
    talk(&mut world, filaur, Q459);
    event(&mut world, filaur, Q459, "30535-05.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q459), Some(1));
    assert!(page(&mut world, &mut rx, filaur, Q459).contains("gather allies"));
    give_quest(&mut world, RAID[6], Q459, "1");

    let id = enter(&mut world);
    // Past the last eggs is the real one, and by him another one.
    assert!(alive(&world, id, TEREDOR).is_empty());
    walk_in(&mut world, (180490, -185147, -3505));
    let teredor = alive(&world, id, TEREDOR);
    assert_eq!(teredor.len(), 1);
    let teredor = teredor[0];
    walk_in(&mut world, (176192, -185232, -3792));
    let fake = alive(&world, id, FAKE_TEREDOR);
    assert_eq!(fake.len(), 1);
    let npc = world.objects.get_component::<model::npc::Npc>(&fake[0]);
    assert_eq!(npc.unwrap().rhand_override, Some(15280));
    clear(&mut world, id, FAKE_TEREDOR);

    // He is on his way until somebody strikes him.
    let on_the_way = |world: &mut World| {
        let before = pos_of(world, teredor).unwrap();
        for _ in 0..5 {
            walker_tick(world);
            pass(world, 1);
        }
        before != pos_of(world, teredor).unwrap()
    };
    assert!(on_the_way(&mut world));
    let walks_off = |world: &mut World, ratio: f64| {
        let beside = pos_of(world, teredor).unwrap();
        for member in &RAID[..7] {
            set_position(world, *member, beside);
        }
        strike(world, teredor, 0.95);
        game_loop::combat::target::set_target(world, 1, PLAYER, Some(teredor));
        assert_eq!(current(world, PLAYER), Some(teredor));
        clear(world, id, CLOUD);
        strike(world, teredor, ratio);
        assert!(!is_targetable(world, teredor));
        assert_eq!(current(world, PLAYER), None, "let go of");
        pass(world, 15);
        assert_eq!(alive(world, id, CLOUD).len(), 6);
        assert!(on_the_way(world));
        pass(world, 11);
        assert!(is_targetable(world, teredor));
    };
    walks_off(&mut world, 0.75);
    // F230: from the second stage into the last one.
    walks_off(&mut world, 0.1);
    strike(&mut world, teredor, 0.05);
    assert!(is_targetable(&world, teredor), "no fifth time");

    let beside = pos_of(&world, teredor).unwrap();
    set_position(&mut world, RAID[6], beside);
    set_position(&mut world, PLAYER, beside);
    npc_do_die(&mut world, teredor, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q459), Some(2));
    assert_eq!(quest_cond(&world, RAID[6], Q459), Some(2));
    pass(&mut world, 301);
    assert!(world.instances.get(id).is_none());
    appear(&mut world);

    let filaur = npc_here(&mut world, FILAUR);
    talk(&mut world, filaur, Q459);
    assert_eq!(item_count(&world, PLAYER, PROOF), 6);
    for _ in 0..2 {
        let again = page(&mut world, &mut rx, filaur, Q459);
        assert!(again.contains("once a day"), "F230: {again}");
    }
    new_day(&mut world, Q459);
    assert!(page(&mut world, &mut rx, filaur, Q459).contains("Vicious one"));
}

#[test]
fn the_eggs_of_teredor_and_q460() {
    let (mut world, mut rx, _) = raid();
    let id = enter(&mut world);
    assert_eq!(alive(&world, id, EGG).len(), 190);
    // No beetle about, for now.
    let amer = alive(&world, id, AMER)[0];
    let beside = pos_of(&world, amer).unwrap();
    set_position(&mut world, PLAYER, beside);
    talk(&mut world, amer, Q460);
    assert_eq!(quest_cond(&world, PLAYER, Q460), Some(1));
    let filaur = npc_here(&mut world, FILAUR);
    event(&mut world, filaur, Q460, "30535-02.html");
    assert_eq!(item_count(&world, PLAYER, PROOF), 0, "F230");

    // Those by the first checker crack, and hatch half a minute later.
    let nest = (186820, -176700, -3568);
    let before = eggs_near(&world, id, (187038, -176836, -3568), 700);
    assert!(before.len() >= 5);
    let beetles = alive(&world, id, BEETLE).len();
    walk_in(&mut world, nest);
    assert!(alive(&world, id, BEETLE).len() >= beetles + 3);
    pass(&mut world, 31);
    for egg in before {
        assert_ne!(game_loop::npc::npc_id_of(&world, egg), Some(EGG), "hatched");
    }

    // A beetle hatches those that have seen somebody.
    let nest = (185280, -184032, -3312);
    // One that has not incubated yet: a beetle does it once, and those that
    // met the raid at the first nest are spent.
    let beetle = alive(&world, id, BEETLE)
        .into_iter()
        .filter(|b| {
            world
                .objects
                .get_component::<model::npc::Npc>(b)
                .is_some_and(|n| n.script_value == 0)
        })
        .min_by_key(|&b| {
            let p = pos_of(&world, b).unwrap();
            (p.0 - nest.0).pow(2) + (p.1 - nest.1).pow(2)
        })
        .unwrap();
    walk_in(&mut world, nest);
    set_position(&mut world, beetle, nest);
    let near = eggs_near(&world, id, nest, 350);
    assert!(!near.is_empty());
    handle_creature_see_sweep(&mut world);
    pass(&mut world, 5);
    for egg in near {
        assert_ne!(game_loop::npc::npc_id_of(&world, egg), Some(EGG), "hatched");
    }

    // One left alone wakes after three to five minutes; a broken one does not.
    let nest = (186860, -185000, -3254);
    clear(&mut world, id, BEETLE);
    // The eggs lie where the territory's dice put them: three untouched ones
    // are brought here, so that the nest never holds too few.
    let mut far: Vec<i32> = alive(&world, id, EGG)
        .into_iter()
        .filter(|egg| {
            world
                .objects
                .get_component::<model::npc::Npc>(egg)
                .is_some_and(|n| n.script_value == 0)
        })
        .collect();
    far.sort_by_key(|&egg| {
        let p = pos_of(&world, egg).unwrap();
        std::cmp::Reverse((p.0 - nest.0).pow(2) + (p.1 - nest.1).pow(2))
    });
    for (i, egg) in far.into_iter().take(3).enumerate() {
        let x = nest.0 + 80 * (i as i32 + 1);
        game_loop::npc::relocate_npc(&mut world, egg, x, nest.1, nest.2, 0);
    }
    walk_in(&mut world, nest);
    let mut seen = eggs_near(&world, id, nest, 500);
    assert!(seen.len() >= 2, "{}", seen.len());
    let broken = seen.pop().unwrap();
    let vitals = world
        .objects
        .get_component_mut::<model::components::stats::Vitals>(&broken)
        .unwrap();
    vitals.dead = true;
    assert!(alive(&world, id, AWAKENED).is_empty());
    walk_in(&mut world, beside);
    pass(&mut world, 301);
    assert!(alive(&world, id, AWAKENED).len() >= seen.len());
    for egg in seen {
        assert_ne!(game_loop::npc::npc_id_of(&world, egg), Some(EGG), "awake");
    }

    // The fragments go to whoever has the quest, whoever broke the egg (F230).
    for egg in alive(&world, id, EGG) {
        if quest_cond(&world, PLAYER, Q460) == Some(2) {
            break;
        }
        let at = pos_of(&world, egg).unwrap();
        set_position(&mut world, PLAYER, at);
        set_position(&mut world, RAID[1], at);
        npc_do_die(&mut world, egg, RAID[1]);
    }
    assert_eq!(item_count(&world, RAID[1], FRAGMENT), 0);
    assert_eq!(item_count(&world, PLAYER, FRAGMENT), 20);
    game_loop::space::instances::exit(&mut world, PLAYER);
    appear(&mut world);
    let filaur = npc_here(&mut world, FILAUR);
    assert!(page(&mut world, &mut rx, filaur, Q460).contains("What's that you're holding"));
    event(&mut world, filaur, Q460, "30535-02.html");
    assert_eq!(item_count(&world, PLAYER, PROOF), 3);
    assert_eq!(item_count(&world, PLAYER, FRAGMENT), 0);
}

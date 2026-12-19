//! Kimerian's hideout from the door to Noeti's thanks, and Apherus' prison
//! with the keys to it.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, complete, event, kill, npc_here, talk, ti_world};
use super::*;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::quests;
use crate::model::components::player::AdminFlags;
use crate::model::components::space::{InstanceSpawn, Position};
use crate::model::components::stats::Vitals;

const KIMERIAN: i32 = 25745;
const GHOST: i32 = 25746;
const SCRIPT: &str = "KimerianCommon";
const Q10306: &str = "Q10306_TheCorruptedLeader";

const APHERUS: i32 = 25775;
const KEY: i32 = 17373;
const DOOR: i32 = 26210041;
const ZONE: i32 = 60060;

fn pass(world: &mut World, seconds: u64) {
    for _ in 0..seconds {
        advance_world(world, 10);
        quests::dispatch::handle_creature_see_sweep(world);
    }
}

fn here(world: &World, npc_id: i32) -> Vec<i32> {
    let id = instance_of(world, PLAYER);
    let Some(instance) = world.instances.get(id) else {
        return Vec::new();
    };
    let mut found: Vec<i32> = instance
        .npcs
        .iter()
        .copied()
        .filter(|&o| {
            game_loop::npc::npc_id_of(world, o) == Some(npc_id)
                && !game_loop::helpers::is_dead(world, o)
        })
        .collect();
    found.sort();
    found
}

fn stand_at(world: &mut World, npc: i32) {
    let p = *world.objects.get_component::<Position>(&npc).unwrap();
    game_loop::combat::death::teleport_player(world, PLAYER, p.x, p.y, p.z);
    game_loop::death::handle_appearing(world, 1);
}

fn slay(world: &mut World, npc: i32) {
    game_loop::npc::npc_do_die(world, npc, PLAYER);
}

fn untargetable(world: &World, npc: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&npc)
        .is_some_and(|f| f.untargetable)
}

pub(super) fn affected(world: &World, oid: i32, skill_id: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&oid)
        .is_some_and(|b| b.0.iter().any(|b| b.skill_id == skill_id))
}

/// In, as the quest's button sends the player.
fn enter(world: &mut World) {
    complete(world, "Q10305_UnstoppableFutileEfforts");
    let naomi = npc_here(world, 32896);
    talk(world, naomi, Q10306);
    event(world, naomi, Q10306, "32896-03.htm");
    event(world, naomi, SCRIPT, "enterInstance");
}

/// Every line without coordinates stands in its own territory, Kimerian has
/// his escort, and a party is turned away.
#[test]
fn kimerian_the_way_in() {
    let (mut world, mut rx) = ti_world(92);
    let naomi = npc_here(&mut world, 32896);
    talk(&mut world, naomi, Q10306);
    let _mate = ingame_player(&mut world, 2, 7_700, 0, 0, 0);
    make_party(&mut world, &[PLAYER, 7_700], LootRule::FindersKeepers);
    drain(&mut rx);
    event(&mut world, naomi, SCRIPT, "enterInstance");
    assert!(any_html(&mut rx).contains("I will not take a party"));
    assert_eq!(instance_of(&world, PLAYER), 0);

    let (mut world, _rx) = ti_world(92);
    enter(&mut world);
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    let template = world.data.instance_templates.get(161).unwrap().clone();
    let mut placed = 0;
    for &npc in &world.instances.get(id).unwrap().npcs {
        let Some(line) = world.objects.get_component::<InstanceSpawn>(&npc) else {
            continue;
        };
        let group = &template.groups[line.group_idx];
        if group.npcs[line.npc_idx].in_territory {
            let p = world.objects.get_component::<Position>(&npc).unwrap();
            assert!(
                group.territories.iter().any(|t| t.contains_2d(p.x, p.y)),
                "{}",
                group.name
            );
            placed += 1;
        }
    }
    assert!(placed > 50, "{placed}");
    assert_eq!(here(&world, GHOST).len(), 4, "the escort");
}

/// Glimmer once, the flute's four fairies once, and the images on the way.
#[test]
fn kimerian_help_and_traps() {
    let (mut world, mut rx) = ti_world(92);
    enter(&mut world);
    let noeti = here(&world, 33098)[0];
    stand_at(&mut world, noeti);
    for _ in 0..2 {
        first_talk(&mut world, noeti);
        assert_eq!(item_count(&world, PLAYER, 17374), 10);
    }
    drain(&mut rx);
    event(&mut world, noeti, SCRIPT, "giveFlute");
    assert!(any_html(&mut rx).contains("don't think you have"));
    give_item(&mut world, PLAYER, 990_030, 17378, 2);
    let rebels = here(&world, 32913).len();
    for _ in 0..2 {
        event(&mut world, noeti, SCRIPT, "giveFlute");
    }
    assert_eq!(here(&world, 32913).len(), rebels + 4);
    assert_eq!(item_count(&world, PLAYER, 17378), 1);
    pass(&mut world, 3);

    let watchers = here(&world, 33137);
    let param = |world: &World, npc: i32, name: &str| {
        let line = world.objects.get_component::<InstanceSpawn>(&npc).unwrap();
        world.data.instance_templates.get(161).unwrap().groups[line.group_idx].npcs[line.npc_idx]
            .parameters
            .get(name)
            .cloned()
    };
    let trap = *watchers
        .iter()
        .find(|&&w| param(&world, w, "trap").as_deref() == Some("2"))
        .unwrap();
    let third = here(&world, 33396)[0];
    for (spot, witches, rogues) in [(trap, 2, 1), (third, 1, 1)] {
        let before = (here(&world, 25740).len(), here(&world, 25736).len());
        let ghosts = here(&world, GHOST).len();
        stand_at(&mut world, spot);
        pass(&mut world, 1);
        assert_eq!(here(&world, GHOST).len(), ghosts + 1, "the image");
        assert_eq!(
            (here(&world, 25740).len(), here(&world, 25736).len()),
            (before.0 + witches, before.1 + rogues)
        );
        pass(&mut world, 8);
        assert_eq!(here(&world, GHOST).len(), ghosts, "gone");
    }
    // The helpers came along.
    let rebel = here(&world, 32913)[0];
    assert!(crate::geo::distance::within_2d(
        &world, PLAYER, rebel, 1100.0
    ));
}

/// Half his HP gone, five ghosts; their end is the illusion's (F218), and a
/// minute is too. Then he runs, and Noeti sees the player out.
#[test]
fn kimerian_illusion_and_flight() {
    for by_kills in [true, false] {
        let (mut world, mut rx) = ti_world(92);
        enter(&mut world);
        let kimerian = here(&world, KIMERIAN)[0];
        let escort = here(&world, GHOST);
        let vitals = world
            .objects
            .get_component_mut::<Vitals>(&kimerian)
            .unwrap();
        vitals.cur_hp = f64::from(vitals.max_hp) * 0.4;
        for _ in 0..2 {
            quests::notify_attack(&mut world, PLAYER, kimerian, KIMERIAN, None, false, 1.0);
        }
        let ghosts: Vec<i32> = here(&world, GHOST)
            .into_iter()
            .filter(|g| !escort.contains(g))
            .collect();
        assert_eq!(ghosts.len(), 5);
        assert!(untargetable(&world, kimerian));
        if by_kills {
            for (i, ghost) in ghosts.into_iter().enumerate() {
                assert!(untargetable(&world, kimerian), "{i}");
                slay(&mut world, ghost);
            }
        } else {
            advance_world(&mut world, 590);
            assert!(untargetable(&world, kimerian));
            advance_world(&mut world, 20);
        }
        assert!(!untargetable(&world, kimerian));
        advance_world(&mut world, 100);
        assert!(
            !affected(&world, kimerian, 14190),
            "no invincibility after the end"
        );

        slay(&mut world, kimerian);
        assert_eq!(quest_cond(&world, PLAYER, Q10306), Some(2));
        advance_world(&mut world, 45);
        assert_eq!(here(&world, 25747).len(), 1);
        advance_world(&mut world, 30);
        assert!(here(&world, 25747).is_empty());
        let noeti = here(&world, 33131)[0];
        stand_at(&mut world, noeti);
        drain(&mut rx);
        first_talk(&mut world, noeti);
        assert!(any_html(&mut rx).contains("bypass -h Script KimerianCommon zdrhamCus"));
        event(&mut world, noeti, SCRIPT, "zdrhamCus");
        assert_eq!(instance_of(&world, PLAYER), 0);
    }
}

/// Three packages from a Lookout, a key in a lucky one.
#[test]
fn apherus_lookout_packages() {
    let (mut world, _rx) = ti_world(92);
    kill(&mut world, 22964);
    let packages: Vec<i32> = [19001, 19002, 19003]
        .iter()
        .flat_map(|&id| npcs_of(&mut world, id))
        .collect();
    assert_eq!(packages.len(), 3);
    for (package, roll, keys) in [(packages[0], 7, 0), (packages[1], 6, 1)] {
        stand_at(&mut world, package);
        first_talk(&mut world, package);
        world.force_rolls([roll]);
        event(&mut world, package, "ApherusLookout", "open_bag");
        world.clear_forced_rolls();
        assert_eq!(item_count(&world, PLAYER, KEY), keys);
    }
    assert_eq!(npc_count(&mut world, 19003), 1);
    assert_eq!(npc_count(&mut world, 19001), 0);
}

/// A key that breaks brings four guards; one that fits opens the prison for
/// everyone, once (F218), and Apherus can be hurt.
#[test]
fn apherus_prison() {
    let (mut world, mut rx) = ti_world(92);
    for id in DOOR..DOOR + 4 {
        let door = world.data.door_data.get(id).unwrap().clone();
        crate::model::door::spawn_door_for_test(&mut world, door);
    }
    let gate = npc_here(&mut world, 33134);
    let boss = npc_here(&mut world, APHERUS);
    let safe = |world: &World| affected(world, boss, 14201);
    assert!(safe(&world));
    drain(&mut rx);
    first_talk(&mut world, gate);
    assert!(any_html(&mut rx).contains("There is no key"));

    give_item(&mut world, PLAYER, 990_040, KEY, 3);
    world.force_rolls([60]);
    first_talk(&mut world, gate);
    world.clear_forced_rolls();
    let guards: usize = [25776, 25777, 25778]
        .iter()
        .map(|&id| npc_count(&mut world, id))
        .sum();
    // A royal guard brings four of his own.
    let royal = npc_count(&mut world, 25776);
    assert_eq!(guards, 4 + 4 * royal);
    assert_eq!(item_count(&world, PLAYER, KEY), 2);
    assert!(!door_is_open(&world));
    let at = game_loop::space::position::pos_of(&world, PLAYER);
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, ZONE);
    assert_ne!(
        game_loop::space::position::pos_of(&world, PLAYER),
        at,
        "to town"
    );

    stand_at(&mut world, gate);
    world.force_rolls([61]);
    first_talk(&mut world, gate);
    world.clear_forced_rolls();
    assert!(door_is_open(&world));
    advance_world(&mut world, 10);
    assert!(!safe(&world));
    first_talk(&mut world, gate);
    assert_eq!(item_count(&world, PLAYER, KEY), 1, "no second key");
    let at = game_loop::space::position::pos_of(&world, PLAYER);
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, ZONE);
    assert_eq!(game_loop::space::position::pos_of(&world, PLAYER), at);

    let at = |world: &mut World, x: i32, y: i32| {
        crate::game_loop::npc::relocate_npc(world, boss, x, y, -856, 0);
        advance_world(world, 11);
        affected(world, boss, 14088)
    };
    assert!(at(&mut world, 215_500, 115_261), "outside");
    assert!(!at(&mut world, 213_715, 115_261), "inside");
    world.force_rolls([0]);
    quests::notify_attack(&mut world, PLAYER, boss, APHERUS, None, false, 1.0);
    world.clear_forced_rolls();
    assert_eq!(npc_count(&mut world, 25865), 1);
    slay(&mut world, boss);
    assert_eq!(npc_count(&mut world, 25865), 0);
}

fn door_is_open(world: &World) -> bool {
    world.geo.doors.is_open(DOOR)
}

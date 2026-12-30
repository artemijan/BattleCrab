//! The people of Talking Island and the alarm in the Harnak Underground
//! Ruins. F254.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};

use super::*;
use crate::game_loop::npc::{death::npc_do_die, spawn::spawn_npc_at, spawn_scripts};
use crate::game_loop::space::position::pos_of;
use data::model::components::stats::Vitals;
use data::model::npc::Npc;

const ROOM: (i32, i32, i32) = (-117_604, 145_048, -7690);

/// Everything heard in `seconds`.
fn listen(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    seconds: u64,
) -> Vec<Vec<u8>> {
    drain(rx);
    pass(world, seconds);
    drain(rx)
}

fn all(world: &mut World, ids: std::ops::RangeInclusive<i32>) -> Vec<i32> {
    let mut found = Vec::new();
    world.objects.for_each_mut::<&Npc>(|npc| {
        if ids.contains(&npc.npc_id) {
            found.push(npc.object_id);
        }
    });
    found
}

fn apart(world: &World, a: i32, b: i32) -> f64 {
    crate::game_loop::space::distance::distance_2d(world, a, b).unwrap()
}

fn held(world: &World, npc: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Npc>(&npc)
        .unwrap()
        .rhand_override
}

#[test]
fn each_of_the_folk_has_its_own_lines() {
    let (mut world, mut rx) = ti_world(20);
    for (npc, lines) in [
        (33114, vec![1_032_343, 1_032_344, 1_032_345]),
        (33026, vec![1_032_319, 1_032_320, 1_032_321]),
        (33572, vec![1_811_304]),
        (33116, vec![1_811_244]),
        (30006, vec![1_811_308]),
        (33124, vec![17_178_345]),
        (33486, vec![11_021_701]),
        (33487, vec![11_021_702]),
    ] {
        let oid = npc_here(&mut world, npc);
        let mut heard = Vec::new();
        // The die may fall on no line at all, a few times running.
        for _ in 0..40 {
            heard = listen(&mut world, &mut rx, 15);
            if lines.iter().any(|&line| says(&heard, line)) {
                break;
            }
        }
        assert!(
            lines.iter().any(|&line| says(&heard, line)),
            "{npc} never says a line of its own"
        );
        let others = [
            1_032_319, 1_032_320, 1_032_321, 1_032_343, 1_032_344, 1_032_345,
        ];
        for line in others {
            assert!(
                lines.contains(&line) || !says(&heard, line),
                "{npc}: {line}"
            );
        }
        game_loop::npc::death::despawn_npc_by_oid(&mut world, oid);
    }
    assert!(
        !says(&listen(&mut world, &mut rx, 30), 1_811_308),
        "nobody speaks who is gone"
    );
}

#[test]
fn the_children_run_about_and_rinne_has_company() {
    let (mut world, _rx) = ti_world(20);
    let boy = npc_here(&mut world, 33224);
    let mut farthest: f64 = 0.0;
    let mut parasols = rustc_hash::FxHashSet::default();
    for _ in 0..60 {
        pass(&mut world, 1);
        let (x, y, _) = pos_of(&world, boy).unwrap();
        farthest = farthest.max(f64::from(x - SPOT.0).hypot(f64::from(y - SPOT.1)));
        parasols.insert(held(&world, boy));
    }
    assert!((100.0..900.0).contains(&farthest), "{farthest}");
    assert!(parasols.contains(&Some(15304)) && parasols.contains(&Some(0)));

    let rinne = npc_here(&mut world, 33234);
    pass(&mut world, 1);
    let allada = all(&mut world, 33220..=33220)[0];
    assert_eq!(held(&world, allada), Some(15304));
    ai::move_npc_to(&mut world, rinne, SPOT.0 + 1500, SPOT.1, SPOT.2);
    let mut parasols = rustc_hash::FxHashSet::default();
    for _ in 0..20 {
        pass(&mut world, 1);
        parasols.insert(held(&world, rinne));
    }
    assert!(parasols.contains(&Some(15302)) && parasols.contains(&Some(0)));
    let mut worst: f64 = 0.0;
    for _ in 0..20 {
        pass(&mut world, 1);
        worst = worst.max(apart(&world, rinne, allada));
    }
    assert!(worst < 350.0, "Allada falls behind: {worst}");
}

#[test]
fn the_soldiers_train_and_the_guards_hunt() {
    let (mut world, _rx) = ti_world(20);
    let soldier = npc_here(&mut world, 33201);
    npc_here(&mut world, 33023);
    npc_here(&mut world, 19152);
    let prey = npc_here(&mut world, 23349);
    let golem = npc_here(&mut world, 27532);
    assert!(
        world
            .objects
            .has_component::<data::model::components::combat::Immobilized>(&golem)
    );
    game_loop::npc::death::despawn_npc_by_oid(&mut world, golem);
    // The Training Dummy is a `Folk`, whose `FolkStatus.reduceHp` does
    // nothing: the soldier's drill shows as it attacking a dummy, not as HP.
    let mut struck = (false, false);
    for _ in 0..120 {
        pass(&mut world, 1);
        struck.0 |= world
            .objects
            .get_component::<data::model::npc::NpcAi>(&soldier)
            .is_some_and(|ai| {
                ai.intention == data::model::npc::NpcIntention::Attack
                    && game_loop::npc::npc_id_of(&world, ai.target) == Some(33023)
            });
        let v = world.objects.get_component::<Vitals>(&prey);
        struck.1 |= v.is_none_or(|v| v.cur_hp < f64::from(v.max_hp));
    }
    assert_eq!(struck, (true, true));
}

#[test]
fn the_pages_below_the_museum_lead_out_again() {
    let (mut world, mut rx) = ti_world(84);
    let roviel = npc_here(&mut world, 33485);
    first_talk(&mut world, roviel);
    assert!(any_html(&mut rx).contains("Script GiantSoldiers 33485-1.html"));
    event(&mut world, roviel, "GiantSoldiers", "33485-1.html");
    assert!(any_html(&mut rx).contains("Sayune's life expired"));
    event(&mut world, roviel, "GiantSoldiers", "TELEPORT_OUT");
    assert_eq!(pos_of(&world, PLAYER).map(|p| p.0), Some(-114_371));

    let hadel = npc_here(&mut world, 33344);
    set_position(&mut world, PLAYER, SPOT);
    first_talk(&mut world, hadel);
    assert!(any_html(&mut rx).contains("Hadel teleportToHarnak"));
    event(&mut world, hadel, "Hadel", "teleportToHarnak");
    assert!(!any_html(&mut rx).is_empty(), "too young");
    assert_eq!(pos_of(&world, PLAYER).map(|p| p.0), Some(SPOT.0));
    set_level_class(&mut world, PLAYER, 85, 148);
    event(&mut world, hadel, "Hadel", "teleportToHarnak");
    assert_eq!(pos_of(&world, PLAYER).map(|p| p.1), Some(147_909));
}

#[test]
fn the_apprentice_lends_a_kukuri() {
    let (mut world, mut rx) = ti_world(20);
    let apprentice = npc_here(&mut world, 33124);
    first_talk(&mut world, apprentice);
    assert!(any_html(&mut rx).contains("rideKukuru"));
    event(&mut world, apprentice, "Apprentice", "rideKukuru");
    assert!(game_loop::skills::abnormal::has_buff(&world, PLAYER, 9204));
    drain(&mut rx);
    event(&mut world, apprentice, "Apprentice", "rideKukuru");
    assert!(says(&drain(&mut rx), 1_811_297), "on one already");
}

/// 300 killed in a room, ten more within the half minute, and the demonic
/// twins have it for ten minutes, coming back as the others do.
#[test]
fn the_demonic_ones_take_a_room_of_harnak() {
    let (mut world, mut rx) = ti_world(85);
    let ruins = harnak(&world);
    for group in 1..=2 {
        spawn_scripts::spawn_group(&mut world, ruins, group);
    }
    assert_eq!(all(&mut world, 22931..=22937).len(), 24, "two rooms");
    set_position(&mut world, PLAYER, ROOM);
    let kill = |world: &mut World| {
        let npc = spawn_npc_at(world, 22931, ROOM.0, ROOM.1, ROOM.2, 0).unwrap();
        world
            .objects
            .get_component_mut::<Npc>(&npc)
            .unwrap()
            .display_effect = 0;
        npc_do_die(world, npc, PLAYER);
    };
    for _ in 0..300 {
        kill(&mut world);
    }
    let heard = listen(&mut world, &mut rx, 2);
    assert!(says(&heard, 1_600_064), "30 seconds");
    for _ in 0..10 {
        kill(&mut world);
    }
    assert!(says(&listen(&mut world, &mut rx, 31), 1_600_071));
    let demonic = all(&mut world, 22939..=22946);
    assert_eq!(demonic.len(), 12);
    assert_eq!(all(&mut world, 22931..=22937).len(), 12, "the other room");
    npc_do_die(&mut world, demonic[0], PLAYER);
    pass(&mut world, 80);
    assert_eq!(all(&mut world, 22939..=22946).len(), 12, "back again");
    pass(&mut world, 525);
    assert!(all(&mut world, 22939..=22946).is_empty());
    assert_eq!(all(&mut world, 22931..=22937).len(), 24);
}

fn harnak(world: &World) -> usize {
    let spawns = &world.data.spawn_data.spawns;
    spawns
        .iter()
        .position(|s| s.name.as_deref() == Some("HarnakUndergroundRuins"))
        .unwrap()
}

/// Nobody kills ten in time: the room calms down.
#[test]
fn the_alarm_dies_down() {
    let (mut world, mut rx) = ti_world(85);
    set_position(&mut world, PLAYER, ROOM);
    for _ in 0..300 {
        let npc = spawn_npc_at(&mut world, 22933, ROOM.0, ROOM.1, ROOM.2, 0).unwrap();
        npc_do_die(&mut world, npc, PLAYER);
    }
    let avengers = all(&mut world, 22933..=22933)
        .into_iter()
        .filter(|&oid| !game_loop::helpers::is_dead(&world, oid))
        .count();
    assert!((1..60).contains(&avengers), "one in twenty: {avengers}");
    assert!(!says(&listen(&mut world, &mut rx, 40), 1_600_071));
    assert!(all(&mut world, 22939..=22946).is_empty());
}

/// Who glowed is avenged: another of its kind comes and goes for the killer.
/// One that did not glow just dies.
#[test]
fn the_glowing_are_avenged() {
    const NOCTUM: i32 = 23349;
    let (mut world, _rx) = ti_world(85);
    set_position(&mut world, PLAYER, ROOM);
    game_loop::space::visibility::update_region(&mut world, PLAYER);
    let mut slay = |glow: i32| {
        let npc = spawn_npc_at(&mut world, NOCTUM, ROOM.0, ROOM.1, ROOM.2, 0).unwrap();
        world
            .objects
            .get_component_mut::<Npc>(&npc)
            .unwrap()
            .display_effect = glow;
        npc_do_die(&mut world, npc, PLAYER);
        living(&world, NOCTUM)
    };
    assert!(slay(0).is_empty(), "no glow, no avenger");
    let avengers = slay(1);
    assert_eq!(avengers.len(), 1);
    assert_eq!(intention(&world, avengers[0]), NpcIntention::Attack);
    let hated = world.objects.get_component::<AggroList>(&avengers[0]);
    assert!(
        hated.unwrap().0.get(&PLAYER).is_some_and(|h| h.hate > 0.0),
        "it is after the killer"
    );
}

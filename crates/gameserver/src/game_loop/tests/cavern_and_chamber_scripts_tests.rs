//! What the instances share with Java to the letter: the Crystal Caverns, the
//! Altar of Shilen, the chambers and the dimensions.

use super::crystal_caverns_tests::{MATE, arrive, enter, seven, step_to};
use super::*;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::spawn_scripts::SpawnActivity;
use crate::game_loop::quests::{dispatch, timers};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::testutils::story::{PLAYER, npc_here, open_chat};
use crate::scripts::ai::areas::parnassus::crystal_caverns::{CORAL_GARDEN, STEAM_CORRIDOR};
use data::model::components::stats::Speeds;
use network::server_packets::sm_ids;

fn running(world: &World, npc: i32) -> bool {
    world.comp_is::<Speeds>(npc, |s| s.running)
}

/// Whether `npc` stands `(dx, dy)` from `from`.
fn off_by(world: &World, npc: i32, from: (i32, i32, i32), (dx, dy): (i32, i32)) -> bool {
    pos_of(world, npc).is_some_and(|p| (p.0 - from.0, p.1 - from.1) == (dx, dy))
}

/// Stands the first party mate 1500 from the player, whose spot it returns.
fn mate_out_of_reach(world: &mut World) -> (i32, i32, i32) {
    let p = pos_of(world, PLAYER).unwrap();
    stand(world, MATE, (p.0 + 1500, p.1, p.2));
    p
}

/// The player asks `npc` for an instance of `script` and stays outside.
/// Returns what they are told.
#[track_caller]
fn refused_entry(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc: i32,
    script: &str,
) -> Vec<Vec<u8>> {
    drain(rx);
    event(world, npc, script, "enterInstance");
    assert_eq!(instance_of(world, PLAYER), 0, "{script}: not let in");
    drain(rx)
}

/// The Command Post asks of the party in its own words: "must go closer to
/// Gatekeeper Spirit." and, for one not due yet, the other-instance message.
#[test]
fn the_command_post_speaks_its_own_words() {
    let (mut world, mut all) = seven(103);
    let devianne = npc_here(&mut world, 34089);
    let p = mate_out_of_reach(&mut world);
    let pkts = refused_entry(&mut world, &mut all[0], devianne, "CommandPost");
    assert!(
        pkts.iter()
            .any(|p| contains_utf16(p, "must go closer to Gatekeeper Spirit."))
    );
    assert!(!pkts.iter().any(|p| contains_utf16(p, "must come closer.")));

    stand(&mut world, MATE, p);
    let until = world.now_millis() + 3_600_000;
    world.instances.set_reenter_penalty(MATE + 1, 259, until);
    let pkts = refused_entry(&mut world, &mut all[0], devianne, "CommandPost");
    let other_zone =
        sm_ids::YOU_HAVE_ENTERED_ANOTHER_INSTANT_ZONE_THEREFORE_YOU_CANNOT_ENTER_CORRESPONDING_DUNGEON;
    assert!(has_system_message(&pkts, other_zone));
    assert!(!has_system_message(&pkts, sm_ids::C1_MAY_NOT_RE_ENTER_YET));
}

/// Ashen Shadow keeps Nightmare Kamaloka's words.
#[test]
fn ashen_shadow_keeps_its_words() {
    let (mut world, mut all) = seven(103);
    let neti = npc_here(&mut world, 34095);
    mate_out_of_reach(&mut world);
    let pkts = refused_entry(&mut world, &mut all[0], neti, "AshenShadowRevolutionaries");
    assert!(pkts.iter().any(|p| contains_utf16(p, "must come closer.")));
}

/// The Steam Corridor's traps come `addSpawn`'s random offset away, 50 to 100
/// on each axis, not anywhere within 50.
#[test]
fn steam_corridor_traps_fall_50_to_100_away() {
    let (mut world, _all) = seven(99);
    let id = enter(&mut world, STEAM_CORRIDOR);
    let detector = alive(&world, id, 19075)[0];
    let at = pos_of(&world, detector).unwrap();
    step_to(&mut world, detector);
    // Two traps, each 52 east and 52 north.
    world.force_rolls(vec![2; 400]);
    for _ in 0..3 {
        dispatch::handle_creature_see_sweep(&mut world);
    }
    world.clear_forced_rolls();
    assert!(!world.objects.contains_id(&detector));
    let traps: Vec<i32> = [19011, 19012]
        .iter()
        .flat_map(|&t| alive(&world, id, t))
        .filter(|&t| {
            let p = pos_of(&world, t).unwrap();
            f64::from(p.0 - at.0).hypot(f64::from(p.1 - at.1)) < 300.0
        })
        .collect();
    assert_eq!(traps.len(), 2);
    for trap in traps {
        assert!(
            off_by(&world, trap, at, (52, 52)),
            "{:?}",
            pos_of(&world, trap)
        );
    }
}

/// The Altar of Shilen's hidden spots call their six Etina with the same
/// random offset.
#[test]
fn altar_etina_come_50_to_100_away() {
    let (mut world, _all) = seven(103);
    let georgio = npc_here(&mut world, 33515);
    event(&mut world, georgio, "AltarOfShilen", "enterInstance");
    let id = arrive(&mut world);
    assert_eq!(world.instances.get(id).map(|i| i.template_id), Some(194));
    let p = pos_of(&world, PLAYER).unwrap();
    let spot =
        game_loop::space::instances::spawn_npc(&mut world, id, 8561, p.0, p.1, p.2, 0).unwrap();
    world.force_rolls(vec![1; 400]);
    timers::add(
        &mut world,
        "AltarOfShilen",
        "CHECK_PLAYER",
        100,
        spot,
        0,
        false,
    );
    advance_ticks(&mut world, 2);
    world.clear_forced_rolls();
    for etina in 23132..=23137 {
        let called = alive(&world, id, etina);
        assert_eq!(called.len(), 1, "{etina}");
        assert!(off_by(&world, called[0], p, (51, 51)), "{etina}");
    }
}

/// A golem left behind runs off, and walks again once it is home.
#[test]
fn a_lost_golem_runs_off_and_walks_home() {
    let (mut world, mut all) = seven(99);
    let id = enter(&mut world, CORAL_GARDEN);
    let golem = alive(&world, id, 19013)[0];
    let home = pos_of(&world, golem).unwrap();
    step_to(&mut world, golem);
    drain(&mut all[0]);
    open_chat(&mut world, golem);
    pass_with_sweeps(&mut world, 3);
    let now = pos_of(&world, golem).unwrap();
    stand(&mut world, PLAYER, (now.0 + 1500, now.1, now.2));
    pass_with_sweeps(&mut world, 1);
    assert!(running(&world, golem), "it runs off");
    pass_with_sweeps(&mut world, 6);
    // Teleported home: teleToLocation's z + 5.
    assert_eq!(pos_of(&world, golem), Some((home.0, home.1, home.2 + 5)));
    assert!(!running(&world, golem), "and walks again");
}

/// The Tainted Dimension's dead keep their template's walk; only the
/// animation goes. The Ashen Shadow's soldiers keep their template's
/// animation; only the walk goes.
#[test]
fn spawn_overrides_touch_only_what_java_sets() {
    let (mut world, _all) = seven(99);
    for (npc_id, walk_off, animation_off) in [(33373, false, true), (23616, true, false)] {
        let npc = npc_here(&mut world, npc_id);
        let walks = world
            .objects
            .get_component::<model::npc::Npc>(&npc)
            .and_then(|n| n.template(&world.data))
            .unwrap()
            .random_walk;
        let animates = world
            .comp::<model::npc::Npc>(npc)
            .random_animation(&world.data);
        let activity = *world.comp::<SpawnActivity>(npc);
        let walk = if walk_off { false } else { walks };
        let animation = if animation_off { false } else { animates };
        assert_eq!(activity.random_walk, walk, "{npc_id}");
        assert_eq!(activity.random_animation, animation, "{npc_id}");
    }
}

/// The Steam Corridor's fire neither wanders nor idles.
#[test]
fn the_steam_corridors_fire_stands_still() {
    let (mut world, _all) = seven(99);
    let id = enter(&mut world, STEAM_CORRIDOR);
    let fires = alive(&world, id, 19161);
    assert_ne!(fires, [] as [i32; 0]);
    for fire in fires {
        let activity = *world.comp::<SpawnActivity>(fire);
        assert!(!activity.random_walk && !activity.random_animation);
    }
}

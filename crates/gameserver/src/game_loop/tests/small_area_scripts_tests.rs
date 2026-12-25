//! The small scripts of `ai/areas`: those with a page and a button, and the
//! monsters with something of their own to do. F255.

use super::ai_others_tests::first_talk;
use super::crystal_caverns_tests::stand;
use super::talking_island_tests::{PLAYER, SPOT, complete, npc_here, ti_world};

use super::*;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::quests;
use crate::game_loop::space::position::pos_of;
use data::model::components::combat::Immobilized;
use data::model::components::player::AdminFlags;
use data::model::npc::{AggroList, Npc};

type Rx = UnboundedReceiver<bytes::Bytes>;

fn all(world: &mut World, ids: &[i32]) -> Vec<i32> {
    let mut found = Vec::new();
    world.objects.for_each_mut::<&Npc>(|npc| {
        if ids.contains(&npc.npc_id) {
            found.push(npc.object_id);
        }
    });
    found.retain(|&oid| !game_loop::helpers::is_dead(world, oid));
    found
}

fn x(world: &World) -> i32 {
    pos_of(world, PLAYER).unwrap().0
}

fn world_of(level: i32) -> (World, Rx) {
    let (mut world, rx) = ti_world(level);
    let flags = AdminFlags {
        undying: true,
        ..Default::default()
    };
    world.objects.add_components(&PLAYER, flags);
    quests::handle_creature_see_sweep(&mut world);
    (world, rx)
}

fn hates(world: &World, npc: i32) -> bool {
    world
        .objects
        .get_component::<AggroList>(&npc)
        .is_some_and(|a| a.0.get(&PLAYER).is_some_and(|i| i.hate > 0.0))
}

/// Each has its first page, and the devices lead where they say.
#[test]
fn the_devices_of_the_areas_lead_on() {
    for (npc, script, button, to) in [
        (33973, "MercenaryTeleport", "TownOfGiran", 83_497),
        (33900, "WrapGate", "enter_hellbound", -28_575),
        (15929, "SeedTeleportDevice", "seedOfInfinity", -213_699),
        (31920, "ElmoredenServantsGhost", "teleport2", 186_699),
        (32652, "MithrilMinesTeleporter", "4", 179_299),
        (32864, "SeparatedSoul", "DragonValley", 73_122),
        (32640, "StakatoNestTeleporter", "3", 87_464),
    ] {
        let (mut world, mut rx) = world_of(90);
        give_item(&mut world, PLAYER, 999_100, 7261, 1);
        let oid = npc_here(&mut world, npc);
        // The Mithril crystal stands off its three spots here, where Java's
        // first talk answers no page (round 20); its buttons still lead on.
        if ![32864, 32640, 32652].contains(&npc) {
            first_talk(&mut world, oid);
            assert!(!any_html(&mut rx).is_empty(), "{npc}");
        }
        event(&mut world, oid, script, button);
        assert!((x(&world) - to).abs() <= 100, "{script}: {}", x(&world));
    }
}

#[test]
fn some_devices_are_not_for_everybody() {
    let (mut world, mut rx) = world_of(79);
    for (npc, script, button, refusal) in [
        (32864, "SeparatedSoul", "AntharasLair", "80"),
        (32864, "SeparatedSoul", "Synthesis", ""),
        (34242, "TeleportDevice", "teleport1", ""),
        (34238, "Rotoeh", "teleport", "Eubina"),
        (34239, "Rotoeh", "teleport", "Rotoeh"),
        (15929, "SeedTeleportDevice", "seedOfHellfire", ""),
        (31920, "ElmoredenServantsGhost", "teleport1", ""),
        (33521, "Lykus", "trade1", ""),
        (32871, "DragonVortex", "Spawn", ""),
    ] {
        let oid = npc_here(&mut world, npc);
        drain(&mut rx);
        event(&mut world, oid, script, button);
        let html = any_html(&mut rx);
        assert!(!html.is_empty() && html.contains(refusal), "{npc}: {html}");
        assert_eq!(x(&world), SPOT.0);
    }
    let kintaijin = npc_here(&mut world, 32640);
    talk(&mut world, kintaijin, "StakatoNestTeleporter");
    assert!(!any_html(&mut rx).contains("StakatoNestTeleporter 1"));
    complete(&mut world, "Q00240_ImTheOnlyOneYouCanTrust");
    talk(&mut world, kintaijin, "StakatoNestTeleporter");
    assert!(any_html(&mut rx).contains("StakatoNestTeleporter 1"));
}

#[test]
fn lykus_polishes_and_the_fortune_teller_is_paid() {
    let (mut world, mut rx) = world_of(90);
    give_item(&mut world, PLAYER, 999_101, 57, 11_000);
    give_item(&mut world, PLAYER, 999_102, 17724, 2);
    let lykus = npc_here(&mut world, 33521);
    event(&mut world, lykus, "Lykus", "tradeAll");
    assert_eq!(item_count(&world, PLAYER, 17723), 2);
    assert_eq!(item_count(&world, PLAYER, 17724), 0);
    assert_eq!(item_count(&world, PLAYER, 57), 1000);
    let mine = npc_here(&mut world, 32616);
    drain(&mut rx);
    talk(&mut world, mine, "FortuneTelling");
    assert!(any_html(&mut rx).contains("1800"), "a fortune");
    assert_eq!(item_count(&world, PLAYER, 57), 0);
    let acateo = npc_here(&mut world, 33905);
    event(&mut world, acateo, "Acateo", "give_circlet");
    event(&mut world, acateo, "Acateo", "give_circlet");
    assert_eq!(item_count(&world, PLAYER, 8181), 1);
}

#[test]
fn the_dragon_vortex_rests_a_minute() {
    const RAIDS: [i32; 7] = [25718, 25719, 25720, 25721, 25722, 25723, 25724];
    let (mut world, _rx) = world_of(85);
    give_item(&mut world, PLAYER, 999_103, 17248, 3);
    let vortex = npc_here(&mut world, 32871);
    event(&mut world, vortex, "DragonVortex", "Spawn");
    event(&mut world, vortex, "DragonVortex", "Spawn");
    assert_eq!(all(&mut world, &RAIDS).len(), 1);
    assert_eq!(item_count(&world, PLAYER, 17248), 2);
    pass(&mut world, 61);
    event(&mut world, vortex, "DragonVortex", "Spawn");
    assert_eq!(all(&mut world, &RAIDS).len(), 2);
}

/// `kill` many of `npc`, and count what came of it.
fn kill(world: &mut World, npc: i32, times: usize) {
    for _ in 0..times {
        let oid = npc_here(world, npc);
        npc_do_die(world, oid, PLAYER);
    }
}

#[test]
fn the_fallen_are_followed_by_others() {
    for (npc, after, times, between) in [
        (23441, vec![23441], 100, 4..=35),
        (22844, vec![22845], 100, 50..=88),
        (22845, vec![22846], 100, 50..=88),
        (19600, vec![23582, 23583, 23584, 23585], 10, 10..=10),
        (23544, vec![23545], 40, 8..=32),
    ] {
        let (mut world, _rx) = world_of(100);
        kill(&mut world, npc, times);
        pass(&mut world, 5);
        let come = all(&mut world, &after);
        assert!(between.contains(&come.len()), "{npc}: {}", come.len());
        assert!(come.iter().all(|&oid| hates(&world, oid)), "{npc}");
    }
}

#[test]
fn an_ertheia_meets_stronger_ones() {
    for (race, class, barracks, vortex) in [
        (6, 182, 23421, Some(23419)),
        (6, 183, 23422, Some(23420)),
        (0, 0, 23421, None),
    ] {
        let (mut world, _rx) = world_of(30);
        set_level_class(&mut world, PLAYER, 30, class);
        world
            .objects
            .get_component_mut::<data::model::Player>(&PLAYER)
            .unwrap()
            .race = race;
        kill(&mut world, 20495, 20);
        let come = all(&mut world, &[barracks]).len();
        assert_eq!(come >= 8, race == 6, "{come}");
        let wind = npc_here(&mut world, 23417);
        for _ in 0..3 {
            combat::npc_receive_damage(&mut world, wind, PLAYER, 1.0, combat::DamageHit::default());
        }
        let come = all(&mut world, &[23419, 23420]);
        assert_eq!(come.len(), usize::from(vortex.is_some()));
        assert_eq!(
            come.first()
                .and_then(|&oid| game_loop::npc::npc_id_of(&world, oid)),
            vortex
        );
    }
}

#[test]
fn the_hatchling_flees_to_the_vortex_and_comes_back_grown() {
    let mut grown = 0;
    for _ in 0..6 {
        let (mut world, mut rx) = world_of(85);
        stand(&mut world, PLAYER, (84_199, 119_000, -2944));
        let spawn = game_loop::npc::spawn::spawn_npc_at;
        let hatchling = spawn(&mut world, 23434, 84_199, 119_300, -2944, 0).unwrap();
        drain(&mut rx);
        combat::npc_receive_damage(
            &mut world,
            hatchling,
            PLAYER,
            1.0,
            combat::DamageHit::default(),
        );
        assert!(says(&drain(&mut rx), 1_802_521));
        pass(&mut world, 20);
        assert!(all(&mut world, &[23434]).is_empty(), "transformed");
        let leopards = all(&mut world, &[23435]);
        assert!(leopards.len() < 4);
        assert!(leopards.iter().all(|&oid| hates(&world, oid)));
        grown += leopards.len();
    }
    assert!(grown > 0);
}

#[test]
fn the_isle_of_prayer_gives_its_shards() {
    let (mut world, _rx) = world_of(80);
    let dropped = |world: &mut World, item: i32| {
        let mut n = 0;
        world
            .objects
            .for_each_mut::<&data::model::components::commerce::GroundItem>(|i| {
                n += i32::from(i.item_id == item);
            });
        n
    };
    kill(&mut world, 22257, 60);
    let shards = dropped(&mut world, 9593);
    assert!((2..=30).contains(&shards), "{shards}");
    kill(&mut world, 32342, 20);
    assert_eq!(dropped(&mut world, 9693), 0, "without Eva's kiss");
}

#[test]
fn the_garden_of_genesis_bites() {
    let (mut world, _rx) = world_of(90);
    let watchman = npc_here(&mut world, 22952);
    world.objects.add_components(&watchman, Immobilized);
    stand(&mut world, PLAYER, (SPOT.0 + 2500, SPOT.1, SPOT.2));
    pass(&mut world, 55);
    assert_eq!(all(&mut world, &[18985, 18986]).len(), 1, "a trap is set");
    game_loop::npc::death::despawn_npc_by_oid(&mut world, watchman);
    let trap = all(&mut world, &[18985, 18986])[0];
    let at = pos_of(&world, trap).unwrap();
    // Let the trap debuff land on a mortal player.
    world.objects.remove_component::<AdminFlags>(&PLAYER);
    stand(&mut world, PLAYER, (at.0 + 30, at.1, at.2));
    pass(&mut world, 8);
    assert!(
        [14075, 14076]
            .iter()
            .any(|&s| game_loop::skills::abnormal::has_buff(&world, PLAYER, s))
    );
    assert!(all(&mut world, &[18985, 18986]).is_empty(), "it is spent");
    npc_here(&mut world, 18987);
    pass(&mut world, 151);
    assert!(all(&mut world, &[18987]).is_empty(), "the vine withers");
}

#[test]
fn the_wisp_heals_and_fades() {
    let (mut world, _rx) = world_of(40);
    world.objects.remove_component::<AdminFlags>(&PLAYER);
    let wisp = npc_here(&mut world, 32915);
    let hurt = |world: &mut World| {
        let vitals = world
            .objects
            .get_component_mut::<data::model::components::stats::Vitals>(&PLAYER);
        let vitals = vitals.unwrap();
        vitals.cur_hp = 10.0;
    };
    hurt(&mut world);
    pass(&mut world, 4);
    let hp = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&PLAYER)
        .unwrap()
        .cur_hp;
    assert!(hp > 19.0, "seven in a hundred: {hp}");
    stand(&mut world, PLAYER, (SPOT.0 + 9000, SPOT.1, SPOT.2));
    pass(&mut world, 8);
    assert!(pos_of(&world, wisp).is_none());
    assert!(all(&mut world, &[32915, 32916]).is_empty());
    pass(&mut world, 125);
    assert_eq!(all(&mut world, &[32915, 32916]).len(), 1);
}

#[test]
fn escorts_and_callers() {
    let (mut world, mut rx) = world_of(90);
    npc_here(&mut world, 22678);
    assert_eq!(all(&mut world, &[22683, 22684]).len(), 1);
    for (npc, line) in [(33970, 1_802_518), (33972, 1_802_519), (33973, 1_802_519)] {
        let oid = npc_here(&mut world, npc);
        drain(&mut rx);
        pass(&mut world, 8);
        assert!(says(&drain(&mut rx), line), "{npc}");
        stand(&mut world, PLAYER, (SPOT.0 + 9000, SPOT.1, SPOT.2));
        pass(&mut world, 8);
        assert_eq!(world.script_timers.len(), 0, "{npc} calls to nobody");
        stand(&mut world, PLAYER, SPOT);
        game_loop::npc::death::despawn_npc_by_oid(&mut world, oid);
    }
    let masa = npc_here(&mut world, 34257);
    let at = pos_of(&world, masa).unwrap();
    stand(&mut world, PLAYER, (at.0 + 600, at.1, at.2));
    drain(&mut rx);
    pass(&mut world, 4);
    assert!(!says(&drain(&mut rx), 1_802_417), "too far");
    stand(&mut world, PLAYER, (at.0 + 200, at.1, at.2));
    pass(&mut world, 9);
    let heard = drain(&mut rx);
    assert!(says(&heard, 1_802_417) && says(&heard, 1_802_418));
    let knoriks = npc_here(&mut world, 22857);
    for _ in 0..40 {
        quests::dispatch::notify_aggro_range_enter(&mut world, knoriks, 22857, PLAYER);
    }
    assert!(says(&drain(&mut rx), 1_811_137));
}

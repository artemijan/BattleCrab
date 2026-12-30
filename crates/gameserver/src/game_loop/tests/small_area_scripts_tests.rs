//! The small scripts of `ai/areas`: those with a page and a button, and the
//! monsters with something of their own to do. F255.

use super::*;
use crate::game_loop::npc::area;
use crate::game_loop::quests::{self, dispatch::notify_kill};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::testutils::story::{
    PLAYER, SPOT, complete, npc_here, open_chat, ti_world, unhurt_world,
};
use data::model::components::combat::Immobilized;
use data::model::components::player::AdminFlags;
use data::model::npc::Npc;

type Rx = UnboundedReceiver<bytes::Bytes>;

fn x(world: &World) -> i32 {
    pos_of(world, PLAYER).unwrap().0
}

/// A player who only cannot die, so that monsters go on hating him.
fn undying_world(level: i32) -> (World, Rx) {
    let (mut world, rx) = ti_world(level);
    let flags = AdminFlags {
        undying: true,
        ..Default::default()
    };
    world.objects.add_components(&PLAYER, flags);
    quests::handle_creature_see_sweep(&mut world);
    (world, rx)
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
        let (mut world, mut rx) = undying_world(90);
        give_item(&mut world, PLAYER, 999_100, 7261, 1);
        let oid = npc_here(&mut world, npc);
        // The Mithril crystal stands off its three spots here, where Java's
        // first talk answers no page (round 20); its buttons still lead on.
        if ![32864, 32640, 32652].contains(&npc) {
            open_chat(&mut world, oid);
            assert!(!any_html(&mut rx).is_empty(), "{npc}");
        }
        event(&mut world, oid, script, button);
        assert!((x(&world) - to).abs() <= 100, "{script}: {}", x(&world));
    }
}

#[test]
fn some_devices_are_not_for_everybody() {
    let (mut world, mut rx) = undying_world(79);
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

/// Lykus polishes every shield on `tradeAll`, and on any other `trade…` but
/// `trade1`, for 5000 each.
#[test]
fn lykus_polishes_every_shield() {
    for button in ["tradeAll", "trade3"] {
        let (mut world, _rx) = undying_world(90);
        give_item(&mut world, PLAYER, 999_101, 57, 11_000);
        give_item(&mut world, PLAYER, 999_102, 17724, 2);
        let lykus = npc_here(&mut world, 33521);
        event(&mut world, lykus, "Lykus", button);
        assert_eq!(item_count(&world, PLAYER, 17723), 2, "{button}");
        assert_eq!(item_count(&world, PLAYER, 17724), 0, "{button}");
        assert_eq!(item_count(&world, PLAYER, 57), 1000, "{button}");
    }
}

#[test]
fn the_fortune_teller_is_paid() {
    let (mut world, mut rx) = undying_world(90);
    give_item(&mut world, PLAYER, 999_101, 57, 1000);
    let mine = npc_here(&mut world, 32616);
    drain(&mut rx);
    talk(&mut world, mine, "FortuneTelling");
    assert!(any_html(&mut rx).contains("1800"), "a fortune");
    assert_eq!(item_count(&world, PLAYER, 57), 0);
}

#[test]
fn acateo_gives_one_circlet() {
    let (mut world, _rx) = undying_world(90);
    let acateo = npc_here(&mut world, 33905);
    event(&mut world, acateo, "Acateo", "give_circlet");
    event(&mut world, acateo, "Acateo", "give_circlet");
    assert_eq!(item_count(&world, PLAYER, 8181), 1);
}

#[test]
fn the_dragon_vortex_rests_a_minute() {
    const RAIDS: [i32; 7] = [25718, 25719, 25720, 25721, 25722, 25723, 25724];
    let (mut world, _rx) = undying_world(85);
    give_item(&mut world, PLAYER, 999_103, 17248, 3);
    let vortex = npc_here(&mut world, 32871);
    event(&mut world, vortex, "DragonVortex", "Spawn");
    event(&mut world, vortex, "DragonVortex", "Spawn");
    assert_eq!(living_any(&world, &RAIDS).len(), 1);
    assert_eq!(item_count(&world, PLAYER, 17248), 2);
    pass(&mut world, 61);
    event(&mut world, vortex, "DragonVortex", "Spawn");
    assert_eq!(living_any(&world, &RAIDS).len(), 2);
}

/// Bring down `times` of `npc`, one after the other.
fn kill_many(world: &mut World, npc: i32, times: usize) {
    for _ in 0..times {
        let oid = npc_here(world, npc);
        slay(world, PLAYER, oid);
    }
}

/// Those a kill may bring: whether they come is one roll, they appear as
/// summoned and go for the player whose side killed (a summon's owner too).
#[test]
fn the_fallen_are_followed_by_others() {
    for (npc, roll, by_summon, next, comes) in [
        // Dragon Valley's dead: `getRandom(100) < 15`.
        (23441, 14, false, 23441, true),
        (23441, 15, false, 23441, false),
        // The knights of the Lair: `getRandom(100) > 30`.
        (22844, 31, true, 22845, true),
        (22844, 30, false, 22845, false),
        (22845, 31, false, 22846, true),
        (22845, 30, false, 22846, false),
        // A Fury Sylph's Kiku: `getRandom(10) < 5`, two seconds later.
        (23544, 4, false, 23545, true),
        (23544, 5, false, 23545, false),
    ] {
        let (mut world, _rx) = undying_world(100);
        let fallen = npc_here(&mut world, npc);
        world.force_roll(roll);
        notify_kill(&mut world, PLAYER, fallen, npc, by_summon);
        world.clear_forced_rolls();
        pass(&mut world, 5);
        let mut come = living(&world, next);
        come.retain(|&oid| oid != fallen);
        assert_eq!(come.len(), usize::from(comes), "{npc} on {roll}");
        for oid in come {
            assert!(world.comp::<Npc>(oid).show_summon_animation, "{npc}");
            assert!(hate_on(&world, oid, PLAYER) > 0.0, "{npc}");
        }
    }
}

#[test]
fn a_fallen_bud_always_blooms() {
    let (mut world, _rx) = undying_world(100);
    kill_many(&mut world, 19600, 10);
    pass(&mut world, 5);
    let flowers = living_any(&world, &[23582, 23583, 23584, 23585]);
    assert_eq!(flowers.len(), 10);
    assert!(
        flowers
            .iter()
            .all(|&oid| hate_on(&world, oid, PLAYER) > 0.0)
    );
}

#[test]
fn an_ertheia_meets_stronger_ones() {
    for (race, class, barracks, vortex) in [
        (6, 182, 23421, Some(23419)),
        (6, 183, 23422, Some(23420)),
        (0, 0, 23421, None),
    ] {
        let (mut world, _rx) = undying_world(30);
        set_level_class(&mut world, PLAYER, 30, class);
        world.player_mut(PLAYER).race = race;
        kill_many(&mut world, 20495, 20);
        let come = living(&world, barracks).len();
        assert_eq!(come >= 8, race == 6, "{come}");
        let wind = npc_here(&mut world, 23417);
        for _ in 0..3 {
            hit(&mut world, PLAYER, wind);
        }
        let come = living_any(&world, &[23419, 23420]);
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
        let (mut world, mut rx) = undying_world(85);
        stand(&mut world, PLAYER, (84_199, 119_000, -2944));
        let spawn = game_loop::npc::spawn::spawn_npc_at;
        let hatchling = spawn(&mut world, 23434, 84_199, 119_300, -2944, 0).unwrap();
        drain(&mut rx);
        hit(&mut world, PLAYER, hatchling);
        assert!(says(&drain(&mut rx), 1_802_521));
        pass(&mut world, 20);
        assert!(living(&world, 23434).is_empty(), "transformed");
        let leopards = living(&world, 23435);
        assert!(leopards.len() < 4);
        assert!(
            leopards
                .iter()
                .all(|&oid| hate_on(&world, oid, PLAYER) > 0.0)
        );
        grown += leopards.len();
    }
    assert!(grown > 0);
}

#[test]
fn the_isle_of_prayer_gives_its_shards() {
    let (mut world, _rx) = undying_world(80);
    let dropped = |world: &mut World, item: i32| {
        let mut n = 0;
        world
            .objects
            .for_each_mut::<&data::model::components::commerce::GroundItem>(|i| {
                n += i32::from(i.item_id == item);
            });
        n
    };
    kill_many(&mut world, 22257, 60);
    let shards = dropped(&mut world, 9593);
    assert!((2..=30).contains(&shards), "{shards}");
    kill_many(&mut world, 32342, 20);
    assert_eq!(dropped(&mut world, 9693), 0, "without Eva's kiss");
}

#[test]
fn the_garden_of_genesis_bites() {
    let (mut world, _rx) = undying_world(90);
    let watchman = npc_here(&mut world, 22952);
    world.objects.add_components(&watchman, Immobilized);
    stand(&mut world, PLAYER, (SPOT.0 + 2500, SPOT.1, SPOT.2));
    pass(&mut world, 55);
    assert_eq!(
        living_any(&world, &[18985, 18986]).len(),
        1,
        "a trap is set"
    );
    game_loop::npc::death::despawn_npc_by_oid(&mut world, watchman);
    let trap = living_any(&world, &[18985, 18986])[0];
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
    assert!(
        living_any(&world, &[18985, 18986]).is_empty(),
        "it is spent"
    );
    npc_here(&mut world, 18987);
    pass(&mut world, 151);
    assert!(living(&world, 18987).is_empty(), "the vine withers");
}

#[test]
fn the_wisp_heals_and_fades() {
    let (mut world, _rx) = undying_world(40);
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
    let hp = world.vitals(PLAYER).cur_hp;
    assert!(hp > 19.0, "seven in a hundred: {hp}");
    stand(&mut world, PLAYER, (SPOT.0 + 9000, SPOT.1, SPOT.2));
    pass(&mut world, 8);
    assert!(pos_of(&world, wisp).is_none());
    assert!(living_any(&world, &[32915, 32916]).is_empty());
    pass(&mut world, 125);
    assert_eq!(living_any(&world, &[32915, 32916]).len(), 1);
}

#[test]
fn a_leader_comes_with_one_of_his_escorts() {
    let (mut world, _rx) = undying_world(90);
    npc_here(&mut world, 22678);
    assert_eq!(living_any(&world, &[22683, 22684]).len(), 1);
}

#[test]
fn the_mercenaries_call_whoever_is_near() {
    let (mut world, mut rx) = undying_world(90);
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
}

#[test]
fn masa_calls_whoever_comes_close() {
    let (mut world, mut rx) = undying_world(90);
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
}

/// Knoriks shouts at six in ten who come near, until one time in two he has
/// had enough.
#[test]
fn knoriks_asks_who_is_there() {
    const KNORIKS: i32 = 22857;
    let (mut world, mut rx) = undying_world(90);
    let knoriks = npc_here(&mut world, KNORIKS);
    drain(&mut rx);
    for (rolls, shouts) in [
        ([60, 0], false),
        ([59, 50], true),
        ([59, 49], true),
        ([0, 0], false),
    ] {
        world.force_rolls(rolls);
        quests::dispatch::notify_aggro_range_enter(&mut world, knoriks, KNORIKS, PLAYER);
        world.clear_forced_rolls();
        assert_eq!(says(&drain(&mut rx), 1_811_137), shouts, "{rolls:?}");
    }
}

/// The Dragon Vortex's raid (`isSummonSpawn`): a roll under 3 is the Muscle
/// Bomber, 500 on both offsets puts it right by the vortex.
#[test]
fn the_vortex_raid_appears_summoned() {
    let (mut world, _rx) = ti_world(85);
    give_item(&mut world, PLAYER, 999_500, 17248, 1);
    let vortex = npc_here(&mut world, 32871);
    world.force_rolls([2, 500, 500]);
    event(&mut world, vortex, "DragonVortex", "Spawn");
    let raid = living(&world, 25724)[0];
    assert!(world.comp::<Npc>(raid).show_summon_animation);
    let (x, y, _) = pos_of(&world, raid).unwrap();
    assert_eq!((x, y), (SPOT.0 + 50, SPOT.1));
}

/// A Teleport Crystal shows the page of the spot it stands on; away from the
/// three it knows it shows none (Java's `super.onFirstTalk`, null).
#[test]
fn a_crystal_elsewhere_has_no_page() {
    let (mut world, mut rx) = ti_world(85);
    for (spot, page) in [
        ((173_147, -173_762, 3480), Some("32652-01.htm")),
        ((181_941, -174_614, 3480), Some("32652-02.htm")),
        (SPOT, None),
    ] {
        step(&mut world, PLAYER, spot);
        let (x, y, z) = spot;
        let crystal =
            game_loop::npc::spawn::spawn_npc_at(&mut world, 32652, x + 50, y, z, 0).unwrap();
        drain(&mut rx);
        open_chat(&mut world, crystal);
        let expected = page.map(|page| {
            dist_page(
                &format!("data/scripts/ai/areas/MithrilMines/MithrilMinesTeleporter/{page}"),
                crystal,
            )
        });
        assert_eq!(served_any_html(&mut rx), expected, "at {spot:?}");
    }
}

/// The ghost knows two places only: `teleport1` takes a pass and the player
/// goes; a third button neither refuses nor takes the pass.
#[test]
fn the_ghost_knows_two_places() {
    const GHOST: i32 = 31920;
    const USED_GRAVE_PASS: i32 = 7261;
    let (mut world, mut rx) = ti_world(85);
    let ghost = npc_here(&mut world, GHOST);
    let press = |world: &mut World, rx: &mut Rx, button: &str| {
        drain(rx);
        event(world, ghost, "ElmoredenServantsGhost", button);
        !any_html(rx).is_empty()
    };
    assert!(
        press(&mut world, &mut rx, "teleport1"),
        "refused without a pass"
    );
    assert_eq!(pos(&world, PLAYER), (SPOT.0, SPOT.1));

    give_item(&mut world, PLAYER, 999_505, USED_GRAVE_PASS, 2);
    assert!(!press(&mut world, &mut rx, "teleport3"));
    assert_eq!(item_count(&world, PLAYER, USED_GRAVE_PASS), 2);
    assert_eq!(pos(&world, PLAYER), (SPOT.0, SPOT.1));

    let template = world.data.npc_data.get(GHOST).unwrap();
    let to = ["TelPos_X1", "TelPos_Y1"].map(|axis| template.ai_param_i32(axis, 0));
    assert!(!press(&mut world, &mut rx, "teleport1"));
    assert_eq!(item_count(&world, PLAYER, USED_GRAVE_PASS), 1);
    assert_eq!(pos(&world, PLAYER), (to[0], to[1]));
}

/// The vortex rides on the Dimensional Stones (4401–4403), not their shards,
/// and Keplon sells a stone for 10,000 adena, as his page says.
#[test]
fn toi_vortex_runs_on_dimensional_stones_at_ten_thousand() {
    let (mut world, mut rx) = unhurt_world(80);
    let vortex = npc_here(&mut world, 30952);
    give_item(&mut world, PLAYER, 999_401, 4405, 1); // Blue shard
    drain(&mut rx);
    event(&mut world, vortex, "ToIVortex", "4");
    assert!(
        any_html(&mut rx).contains("Dimensional Stone"),
        "a shard is no stone"
    );
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, SPOT.0, "nobody moved");

    give_item(&mut world, PLAYER, 999_402, 4402, 1); // Blue stone
    event(&mut world, vortex, "ToIVortex", "4");
    assert_eq!(count_of_item(&world, PLAYER, 4402), 0, "the stone is spent");
    assert_eq!(count_of_item(&world, PLAYER, 4405), 1, "the shard is not");
    let (x, y, _) = pos_of(&world, PLAYER).unwrap();
    assert!(
        (x - 114_636).abs() <= 200 && (y - 13_413).abs() <= 200,
        "the fourth floor: {x}, {y}"
    );

    let (mut world, _rx) = unhurt_world(80);
    let keplon = npc_here(&mut world, 30949);
    give_item(&mut world, PLAYER, 999_403, 57, 15_000);
    event(&mut world, keplon, "ToIVortex", "GREEN");
    assert_eq!(adena_of(&world, PLAYER), 5_000, "10,000 for a stone");
    assert_eq!(
        count_of_item(&world, PLAYER, 4401),
        1,
        "a Green Dimensional Stone"
    );
}

/// Eilhalder von Hellmann walks only at night: daybreak never brings him,
/// even after a night kill.
#[test]
fn eilhalder_comes_only_at_night() {
    let (mut world, _rx) = unhurt_world(80);
    area::eilhalder_on_day_night_change(&mut world, false);
    assert!(living(&world, area::EILHALDER).is_empty(), "not by day");

    area::eilhalder_on_day_night_change(&mut world, true);
    let boss = living(&world, area::EILHALDER);
    assert_eq!(boss.len(), 1, "night: he walks");
    world.vitals_mut(boss[0]).dead = true;

    area::eilhalder_on_day_night_change(&mut world, false);
    assert!(
        living(&world, area::EILHALDER).is_empty(),
        "killed at night, he is not back at daybreak"
    );
    area::eilhalder_on_day_night_change(&mut world, true);
    assert_eq!(living(&world, area::EILHALDER).len(), 1, "the next night");
}

/// Rooney was never placed: the script puts him at one of his spots at boot.
/// A player in sight gets a welcome, four minutes of grumbling follow, and on
/// the fifth he goes elsewhere and waits again.
#[test]
fn rooney_is_placed_at_boot_and_moves_on() {
    let (mut world, mut rx) = unhurt_world(80);
    world.force_roll(0);
    crate::scripts::ai::areas::forge_of_the_gods::spawn_rooney(&mut world);
    let rooney = living(&world, 32049);
    assert_eq!(rooney.len(), 1, "Rooney is in the world");
    let rooney = rooney[0];
    let (x, y, z) = pos_of(&world, rooney).unwrap();
    assert_eq!((x, y), (175_937, -112_167), "at the first spot");

    stand(&mut world, PLAYER, (x + 50, y, z));
    drain(&mut rx);
    quests::handle_creature_see_sweep(&mut world);
    assert!(says(&drain(&mut rx), 1_800_886), "Welcome!");
    assert_eq!(script_value(&world, rooney), 1);

    pass(&mut world, 61);
    assert!(says(&drain(&mut rx), 1_800_882), "Hurry hurry");
    pass(&mut world, 180);
    assert_eq!(script_value(&world, rooney), 5, "four lines said");

    world.force_roll(10);
    pass(&mut world, 60);
    let (nx, ny, _) = pos_of(&world, rooney).unwrap();
    assert_eq!(
        (nx, ny),
        (183_847, -119_231),
        "he moved on to his eleventh spot"
    );
    assert_eq!(script_value(&world, rooney), 0, "and waits again");
}

/// Cruma Tower was not ported: Carsus points at the elevator every 15 s.
#[test]
fn carsus_points_at_the_elevator() {
    let (mut world, mut rx) = unhurt_world(40);
    let carsus = npc_here(&mut world, 30483);
    assert!(has_script_timer(&world, "CrumaTower", "MESSAGE", carsus));
    drain(&mut rx);
    pass(&mut world, 16);
    assert!(says(&drain(&mut rx), 1_802_656), "the first time");
    pass(&mut world, 15);
    assert!(says(&drain(&mut rx), 1_802_656), "and again");
}

/// The Frightened Ragna Orc's timers are his own: one player frightening two
/// orcs sets both whimpering, and the bribe's reward rides on the orc.
#[test]
fn two_frightened_orcs_whimper_each() {
    let (mut world, _rx) = unhurt_world(80);
    let first = npc_here(&mut world, 18807);
    let second = npc_here(&mut world, 18807);
    world.force_rolls([0, 0]);
    quests::notify_attack(&mut world, PLAYER, first, 18807, None, false, 1.0);
    quests::notify_attack(&mut world, PLAYER, second, 18807, None, false, 1.0);
    assert!(has_script_timer(&world, "FrightenedRagnaOrc", "say", first));
    assert!(
        has_script_timer(&world, "FrightenedRagnaOrc", "say", second),
        "the second orc's timer is not refused for the first one's"
    );

    world.vitals_mut(second).cur_hp = 1.0;
    quests::notify_attack(&mut world, PLAYER, second, 18807, None, false, 1.0);
    assert_eq!(script_value(&world, second), 2, "the bribe");
    assert!(has_script_timer(
        &world,
        "FrightenedRagnaOrc",
        "reward",
        second
    ));
    assert!(!has_script_timer(
        &world,
        "FrightenedRagnaOrc",
        "reward",
        first
    ));
}

/// J, fixed: Alexandria's draw always gave the first agathion; a draw past
/// the first 630 of 1000 gives the last one.
#[test]
fn alexandria_draws_by_the_listed_chances() {
    let (mut world, _rx) = unhurt_world(80);
    let alexandria = npc_here(&mut world, 30098);
    for (i, (id, count)) in [
        (57, 3_550_000),
        (5094, 400),
        (6471, 200),
        (9814, 40),
        (9815, 30),
        (9816, 50),
        (9817, 50),
    ]
    .into_iter()
    .enumerate()
    {
        give_item(&mut world, PLAYER, 999_500 + i as i32, id, count);
    }
    world.force_roll(700);
    event(&mut world, alexandria, "Alexandria", "littleDevil");
    assert_eq!(
        count_of_item(&world, PLAYER, 10326),
        1,
        "the 370-in-1000 one"
    );
    assert_eq!(count_of_item(&world, PLAYER, 10321), 0);
    assert_eq!(count_of_item(&world, PLAYER, 10408), 0, "no elixir with it");
}

/// The Guillotine Fortress spirits lament within 1000, not 1250.
#[test]
fn the_spirits_lament_within_a_thousand() {
    let heard = |distance: i32| {
        let (mut world, mut rx) = unhurt_world(90);
        game_loop::npc::spawn::spawn_npc_at(
            &mut world,
            33682,
            SPOT.0 + distance,
            SPOT.1,
            SPOT.2,
            0,
        )
        .expect("spawned");
        drain(&mut rx);
        pass(&mut world, 51);
        let out = drain(&mut rx);
        (1_801_495..=1_801_506).any(|line| says(&out, line))
    };
    assert!(heard(900), "near enough");
    assert!(!heard(1100), "too far");
}

/// One Atelia Crystal buys one coin. Java never takes it, so the same crystal
/// paid out coins and SP for as long as one clicked.
#[test]
fn merlot_takes_the_crystal_he_pays_for() {
    let (mut world, mut rx) = unhurt_world(99);
    let merlot = npc_here(&mut world, 34018);
    give_item(&mut world, PLAYER, 999_402, 45610, 1);
    let sp = |w: &World| w.player(PLAYER).sp;
    let before = sp(&world);

    event(&mut world, merlot, "Merlot", "give_coin");
    assert_eq!(item_count(&world, PLAYER, 45610), 0, "the crystal is spent");
    assert_eq!(item_count(&world, PLAYER, 45941), 1);
    let paid = sp(&world);
    assert!(paid > before);

    world.tick += 100;
    drain(&mut rx);
    event(&mut world, merlot, "Merlot", "give_coin");
    assert!(any_html(&mut rx).contains("You don't have"));
    assert_eq!(
        item_count(&world, PLAYER, 45941),
        1,
        "one crystal, one coin"
    );
    assert_eq!(sp(&world), paid);
}

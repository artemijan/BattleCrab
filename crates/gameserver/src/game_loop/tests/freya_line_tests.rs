//! Level 82: Rafforty's line to Freya (10283–10285) with Jinia's hideouts,
//! the Mithril Mine and the Ice Queen's Castle, and Fade to Black (10289).

use super::ai_others_tests::says;
use super::level_81_tests::created;
use super::talking_island_tests::{PLAYER, complete, event, kill, talk, ti_world};
use super::*;
use crate::model::components::space::{InMovie, Position};
use game_loop::space::instances;

const ADENA: i32 = 57;
const RAFFORTY: i32 = 32020;
const JINIA: i32 = 32760;
const Q115: &str = "Q00115_TheOtherSideOfTruth";
const Q10283: &str = "Q10283_RequestOfIceMerchant";
const Q10284: &str = "Q10284_AcquisitionOfDivineSword";
const Q10285: &str = "Q10285_MeetingSirra";
const Q10288: &str = "Q10288_SecretMission";
const Q10289: &str = "Q10289_FadeToBlack";

fn at(world: &World, oid: i32) -> (i32, i32, i32) {
    let p = world.objects.get_component::<Position>(&oid).unwrap();
    (p.x, p.y, p.z)
}

/// A new NPC wherever the player now stands.
fn beside(world: &mut World, npc_id: i32) -> i32 {
    let (x, y, z) = at(world, PLAYER);
    game_loop::npc::spawn_npc_at(world, npc_id, x + 30, y, z, 0).expect("spawned")
}

fn stand_by(world: &mut World, npc: i32) {
    let (x, y, z) = at(world, npc);
    game_loop::death::teleport_player(world, PLAYER, x + 30, y, z);
}

fn seconds(world: &mut World, s: u64) {
    advance_ticks(world, crate::scheduler::ms_to_ticks(s * 1000));
}

/// The player's instance, 0 outside.
fn inside(world: &World) -> i32 {
    game_loop::helpers::instance_of(world, PLAYER)
}

/// The live NPCs of `npc_id` in the player's instance.
fn inner(world: &World, npc_id: i32) -> Vec<i32> {
    let Some(instance) = world.instances.get(inside(world)) else {
        return Vec::new();
    };
    let mut npcs: Vec<i32> = instance
        .npcs
        .iter()
        .copied()
        .filter(|&o| {
            game_loop::npc::npc_id_of(world, o) == Some(npc_id)
                && world
                    .objects
                    .get_component::<Vitals>(&o)
                    .is_some_and(|v| !v.dead)
        })
        .collect();
    npcs.sort_unstable();
    npcs
}

/// Walks up to the instance's `npc_id` and opens `script` there.
fn inner_talk(world: &mut World, npc_id: i32, script: &str) -> i32 {
    let npc = inner(world, npc_id)[0];
    stand_by(world, npc);
    talk(world, npc, script);
    npc
}

/// Rafforty, Kier's sculpture, Jinia. F176, F207.
#[test]
fn q10283_request_of_ice_merchant() {
    let (mut world, _rx) = ti_world(82);
    let rafforty = beside(&mut world, RAFFORTY);
    let kier = beside(&mut world, 32022);
    created(&mut world, Q10283);
    event(&mut world, rafforty, Q10283, "32020-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10283), Some(0), "F176: 115");
    complete(&mut world, Q115);
    event(&mut world, rafforty, Q10283, "32020-07.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10283), Some(0), "F207");
    event(&mut world, rafforty, Q10283, "32020-03.htm");
    event(&mut world, rafforty, Q10283, "32020-07.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10283), Some(2));

    event(&mut world, kier, Q10283, "spawn");
    event(&mut world, kier, Q10283, "spawn");
    let jinia = npcs_of(&mut world, JINIA);
    assert_eq!(jinia.len(), 1, "one Jinia at a time");
    let jinia = jinia[0];
    stand_by(&mut world, jinia);
    talk(&mut world, jinia, Q10283);
    event(&mut world, jinia, Q10283, "32760-04.html");
    assert!(quest_completed(&world, PLAYER, Q10283));
    assert_eq!(item_count(&world, PLAYER, ADENA), 190_000);
    event(&mut world, jinia, Q10283, "32760-04.html");
    assert_eq!(item_count(&world, PLAYER, ADENA), 190_000, "F207: once");
    assert_eq!(npcs_of(&mut world, JINIA).len(), 1, "F207: she walks off");

    // F207: the sculpture is free again as soon as she has answered.
    created(&mut world, Q10283);
    set_level(&mut world, PLAYER, 82);
    stand_by(&mut world, rafforty);
    event(&mut world, rafforty, Q10283, "32020-03.htm");
    event(&mut world, rafforty, Q10283, "32020-07.htm");
    stand_by(&mut world, kier);
    event(&mut world, kier, Q10283, "spawn");
    assert_eq!(npcs_of(&mut world, JINIA).len(), 2);
    seconds(&mut world, 6);
    assert_eq!(npcs_of(&mut world, JINIA).len(), 1, "the first is gone");
}

/// Starts 10284 and tells Jinia's three stories in hideout 1.
fn to_the_mine(world: &mut World) {
    complete(world, Q10283);
    let rafforty = beside(world, RAFFORTY);
    talk(world, rafforty, Q10284);
    event(world, rafforty, Q10284, "32020-02.html");
    talk(world, rafforty, "JiniaGuildHideout1");
    assert_ne!(inside(world), 0, "in the hideout");
    assert_eq!(quest_cond(world, PLAYER, Q10284), Some(2));
    let jinia = inner_talk(world, JINIA, Q10284);
    event(world, jinia, Q10284, "32760-07.html");
    assert_eq!(quest_cond(world, PLAYER, Q10284), Some(2), "stories first");
    event(world, jinia, Q10284, "32760-02c.html");

    // F207: leaving closes the hideout; the player may come back, and the
    // story told stays told.
    instances::exit(world, PLAYER);
    seconds(world, 2);
    assert_eq!(inside(world), 0);
    stand_by(world, rafforty);
    talk(world, rafforty, "JiniaGuildHideout1");
    assert_ne!(inside(world), 0, "F207: back in at cond 2");
    let jinia = inner_talk(world, JINIA, Q10284);
    for page in ["32760-03c.html", "32760-04c.html", "32760-07.html"] {
        event(world, jinia, Q10284, page);
    }
    assert_eq!(quest_cond(world, PLAYER, Q10284), Some(3));
    assert_eq!(inside(world), 0, "Jinia shows the player out");
}

/// Krun's way into the mine, and the antidote for Kegor.
fn feed_kegor(world: &mut World) -> i32 {
    let krun = beside(world, 32653);
    talk(world, krun, "MithrilMine");
    assert_eq!(quest_cond(world, PLAYER, Q10284), Some(4));
    assert_eq!(item_count(world, PLAYER, 15514), 1);
    let kegor = inner_talk(world, 18846, "MithrilMine");
    assert_eq!(quest_cond(world, PLAYER, Q10284), Some(5));
    assert_eq!(item_count(world, PLAYER, 15514), 0);
    kegor
}

fn attackers(world: &World) -> Vec<i32> {
    inner(world, 22766)
        .into_iter()
        .filter(|o| {
            world
                .objects
                .get_component::<model::npc::Npc>(o)
                .is_some_and(|n| n.script_value == 1)
        })
        .collect()
}

/// Three stories, the mine, five millipedes, Kegor's reward. F176, F207.
#[test]
fn q10284_acquisition_of_divine_sword() {
    let (mut world, mut rx) = ti_world(82);
    world.cfg.general.instance_finish_time_min = 5;
    let rafforty = beside(&mut world, RAFFORTY);
    created(&mut world, Q10284);
    event(&mut world, rafforty, Q10284, "32020-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10284), Some(0), "F176: 10283");
    talk(&mut world, rafforty, "JiniaGuildHideout1");
    assert_eq!(inside(&world), 0, "no quest, no hideout");

    to_the_mine(&mut world);
    let kegor = feed_kegor(&mut world);
    drain(&mut rx);
    let mut killed = 0;
    for _ in 0..40 {
        advance_ticks(&mut world, 1);
        if !attackers(&world).is_empty() {
            break;
        }
    }
    for mob in attackers(&world) {
        // F207: Kegor's own kill counts too.
        let killer = if killed == 0 { kegor } else { PLAYER };
        game_loop::npc::npc_do_die(&mut world, mob, killer);
        killed += 1;
    }
    assert_eq!(killed, 5);
    assert_eq!(quest_cond(&world, PLAYER, Q10284), Some(6), "F207");
    seconds(&mut world, 4);
    assert!(says(&drain(&mut rx), 1801099), "Kegor's thanks");
    stand_by(&mut world, kegor);
    game_loop::quests::dispatch::notify_first_talk(&mut world, 1, PLAYER, kegor, 18846);
    assert!(quest_completed(&world, PLAYER, Q10284));
    assert_eq!(item_count(&world, PLAYER, ADENA), 296_425);
    assert_eq!(inside(&world), 0, "out of the mine");
}

/// Kegor's death closes the mine; Krun gives another antidote.
#[test]
fn the_mithril_mine_closes_when_kegor_falls() {
    let (mut world, mut rx) = ti_world(82);
    to_the_mine(&mut world);
    let kegor = feed_kegor(&mut world);
    // Someone on the same ground outside the mine hears nothing of it.
    let (x, y, z) = at(&world, kegor);
    let mut outsider = ingame_player(&mut world, 2, PLAYER + 1, x, y, z);
    drain(&mut outsider);
    drain(&mut rx);
    let mob = inner(&world, 22766)[0];
    game_loop::npc::npc_do_die(&mut world, kegor, mob);
    assert!(says(&drain(&mut rx), 1801098), "his last line");
    assert!(!says(&drain(&mut outsider), 1801098), "kept inside");
    seconds(&mut world, 62);
    assert_eq!(inside(&world), 0, "closed after a minute");
    feed_kegor(&mut world);
}

/// The hideout talk, the steward, the castle. F207: Sirra again after a
/// break, and the castle only for the quest.
#[test]
fn q10285_meeting_sirra() {
    let (mut world, mut rx) = ti_world(82);
    complete(&mut world, Q10284);
    let gate = beside(&mut world, 32781);
    talk(&mut world, gate, "IceQueensCastle");
    assert_eq!(inside(&world), 0, "F207: no quest, no castle");

    let rafforty = beside(&mut world, RAFFORTY);
    talk(&mut world, rafforty, Q10285);
    event(&mut world, rafforty, Q10285, "32020-03.htm");
    talk(&mut world, rafforty, "JiniaGuildHideout2");
    let jinia = inner_talk(&mut world, JINIA, Q10285);
    event(&mut world, jinia, Q10285, "32760-02.html");
    let kegor = inner_talk(&mut world, 32761, Q10285);
    event(&mut world, kegor, Q10285, "32761-02.html");
    stand_by(&mut world, jinia);
    event(&mut world, jinia, Q10285, "32760-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10285), Some(5));
    assert_eq!(inner(&world, 32762).len(), 1, "Sirra");

    instances::exit(&mut world, PLAYER);
    seconds(&mut world, 2);
    stand_by(&mut world, rafforty);
    talk(&mut world, rafforty, "JiniaGuildHideout2");
    assert_eq!(quest_cond(&world, PLAYER, Q10285), Some(5), "F207: kept");
    assert_eq!(inner(&world, 32762).len(), 1, "F207: Sirra is back");
    let sirra = inner_talk(&mut world, 32762, Q10285);
    event(&mut world, sirra, Q10285, "32762-08.html");
    assert!(inner(&world, 32762).is_empty());
    let jinia = inner_talk(&mut world, JINIA, Q10285);
    event(&mut world, jinia, Q10285, "32760-12.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10285), Some(7));
    event(&mut world, jinia, Q10285, "32760-13.html");
    assert_eq!(inside(&world), 0);

    let steward = beside(&mut world, 32029);
    talk(&mut world, steward, Q10285);
    assert_eq!(quest_cond(&world, PLAYER, Q10285), Some(8));
    event(&mut world, steward, Q10285, "TELEPORT");
    let (x, y, _) = at(&world, PLAYER);
    assert_eq!((x, y), (103045, -124361));

    let gate = beside(&mut world, 32781);
    talk(&mut world, gate, "IceQueensCastle");
    assert_ne!(inside(&world), 0, "in the castle");
    assert_eq!(inner(&world, 18847).len(), 1, "Freya");
    let soldier = inner(&world, 18848)[0];
    drain(&mut rx);
    stand_by(&mut world, soldier);
    game_loop::quests::dispatch::handle_creature_see_sweep(&mut world);
    assert!(says(&drain(&mut rx), 1801096), "the soldier's blessing");
    let aggro = world
        .objects
        .get_component::<model::npc::AggroList>(&soldier)
        .unwrap();
    assert!(!aggro.0.is_empty(), "he turns on the knights");

    // Freya walks in, casts and is beaten; the player is kept alive.
    let mut heard = false;
    let mut movie = false;
    for _ in 0..230 {
        advance_world(&mut world, crate::scheduler::ms_to_ticks(1000));
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&PLAYER) {
            v.cur_hp = f64::from(v.max_hp);
        }
        heard |= says(&drain(&mut rx), 1801125);
        movie |= world.objects.has_component::<InMovie>(&PLAYER);
        assert!(inside(&world) != 0 || movie, "still in the castle");
    }
    assert!(heard, "Freya's line");
    assert!(movie, "the defeat");
    assert_eq!(quest_cond(&world, PLAYER, Q10285), Some(10));
    assert_eq!(inside(&world), 0);

    let rafforty = beside(&mut world, RAFFORTY);
    talk(&mut world, rafforty, Q10285);
    assert!(quest_completed(&world, PLAYER, Q10285));
    assert_eq!(item_count(&world, PLAYER, ADENA), 283_425);
}

/// The steward's own teleport and Jinia's one Frozen Core.
#[test]
fn the_steward_and_jinia_at_the_gate() {
    let (mut world, mut rx) = ti_world(81);
    let steward = beside(&mut world, 32029);
    talk(&mut world, steward, "FreyasSteward");
    assert!(any_html(&mut rx).contains("beyond you"));
    set_level(&mut world, PLAYER, 82);
    talk(&mut world, steward, "FreyasSteward");
    let (x, y, _) = at(&world, PLAYER);
    assert_eq!((x, y), (103045, -124361));
    let jinia = beside(&mut world, 32781);
    event(&mut world, jinia, "Jinia", "check");
    event(&mut world, jinia, "Jinia", "check");
    assert_eq!(item_count(&world, PLAYER, 15470), 1);
    assert_eq!(item_count(&world, PLAYER, 15469), 0);
}

fn fade_to_black(world: &mut World) -> i32 {
    complete(world, Q10288);
    let greymore = beside(world, 32757);
    talk(world, greymore, Q10289);
    event(world, greymore, Q10289, "32757-03.htm");
    assert_eq!(quest_cond(world, PLAYER, Q10289), Some(1));
    greymore
}

/// Alone the mark is the player's. F207: each button gives the recipe its
/// page names.
#[test]
fn q10289_gives_the_recipe_named() {
    for (choice, recipe, adena) in [
        ("14", 15778, 0),
        ("24", 15788, 505_100),
        ("28", 15812, 563_860),
        ("30", 15814, 454_240),
    ] {
        let (mut world, _rx) = ti_world(82);
        let greymore = fade_to_black(&mut world);
        event(&mut world, greymore, Q10289, choice);
        assert_eq!(item_count(&world, PLAYER, recipe), 0, "no mark yet");
        kill(&mut world, 25701);
        assert_eq!(quest_cond(&world, PLAYER, Q10289), Some(3));
        event(&mut world, greymore, Q10289, choice);
        assert_eq!(item_count(&world, PLAYER, recipe), 1, "{choice}");
        assert_eq!(item_count(&world, PLAYER, ADENA), adena, "{choice}");
        assert!(quest_completed(&world, PLAYER, Q10289));
    }
}

/// F207: the unlucky member's Darkness mark does not end the hunt.
#[test]
fn q10289_darkness_then_splendor() {
    let (mut world, _rx) = ti_world(82);
    let mate = PLAYER + 1;
    let _mate_rx = ingame_player(&mut world, 2, mate, -114500, 255000, -1440);
    make_party(&mut world, &[PLAYER, mate], LootRule::FindersKeepers);
    created(&mut world, Q10289);
    let greymore = beside(&mut world, 32757);
    event(&mut world, greymore, Q10289, "32757-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10289), Some(0), "F176: 10288");
    let _ = fade_to_black(&mut world);
    let anays = beside(&mut world, 25701);
    for (lucky, cond) in [(1, 2), (0, 3)] {
        world.force_rolls([0, lucky]); // the pick, then the lucky member
        game_loop::quests::dispatch::notify_kill(&mut world, PLAYER, anays, 25701, false);
        assert_eq!(quest_cond(&world, PLAYER, Q10289), Some(cond));
    }
    assert_eq!(item_count(&world, PLAYER, 15528), 1);
    assert_eq!(item_count(&world, PLAYER, 15527), 1);
}

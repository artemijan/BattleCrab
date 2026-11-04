//! The Essence `ai/areas` scripts (E12.4): the kill ambushes, the Primeval
//! Isle buffs, the Lair of Antharas and Tarba.

use super::*;
use crate::game_loop::quests;
use crate::model::components::skills::Buffs;

const ME: i32 = 6601;
/// Giran's square: a peace zone.
const GIRAN: (i32, i32, i32) = (83400, 148600, -3400);

fn setup() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, ME, GIRAN.0, GIRAN.1, GIRAN.2);
    (world, rx)
}

fn spawn(world: &mut World, npc_id: i32) -> i32 {
    game_loop::npc::spawn_npc_at(world, npc_id, GIRAN.0 + 50, GIRAN.1, GIRAN.2, 0).unwrap()
}

fn has_buff(world: &World, skill_id: i32) -> usize {
    world
        .objects
        .get_component::<Buffs>(&ME)
        .map_or(0, |b| b.0.iter().filter(|e| e.skill_id == skill_id).count())
}

/// War-Torn Plains: a roll under 10 swaps the corpse for a Fierce Guard set
/// on the killer; anything higher leaves the corpse alone.
#[test]
fn a_war_torn_plains_kill_can_call_a_guard() {
    let (mut world, _rx) = setup();
    let ratman = spawn(&mut world, 20661);
    world.force_roll(50);
    quests::notify_kill(&mut world, ME, ratman, 20661, false);
    assert_eq!(world.npcs_with_id(22103).len(), 0);
    assert_eq!(world.npcs_with_id(20661).len(), 1);

    world.force_roll(9);
    quests::notify_kill(&mut world, ME, ratman, 20661, false);
    assert_eq!(world.npcs_with_id(22103).len(), 1, "the guard came");
    assert_eq!(world.npcs_with_id(20661).len(), 0, "the corpse went");
}

/// The Oasis: Vander for an Oasis Creature, an Elite Raider for the others.
#[test]
fn the_oasis_calls_vander_or_a_raider() {
    let (mut world, _rx) = setup();
    let creature = spawn(&mut world, 22918);
    let archon = spawn(&mut world, 22924);
    world.force_roll(0);
    quests::notify_kill(&mut world, ME, creature, 22918, false);
    world.force_roll(0);
    quests::notify_kill(&mut world, ME, archon, 22924, false);
    assert_eq!(world.npcs_with_id(22928).len(), 1);
    assert_eq!(world.npcs_with_id(22923).len(), 1);
}

/// A Sel Mahum Thief joins the corpse rather than replacing it.
#[test]
fn a_sel_mahum_kill_can_bring_a_thief() {
    let (mut world, _rx) = setup();
    let soldier = spawn(&mut world, 22239);
    world.force_roll(19);
    quests::notify_kill(&mut world, ME, soldier, 22239, false);
    assert_eq!(world.npcs_with_id(22241).len(), 1);
    assert_eq!(world.npcs_with_id(22239).len(), 1);
}

/// A dinosaur's kill grants Benefaction of Blue Hawk once; a Tyrannosaurus
/// blow grants Burning.
#[test]
fn primeval_isle_kills_and_blows_buff_the_player() {
    let (mut world, _rx) = setup();
    let strider = spawn(&mut world, 21962);
    quests::notify_kill(&mut world, ME, strider, 21962, false);
    quests::notify_kill(&mut world, ME, strider, 21962, false);
    assert_eq!(has_buff(&world, 50123), 1);

    let rex = spawn(&mut world, 21978);
    quests::notify_attack(&mut world, ME, rex, 21978, None, false);
    assert_eq!(has_buff(&world, 48054), 1);
}

/// Tarr offers the bridge only from a peace zone.
#[test]
fn tarr_offers_the_bridge_in_a_peace_zone() {
    let (mut world, mut rx) = setup();
    let tarr = spawn(&mut world, 34161);
    let page = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, npc: i32| {
        drain(rx);
        quests::notify_first_talk(world, 1, ME, npc, 34161);
        drain(rx).iter().find_map(|p| decode_npc_html(p)).unwrap()
    };
    let html = page(&mut world, &mut rx, tarr);
    assert!(html.contains("teleport OTHER 2"));
    assert!(!html.contains("%bridge%"));

    let lair = game_loop::npc::spawn_npc_at(&mut world, 34161, 147294, 116274, -3712, 0).unwrap();
    let html = page(&mut world, &mut rx, lair);
    assert!(!html.contains("teleport OTHER 2"));
    assert!(html.contains("Crossroads of the Lair"));
}

/// From `34134-02.htm`.
const TARBA_REFUSAL: &str = "buy a special Scroll of Escape to the Orc Barracks";

/// Tarba's teleport works once a day.
#[test]
fn tarba_teleports_once_a_day() {
    let (mut world, mut rx) = setup();
    let tarba = spawn(&mut world, 34134);
    world.forced_now_millis = Some(20_761 * 86_400_000);
    quests::dispatch::process_quest_event(&mut world, 1, ME, tarba, "Tarba", "teleport");
    let pos = world.objects.get_component::<Position>(&ME).unwrap();
    assert_eq!((pos.x, pos.y), (-93255, 109021));
    assert_eq!(
        crate::game_loop::helpers::player_var(&world, ME, "TARBA_TIME"),
        Some("1793750400000")
    );

    drain(&mut rx);
    quests::dispatch::process_quest_event(&mut world, 1, ME, tarba, "Tarba", "teleport");
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .unwrap();
    assert!(html.contains(TARBA_REFUSAL), "{html}");
}

/// Karim's daily beats: armed at load for 18:50 and 19:20, he appears at
/// one of four spots and is removed by the despawn beat.
#[test]
fn karim_appears_and_leaves_on_his_beats() {
    const BEFORE_1850: i64 = 20_761 * 86_400_000 + (18 * 60 + 50) * 60_000 - 100;
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(BEFORE_1850);
    quests::dispatch::notify_load(&mut world);
    assert!(world.script_timers.has_shared("KARIM_SPAWN"));
    assert!(world.script_timers.has_shared("KARIM_DESPAWN"));
    assert!(world.npcs_with_id(25913).is_empty());

    world.force_roll(1);
    advance_world(&mut world, 20);
    let karims = world.npcs_with_id(25913).to_vec();
    assert_eq!(karims.len(), 1);
    let pos = world.objects.get_component::<Position>(&karims[0]).unwrap();
    assert_eq!((pos.x, pos.y), (147294, 116274));

    // Loaded again just before 19:20, the despawn beat comes first.
    world.forced_now_millis = Some(BEFORE_1850 + 30 * 60_000);
    quests::dispatch::notify_load(&mut world);
    advance_world(&mut world, 20);
    assert!(world.npcs_with_id(25913).is_empty());
}

fn template_npcs(world: &World, name: &str) -> usize {
    let idx: Vec<usize> = world
        .data
        .spawn_data
        .spawns
        .iter()
        .enumerate()
        .filter(|(_, t)| t.name.as_deref() == Some(name))
        .map(|(i, _)| i)
        .collect();
    world
        .npcs_by_id
        .values()
        .flatten()
        .filter_map(|oid| world.objects.get_component::<crate::model::npc::Npc>(oid))
        .filter(|npc| idx.contains(&npc.spawn_ref.0))
        .count()
}

/// Dragon Valley's halves are both off by default; the load places the
/// dragons on a Saturday (2026-11-07) and the usual monsters on a Wednesday.
#[test]
fn dragon_valley_holds_dragons_only_when_loaded_on_saturday() {
    const ANTHARAS: &str = "Dragon Valley Antharas";
    const NO_ANTHARAS: &str = "Dragon Valley No Antharas";
    let (mut world, _rx) = setup();
    let off = |world: &World, name: &str| {
        world
            .data
            .spawn_data
            .spawns
            .iter()
            .any(|t| t.name.as_deref() == Some(name) && !t.spawn_by_default)
    };
    assert!(off(&world, ANTHARAS) && off(&world, NO_ANTHARAS));

    world.forced_now_millis = Some(20_764 * 86_400_000 + 3_600_000);
    quests::dispatch::notify_load(&mut world);
    assert!(template_npcs(&world, ANTHARAS) > 0);
    assert_eq!(template_npcs(&world, NO_ANTHARAS), 0);

    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(20_761 * 86_400_000);
    quests::dispatch::notify_load(&mut world);
    assert_eq!(template_npcs(&world, ANTHARAS), 0);
    assert!(template_npcs(&world, NO_ANTHARAS) > 0);
}

/// Fellow sends a channel of 27 to 300 to Antharas' heart, asked by its
/// leader; anyone else gets the refusal.
#[test]
fn fellow_refuses_a_player_outside_a_channel() {
    let (mut world, mut rx) = setup();
    let fellow = spawn(&mut world, 31713);
    drain(&mut rx);
    quests::dispatch::process_quest_event(&mut world, 1, ME, fellow, "Fellow", "teleToAntharas");
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .unwrap();
    assert!(!html.is_empty());
    let pos = world.objects.get_component::<Position>(&ME).unwrap();
    assert_eq!((pos.x, pos.y), (GIRAN.0, GIRAN.1));
}

/// Bee Hive: a pet-less kill may call a Rusty on the killer, once while it
/// is in sight.
#[test]
fn a_bee_hive_kill_can_call_a_rusty_once() {
    let (mut world, _rx) = setup();
    let bee = spawn(&mut world, 22293);
    world.force_roll(1);
    quests::notify_kill(&mut world, ME, bee, 22293, false);
    let rusty = world.npcs_with_id(22303).to_vec();
    assert_eq!(rusty.len(), 1);
    let value = world
        .objects
        .get_component::<crate::model::npc::Npc>(&rusty[0])
        .unwrap()
        .script_value;
    assert_eq!(value, ME);

    let bee = spawn(&mut world, 22293);
    world.force_roll(1);
    quests::notify_kill(&mut world, ME, bee, 22293, false);
    assert_eq!(world.npcs_with_id(22303).len(), 1, "one is already out");

    // A roll of 0 is `getRandomBoolean() == false`: nothing comes.
    let (mut world, _rx) = setup();
    let bee = spawn(&mut world, 22293);
    world.force_roll(0);
    quests::notify_kill(&mut world, ME, bee, 22293, false);
    assert!(world.npcs_with_id(22303).is_empty());
}

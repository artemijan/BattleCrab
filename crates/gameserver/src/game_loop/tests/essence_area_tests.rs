//! The Essence `ai/areas` scripts (E12.4): the kill ambushes, the Primeval
//! Isle buffs, the Lair of Antharas, Tarba, Bee Hive, Dragon Valley and the
//! small area NPCs.

use super::*;
use crate::game_loop::quests;
use crate::model::components::skills::Buffs;

const ME: i32 = 6601;
/// Giran's square: a peace zone.
const GIRAN: (i32, i32, i32) = (83400, 148600, -3400);

fn setup() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4800_0000..0x4800_1000;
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

fn set_level(world: &mut World, level: i32) {
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .level = level;
}

fn kerr_spots(world: &World) -> Vec<i32> {
    let mut spots: Vec<i32> = world
        .npcs_with_id(22140)
        .iter()
        .filter(|&&npc| !crate::game_loop::helpers::is_dead(world, npc))
        .map(|npc| {
            world
                .objects
                .get_component::<crate::model::npc::Npc>(npc)
                .unwrap()
                .script_value
        })
        .collect();
    spots.sort_unstable();
    spots
}

/// Three Kerrs at three different spots; a killed one holds its spot until
/// its respawn a minute later, which lands on a spot no live Kerr holds.
#[test]
fn kerr_keeps_three_on_distinct_spots() {
    let (mut world, _rx) = setup();
    // Spot 4 twice: the second draw is refused, then 9.
    world.force_rolls([3, 3, 8, 0]);
    quests::dispatch::notify_load(&mut world);
    assert_eq!(kerr_spots(&world), vec![1, 4, 9]);

    let first = world
        .npcs_with_id(22140)
        .iter()
        .copied()
        .find(|&n| {
            world
                .objects
                .get_component::<crate::model::npc::Npc>(&n)
                .unwrap()
                .script_value
                == 4
        })
        .unwrap();
    quests::notify_kill(&mut world, ME, first, 22140, false);
    let region = world
        .objects
        .get_component::<crate::model::components::space::RegionCell>(&first)
        .unwrap()
        .0;
    game_loop::npc::despawn_npc(&mut world, first, region);
    assert!(world.script_timers.has_shared("KERR_RESPAWN 3"));
    assert_eq!(kerr_spots(&world), vec![1, 9]);
    advance_world(&mut world, 700);
    assert!(!world.script_timers.has_shared("KERR_RESPAWN 3"));
    let spots = kerr_spots(&world);
    assert_eq!(spots.len(), 3);
    assert!(spots.contains(&1) && spots.contains(&9));
}

/// Ateld turns away a player outside a command channel.
#[test]
fn ateld_refuses_a_player_outside_a_channel() {
    let (mut world, mut rx) = setup();
    let ateld = spawn(&mut world, 31714);
    drain(&mut rx);
    quests::dispatch::process_quest_event(&mut world, 1, ME, ateld, "Ateld", "teleToBaium");
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .unwrap();
    assert!(!html.is_empty());
    let pos = world.objects.get_component::<Position>(&ME).unwrap();
    assert_eq!((pos.x, pos.y), (GIRAN.0, GIRAN.1));
}

/// Eva's Avatar: no water, no blessing; with it, a bystander gets the
/// day's level (Wednesday, 3) and the water is gone.
#[test]
fn evas_avatar_blesses_for_a_water() {
    const OTHER: i32 = 6602;
    let (mut world, mut rx) = setup();
    let _other_rx = ingame_player(&mut world, 2, OTHER, GIRAN.0 + 100, GIRAN.1, GIRAN.2);
    let eva = spawn(&mut world, 34455);
    world.forced_now_millis = Some(20_761 * 86_400_000);
    drain(&mut rx);
    quests::dispatch::process_quest_event(&mut world, 1, ME, eva, "EvasAvatar", "giveBuff");
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .unwrap();
    assert!(!html.is_empty());

    crate::game_loop::character::inventory::add_inventory_item(&mut world, ME, 100884, 1).unwrap();
    // The casts before the leaf roll may roll too; make every roll 99.
    world.force_rolls([99; 16]);
    quests::dispatch::process_quest_event(&mut world, 1, ME, eva, "EvasAvatar", "giveBuff");
    world.clear_forced_rolls();
    assert_eq!(
        crate::game_loop::character::inventory::count_of(&world, ME, 100884),
        0
    );
    let level = world.objects.get_component::<Buffs>(&OTHER).and_then(|b| {
        b.0.iter()
            .find(|e| e.skill_id == 48934)
            .map(|e| e.skill_level)
    });
    assert_eq!(level, Some(3));
    assert_eq!(
        crate::game_loop::character::inventory::count_of(&world, ME, 100886),
        0,
        "no leaf on a 99"
    );
}

/// The Hellbound messenger sends level 85 and up to the Ivory Tower.
#[test]
fn the_hellbound_messenger_wants_level_85() {
    let (mut world, mut rx) = setup();
    let messenger = spawn(&mut world, 34196);
    set_level(&mut world, 84);
    drain(&mut rx);
    quests::dispatch::process_quest_event(
        &mut world,
        1,
        ME,
        messenger,
        "HellboundMessenger",
        "teleport",
    );
    assert!(drain(&mut rx).iter().any(|p| decode_npc_html(p).is_some()));
    set_level(&mut world, 85);
    quests::dispatch::process_quest_event(
        &mut world,
        1,
        ME,
        messenger,
        "HellboundMessenger",
        "teleport",
    );
    let pos = world.objects.get_component::<Position>(&ME).unwrap();
    assert_eq!((pos.x, pos.y), (86722, 15389));
}

/// The citadel teleporters send anyone to a random spot.
#[test]
fn a_citadel_teleporter_picks_a_spot() {
    let (mut world, _rx) = setup();
    let device = spawn(&mut world, 34245);
    world.force_roll(10);
    quests::dispatch::process_quest_event(&mut world, 1, ME, device, "CitadelTeleport", "teleport");
    let pos = world.objects.get_component::<Position>(&ME).unwrap();
    assert_eq!((pos.x, pos.y), (16679, 244326));
}

const HELLBOUND_TP_1: (i32, i32, i32) = (82809, 14717, -3450);
const HELLBOUND_OUST_1: (i32, i32) = (6736, 251024);

fn move_to(world: &mut World, (x, y, z): (i32, i32, i32)) {
    set_position(world, ME, (x, y, z));
    zones::revalidate_zone(world, ME, true);
}

fn at_xy(world: &World) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&ME).unwrap();
    (p.x, p.y)
}

/// A teleport zone sends a player of its level to the oust point, and only
/// while it is enabled.
#[test]
fn an_open_hellbound_gate_sends_a_level_85_player_out() {
    let (mut world, _rx) = setup();
    set_level(&mut world, 85);
    zones::set_zone_enabled_by_name(&mut world, "hellbound_tp_1", false);
    move_to(&mut world, HELLBOUND_TP_1);
    assert_eq!(
        at_xy(&world),
        (HELLBOUND_TP_1.0, HELLBOUND_TP_1.1),
        "closed"
    );

    move_to(&mut world, GIRAN);
    zones::set_zone_enabled_by_name(&mut world, "hellbound_tp_1", true);
    move_to(&mut world, HELLBOUND_TP_1);
    assert_eq!(at_xy(&world), HELLBOUND_OUST_1);
}

/// Under the zone's `affectedLvlMin` the player stays, and is told why on
/// each revalidate.
#[test]
fn a_hellbound_gate_turns_back_a_low_level_player() {
    let (mut world, mut rx) = setup();
    set_level(&mut world, 84);
    zones::set_zone_enabled_by_name(&mut world, "hellbound_tp_1", true);
    drain(&mut rx);
    move_to(&mut world, HELLBOUND_TP_1);
    assert_eq!(at_xy(&world), (HELLBOUND_TP_1.0, HELLBOUND_TP_1.1));
    let banner = server_packets::ex_show_screen_message_sm(13768, 2, 10_000);
    assert_eq!(
        drain(&mut rx)
            .iter()
            .filter(|p| p[..] == banner[..])
            .count(),
        1
    );
    zones::revalidate_zone(&mut world, ME, true);
    assert_eq!(
        drain(&mut rx)
            .iter()
            .filter(|p| p[..] == banner[..])
            .count(),
        1
    );
}

/// Booted on a Saturday afternoon the gates open; on a Monday they close.
#[test]
fn ivory_tower_gates_follow_the_boot_day() {
    // 2026-11-07, a Saturday, 15:00 UTC.
    const SATURDAY_3PM: i64 = 1_794_009_600_000 + 15 * 3_600_000;
    let gate = |world: &World| {
        let idx = world
            .data
            .zone_data
            .zones
            .iter()
            .position(|z| z.name == "hellbound_tp_2")
            .unwrap();
        zones::zone_enabled(world, idx)
    };
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SATURDAY_3PM);
    quests::dispatch::notify_load(&mut world);
    assert!(gate(&world));

    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SATURDAY_3PM + 2 * 86_400_000);
    quests::dispatch::notify_load(&mut world);
    assert!(!gate(&world));
}

/// The dist's Normal-by-day / Flowers-by-night pair: entering Giran shows the
/// effect for the hour, a day/night flip resends it, and the square's water
/// zone stays off. Set night to Water and the zone comes on.
#[test]
fn giran_shows_its_day_and_night_effects() {
    const NIGHT: i64 = 0;
    const DAY: i64 = 720 * 10_000;
    let (mut world, mut rx) = setup();
    // The test config is Java's defaults (Normal / Normal); take the dist's.
    world.cfg.feature.giran_night_effect = 4;
    world.forced_now_millis = Some(NIGHT);
    quests::dispatch::notify_load(&mut world);
    let water = world
        .data
        .zone_data
        .zones
        .iter()
        .position(|z| z.name == "Giran Square Water Zone")
        .unwrap();
    assert!(!zones::zone_enabled(&world, water));

    move_to(&mut world, (0, 0, 0));
    drain(&mut rx);
    move_to(&mut world, GIRAN);
    let flowers = server_packets::ex_client_effect_info(0, 0, 4);
    assert!(drain(&mut rx).iter().any(|p| p[..] == flowers[..]));

    crate::scripts::giran_zone_effect::on_day_night_change(&mut world, false);
    let normal = server_packets::ex_client_effect_info(0, 0, 1);
    assert!(drain(&mut rx).iter().any(|p| p[..] == normal[..]));

    world.forced_now_millis = Some(DAY);
    world.cfg.feature.giran_night_effect = 5;
    crate::scripts::giran_zone_effect::on_day_night_change(&mut world, true);
    assert!(zones::zone_enabled(&world, water));
}

/// 2026-11-07, a Saturday, 00:00 UTC.
const SATURDAY: i64 = 1_794_009_600_000;
const HOUR: i64 = 3_600_000;

/// A second before the hour: the start timer is a few ticks out.
fn just_before(world: &mut World, hour: i64) {
    world.forced_now_millis = Some(SATURDAY + hour * HOUR - 1_000);
    quests::dispatch::notify_load(world);
    advance_world(world, 20);
}

/// Saturday 14:00: Satina comes out, the island zone hears about it, and
/// she leaves after an hour. The zone's circle doesn't reach her spots, so
/// the listener stands at its centre.
#[test]
fn satina_comes_out_on_saturday_for_an_hour() {
    let (mut world, mut rx) = setup();
    move_to(&mut world, (-12499, 282346, -2000));
    drain(&mut rx);
    just_before(&mut world, 14);
    assert_eq!(world.npcs_with_id(25934).len(), 1);
    let banner =
        server_packets::ex_show_screen_message("Raidboss: Vampire Queen Satina - Spawned", 2, 6000);
    assert!(drain(&mut rx).iter().any(|p| p[..] == banner[..]));
    assert!(world.script_timers.has_shared("SATINA_DELETE"));

    // The clock is pinned; move it on so the next start is next week's.
    world.forced_now_millis = Some(SATURDAY + 15 * HOUR);
    advance_world(&mut world, 36_050);
    assert_eq!(world.npcs_with_id(25934).len(), 0, "the hour is up");
    assert!(
        world.script_timers.has_shared("SATINA_START"),
        "next week armed"
    );
}

/// Java's static tasks: killing any NPC of Satina's id cancels the scripted
/// one's hour.
#[test]
fn killing_any_satina_cancels_the_hour() {
    let (mut world, _rx) = setup();
    just_before(&mut world, 14);
    let other = spawn(&mut world, 25934);
    quests::notify_kill(&mut world, ME, other, 25934, false);
    assert!(!world.script_timers.has_shared("SATINA_DELETE"));
    assert!(world.script_timers.has_shared("SATINA_START"));
}

/// Ryuminir at noon, without an announcement.
#[test]
fn ryuminir_comes_out_on_saturday_at_noon() {
    let (mut world, _rx) = setup();
    just_before(&mut world, 12);
    assert_eq!(world.npcs_with_id(25936).len(), 1);
    assert_eq!(world.npcs_with_id(25934).len(), 0);
}

/// Every kill reports the tally to the killer.
#[test]
fn a_fairy_kill_reports_the_tally() {
    let (mut world, mut rx) = setup();
    let fairy = spawn(&mut world, 22789);
    drain(&mut rx);
    quests::notify_kill(&mut world, ME, fairy, 22789, false);
    assert_eq!(world.fairy_invaded_lands.kill_counter, 1);
    assert!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .any(|t| t == "Killer count: 1 /500")
    );
}

/// The 500th kill in one of the drawn hours brings out both guardians for an
/// hour; outside the hours the tally keeps climbing.
#[test]
fn the_500th_fairy_kill_calls_the_guardians_in_their_hour() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SATURDAY + 9 * HOUR + 60_000);
    world.fairy_invaded_lands.spawn_hours = [3, 4, 5];
    world.fairy_invaded_lands.kill_counter = 499;
    let fairy = spawn(&mut world, 22789);
    quests::notify_kill(&mut world, ME, fairy, 22789, false);
    advance_world(&mut world, 20);
    assert_eq!(world.npcs_with_id(22800).len(), 0, "not their hour");
    assert_eq!(world.fairy_invaded_lands.kill_counter, 500);

    world.fairy_invaded_lands.spawn_hours = [3, 9, 5];
    quests::notify_kill(&mut world, ME, fairy, 22789, false);
    advance_world(&mut world, 20);
    assert_eq!(world.npcs_with_id(22800).len(), 1);
    assert_eq!(world.npcs_with_id(22802).len(), 1);
    assert_eq!(world.fairy_invaded_lands.kill_counter, 0);

    advance_world(&mut world, 36_050);
    assert_eq!(world.npcs_with_id(22800).len(), 0, "the hour is up");
    assert_eq!(world.npcs_with_id(22802).len(), 0);
    assert!(!world.fairy_invaded_lands.lycaria_spawned);
}

fn ground_count(world: &mut World, item_id: i32) -> usize {
    let mut n = 0;
    world
        .objects
        .for_each_mut::<&crate::model::components::commerce::GroundItem>(|g| {
            if g.item_id == item_id {
                n += 1;
            }
        });
    n
}

/// Gray Keltir (21981, level 1) is on the rock list: a roll of 4 or less
/// drops one, but only for a killer at most 9 levels above it.
#[test]
fn a_gray_keltir_can_drop_an_unidentified_rock() {
    let (mut world, _rx) = setup();
    set_level(&mut world, 10);
    let keltir = spawn(&mut world, 21981);
    world.force_roll(5);
    quests::notify_kill(&mut world, ME, keltir, 21981, false);
    assert_eq!(ground_count(&mut world, 49766), 0);
    world.force_roll(4);
    quests::notify_kill(&mut world, ME, keltir, 21981, false);
    assert_eq!(ground_count(&mut world, 49766), 1);

    set_level(&mut world, 11);
    world.force_roll(0);
    quests::notify_kill(&mut world, ME, keltir, 21981, false);
    assert_eq!(ground_count(&mut world, 49766), 1, "too high");
}

/// Elmoreden Lady comes in invulnerable and turns mortal when her last
/// escort dies. Her template's `Privates` is empty on this dist, so the
/// escort is attached by hand.
#[test]
fn elmoreden_turns_mortal_with_her_escort_gone() {
    let (mut world, _rx) = setup();
    let lady = spawn(&mut world, 20977);
    let invul = |world: &World| {
        world
            .objects
            .get_component::<crate::model::components::player::AdminFlags>(&lady)
            .is_some_and(|f| f.invul)
    };
    assert!(invul(&world));
    assert!(game_loop::npc::minions::add_minion(&mut world, lady, 20978));
    assert!(game_loop::npc::minions::add_minion(&mut world, lady, 20979));
    let pack = game_loop::npc::minions::live_pack(&world, lady);
    assert!(!pack.is_empty(), "she has an escort");
    for (i, &minion) in pack.iter().enumerate() {
        world
            .objects
            .get_component_mut::<crate::model::components::stats::Vitals>(&minion)
            .unwrap()
            .dead = true;
        let npc_id = game_loop::npc::npc_id_of(&world, minion).unwrap();
        quests::notify_kill(&mut world, ME, minion, npc_id, false);
        assert_eq!(invul(&world), i + 1 < pack.len());
    }
}

const FROST: &str = "Script FrostLordCastleZone ";

fn frost_bypass(world: &mut World, event: &str) {
    let cmd = format!("{FROST}{event}");
    handle_request_bypass_to_server(world, 1, &bypass_body(&cmd));
}

fn adena(world: &World) -> i64 {
    crate::game_loop::character::inventory::count_of(world, ME, 57)
}

/// Tuesday 21:30: Reggiesys (or Slicing at 7%) comes; his death calls a
/// Glakias and the pretorians; his despawn arms the next raid.
#[test]
fn reggiesys_comes_on_tuesday_and_calls_glakias() {
    const TUESDAY: i64 = 1_793_664_000_000;
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(TUESDAY + 21 * HOUR + 30 * 60_000 - 1_000);
    quests::dispatch::notify_load(&mut world);
    world.clear_forced_rolls();
    world.force_roll(50);
    advance_world(&mut world, 20);
    let boss = world.npcs_with_id(25942).to_vec();
    assert_eq!(boss.len(), 1);
    assert!(!world.script_timers.has_shared("FIRST_RAID_SPAWN"));

    quests::notify_kill(&mut world, ME, boss[0], 25942, false);
    let glakias = world.npcs_with_id(29136).len() + world.npcs_with_id(29137).len();
    assert_eq!(glakias, 1);
    assert!(template_npcs(&world, "glakias_mobs_pretorian") > 0);

    world.forced_now_millis = Some(TUESDAY + 23 * HOUR);
    game_loop::npc::despawn_npc_by_oid(&mut world, boss[0]);
    assert!(
        world.script_timers.has_shared("FIRST_RAID_SPAWN"),
        "next raid armed"
    );
}

/// The agent's passages cost adena, need the agent in range and his page
/// to offer them; the raid events can't be reached by a bypass.
#[test]
fn the_undercover_agent_sells_passages_from_his_page_only() {
    let (mut world, _rx) = setup();
    give_item(&mut world, ME, 0x7300_0001, 57, 150_000);
    let agent = spawn(&mut world, 34230);
    world.objects.add_components(&ME, LastFolkNpc(agent));

    frost_bypass(&mut world, "The_north_eastern_entrance");
    assert_eq!(adena(&world), 150_000, "not on this page");
    frost_bypass(&mut world, "FIRST_RAID_SPAWN");
    assert_eq!(
        world.npcs_with_id(25942).len() + world.npcs_with_id(25943).len(),
        0
    );

    frost_bypass(&mut world, "Crossroad");
    assert_eq!(adena(&world), 50_000, "paid once");
    assert_eq!(at_xy(&world), (145598, 144091));

    // Out of range now: nothing happens.
    frost_bypass(&mut world, "Northern_Secret_Passage");
    assert_eq!(adena(&world), 50_000);
}

/// Short of adena: refused, and (as in Java) both routes say so.
#[test]
fn a_short_purse_is_refused_twice() {
    let (mut world, mut rx) = setup();
    let agent = spawn(&mut world, 34230);
    world.objects.add_components(&ME, LastFolkNpc(agent));
    drain(&mut rx);
    frost_bypass(&mut world, "Crossroad");
    assert_eq!(at_xy(&world), (GIRAN.0, GIRAN.1));
    let refusals = drain(&mut rx)
        .iter()
        .filter(|p| {
            p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && i16::from_le_bytes([p[1], p[2]])
                    == server_packets::sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION
        })
        .count();
    assert_eq!(refusals, 2);
}

// E12.4b5: the Dwelling of Spirits residences.

use crate::game_loop::space::instances;
use crate::model::components::stats::Vitals;

/// A Dwelling of Spirits instance (template 214) with the player inside at
/// `at`, and `boss` spawned there.
fn residence(world: &mut World, boss: i32, at: (i32, i32, i32)) -> (i32, i32) {
    let id = instances::create_from_template(world, 214, ME).expect("template 214");
    instances::enter_at(world, ME, id, Some(at));
    let npc = instances::spawn_npc(world, id, boss, at.0, at.1, at.2, 0).expect("boss");
    (id, npc)
}

fn set_hp_ratio(world: &mut World, npc: i32, ratio: f64) {
    let v = world.objects.get_component_mut::<Vitals>(&npc).unwrap();
    v.cur_hp = f64::from(v.max_hp) * ratio;
}

fn casting(world: &World, oid: i32) -> Option<(i32, i32)> {
    world
        .objects
        .get_component::<crate::model::components::combat::Casting>(&oid)
        .map(|c| (c.0.skill_id, c.0.skill_level))
}

fn kill(world: &mut World, npc: i32) {
    world
        .objects
        .get_component_mut::<Vitals>(&npc)
        .unwrap()
        .dead = true;
    let npc_id = game_loop::npc::npc_id_of(world, npc).unwrap();
    quests::notify_kill(world, ME, npc, npc_id, false);
}

fn alive_in(world: &World, instance: i32, npc_id: i32) -> Vec<i32> {
    world
        .instances
        .get(instance)
        .map(|i| {
            i.npcs
                .iter()
                .copied()
                .filter(|&oid| game_loop::npc::npc_id_of(world, oid) == Some(npc_id))
                .filter(|&oid| !game_loop::helpers::is_dead(world, oid))
                .collect()
        })
        .unwrap_or_default()
}

fn admin_flags(world: &World, oid: i32) -> crate::model::components::player::AdminFlags {
    world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&oid)
        .copied()
        .unwrap_or_default()
}

/// A hit leaving Ignis at 60% casts Fire Rage level 2 a second later; under
/// 10% it is level 10, never 7-9.
#[test]
fn ignis_answers_a_hit_with_the_band_s_fire_rage() {
    let (mut world, _rx) = setup();
    let ignis = spawn(&mut world, 29105);
    set_hp_ratio(&mut world, ignis, 0.6);
    quests::notify_attack(&mut world, ME, ignis, 29105, None, false);
    assert_eq!(casting(&world, ignis), None, "a second later");
    advance_world(&mut world, 11);
    assert_eq!(casting(&world, ignis), Some((50050, 2)));

    let ignis = spawn(&mut world, 29105);
    set_hp_ratio(&mut world, ignis, 0.05);
    quests::notify_attack(&mut world, ME, ignis, 29105, None, false);
    advance_world(&mut world, 11);
    assert_eq!(casting(&world, ignis), Some((50050, 10)));
}

/// Five minutes in, Nebula calls 4-6 Water Slimes; a slime kill can step the
/// killer's Aqua Rage down a level.
#[test]
fn nebula_calls_slimes_and_a_slime_kill_eases_aqua_rage() {
    let (mut world, _rx) = setup();
    let (id, _nebula) = residence(&mut world, 29106, (222149, 168087, -15485));
    advance_world(&mut world, 2990);
    assert!(alive_in(&world, id, 29111).is_empty());
    advance_world(&mut world, 20);
    let slimes = alive_in(&world, id, 29111);
    assert!((4..=6).contains(&slimes.len()), "{} slimes", slimes.len());

    let rage = |world: &World| {
        world.objects.get_component::<Buffs>(&ME).and_then(|b| {
            b.0.iter()
                .find(|e| e.skill_id == 50036)
                .map(|e| e.skill_level)
        })
    };
    let skill = world.data.skill_data.get(50036, 2).cloned().unwrap();
    game_loop::skills::effects::apply_skill_effects(&mut world, ME, ME, &skill);
    assert_eq!(rage(&world), Some(2));
    world.force_roll(0);
    kill(&mut world, slimes[0]);
    assert_eq!(rage(&world), Some(2), "the coin said no");
    world.force_roll(1);
    kill(&mut world, slimes[1]);
    assert_eq!(rage(&world), Some(1));
    world.force_roll(1);
    kill(&mut world, slimes[2]);
    assert_eq!(rage(&world), None);
}

/// Procella calls a Storm every minute from 5 s in, hides behind his three
/// Guardians from the first round on, and shows again a second after the
/// last of them dies.
#[test]
fn procella_hides_behind_his_guardians() {
    let (mut world, _rx) = setup();
    let (id, procella) = residence(&mut world, 29107, (212884, 178847, -15485));
    advance_world(&mut world, 60);
    assert_eq!(alive_in(&world, id, 29115).len(), 1);
    // Rounds land at 285-315 s; at 320 s the hide has run too.
    advance_world(&mut world, 3140);
    assert_eq!(
        alive_in(&world, id, 29115).len(),
        6,
        "5 s, then every minute"
    );
    let guardians: Vec<i32> = [29112, 29113, 29114]
        .iter()
        .flat_map(|&g| alive_in(&world, id, g))
        .collect();
    assert_eq!(guardians.len(), 3);
    assert!(admin_flags(&world, procella).hidden);
    for g in guardians {
        kill(&mut world, g);
    }
    assert!(admin_flags(&world, procella).hidden, "a second later");
    advance_world(&mut world, 11);
    assert!(!admin_flags(&world, procella).hidden);
}

/// Under 75% Petram calls 4 Fragments behind a barrier that falls when they
/// die; a hit from there to 5% skips stage 2's call and brings stage 3's 12
/// Pieces, whose barrier falls with 6 still standing, and those 6 go.
#[test]
fn petram_shields_himself_with_each_stage_s_minions() {
    let (mut world, _rx) = setup();
    let (id, petram) = residence(&mut world, 29108, (222081, 190538, -15485));
    set_hp_ratio(&mut world, petram, 0.7);
    quests::notify_attack(&mut world, ME, petram, 29108, None, false);
    advance_world(&mut world, 2);
    let fragments = alive_in(&world, id, 29117);
    assert_eq!(fragments.len(), 4);
    assert!(admin_flags(&world, petram).invul);
    for f in fragments {
        kill(&mut world, f);
    }
    advance_world(&mut world, 6);
    assert!(!admin_flags(&world, petram).invul);

    set_hp_ratio(&mut world, petram, 0.05);
    quests::notify_attack(&mut world, ME, petram, 29108, None, false);
    advance_world(&mut world, 2);
    assert!(alive_in(&world, id, 29117).is_empty(), "no stage-2 call");
    let pieces = alive_in(&world, id, 29116);
    assert_eq!(pieces.len(), 12);
    assert!(admin_flags(&world, petram).invul);
    for &p in &pieces[..5] {
        kill(&mut world, p);
    }
    advance_world(&mut world, 6);
    assert!(admin_flags(&world, petram).invul, "7 still standing");
    kill(&mut world, pieces[5]);
    advance_world(&mut world, 6);
    assert!(!admin_flags(&world, petram).invul);
    assert!(alive_in(&world, id, 29116).is_empty(), "the rest removed");
}

// E12.4b6: Radin in the Garden of Authority.

/// Inside `fg_authority_thz`, by Radin's spot.
const GARDEN: (i32, i32, i32) = (-50500, 83300, -5133);

/// 23:00: Radin comes with the banner and the cubes, a cube sends a player
/// to the exit point, and her killer gets a scroll; after that the cubes are
/// off and Phon stands (off the map) for five minutes.
#[test]
fn radin_comes_at_23_and_her_killer_gets_a_scroll() {
    let (mut world, mut rx) = setup();
    // The garden is a timed hunting zone; a GM may stand in it without a
    // session.
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .access_level = 100;
    move_to(&mut world, GARDEN);
    assert_eq!(at_xy(&world), (GARDEN.0, GARDEN.1));
    drain(&mut rx);
    just_before(&mut world, 23);
    let radin = world.npcs_with_id(25984).to_vec();
    assert_eq!(radin.len(), 1);
    let sent = drain(&mut rx);
    let banner =
        server_packets::ex_show_screen_message_npc_string_effect(1_805_082, 2, 17_000, true, &[]);
    assert!(sent.iter().any(|p| p[..] == banner[..]));
    let cube_on = crate::network::enter_world::event_trigger(18202104, true);
    assert!(sent.iter().any(|p| p[..] == cube_on[..]));

    move_to(&mut world, (-57019, 76458, -4100));
    assert_eq!(at_xy(&world), (-51348, 83629), "a cube sends you out");

    world.clear_forced_rolls();
    world.force_roll(10);
    quests::notify_kill(&mut world, ME, radin[0], 25984, false);
    assert_eq!(
        crate::game_loop::character::inventory::count_of(&world, ME, 729),
        1
    );
    assert_eq!(world.npcs_with_id(34405).len(), 1);
    move_to(&mut world, (-60599, 76600, -2000));
    assert_eq!(at_xy(&world), (-60599, 76600), "the cubes are off");
}

/// Left alive, Radin goes after the hour and the next day's start stays
/// armed.
#[test]
fn radin_leaves_after_an_hour() {
    let (mut world, _rx) = setup();
    just_before(&mut world, 23);
    assert_eq!(world.npcs_with_id(25984).len(), 1);
    advance_world(&mut world, 36_050);
    assert_eq!(world.npcs_with_id(25984).len(), 0);
    assert!(world.script_timers.has_shared("START"));
    assert!(!world.garden_of_authority.in_progress);
}

// E12.4b7: the Lands of Shadow's Mother Trees.

/// Sapling 1's spot.
const SAPLING_1: (i32, i32, i32) = (13106, 49873, -12816);

/// The game loop's effect-zone sweep, which `advance_world` does not run.
fn effect_sweeps(world: &mut World, n: u64) {
    for _ in 0..n {
        world.tick += game_loop::space::effect_zones::SWEEP_PERIOD;
        game_loop::space::effect_zones::effect_zone_tick(world);
    }
}

fn shadow_kills(world: &mut World, n: usize) {
    for _ in 0..n {
        let mob = spawn(world, 22913);
        quests::notify_kill(world, ME, mob, 22913, false);
    }
}

/// Only a High Elf's kills count. The 50th brings the Mother Tree and its
/// light a second later; half an hour on, the Sapling is back, the light
/// is off and the count is reset.
#[test]
fn fifty_high_elf_kills_bring_the_mother_tree() {
    let (mut world, _rx) = setup();
    move_to(&mut world, SAPLING_1);
    shadow_kills(&mut world, 60);
    assert_eq!(world.lands_of_shadow.kill_counters[0], 0, "not a High Elf");

    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .class_id = 236;
    shadow_kills(&mut world, 49);
    assert!(!world.script_timers.has_shared("spawn1"));
    shadow_kills(&mut world, 2);
    assert_eq!(world.lands_of_shadow.kill_counters[0], 51);
    assert!(world.script_timers.has_shared("spawn1"));
    advance_world(&mut world, 11);
    assert_eq!(template_npcs(&world, "MotherTree1"), 1);
    assert_eq!(template_npcs(&world, "Sapling1"), 0);
    // As in Java, a player standing still is not counted into the zone it
    // turned on around them until their zones are next revalidated.
    effect_sweeps(&mut world, 10);
    assert_eq!(has_buff(&world, 48914), 0);
    move_to(&mut world, (SAPLING_1.0 + 10, SAPLING_1.1, SAPLING_1.2));
    // `initialDelay` is 1 s but the first fire waits for the 6 s `reuse`.
    effect_sweeps(&mut world, 7);
    assert_eq!(has_buff(&world, 48914), 1, "Mother Tree's Light");
    shadow_kills(&mut world, 5);
    assert_eq!(world.lands_of_shadow.kill_counters[0], 51, "not while lit");

    advance_world(&mut world, 18_000);
    assert_eq!(template_npcs(&world, "MotherTree1"), 0);
    assert_eq!(template_npcs(&world, "Sapling1"), 1);
    assert_eq!(world.lands_of_shadow.kill_counters[0], 0);
    shadow_kills(&mut world, 1);
    assert_eq!(world.lands_of_shadow.kill_counters[0], 1);
}

// E12.4b8: the Seven Signs dungeons.

fn seven_signs_bypass(world: &mut World, event: &str) {
    let cmd = format!("Script SevenSignsDungeons {event}");
    handle_request_bypass_to_server(world, 1, &bypass_body(&cmd));
}

/// 21:55 announces; 22:00 opens the catacombs, offers the teleport and lets
/// the entrance Ziggurat in; the offer's "yes" casts the teleport; midnight
/// closes everything and sets the next day.
#[test]
fn the_catacombs_open_at_22_for_two_hours() {
    use crate::network::server_packets as sp;
    let (mut world, mut rx) = setup();
    drain(&mut rx);
    world.forced_now_millis = Some(SATURDAY + 21 * HOUR + 55 * 60_000 - 1_000);
    quests::dispatch::notify_load(&mut world);
    advance_world(&mut world, 20);
    for id in 31075..=31080 {
        assert_eq!(world.npcs_with_id(id).len(), 1, "Ziggurat {id}");
    }
    let sent = drain(&mut rx);
    let hud_on = sp::ex_popup_event_hud(sp::POPUP_EVENT_HUD_CATACOMBS, true);
    assert!(sent.iter().any(|p| p[..] == hud_on[..]));
    assert!(!world.seven_signs_dungeons.active);
    assert_eq!(template_npcs(&world, "CatacombOfTheWitch"), 0);

    // The entrance Ziggurat refuses while closed.
    let ziggurat = world.npcs_with_id(31079)[0];
    move_to(&mut world, (140082, 79680, -5424));
    world.objects.add_components(&ME, LastFolkNpc(ziggurat));
    seven_signs_bypass(&mut world, "ENTER");
    assert_eq!(at_xy(&world), (140082, 79680));

    advance_world(&mut world, 3_000);
    assert!(world.seven_signs_dungeons.active);
    assert!(template_npcs(&world, "CatacombOfTheWitch") > 0);
    let offer = sp::confirm_dlg_with(
        sp::S1_3_MESSAGE_ID,
        &[sp::SmParam::Text(
            "Seven Signs Dungeons are open. Teleport to the Catacombs?".into(),
        )],
        60_000,
        0,
    );
    assert!(drain(&mut rx).iter().any(|p| p[..] == offer[..]));

    seven_signs_bypass(&mut world, "ENTER");
    assert_eq!(at_xy(&world), (140613, 79692), "in");

    on_packet(
        &mut world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(sp::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
    let state = world
        .objects
        .get_component::<crate::model::components::player::TeleportState>(&ME)
        .copied()
        .unwrap_or_default();
    assert_eq!(state.location, Some((139938, 79727, -5424)));
    assert!(
        world.seven_signs_dungeons.offers.is_empty(),
        "answered once"
    );

    // The clock is pinned; move it on so the next 21:55 is tomorrow's.
    world.forced_now_millis = Some(SATURDAY + 24 * HOUR);
    advance_world(&mut world, 72_000);
    assert!(!world.seven_signs_dungeons.active);
    assert_eq!(template_npcs(&world, "CatacombOfTheWitch"), 0);
    let hud_off = sp::ex_popup_event_hud(sp::POPUP_EVENT_HUD_CATACOMBS, false);
    assert!(drain(&mut rx).iter().any(|p| p[..] == hud_off[..]));
    assert!(world.script_timers.has_shared("ANNOUNCE"));
}

// E12.4b9: Aztacan's ritual.

const AZTACAN: i32 = 29228;
const DEFENSIVE_TOTEM: i32 = 18966;
const TRAZENTA: i32 = 18970;
/// `TIME_TILL_THE_RITUAL_END`.
const NS_TIME_TILL_END: i32 = 1_805_140;
/// `TRAZENTA`.
const NS_TRAZENTA: i32 = 1_805_135;

fn locked(world: &World, oid: i32) -> bool {
    let f = admin_flags(world, oid);
    let rooted = world
        .objects
        .has_component::<crate::model::components::combat::Immobilized>(&oid);
    assert_eq!((f.invul, f.untargetable), (rooted, rooted));
    rooted
}

/// At 06:00 Aztacan comes, locked, with four locked totems and the four
/// keepers. A keeper's death unlocks its totem; four totems down unlock him;
/// his death ends the ritual and the `Before_Mobs` return 20 seconds later.
#[test]
fn aztacan_opens_after_his_four_totems() {
    use crate::network::server_packets as sp;
    let (mut world, mut rx) = setup();
    // The temple is a timed hunting zone; a GM may stand in it without a
    // session.
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .access_level = 100;
    move_to(&mut world, (16793, 215771, -15150));
    assert_eq!(at_xy(&world), (16793, 215771));
    world.forced_now_millis = Some(SATURDAY + 6 * HOUR - 1_000);
    quests::dispatch::notify_load(&mut world);
    // The clock is pinned: put it on the hour, so the next ritual is 12:00's.
    world.forced_now_millis = Some(SATURDAY + 6 * HOUR);
    advance_world(&mut world, 20);

    let boss = world.npcs_with_id(AZTACAN).to_vec();
    assert_eq!(boss.len(), 1);
    let boss = boss[0];
    assert!(locked(&world, boss));
    let totems = world.npcs_with_id(DEFENSIVE_TOTEM).to_vec();
    assert_eq!(totems.len(), 4);
    assert!(totems.iter().all(|&t| locked(&world, t)));
    assert_eq!(template_npcs(&world, "boss_guardianmobs"), 4);
    assert_eq!(template_npcs(&world, "Before_Mobs"), 0);

    // The countdown, six seconds after he appears; the clock is pinned.
    drain(&mut rx);
    advance_world(&mut world, 60);
    let countdown = sp::ex_send_ui_event(ME, false, false, 3600, 0, NS_TIME_TILL_END);
    assert!(drain(&mut rx).iter().any(|p| p[..] == countdown[..]));

    let keeper = world.npcs_with_id(TRAZENTA)[0];
    kill(&mut world, keeper);
    let trazenta_totem = totems
        .iter()
        .copied()
        .find(|t| {
            world
                .objects
                .get_component::<crate::model::npc::Npc>(t)
                .is_some_and(|n| n.title_string == Some(NS_TRAZENTA))
        })
        .unwrap();
    assert!(!locked(&world, trazenta_totem));
    assert_eq!(totems.iter().filter(|&&t| locked(&world, t)).count(), 3);

    for &totem in &totems[..3] {
        kill(&mut world, totem);
    }
    assert!(locked(&world, boss), "three are not enough");
    kill(&mut world, totems[3]);
    assert!(!locked(&world, boss));
    assert_eq!(world.aztacan.totem_defeat_count, 0);

    kill(&mut world, boss);
    assert!(!world.aztacan.in_progress);
    assert_eq!(template_npcs(&world, "boss_guardianmobs"), 0);
    assert!(world.npcs_with_id(AZTACAN).is_empty());
    assert!(!world.script_timers.has_shared("DESPAWN"));
    advance_world(&mut world, 210);
    assert!(template_npcs(&world, "Before_Mobs") > 0);
    assert!(world.script_timers.has_shared("RAID"));
}

/// Unkilled, the ritual ends with the hour, and the totems killed in it
/// still count towards the next one (Java's).
#[test]
fn a_timed_out_ritual_leaves_its_totem_count() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SATURDAY + 12 * HOUR - 1_000);
    quests::dispatch::notify_load(&mut world);
    world.forced_now_millis = Some(SATURDAY + 12 * HOUR);
    advance_world(&mut world, 20);
    let totems = world.npcs_with_id(DEFENSIVE_TOTEM).to_vec();
    kill(&mut world, totems[0]);
    kill(&mut world, totems[1]);
    advance_world(&mut world, 36_010);
    assert!(!world.aztacan.in_progress);
    assert!(world.npcs_with_id(AZTACAN).is_empty());
    assert_eq!(world.aztacan.totem_defeat_count, 2);
}

fn aztacan_bypass(world: &mut World, event: &str) {
    let cmd = format!("Script AztacanArea {event}");
    handle_request_bypass_to_server(world, 1, &bypass_body(&cmd));
}

/// Siben's gates cost 100 000 adena; her shop opens buy list 3441401.
#[test]
fn siben_sells_the_gates_and_opens_her_shop() {
    use crate::network::server_packets as sp;
    let (mut world, mut rx) = setup();
    give_item(&mut world, ME, 0x7300_0001, 57, 150_000);
    let siben = spawn(&mut world, 34414);
    world.objects.add_components(&ME, LastFolkNpc(siben));
    drain(&mut rx);
    aztacan_bypass(&mut world, "Mineral_shop");
    assert!(drain(&mut rx).iter().any(|p| p[0] == sp::opcodes::EX
        && i16::from_le_bytes([p[1], p[2]]) == crate::network::trade::EX_BUY_SELL_LIST));

    aztacan_bypass(&mut world, "The_Midway_Gate");
    assert_eq!(adena(&world), 50_000);
    assert_eq!(at_xy(&world), (16794, 218468));
}

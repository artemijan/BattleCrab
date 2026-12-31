//! Kartia's Labyrinth from end to end, alone and with a party, its helpers,
//! the Researcher's dailies (494–499) and Penny's missions (564, 570).

use super::penny_missions_tests::PENNY;
use super::*;
use crate::game_loop::quests;
use crate::game_loop::space::instances;
use crate::game_loop::testutils::story::{
    MATE, PLAYER, complete, guild_points, kill, mate_on, new_day, npc_here, open_chat, ti_world,
};
use data::model::components::player::AdminFlags;
use data::model::components::social::Quests;

const RESEARCHER: i32 = 33647;
const LABYRINTH: &str = "KartiasLabyrinth";
const HELPERS: &str = "KartiaHelpers";
const Q494: &str = "Q00494_IncarnationOfGreedZellakaGroup";
const Q497: &str = "Q00497_IncarnationOfGreedZellakaSolo";
const Q498: &str = "Q00498_IncarnationOfJealousyPellineSolo";
const Q564: &str = "Q00564_BasicMissionKartiasLabyrinthSolo";
const Q570: &str = "Q00570_SpecialMissionKartiasLabyrinthParty";

const GUARD: i32 = 19220;
const WATCHMAN: i32 = 19222;
const MIRROR: i32 = 33798;
const PRISONER: i32 = 33641;
const TROOP: i32 = 33642;
const ZELLAKA: i32 = 19253;
const ADOLPH: i32 = 33609;
const ELISE: i32 = 33617;
/// Where room 3 is entered.
const ROOM_3: (i32, i32, i32) = (-111618, 18200, -10319);
const DOORS: [i32; 3] = [16180031, 16180032, 16180033];

/// One who only cannot die: an invulnerable one is struck off a mob's
/// hate list when it weighs its targets (`Attackable.getHating`).
fn set_undying(world: &mut World, oid: i32) {
    let flags = AdminFlags {
        undying: true,
        ..Default::default()
    };
    world.objects.add_components(&oid, flags);
}

fn flags(world: &World, oid: i32) -> (bool, bool) {
    let f = world.comp::<AdminFlags>(oid);
    (f.untargetable, f.invul)
}

/// Every living monster of the labyrinth's own ids, dead by no one's hand.
fn clear(world: &mut World, id: i32) {
    for npc_id in 19220..=19237 {
        for oid in alive(world, id, npc_id) {
            slay(world, PLAYER, oid);
        }
    }
}

fn monsters(world: &World, id: i32) -> usize {
    (19220..=19237).map(|n| alive(world, id, n).len()).sum()
}

/// Whether it is on a route.
fn walks(world: &World, oid: i32) -> bool {
    world
        .objects
        .has_component::<game_loop::npc::walkers::WalkState>(&oid)
}

fn param(world: &World, id: i32, key: &str) -> i64 {
    world.instances.get_var(id, key)
}

fn place(world: &mut World, oid: i32, (x, y, z): (i32, i32, i32)) {
    game_loop::death::teleport_player(world, oid, x, y, z);
    if let Some(client) = game_loop::helpers::client_for_player(world, oid) {
        game_loop::death::handle_appearing(world, client);
    }
}

fn set_hp_fraction(world: &mut World, oid: i32, fraction: f64) {
    let v = world.vitals_mut(oid);
    v.cur_hp = f64::from(v.max_hp) * fraction;
}

/// Into the level 85 labyrinth alone, with `messenger` sent away.
fn enter_solo(messenger: &str) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx) = ti_world(85);
    world.cfg.general.instance_finish_time_min = 5;
    set_undying(&mut world, PLAYER);
    let researcher = npc_here(&mut world, RESEARCHER);
    talk(&mut world, researcher, Q497);
    event(&mut world, researcher, Q497, "33647-03.htm");
    open_chat(&mut world, researcher);
    event(&mut world, researcher, LABYRINTH, "request_zellaka_solo");
    let id = instances::instance_of_for_test(&world, PLAYER);
    assert_ne!(id, 0, "inside");
    let adolph = alive(&world, id, 33608)[0];
    place(&mut world, PLAYER, (-107700, 22037, -10962));
    event(&mut world, adolph, LABYRINTH, messenger);
    (world, rx, id)
}

/// The waves of room 1, each cleared as it comes, until `room` is next.
fn clear_room_1(world: &mut World, id: i32, room: i64) -> usize {
    let mut killed = 0;
    for _ in 0..400 {
        if param(world, id, "ROOM") >= room {
            return killed;
        }
        killed += monsters(world, id);
        clear(world, id);
        pass_with_sweeps(world, 1);
    }
    panic!("room 1 never ends");
}

/// The whole of it alone. F214: it can be finished.
#[test]
fn solo_labyrinth() {
    let (mut world, mut rx, id) = enter_solo("sendHayuk");
    assert!(door_open(&world, id, DOORS[0]));
    assert!(alive(&world, id, 33613).is_empty(), "Hayuk is off");
    assert_eq!(alive(&world, id, 33618).len(), 0);
    let zellaka = alive(&world, id, ZELLAKA)[0];
    assert_eq!(flags(&world, zellaka), (true, true));
    assert_eq!(alive(&world, id, PRISONER).len(), 10);
    pass_with_sweeps(&mut world, 3);
    assert!(!door_open(&world, id, DOORS[0]));
    assert_eq!(alive(&world, id, 33618).len(), 3, "Eliyah's spirits");
    let guards = alive(&world, id, GUARD);
    assert_eq!(guards.len(), 7);
    assert!(guards.iter().all(|&g| flags(&world, g) == (true, true)));

    // Seventy-four in the three stages.
    let killed = clear_room_1(&mut world, id, 2);
    assert_eq!(killed, 7 + 8 + 8 + 10 * 5 + 5);
    let mirror = alive(&world, id, MIRROR)[0];
    assert!(!door_open(&world, id, DOORS[1]), "the mirror first");
    let survivors = param(&world, id, "SURVIVOR_COUNT");
    assert!(survivors > 0);
    pass_with_sweeps(&mut world, 20);
    assert_eq!(param(&world, id, "ROOM"), 2, "no stale timer goes on");

    drain(&mut rx);
    set_hp_fraction(&mut world, mirror, 0.05);
    let hit = combat::DamageHit::default();
    combat::npc_receive_damage(&mut world, mirror, PLAYER, 1e6, hit);
    quests::dispatch::notify_attack(&mut world, PLAYER, mirror, MIRROR, None, false, 1.0);
    assert!(!game_loop::helpers::is_dead(&world, mirror), "undying");
    assert!(door_open(&world, id, DOORS[1]));
    pass_with_sweeps(&mut world, 6);
    assert!(alive(&world, id, MIRROR).is_empty());
    assert_eq!(param(&world, id, "ROOM"), 3);

    // Room 2: the door closes 20 seconds after the first comes in, and the
    // Watchman opens the next.
    let others = monsters(&world, id);
    assert_eq!(others, 21);
    place(&mut world, PLAYER, (-111614, 20300, -10462));
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12020);
    pass_with_sweeps(&mut world, 21);
    assert!(!door_open(&world, id, DOORS[1]));
    assert!(!door_open(&world, id, DOORS[2]));
    let watchman = alive(&world, id, WATCHMAN)[0];
    slay(&mut world, PLAYER, watchman);
    assert!(door_open(&world, id, DOORS[2]));

    // Room 3: the rest of room 2 dies behind the door; three stages.
    place(&mut world, PLAYER, ROOM_3);
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12021);
    pass_with_sweeps(&mut world, 10);
    assert!(!door_open(&world, id, DOORS[2]));
    assert!(monsters(&world, id) <= 16);
    pass_with_sweeps(&mut world, 2);
    assert_eq!(alive(&world, id, TROOP).len() as i64, survivors);
    assert_eq!(flags(&world, zellaka), (true, true));
    pass_with_sweeps(&mut world, 75);
    assert_eq!(flags(&world, zellaka), (false, false), "awake");

    // Adolph's blow is as good as the player's.
    let adolph = alive(&world, id, ADOLPH)[0];
    let exp = world.player(PLAYER).exp;
    slay(&mut world, adolph, zellaka);
    assert_eq!(quest_cond(&world, PLAYER, Q497), Some(2));
    let gained = world.player(PLAYER).exp - exp;
    assert!((480_000_000..488_055_934).contains(&gained), "{gained}");
    assert!(instances::instance_time(&mut world, PLAYER, 205).is_some());
    pass_with_sweeps(&mut world, 301);
    assert!(world.instances.get(id).is_none());
}

/// A monster is nobody's to hit until it sees somebody; then it attacks.
/// Its way leads to the prisoners' steps and along one of the routes.
#[test]
fn monsters_wake_on_sight() {
    let (mut world, _rx, id) = enter_solo("sendElise");
    place(&mut world, PLAYER, (-107700, 22037, -10962));
    pass_with_sweeps(&mut world, 3);
    let guard = alive(&world, id, GUARD)[0];
    // Nobody near: out of the way.
    place(&mut world, PLAYER, (-107700, 22037, -10962));
    for helper in [ADOLPH, 33611, 33613, 33615, 33618] {
        for oid in alive(&world, id, helper) {
            game_loop::npc::death::despawn_npc_by_oid(&mut world, oid);
        }
    }
    let mut walked = false;
    for _ in 0..40 {
        pass_with_sweeps(&mut world, 1);
        walked |= walks(&world, guard);
    }
    assert!(walked, "on its route");
    assert_eq!(flags(&world, guard), (true, true));
    let at = world.position(guard);
    assert!((at.x + 109_480).abs() < 400, "the route's end: {}", at.x);
    let at = (at.x + 200, at.y, at.z);
    place(&mut world, PLAYER, at);
    pass_with_sweeps(&mut world, 2);
    assert_eq!(flags(&world, guard), (false, false));
    assert!(!walks(&world, guard));
    let hate = world.comp::<model::npc::AggroList>(guard);
    assert!(hate.0.contains_key(&PLAYER));
}

/// The Life Plunderer leaves after three minutes, and room 2 opens.
#[test]
fn the_mirror_leaves() {
    let (mut world, _rx, id) = enter_solo("sendBarton");
    pass_with_sweeps(&mut world, 3);
    clear_room_1(&mut world, id, 2);
    pass_with_sweeps(&mut world, 175);
    assert_eq!(alive(&world, id, MIRROR).len(), 1);
    pass_with_sweeps(&mut world, 8);
    assert!(alive(&world, id, MIRROR).is_empty());
    assert!(door_open(&world, id, DOORS[1]));
    assert_eq!(param(&world, id, "ROOM"), 3);
}

/// Adolph and the others fight and keep up; Elise heals; without Adolph it
/// is over.
#[test]
fn helpers() {
    let (mut world, _rx, id) = enter_solo("sendHayuk");
    pass_with_sweeps(&mut world, 3);
    let adolph = alive(&world, id, ADOLPH)[0];
    let barton = alive(&world, id, 33611)[0];
    let spirit = alive(&world, id, 33618)[0];
    // One guard, next to Adolph.
    clear(&mut world, id);
    let at = *world.position(adolph);
    let guard = instances::spawn_npc(&mut world, id, GUARD, at.x + 100, at.y, at.z, 0).unwrap();
    // It must outlast the twelve seconds: undying, as a raised max HP would
    // be put back by the next stat refresh.
    set_undying(&mut world, guard);
    let mut fought = [false; 3];
    for _ in 0..12 {
        pass_with_sweeps(&mut world, 1);
        for (i, oid) in [adolph, barton, spirit].into_iter().enumerate() {
            fought[i] |= prey(&world, oid).is_some();
        }
    }
    assert_eq!(fought, [true; 3]);
    assert!(world.vitals(guard).cur_hp < f64::from(world.vitals(guard).max_hp));

    // Two in need: a fifth of their HP each.
    clear(&mut world, id);
    for oid in [adolph, barton] {
        set_hp_fraction(&mut world, oid, 0.5);
    }
    pass_with_sweeps(&mut world, 4);
    assert!(health(&world, adolph) >= 0.69, "{}", health(&world, adolph));
    assert!(health(&world, barton) >= 0.69);

    // Far from the player: Adolph first, then the rest.
    place(&mut world, PLAYER, (-111550, 22036, -10580));
    pass_with_sweeps(&mut world, 8);
    for oid in [adolph, barton, spirit] {
        let p = world.position(oid);
        assert!((p.x + 111_550).abs() < 700, "{}", p.x);
    }

    // Eliyah's spirits go with him.
    let eliyah = alive(&world, id, 33615)[0];
    slay(&mut world, spirit, eliyah);
    assert!(alive(&world, id, 33618).is_empty());
    slay(&mut world, spirit, adolph);
    assert!(world.instances.get(id).is_none());
    assert_eq!(instances::instance_of_for_test(&world, PLAYER), 0);
}

/// The boss calls three guards and three watchmen at 75, 50 and 25%.
#[test]
fn the_boss_calls_for_help() {
    let (mut world, _rx, id) = enter_solo("sendHayuk");
    let zellaka = alive(&world, id, ZELLAKA)[0];
    for (fraction, called) in [
        (0.9, 0),
        (0.7, 6),
        (0.6, 6),
        (0.45, 12),
        (0.2, 18),
        (0.1, 18),
    ] {
        set_hp_fraction(&mut world, zellaka, fraction);
        hit(&mut world, PLAYER, zellaka);
        assert_eq!(monsters(&world, id), called, "{fraction}");
        assert_eq!(alive(&world, id, GUARD).len(), called / 2);
    }
}

/// A party of two, at the level 85 party labyrinth.
fn enter_party() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx) = ti_world(87);
    world.cfg.general.instance_finish_time_min = 5;
    let researcher = npc_here(&mut world, RESEARCHER);
    mate_on(&mut world, Q494, 1, 100);
    for oid in [PLAYER, MATE] {
        set_undying(&mut world, oid);
    }
    talk(&mut world, researcher, Q494);
    event(&mut world, researcher, Q494, "33647-03.htm");
    event(&mut world, researcher, LABYRINTH, "request_zellaka_party");
    let id = instances::instance_of_for_test(&world, PLAYER);
    (world, rx, id)
}

/// The party labyrinth's Zellaka has no `cartia_level`: it calls no one,
/// as the datapack has it (the solo one is `the_boss_calls_for_help`).
#[test]
fn the_party_boss_calls_no_one() {
    let (mut world, _rx, id) = enter_party();
    let zellaka = alive(&world, id, 25882)[0];
    let before = monsters(&world, id);
    for fraction in [0.7, 0.45, 0.2] {
        set_hp_fraction(&mut world, zellaka, fraction);
        hit(&mut world, PLAYER, zellaka);
    }
    assert_eq!(monsters(&world, id), before);
}

#[test]
fn party_labyrinth() {
    let (mut world, _rx, id) = enter_party();
    assert_ne!(id, 0);
    assert_eq!(instances::instance_of_for_test(&world, MATE), id);
    // Fourteen waves; the last is at the party's throats too.
    let mut killed = 0;
    let mut last_wave = Vec::new();
    for _ in 0..600 {
        if param(&world, id, "ROOM") >= 2 {
            last_wave = alive(&world, id, 19229);
            break;
        }
        killed += monsters(&world, id);
        clear(&mut world, id);
        pass_with_sweeps(&mut world, 1);
    }
    assert_eq!(killed, 8 * 3 + 10 * 2 + 8 + 12 * 2 + 10 + 14 * 2 + 10 + 14);
    let start = *world.position(last_wave[0]);
    pass_with_sweeps(&mut world, 5);
    let now = *world.position(last_wave[0]);
    assert!((start.y - now.y).abs() > 100, "F214: it moves");

    // The Watchman down, room 2 opens though his guards live; and then
    // nothing more happens by itself.
    let watchman = alive(&world, id, 19231)[0];
    slay(&mut world, PLAYER, watchman);
    pass_with_sweeps(&mut world, 6);
    assert!(door_open(&world, id, DOORS[1]));
    clear(&mut world, id);
    assert!(door_open(&world, id, DOORS[2]), "the second Watchman");
    pass_with_sweeps(&mut world, 15);
    assert_eq!(monsters(&world, id), 0);

    // F214: the one who was late is brought in.
    place(&mut world, PLAYER, (-111614, 20300, -10462));
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12020);
    place(&mut world, MATE, (-111620, 21300, -10577));
    quests::dispatch::notify_enter_zone(&mut world, MATE, 12023);
    assert_eq!(pos(&world, MATE), (-111620, 21300), "the door is open");
    pass_with_sweeps(&mut world, 21);
    quests::dispatch::notify_enter_zone(&mut world, MATE, 12023);
    assert_eq!(pos(&world, MATE), (-111614, 20565));
    place(&mut world, PLAYER, ROOM_3);
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12021);
    pass_with_sweeps(&mut world, 11);
    quests::dispatch::notify_enter_zone(&mut world, MATE, 12024);
    assert_eq!(pos(&world, MATE), (-111618, 18345));

    // Five stages, and the fifth its own monsters.
    let mut stages = Vec::new();
    for _ in 0..5 {
        pass_with_sweeps(&mut world, 1);
        stages.push(monsters(&world, id));
        clear(&mut world, id);
        pass_with_sweeps(&mut world, 35);
    }
    assert_eq!(stages, [16, 18, 20, 22, 22]);
    let zellaka = alive(&world, id, 25882)[0];
    assert_eq!(flags(&world, zellaka), (false, false));

    // The quest is for who is near.
    let near = *world.position(zellaka);
    place(&mut world, PLAYER, (near.x, near.y, near.z));
    place(&mut world, MATE, (-109201, 22021, -10819));
    slay(&mut world, MATE, zellaka);
    assert_eq!(quest_cond(&world, PLAYER, Q494), Some(2));
    assert_eq!(quest_cond(&world, MATE, Q494), Some(1));
}

/// The way in: level, a party, its leader; the Researcher has a page for
/// each refusal.
#[test]
fn entry_conditions() {
    let (mut world, mut rx) = ti_world(84);
    let researcher = npc_here(&mut world, RESEARCHER);
    let mut refused = |world: &mut World, request: &str, page: &str, sm: i16| {
        drain(&mut rx);
        event(world, researcher, LABYRINTH, request);
        let packets = drain(&mut rx);
        assert!(has_system_message(&packets, sm), "{request}");
        let html: String = packets
            .iter()
            .map(|p| String::from_utf8_lossy(p).replace('\0', ""))
            .collect();
        assert!(html.contains(page), "{request}: {page}");
        assert_eq!(instances::instance_of_for_test(world, PLAYER), 0);
    };
    use server_packets::sm_ids;
    let level = sm_ids::C1_S_LEVEL_DOES_NOT_CORRESPOND_TO_THE_REQUIREMENTS_FOR_ENTRY;
    let overstep = "overstep your abilities";
    refused(&mut world, "request_zellaka_solo", overstep, level);
    set_level(&mut world, PLAYER, 85);
    refused(&mut world, "request_pelline_solo", overstep, level);
    let alone = sm_ids::YOU_ARE_NOT_CURRENTLY_IN_A_PARTY_SO_YOU_CANNOT_ENTER;
    refused(&mut world, "request_zellaka_party", "party leader", alone);
    let _rx2 = ingame_player(&mut world, 2, MATE, 0, 0, 0);
    make_party(&mut world, &[MATE, PLAYER], LootRule::FindersKeepers);
    let leader = sm_ids::ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER;
    refused(&mut world, "request_zellaka_party", "party leader", leader);
}

/// 497: once a day. F214: a level too many at the end costs nothing.
#[test]
fn q497_levels_and_days() {
    let (mut world, mut rx) = ti_world(90);
    let researcher = npc_here(&mut world, RESEARCHER);
    talk(&mut world, researcher, Q497);
    event(&mut world, researcher, Q497, "33647-03.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q497), Some(1), "85 to 89");
    set_level(&mut world, PLAYER, 89);
    talk(&mut world, researcher, Q497);
    event(&mut world, researcher, Q497, "33647-03.htm");
    event(&mut world, researcher, Q497, "33647-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q497), Some(1));
    // A Zellaka in the open world is nobody's.
    kill(&mut world, ZELLAKA);
    assert_eq!(quest_cond(&world, PLAYER, Q497), Some(1));
    let quests = world.comp_mut::<Quests>(PLAYER);
    let qs = quests.0.get_mut(Q497).unwrap();
    qs.vars.insert("cond".into(), "2".into());
    set_level(&mut world, PLAYER, 84);
    drain(&mut rx);
    talk(&mut world, researcher, Q497);
    assert!(!any_html(&mut rx).contains("33647-06.html"), "too low now");
    set_level(&mut world, PLAYER, 90);
    drain(&mut rx);
    talk(&mut world, researcher, Q497);
    assert!(any_html(&mut rx).contains("33647-06.html"));
    event(&mut world, researcher, Q497, "33647-06.html");
    assert!(quest_completed(&world, PLAYER, Q497));
    assert_eq!(item_count(&world, PLAYER, 34930), 1);
    set_level(&mut world, PLAYER, 89);
    talk(&mut world, researcher, Q497);
    assert!(quest_completed(&world, PLAYER, Q497), "tomorrow");
    new_day(&mut world, Q497);
    talk(&mut world, researcher, Q497);
    event(&mut world, researcher, Q497, "33647-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q497), Some(1));
}

/// 564 pays 100 and 125 points for two of the three, once a day, and not
/// before the Researcher is asked (F214).
#[test]
fn q564_kartias_labyrinth_solo() {
    let (mut world, _rx) = ti_world(90);
    let penny = npc_here(&mut world, PENNY);
    let researcher = npc_here(&mut world, RESEARCHER);
    complete(&mut world, Q497);
    new_day(&mut world, Q497);
    talk(&mut world, penny, Q564);
    event(&mut world, penny, Q564, "34413-04.html");
    event(&mut world, penny, Q564, "34413-09.html");
    assert_eq!(quest_cond(&world, PLAYER, Q564), Some(1));
    event(&mut world, penny, Q564, "34413-07.html");
    talk(&mut world, researcher, Q564);
    assert_eq!(quest_cond(&world, PLAYER, Q564), Some(2), "yesterday's");
    for quest in [Q497, Q498] {
        done_today(&mut world, quest);
    }
    event(&mut world, penny, Q564, "34413-09.html");
    assert_eq!(quest_cond(&world, PLAYER, Q564), Some(2));
    talk(&mut world, researcher, Q564);
    assert_eq!(quest_cond(&world, PLAYER, Q564), Some(4));
    event(&mut world, penny, Q564, "34413-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q564), Some(4));
    event(&mut world, penny, Q564, "34413-09.html");
    assert!(quest_completed(&world, PLAYER, Q564));
    assert_eq!(guild_points(&world), 225);
    assert_eq!(item_count(&world, PLAYER, 39497), 1);
}

/// 570 wants amity 2, and pays for each daily.
#[test]
fn q570_kartias_labyrinth_party() {
    let (mut world, _rx) = ti_world(87);
    let penny = npc_here(&mut world, PENNY);
    let researcher = npc_here(&mut world, RESEARCHER);
    talk(&mut world, penny, Q570);
    event(&mut world, penny, Q570, "34413-04.html");
    assert_ne!(quest_cond(&world, PLAYER, Q570), Some(1));
    game_loop::helpers::set_player_var_int(&mut world, PLAYER, "ADVENTURE_GUILD", 9600);
    talk(&mut world, penny, Q570);
    event(&mut world, penny, Q570, "34413-04.html");
    event(&mut world, penny, Q570, "34413-07.html");
    done_today(&mut world, Q494);
    talk(&mut world, researcher, Q570);
    let exp = world.player(PLAYER).exp;
    event(&mut world, penny, Q570, "34413-09.html");
    assert!(quest_completed(&world, PLAYER, Q570));
    assert_eq!(guild_points(&world), 9700);
    assert_eq!(item_count(&world, PLAYER, 39497), 0);
    assert!(world.player(PLAYER).exp > exp);
}

/// `quest` finished today.
pub(super) fn done_today(world: &mut World, quest: &str) {
    let script = world.quests.by_name(quest).unwrap().clone();
    complete(world, quest);
    quests::QuestCtx::outside_event(world, 1, PLAYER, script).set_restart_time();
}

/// Guard: every parameter and group name the script hard-codes is in all six
/// templates — the places, the doors, the helpers, the skills and every group
/// it spawns.
#[test]
fn every_labyrinth_has_its_data() {
    use data::instance_data::TemplateParam;
    let data = dist::game_data_owned();
    for id in 205..=210 {
        let template = data.instance_templates.get(id).expect("template");
        let solo = id < 208;
        let params = &template.params;
        let mut places = vec![
            "prisonerEscapeLoc",
            "middlePointRoom1",
            "middlePointRoom3",
            "teleportZone2_loc",
            "teleportZone3_loc",
        ];
        let mut values = vec!["secondDoorId", "thirdDoorId", "helperSurvivor"];
        values.extend(["route1_1", "route1_2", "route1_3"]);
        values.extend(["route2_1", "route2_2", "route2_3"]);
        let mut groups = vec!["PRISONERS".to_string(), "ROOM2_STAGE1_WAVE1".into()];
        let stages = if solo { 3 } else { 5 };
        for stage in 1..=stages {
            let waves = if stage == 5 { 2 } else { 3 };
            groups.extend((1..=waves).map(|w| format!("ROOM1_STAGE{stage}_WAVE{w}")));
            groups.push(format!("ROOM3_STAGE{stage}_WAVE1"));
        }
        if solo {
            places.push("playerLoc");
            values.push("firstDoorId");
            values.extend(["helperAdolph", "helperBarton", "helperHayuk"]);
            values.extend(["helperEliyah", "helperElise"]);
            for who in ["HELPERS", "GUARDIANS", "ROOM1_STAGE3_WAVE4"] {
                groups.push(who.into());
            }
            for skill in ["adolphUltimate", "eliseRecharge", "eliseRadiantHeal"] {
                assert!(matches!(params.get(skill), Some(TemplateParam::Skill(..))));
            }
        }
        for key in places {
            let place = params.get(key);
            assert!(
                matches!(place, Some(TemplateParam::Location(..))),
                "{id} {key}"
            );
        }
        for key in values {
            let value = params.get(key);
            assert!(matches!(value, Some(TemplateParam::Value(_))), "{id} {key}");
        }
        for name in groups {
            let group = template.groups.iter().find(|g| g.name == name);
            assert!(group.is_some_and(|g| !g.npcs.is_empty()), "{id} {name}");
        }
    }
}

/// Whom the NPC is fighting.
fn prey(world: &World, oid: i32) -> Option<i32> {
    let ai = world.objects.get_component::<model::npc::NpcAi>(&oid)?;
    (ai.intention == model::npc::NpcIntention::Attack).then_some(ai.target)
}

/// Poisoned and held, then cured, and gone by the way out.
#[test]
fn prisoners_get_away() {
    let (mut world, _rx, id) = enter_solo("sendHayuk");
    let prisoners = alive(&world, id, PRISONER);
    for &p in &prisoners {
        assert!(affected(&world, p, 14988) && affected(&world, p, 14989));
    }
    pass_with_sweeps(&mut world, 3);
    while param(&world, id, "WAVE") != 4 {
        clear(&mut world, id);
        pass_with_sweeps(&mut world, 1);
    }
    assert!(!alive(&world, id, 18830).is_empty());
    clear_room_1(&mut world, id, 2);
    assert!(alive(&world, id, 18830).is_empty(), "Boz' Energy");
    let left = alive(&world, id, PRISONER);
    assert!(!left.is_empty());
    for p in left {
        assert!(!affected(&world, p, 14988) && !affected(&world, p, 14989));
    }
    pass_with_sweeps(&mut world, 60);
    assert!(alive(&world, id, PRISONER).is_empty());
}

/// F214: a wave that came by the clock leaves no timer behind. And the Life
/// Plunderer, struck at the last moment, does not leave a second time.
#[test]
fn no_timer_is_left_over() {
    let (mut world, _rx, id) = enter_solo("sendHayuk");
    pass_with_sweeps(&mut world, 3);
    let adolph = alive(&world, id, ADOLPH)[0];
    make_invul(&mut world, adolph);
    while (param(&world, id, "STAGE"), param(&world, id, "WAVE")) != (3, 3) {
        clear(&mut world, id);
        pass_with_sweeps(&mut world, 1);
    }
    // The second wave of stage 3 is left standing.
    let guard = alive(&world, id, GUARD)[0];
    with_npc(&mut world, guard).npc_set_undying(guard, true);
    for _ in 0..60 {
        if param(&world, id, "ROOM") == 2 {
            break;
        }
        set_hp_fraction(&mut world, guard, 1.0);
        pass_with_sweeps(&mut world, 1);
    }
    clear(&mut world, id);
    pass_with_sweeps(&mut world, 20);
    assert_eq!(param(&world, id, "ROOM"), 2);

    let mirror = alive(&world, id, MIRROR)[0];
    pass_with_sweeps(&mut world, 157);
    set_hp_fraction(&mut world, mirror, 0.05);
    quests::dispatch::notify_attack(&mut world, PLAYER, mirror, MIRROR, None, false, 1.0);
    pass_with_sweeps(&mut world, 10);
    assert!(alive(&world, id, MIRROR).is_empty());
    let next = (param(&world, id, "ROOM"), param(&world, id, "STAGE"));
    assert_eq!(next, (3, 1));
}

/// A guard walking its route that sees a helper leaves it and attacks.
#[test]
fn a_friend_wakes_them_too() {
    let (mut world, _rx, id) = enter_solo("sendHayuk");
    pass_with_sweeps(&mut world, 3);
    clear(&mut world, id);
    let barton = alive(&world, id, 33611)[0];
    let at = *world.position(barton);
    // Nobody picks one that cannot be targeted: this one sleeps on.
    let sleeper = instances::spawn_npc(&mut world, id, GUARD, at.x + 150, at.y, at.z, 0).unwrap();
    with_npc(&mut world, sleeper).set_npc_script_value(1);
    pass_with_sweeps(&mut world, 7);
    assert_eq!(flags(&world, sleeper), (true, true));
    for helper in [ADOLPH, 33611, 33618] {
        for oid in alive(&world, id, helper) {
            assert_eq!(prey(&world, oid), None);
        }
    }
    clear(&mut world, id);
    let guard = instances::spawn_npc(&mut world, id, GUARD, at.x + 150, at.y, at.z, 0).unwrap();
    game_loop::npc::walkers::start_route(&mut world, guard, "kartia_85_route_1_1");
    assert!(walks(&world, guard));
    place(&mut world, PLAYER, (-111550, 22036, -10580));
    quests::dispatch::handle_creature_see_sweep(&mut world);
    assert_eq!(flags(&world, guard), (false, false));
    assert!(!walks(&world, guard));
    let hate = world.objects.get_component::<model::npc::AggroList>(&guard);
    assert!(
        hate.unwrap().0.keys().any(|&foe| foe != PLAYER),
        "in the fight"
    );

    // Struck, Barton hits back at once.
    let other = instances::spawn_npc(&mut world, id, GUARD, at.x, at.y + 50, at.z, 0).unwrap();
    let spirit = alive(&world, id, 33618)[0];
    for oid in [barton, spirit] {
        assert_eq!(prey(&world, oid), None);
        hit(&mut world, other, oid);
        assert_eq!(prey(&world, oid), Some(other));
    }
}

/// Everyone at work in an emptied room, whole, the player at Adolph's side;
/// Adolph cannot be hurt.
fn helpers_at_rest() -> (World, i32, i32) {
    let (mut world, _rx, id) = enter_solo("sendHayuk");
    pass_with_sweeps(&mut world, 3);
    clear(&mut world, id);
    let adolph = alive(&world, id, ADOLPH)[0];
    make_invul(&mut world, adolph);
    // Whatever they had begun to cast is over.
    pass_with_sweeps(&mut world, 2);
    clear(&mut world, id);
    let at = *world.position(adolph);
    stand(&mut world, PLAYER, (at.x, at.y, at.z));
    for helper in [ADOLPH, 33611, 33615, ELISE, 33618] {
        for oid in alive(&world, id, helper) {
            set_hp_fraction(&mut world, oid, 1.0);
        }
    }
    let v = world.vitals_mut(PLAYER);
    (v.cur_hp, v.cur_mp) = (f64::from(v.max_hp), f64::from(v.max_mp));
    (world, id, adolph)
}

/// `npc_id` next to Adolph, for anyone to hit, and not to be killed.
fn target_beside(world: &mut World, id: i32, adolph: i32, npc_id: i32) -> i32 {
    let at = *world.position(adolph);
    let npc = instances::spawn_npc(world, id, npc_id, at.x + 40, at.y, at.z, 0).unwrap();
    let mut ctx = with_npc(world, npc);
    ctx.set_npc_script_value(1);
    ctx.npc_set_targetable(npc, true);
    ctx.npc_set_undying(npc, true);
    npc
}

/// Adolph goes for a guard, but not for the Life Plunderer.
#[test]
fn adolph_leaves_the_life_plunderer_alone() {
    let (mut world, id, adolph) = helpers_at_rest();
    // One for each level of the instance.
    for mirror in [MIRROR, 33799, 33800] {
        target_beside(&mut world, id, adolph, mirror);
        clock(&mut world, adolph, "CHECK_ACTION");
        assert_eq!(prey(&world, adolph), None, "{mirror}");
    }
    pass_with_sweeps(&mut world, 4);
    assert_eq!(prey(&world, adolph), None);

    let at = *world.position(adolph);
    stand(&mut world, PLAYER, (at.x, at.y, at.z));
    let guard = target_beside(&mut world, id, adolph, GUARD);
    clock(&mut world, adolph, "CHECK_ACTION");
    assert_eq!(prey(&world, adolph), Some(guard));
}

/// Elise's own skill for the one in need; with nobody hurt, MP for the
/// player who has less than half.
#[test]
fn elise_heals_one_or_gives_the_player_mp() {
    for (adolphs_hp, players_mp, skill) in [(0.7, 1.0, 14899), (1.0, 0.1, 14905)] {
        let (mut world, id, adolph) = helpers_at_rest();
        set_hp_fraction(&mut world, adolph, adolphs_hp);
        let v = world.vitals_mut(PLAYER);
        v.cur_mp = f64::from(v.max_mp) * players_mp;
        let elise = alive(&world, id, ELISE)[0];
        clock(&mut world, elise, "CHECK_ACTION");
        assert_eq!(casting(&world, elise), Some(skill));
        advance_world(&mut world, 20);
        let recharged = affected(&world, PLAYER, 14905);
        assert_eq!(recharged, skill == 14905, "{skill}");
    }
}

/// Adolph uses one of his skills on his prey; below half HP he holds out.
#[test]
fn adolph_uses_his_skills() {
    for (hp, skill) in [(1.0, 14846), (0.25, 14852)] {
        let (mut world, id, adolph) = helpers_at_rest();
        let guard = target_beside(&mut world, id, adolph, GUARD);
        set_hp_fraction(&mut world, adolph, hp);
        with_npc(&mut world, adolph).npc_attack_desire(adolph, guard);
        // The second of his five.
        world.force_roll(2);
        clock(&mut world, adolph, "USE_SKILL");
        world.clear_forced_rolls();
        assert_eq!(casting(&world, adolph), Some(skill));
        advance_world(&mut world, 15);
        assert_eq!(affected(&world, adolph, 14852), skill == 14852);
    }
}

/// Adolph sends one, once; a player cannot start the helpers by hand.
#[test]
fn one_messenger() {
    let (mut world, mut rx, id) = enter_solo("sendHayuk");
    let adolph = alive(&world, id, 33608)[0];
    drain(&mut rx);
    event(&mut world, adolph, LABYRINTH, "sendBarton");
    assert_eq!(alive(&world, id, ADOLPH).len(), 1);
    assert_eq!(alive(&world, id, 33611).len(), 1, "Barton stays");
    let eliyah = alive(&world, id, 33615)[0];
    place(&mut world, PLAYER, (-109296, 21800, -10816));
    event(&mut world, eliyah, HELPERS, "start");
    assert!(alive(&world, id, 33618).is_empty());
}

/// The clock at a door runs from the first to come in. In room 3 what is
/// left dies, and a Watchman among them opens nothing (F214); the saved
/// prisoners shout and fight.
#[test]
fn the_doors_and_the_troops_of_party_room_3() {
    let (mut world, mut rx, id) = enter_party();
    world.instances.set_var(id, "ROOM", 2);
    world.instances.set_var(id, "SURVIVOR_COUNT", 2);
    pass_with_sweeps(&mut world, 3);
    assert_eq!(param(&world, id, "ROOM"), 3);
    place(&mut world, PLAYER, (-111614, 20300, -10462));
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12020);
    pass_with_sweeps(&mut world, 10);
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12020);
    pass_with_sweeps(&mut world, 11);
    assert!(!door_open(&world, id, DOORS[1]));

    let watchman = alive(&world, id, 19231)[0];
    slay(&mut world, PLAYER, watchman);
    assert!(door_open(&world, id, DOORS[2]));
    let late = instances::spawn_npc(
        &mut world,
        id,
        19231,
        ROOM_3.0,
        ROOM_3.1 + 2500,
        ROOM_3.2,
        0,
    )
    .unwrap();
    place(&mut world, PLAYER, ROOM_3);
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12021);
    pass_with_sweeps(&mut world, 10);
    assert!(game_loop::helpers::is_dead(&world, late));
    assert!(!door_open(&world, id, DOORS[2]));
    let mut fought = false;
    drain(&mut rx);
    for _ in 0..30 {
        pass_with_sweeps(&mut world, 1);
        let troops = alive(&world, id, TROOP);
        for &t in &troops {
            make_invul(&mut world, t);
        }
        fought |= troops.iter().any(|&t| prey(&world, t).is_some());
    }
    assert!(fought);
    let packets = drain(&mut rx);
    for line in [1801321, 1801322] {
        assert!(says(&packets, line), "{line} {}", packets.len());
    }
}

/// A party that has cleared room 3's five stages, its two saved prisoners
/// alive.
fn party_room_3_cleared() -> (World, i32) {
    let (mut world, _rx, id) = enter_party();
    world.instances.set_var(id, "ROOM", 2);
    world.instances.set_var(id, "SURVIVOR_COUNT", 2);
    pass_with_sweeps(&mut world, 3);
    place(&mut world, PLAYER, (-111614, 20300, -10462));
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12020);
    pass_with_sweeps(&mut world, 21);
    place(&mut world, PLAYER, ROOM_3);
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12021);
    pass_with_sweeps(&mut world, 10);
    for _ in 0..30 {
        pass_with_sweeps(&mut world, 1);
        for troop in alive(&world, id, TROOP) {
            make_invul(&mut world, troop);
        }
    }
    for _ in 0..5 {
        pass_with_sweeps(&mut world, 36);
        clear(&mut world, id);
    }
    (world, id)
}

/// A party gets no exp for the boss.
#[test]
fn a_party_gets_no_exp_for_the_boss() {
    let (mut world, id) = party_room_3_cleared();
    let zellaka = alive(&world, id, 25882)[0];
    assert!(!affected(&world, zellaka, 15155), "no longer stone");
    let before = world.player(PLAYER).exp;
    slay(&mut world, 0, zellaka);
    assert_eq!(world.player(PLAYER).exp, before);
}

/// The saved prisoners look for a fight themselves, before anyone strikes
/// them.
#[test]
fn the_saved_prisoners_look_for_a_fight() {
    let (mut world, id) = party_room_3_cleared();
    let zellaka = alive(&world, id, 25882)[0];
    slay(&mut world, 0, zellaka);
    clear(&mut world, id);
    pass_with_sweeps(&mut world, 2);
    let guard =
        instances::spawn_npc(&mut world, id, 19229, ROOM_3.0, ROOM_3.1 + 700, ROOM_3.2, 0).unwrap();
    let mut ctx = with_npc(&mut world, guard);
    ctx.set_npc_script_value(1);
    ctx.npc_set_targetable(guard, true);
    let troops = alive(&world, id, TROOP);
    assert!(!troops.is_empty());
    let mut found = false;
    // The watchmen's fear has to wear off first, and may have driven them off.
    for _ in 0..30 {
        advance_world(&mut world, 10);
    }
    for &t in &troops {
        with_npc(&mut world, t).npc_teleport(t, ROOM_3);
    }
    for _ in 0..20 {
        advance_world(&mut world, 1);
        found |= troops.iter().any(|&t| prey(&world, t) == Some(guard));
    }
    assert!(found);
}

/// `script` at `npc`.
fn script_at<'w>(world: &'w mut World, script: &str, npc: i32) -> quests::QuestCtx<'w> {
    let npc_id = game_loop::npc::npc_id_of(world, npc).unwrap();
    let script = world.quests.by_name(script).unwrap().clone();
    let mut ctx = quests::QuestCtx::outside_event(world, 1, PLAYER, script);
    (ctx.npc, ctx.npc_id) = (npc, npc_id);
    ctx
}

/// The labyrinth's script at `npc`.
fn with_npc(world: &mut World, npc: i32) -> quests::QuestCtx<'_> {
    script_at(world, LABYRINTH, npc)
}

/// `event` on a helper's clock, now, and it standing still: an NPC on the move
/// casts nothing.
fn clock(world: &mut World, helper: i32, event: &str) {
    game_loop::npc::ai::stop_npc(world, helper);
    let script = world.quests.by_name(HELPERS).unwrap().clone();
    let mut ctx = script_at(world, HELPERS, helper);
    ctx.player = 0;
    script.on_timer_event(&mut ctx, event);
}

/// The skill it is casting.
fn casting(world: &World, oid: i32) -> Option<i32> {
    let cast = world.objects.get_component::<Casting>(&oid);
    cast.map(|c| c.0.skill_id)
}

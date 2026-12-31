//! Nightmare Kamaloka (258), the Chambers of Delusion (127–132) and Dark Cloud
//! Mansion (9). F247.

use super::*;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::quests::dispatch::notify_attack;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::game_loop::testutils::story::{PLAYER, SPOT, npc_here, open_chat, strike, ti_world};
use commons::unsigned::ToUnsigned;
use data::model::components::commerce::GroundItem;
use data::model::components::player::AdminFlags;
use network::server_packets::sm_ids;

const MATE: i32 = 7_902;

type Rx = UnboundedReceiver<bytes::Bytes>;

/// Two of `level` whom nothing can hurt, one party, the first its leader.
fn pair(level: i32) -> (World, Rx, Rx) {
    let (mut world, rx) = ti_world(level);
    world.cfg.general.instance_finish_time_min = 5;
    let mate = ingame_player(&mut world, 2, MATE, SPOT.0, SPOT.1, SPOT.2);
    set_level(&mut world, MATE, level);
    for player in [PLAYER, MATE] {
        let flags = AdminFlags {
            invul: true,
            ..Default::default()
        };
        world.objects.add_components(&player, flags);
    }
    make_party(&mut world, &[PLAYER, MATE], LootRule::FindersKeepers);
    (world, rx, mate)
}

fn arrive(world: &mut World) -> i32 {
    for client in [1, 2] {
        game_loop::death::handle_appearing(world, client);
    }
    instance_of(world, PLAYER)
}

fn step_to(world: &mut World, player: i32, npc: i32) {
    let at = pos_of(world, npc).unwrap();
    stand(world, player, at);
}

fn kill_all(world: &mut World, id: i32, ids: &[i32]) {
    for &npc_id in ids {
        for npc in alive(world, id, npc_id) {
            slay(world, PLAYER, npc);
        }
    }
}

#[test]
fn the_nightmare_kamaloka() {
    const SCRIPT: &str = "NightmareKamaloka";
    let (mut world, _rx, _mate) = pair(99);
    let kurtiz = npc_here(&mut world, 30870);
    let mate_asks = |world: &mut World| {
        let body = bypass_body(&format!("npc_{kurtiz}_Script {SCRIPT} enterInstance"));
        handle_request_bypass_to_server(world, 2, &body);
    };
    mate_asks(&mut world);
    assert_eq!(arrive(&mut world), 0, "the leader only");
    set_position(&mut world, MATE, (SPOT.0 + 1500, SPOT.1, SPOT.2));
    event(&mut world, kurtiz, SCRIPT, "enterInstance");
    assert_eq!(arrive(&mut world), 0, "all of them here");
    set_position(&mut world, MATE, SPOT);
    event(&mut world, kurtiz, SCRIPT, "enterInstance");
    let id = arrive(&mut world);
    assert_eq!(world.instances.get(id).unwrap().template_id, 258);
    assert_eq!(instance_of(&world, MATE), id);
    commons::assert_empty!(alive(&world, id, 26093));
    pass(&mut world, 11);

    // Each with their escort, as the spawn line has it.
    for (boss, escort) in [
        (26093, vec![]),
        (26094, vec![26095]),
        (26096, vec![26097, 26098]),
        (26099, vec![26100, 26101]),
        (26102, vec![26103, 26104]),
    ] {
        assert_eq!(alive(&world, id, boss).len(), 1, "{boss}");
        for minion in escort {
            assert_eq!(alive(&world, id, minion).len(), 2, "{minion}");
        }
    }
    // One who left comes back without the leader.
    instances::exit(&mut world, MATE);
    set_position(&mut world, MATE, SPOT);
    mate_asks(&mut world);
    arrive(&mut world);
    assert_eq!(instance_of(&world, MATE), id, "F247");

    for (boss, door) in [
        (26093, 18_170_002),
        (26094, 18_170_004),
        (26096, 18_170_006),
        (26099, 18_170_008),
    ] {
        assert!(!door_open(&world, id, door));
        kill_all(&mut world, id, &[boss]);
        assert!(door_open(&world, id, door), "{door}");
    }
    assert!(world.instances.get(id).unwrap().end_tick.unwrap() > world.tick + 3000);
    kill_all(&mut world, id, &[26102]);
    assert!(world.instances.get(id).unwrap().end_tick.unwrap() <= world.tick + 3000);
    // Not again before half past six.
    pass(&mut world, 301);
    arrive(&mut world);
    assert!(world.instances.get(id).is_none());
    for player in [PLAYER, MATE] {
        set_position(&mut world, player, SPOT);
    }
    event(&mut world, kurtiz, SCRIPT, "enterInstance");
    assert_eq!(arrive(&mut world), 0);
}

/// Nightmare Kamaloka: a member still locked out is named to the others
/// (`broadcastToPartyMembers(member, …)`), not to himself.
#[test]
fn nightmare_kamaloka_names_the_locked_member_to_the_others() {
    let (mut world, mut rx, mut mate_rx) = pair(99);
    let kurtiz = npc_here(&mut world, 30870);
    let until = world.now_millis() + 3_600_000;
    world.instances.set_reenter_penalty(MATE, 258, until);
    drain(&mut rx);
    drain(&mut mate_rx);
    event(&mut world, kurtiz, "NightmareKamaloka", "enterInstance");
    assert_eq!(instance_of(&world, PLAYER), 0);
    assert!(has_system_message(
        &drain(&mut rx),
        sm_ids::C1_MAY_NOT_RE_ENTER_YET
    ));
    assert!(!has_system_message(
        &drain(&mut mate_rx),
        sm_ids::C1_MAY_NOT_RE_ENTER_YET
    ));
}

/// The chambers: guardian, template, script, Aenkinel, chest, managers.
const CHAMBERS: [(i32, i32, &str, i32, i32, [i32; 2]); 6] = [
    (
        32658,
        127,
        "ChamberOfDelusionEast",
        25690,
        18838,
        [32664, 32668],
    ),
    (
        32659,
        128,
        "ChamberOfDelusionWest",
        25691,
        18838,
        [32669, 32673],
    ),
    (
        32660,
        129,
        "ChamberOfDelusionSouth",
        25692,
        18838,
        [32674, 32678],
    ),
    (
        32661,
        130,
        "ChamberOfDelusionNorth",
        25693,
        18838,
        [32679, 32683],
    ),
    (
        32662,
        131,
        "ChamberOfDelusionSquare",
        25694,
        18820,
        [32684, 32692],
    ),
    (
        32663,
        132,
        "ChamberOfDelusionTower",
        25695,
        18823,
        [32693, 32701],
    ),
];

/// The room's number, from 1, with both players standing in it.
fn room(world: &World, id: i32) -> usize {
    let inst = world.instances.get(id).unwrap();
    let room = inst.vars["currentRoom"].to_usize();
    let template = world.data.instance_templates.get(inst.template_id).unwrap();
    let at = template.enter_locations[room - 1];
    for player in [PLAYER, MATE] {
        let p = pos_of(world, player).unwrap();
        let off = f64::from(p.0 - at.0).hypot(f64::from(p.1 - at.1));
        assert!(off < 60.0, "{player} {p:?} {at:?}");
    }
    room
}

#[test]
fn every_chamber_of_delusion_answers_its_buttons() {
    for (guardian, template, script, aenkinel, chest, [first, last]) in CHAMBERS {
        let (mut world, mut rx, _mate) = pair(85);
        let guardian = npc_here(&mut world, guardian);
        talk(&mut world, guardian, script);
        let id = arrive(&mut world);
        assert_eq!(world.instances.get(id).unwrap().template_id, template);
        let rooms = {
            let data = &world.data.instance_templates;
            data.get(template).unwrap().enter_locations.len()
        };
        assert_eq!((last - first).to_usize() + 1, rooms, "{script}");
        for manager in first..=last {
            assert_eq!(alive(&world, id, manager).len(), 1, "{manager}");
        }
        assert_eq!(alive(&world, id, aenkinel).len(), 1);
        let before = room(&world, id);
        assert_eq!(item_count(&world, PLAYER, 15311), 1);
        assert_eq!(item_count(&world, MATE, 15311), 0);

        // Another room, once.
        let manager = alive(&world, id, first)[0];
        step_to(&mut world, PLAYER, manager);
        event(&mut world, manager, script, "next_room");
        arrive(&mut world);
        assert_ne!(room(&world, id), before, "F247: {script}");
        assert_eq!(item_count(&world, PLAYER, 15311), 0);
        step_to(&mut world, PLAYER, manager);
        drain(&mut rx);
        event(&mut world, manager, script, "next_room");
        assert!(any_html(&mut rx).contains("already used"));
        event(&mut world, manager, script, "look_party");
        arrive(&mut world);
        room(&world, id);

        // Aenkinel's chests, four however often he dies.
        let dead = alive(&world, id, aenkinel)[0];
        slay(&mut world, PLAYER, dead);
        assert_eq!(alive(&world, id, chest).len(), 4, "{script}");

        // The way out is the leader's.
        step_to(&mut world, MATE, manager);
        let body = bypass_body(&format!("npc_{manager}_Script {script} go_out"));
        handle_request_bypass_to_server(&mut world, 2, &body);
        assert_eq!(arrive(&mut world), id);
        step_to(&mut world, PLAYER, manager);
        event(&mut world, manager, script, "go_out");
        assert_eq!(arrive(&mut world), 0, "{script}");
    }
}

#[test]
fn a_small_chamber_by_the_clock() {
    let (mut world, _rx, _mate) = pair(85);
    let guardian = npc_here(&mut world, 32658);
    talk(&mut world, guardian, "ChamberOfDelusionEast");
    let id = arrive(&mut world);
    let first = room(&world, id);
    pass(&mut world, 470);
    arrive(&mut world);
    assert_eq!(room(&world, id), first, "eight minutes at least");
    pass(&mut world, 132);
    arrive(&mut world);
    assert_ne!(room(&world, id), first);

    // Aenkinel dead, out in a minute; and he comes back.
    let boss = alive(&world, id, 25690)[0];
    let before = room(&world, id);
    slay(&mut world, PLAYER, boss);
    pass(&mut world, 50);
    arrive(&mut world);
    assert_eq!(room(&world, id), before);
    pass(&mut world, 12);
    arrive(&mut world);
    assert_ne!(room(&world, id), before);
    pass(&mut world, 10);
    let boss = alive(&world, id, 25690)[0];
    slay(&mut world, PLAYER, boss);
    assert_eq!(alive(&world, id, 18838).len(), 4, "F247: not eight");

    // Out of the party, out of the chamber, both.
    world.objects.remove_component::<PartyRef>(&MATE);
    pass(&mut world, 61);
    assert_eq!(arrive(&mut world), 0);
    assert!(world.instances.get(id).is_none());
}

#[test]
fn a_big_chamber_ends_with_aenkinel() {
    let (mut world, _rx, _mate) = pair(85);
    let guardian = npc_here(&mut world, 32663);
    talk(&mut world, guardian, "ChamberOfDelusionTower");
    let id = arrive(&mut world);
    let left =
        |world: &World| (world.instances.get(id).unwrap().end_tick.unwrap() - world.tick) / 600;
    let mut minutes = 0;
    while room(&world, id) != 9 {
        assert!(left(&world) <= 60 && minutes < 62, "{minutes}");
        pass(&mut world, 60);
        arrive(&mut world);
        minutes += 1;
    }
    assert!(minutes >= 49, "{minutes}");
    assert!(left(&world) >= 18, "twenty more");
    let boss = alive(&world, id, 25695)[0];
    slay(&mut world, PLAYER, boss);
    assert!(left(&world) <= 5);
    assert_eq!(alive(&world, id, 18823).len(), 4);
    let now = world.now_millis();
    assert!(instances::instance_time(&mut world, MATE, 132).is_some_and(|t| t > now));
}

/// One blow under a tenth of a chest's HP settles all four: a roll under 25 of
/// a hundred drops the gems, any other blows them up. They all go with it.
#[test]
fn the_chests_of_delusion() {
    const CHEST: i32 = 18838;
    // The gems have their own chances: the lucky one gets every roll.
    for (rolls, gems) in [
        (vec![0; 40], vec![4042, 4043, 4044, 9628]),
        (vec![25], vec![]),
    ] {
        let (mut world, _rx, _mate) = pair(85);
        let guardian = npc_here(&mut world, 32658);
        talk(&mut world, guardian, "ChamberOfDelusionEast");
        let id = arrive(&mut world);
        let boss = alive(&world, id, 25690)[0];
        slay(&mut world, PLAYER, boss);
        let chests = alive(&world, id, CHEST);
        step_to(&mut world, PLAYER, chests[0]);
        strike(&mut world, chests[0], 0.5);
        assert_eq!(script_value(&world, chests[0]), 0);
        let v = world.vitals_mut(chests[0]);
        v.cur_hp = f64::from(v.max_hp) * 0.05;
        world.force_rolls(rolls);
        notify_attack(&mut world, PLAYER, chests[0], CHEST, None, false, 1.0);
        world.clear_forced_rolls();
        assert!(chests.iter().all(|&c| script_value(&world, c) == 1));
        let mut loot = Vec::new();
        world.objects.for_each_mut::<&GroundItem>(|g| {
            if [4042, 4043, 4044, 9628].contains(&g.item_id) {
                loot.push(g.item_id);
            }
        });
        loot.sort_unstable();
        loot.dedup();
        assert_eq!(loot, gems);
        pass(&mut world, 12);
        assert!(
            chests.iter().all(|&c| is_dead(&world, c)),
            "F247: the one that was struck as well"
        );
    }
}

const SUBORDINATES: [i32; 3] = [22272, 22273, 22274];
const SAMPLES: [i32; 7] = [18371, 18372, 18373, 18374, 18375, 18376, 18377];

fn samples(world: &World, id: i32) -> Vec<i32> {
    SAMPLES.iter().flat_map(|&n| alive(world, id, n)).collect()
}

#[test]
fn the_dark_cloud_mansion() {
    const SCRIPT: &str = "DarkCloudMansion";
    let (mut world, mut rx, _mate) = pair(85);
    let yiyen = npc_here(&mut world, 32282);
    talk(&mut world, yiyen, SCRIPT);
    let id = arrive(&mut world);
    assert_eq!(world.instances.get(id).unwrap().template_id, 9);
    let status = |world: &World| world.instances.get(id).unwrap().status;
    let click = |world: &mut World, npc_id: i32| {
        let npc = alive(world, id, npc_id)[0];
        step_to(world, PLAYER, npc);
        open_chat(world, npc);
    };

    // The start, the hall, the healers, the hall again.
    for (next, door) in [(1, 24_230_001), (2, 24_230_002)] {
        assert!(!door_open(&world, id, door));
        kill_all(&mut world, id, &SUBORDINATES);
        assert_eq!(status(&world), next);
        assert!(door_open(&world, id, door));
    }
    let healers = alive(&world, id, 22400);
    assert_eq!(healers.len(), 4);
    step_to(&mut world, PLAYER, healers[0]);
    strike(&mut world, healers[0], 0.9);
    assert!(!door_open(&world, id, 24_230_002), "shut behind them");
    kill_all(&mut world, id, &[22400]);
    drain(&mut rx);
    click(&mut world, 32288);
    assert!(any_html(&mut rx).contains("Symbol of Faith"));
    assert!(door_open(&world, id, 24_230_002));
    kill_all(&mut world, id, &SUBORDINATES);
    assert_eq!(status(&world), 4);

    // Six stones in their order; a wrong one sends for a golem.
    let golems = |world: &World| [18369, 18370].map(|n| alive(world, id, n).len());
    for turn in 0..6 {
        let stones = alive(&world, id, 32324);
        assert_eq!(stones.len(), 6);
        if turn == 2 {
            let wrong = *stones
                .iter()
                .find(|&&s| script_value(&world, s) == 4)
                .unwrap();
            step_to(&mut world, PLAYER, wrong);
            open_chat(&mut world, wrong);
            assert_eq!(golems(&world).iter().sum::<usize>(), 1);
        }
        let right = *stones
            .iter()
            .find(|&&s| script_value(&world, s) == turn)
            .unwrap();
        step_to(&mut world, PLAYER, right);
        open_chat(&mut world, right);
    }
    assert_eq!(status(&world), 5);
    commons::assert_empty!(alive(&world, id, 32324));
    assert!(!door_open(&world, id, 24_230_005));
    click(&mut world, 32289);
    assert!(door_open(&world, id, 24_230_005));
    kill_all(&mut world, id, &SUBORDINATES);
    assert_eq!(status(&world), 6);
    assert!(door_open(&world, id, 24_230_003));
    kill_all(&mut world, id, &SUBORDINATES);
    assert_eq!(status(&world), 7);

    // Thirty-five columns, fourteen that nothing can break.
    let columns = alive(&world, id, 22402);
    assert_eq!(columns.len(), 35);
    let solid: Vec<i32> = columns
        .into_iter()
        .filter(|&c| game_loop::combat::damage_message::is_invul(&world, c))
        .collect();
    assert_eq!(solid.len(), 14);
    step_to(&mut world, PLAYER, solid[0]);
    for _ in 0..200 {
        strike(&mut world, solid[0], 1.0);
    }
    assert!(!door_open(&world, id, 24_230_004));
    let called: usize = SUBORDINATES
        .iter()
        .map(|&n| alive(&world, id, n).len())
        .sum();
    assert!((5..60).contains(&called), "{called}");
    assert!(!is_dead(&world, solid[0]));
    click(&mut world, 32290);
    assert_eq!(status(&world), 8);
    assert!(door_open(&world, id, 24_230_004));
    kill_all(&mut world, id, &SUBORDINATES);
    assert_eq!(status(&world), 9);
    assert!(door_open(&world, id, 24_230_006));

    // The seven: a miss brings them all anew, and no more than seven.
    for _ in 0..2 {
        let all = samples(&world, id);
        assert_eq!(all.len(), 7, "F247");
        let real: Vec<i32> = all
            .iter()
            .copied()
            .filter(|&s| script_value(&world, s) == 1)
            .collect();
        assert_eq!(real.len(), 3);
        step_to(&mut world, PLAYER, real[0]);
        strike(&mut world, real[0], 0.9);
        assert!(!door_open(&world, id, 24_230_006));
        pass(&mut world, 2);
        assert_eq!(samples(&world, id).len(), 6);
        let fake = all
            .iter()
            .find(|&&s| !real.contains(&s) && script_value(&world, s) == 0);
        let fake = *fake.unwrap();
        strike(&mut world, fake, 0.9);
        strike(&mut world, real[1], 0.9);
        assert_eq!(
            script_value(&world, real[1]),
            1,
            "no more until the next seven"
        );
        pass(&mut world, 5);
    }
    let real: Vec<i32> = samples(&world, id)
        .into_iter()
        .filter(|&s| script_value(&world, s) == 1)
        .collect();
    for sample in real {
        strike(&mut world, sample, 0.9);
    }
    assert_eq!(status(&world), 10);
    commons::assert_empty!(samples(&world, id));
    for _ in 0..2 {
        click(&mut world, 32291);
        assert_eq!(item_count(&world, PLAYER, 9690), 1);
    }
    let truth = alive(&world, id, 32291)[0];
    talk(&mut world, truth, SCRIPT);
    assert_eq!(arrive(&mut world), 0);
    assert_eq!(instance_of(&world, MATE), id);
}

/// `Spawn.initializeNpc`: only a monster comes with its escort, and not one
/// that calls them in.
#[test]
fn who_comes_with_an_escort() {
    let (mut world, _rx) = ti_world(85);
    for (leader, escort, count) in [(32324, 18369, 0), (20767, 20768, 0), (26094, 26095, 2)] {
        npc_here(&mut world, leader);
        let leader = *world.npcs_with_id(leader).first().unwrap();
        game_loop::npc::minions::spawn_minions(&mut world, leader);
        assert_eq!(world.npcs_with_id(escort).len(), count, "{escort}");
    }
}

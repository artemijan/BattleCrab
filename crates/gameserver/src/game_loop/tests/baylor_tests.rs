//! Baylor's prison (instance 166) and Fioren's quest about him (180).

use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, npc_here};
use super::tauti_tests::{RAID, alive, appear, give_quest, raid};
use super::*;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::quests::handle_creature_see_sweep;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::{pos_of, set_position};
use data::model::components::combat::CoreAiDisabled;
use network::server_packets::sm_ids;

const SCRIPT: &str = "BaylorWarzone";
const BAYLOR: i32 = 29213;
const GUARD: i32 = 29104;
const MARK: i32 = 17591;
const Q180: &str = "Q00180_InfernalFlamesBurningInCrystalPrison";

/// The party of seven before the portal, in no channel.
fn party() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    world.command_channels.clear();
    let portal = npc_here(&mut world, 33523);
    (world, rx, portal)
}

fn inside() -> (World, UnboundedReceiver<bytes::Bytes>, i32, i32) {
    let (mut world, rx, portal) = party();
    event(&mut world, portal, SCRIPT, "enterInstance");
    appear(&mut world);
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    (world, rx, portal, id)
}

/// Shot by shot until the fight.
fn entrance(world: &mut World, id: i32) {
    pass(world, 4);
    appear(world);
    for member in &RAID[..7] {
        assert_eq!(pos_of(world, *member).unwrap().1, 143_319);
    }
    pass(world, 10);
    assert!(alive(world, id, GUARD).is_empty(), "he waits for them");
    set_position(world, RAID[1], (153_568, 142_400, -12_736));
    handle_creature_see_sweep(world);
    let mut seconds = 0;
    while alive(world, id, BAYLOR).is_empty() || !alive(world, id, 29106).is_empty() {
        pass(world, 1);
        seconds += 1;
        assert!(seconds < 120, "it never ends");
    }
}

fn shots(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<(i32, i32)> {
    let int = |p: &[u8], at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    drain(rx)
        .iter()
        .filter(|p| p[0] == 0xD6)
        .map(|p| (int(p, 1), int(p, 5)))
        .collect()
}

#[test]
fn the_portal_takes_one_party_by_its_leader() {
    let refused = |sm: i16, change: fn(&mut World)| {
        let (mut world, mut rx, _) = raid();
        let portal = npc_here(&mut world, 33523);
        change(&mut world);
        drain(&mut rx);
        event(&mut world, portal, SCRIPT, "enterInstance");
        assert_eq!(instance_of(&world, PLAYER), 0);
        assert!(has_system_message(&drain(&mut rx), sm), "{sm}");
    };
    refused(
        sm_ids::YOU_CANNOT_ENTER_BECAUSE_YOU_DO_NOT_MEET_THE_REQUIREMENTS,
        |_| {},
    );
    refused(
        sm_ids::ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER,
        |world| {
            world.command_channels.clear();
            let party = world.parties.values_mut().find(|p| p.members[0] == PLAYER);
            party.unwrap().members.rotate_left(1);
        },
    );
    refused(
        sm_ids::YOU_ARE_NOT_CURRENTLY_IN_A_PARTY_SO_YOU_CANNOT_ENTER,
        |world| {
            world.command_channels.clear();
            game_loop::party::on_player_leave_world(world, PLAYER);
        },
    );
}

#[test]
fn both_baylors_come_and_fall() {
    let (mut world, mut rx, _, id) = inside();
    for member in &RAID[..7] {
        assert_eq!(instance_of(&world, *member), id);
        give_quest(&mut world, *member, Q180, "1");
    }
    drain(&mut rx);
    entrance(&mut world, id);
    // Round 6: the third eye outlives the force for the nineteenth shot.
    pass(&mut world, 3);
    let seen = shots(&mut rx);
    let force: Vec<i32> = seen.iter().map(|s| s.1).collect();
    assert_eq!(
        force,
        [
            2300, 10, 15, 5, 5, 200, 500, 850, 0, 200, 100, 45, 500, 500, 900, 500, 700
        ]
    );
    assert!(seen[..11].iter().all(|s| s.0 == seen[0].0));
    assert!(
        seen[11..]
            .iter()
            .all(|s| s.0 == seen[11].0 && s.0 != seen[0].0)
    );
    assert!(alive(&world, id, GUARD).is_empty());
    assert!(alive(&world, id, 29109).is_empty());
    let baylors = alive(&world, id, BAYLOR);
    assert_eq!(baylors.len(), 2);
    for &baylor in &baylors {
        assert!(!world.objects.has_component::<CoreAiDisabled>(&baylor));
        // Round 6: `START_SCENE_12` turns his random animation off.
        let activity = world
            .objects
            .get_component::<crate::game_loop::npc::spawn_scripts::SpawnActivity>(&baylor)
            .unwrap();
        assert!(!activity.random_animation && !activity.random_walk);
    }

    let now = world.now_millis();
    let at = pos_of(&world, baylors[0]).unwrap();
    for member in &RAID[..7] {
        set_position(&mut world, *member, at);
    }
    npc_do_die(&mut world, baylors[0], PLAYER);
    assert!(world.instances.instance_time(PLAYER, 166, now).0.is_some());
    npc_do_die(&mut world, baylors[1], PLAYER);
    for member in &RAID[..7] {
        assert_eq!(quest_cond(&world, *member, Q180), Some(2));
        assert_eq!(item_count(&world, *member, MARK), 1);
    }
    pass(&mut world, 301);
    assert!(world.instances.get(id).is_none());
}

#[test]
fn whoever_comes_back_comes_to_the_fight() {
    let (mut world, _rx, _, id) = inside();
    pass(&mut world, 4);
    appear(&mut world);
    // Not the leader's alone to ask for.
    instances::exit(&mut world, PLAYER);
    appear(&mut world);
    let party = world.parties.values_mut().find(|p| p.members[0] == PLAYER);
    party.unwrap().members.rotate_left(1);
    let portal = npc_here(&mut world, 33523);
    event(&mut world, portal, SCRIPT, "enterInstance");
    appear(&mut world);
    assert_eq!(instance_of(&world, PLAYER), id);
    pass(&mut world, 4);
    assert_eq!(pos_of(&world, PLAYER).unwrap().1, 143_319);
}

#[test]
fn q180_is_done_once() {
    let (mut world, mut rx) = super::talking_island_tests::ti_world(96);
    let fioren = npc_here(&mut world, 33044);
    event(&mut world, fioren, Q180, "33044-06.html");
    assert_ne!(quest_cond(&world, PLAYER, Q180), Some(1));
    set_level(&mut world, PLAYER, 97);
    talk(&mut world, fioren, Q180);
    event(&mut world, fioren, Q180, "33044-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q180), Some(1));
    super::talking_island_tests::kill(&mut world, BAYLOR);
    assert!(page(&mut world, &mut rx, fioren, Q180).contains("you came, killing Baylor"));
    assert_eq!(item_count(&world, PLAYER, 22428), 1);
    assert_eq!(item_count(&world, PLAYER, MARK), 0);
    super::talking_island_tests::kill(&mut world, BAYLOR);
    assert_eq!(item_count(&world, PLAYER, MARK), 0);
    assert!(page(&mut world, &mut rx, fioren, Q180).contains("Quest is completed"));
}

/// Round 6: the script's own party checks come before the template's — a
/// member more than 1000 from the portal stops the party with "Player <name>
/// must come closer.", and one still barred has the rest told so.
#[test]
fn the_portal_checks_the_party_itself_first() {
    let (mut world, mut rx, portal) = party();
    let p = pos_of(&world, PLAYER).unwrap();
    set_position(&mut world, RAID[3], (p.0 + 1500, p.1, p.2));
    drain(&mut rx);
    event(&mut world, portal, SCRIPT, "enterInstance");
    assert_eq!(instance_of(&world, PLAYER), 0);
    assert_eq!(instance_of(&world, RAID[3]), 0);
    assert!(
        has_system_message(&drain(&mut rx), sm_ids::S1_2),
        "must come closer"
    );

    let (mut world, mut rx, portal) = party();
    let until = world.now_millis() + 3_600_000;
    world.instances.set_reenter_penalty(RAID[2], 166, until);
    drain(&mut rx);
    event(&mut world, portal, SCRIPT, "enterInstance");
    assert_eq!(instance_of(&world, PLAYER), 0);
    assert!(has_system_message(
        &drain(&mut rx),
        sm_ids::C1_MAY_NOT_RE_ENTER_YET
    ));
}

/// Round 6: without the third eye, `START_SCENE_14` skips only its shot — the
/// guards still salute.
#[test]
fn the_guards_salute_without_the_third_eye() {
    let (mut world, mut rx, _, id) = inside();
    pass(&mut world, 4);
    appear(&mut world);
    let eye = alive(&world, id, 29106)[0];
    game_loop::quests::timers::add(&mut world, SCRIPT, "SPAWN_GUARD_1", 100, eye, 0, false);
    pass(&mut world, 1);
    let guards = alive(&world, id, GUARD);
    assert!(!guards.is_empty());
    for third in alive(&world, id, 29109) {
        game_loop::npc::death::despawn_npc_by_oid(&mut world, third);
    }
    drain(&mut rx);
    game_loop::quests::timers::add(&mut world, SCRIPT, "START_SCENE_14", 100, eye, 0, false);
    pass(&mut world, 1);
    let int = |p: &[u8], at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    let packets = drain(&mut rx);
    let saluted: Vec<i32> = packets
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SOCIAL_ACTION && int(p, 5) == 2)
        .map(|p| int(p, 1))
        .collect();
    for guard in guards {
        assert!(saluted.contains(&guard), "guard {guard} saluted");
    }
    assert!(
        packets.iter().all(|p| p[0] != 0xD6),
        "no shot without the eye"
    );
}

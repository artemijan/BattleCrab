//! Pagan Temple content: Eli's teleports and altar trips, the priests'
//! guards and the Praetorians' Revelations, and Andreas's think task.

use super::*;
use crate::game_loop::combat::death::handle_appearing;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::quests::dispatch::{InstanceEvent, notify_instance, notify_kill};
use crate::game_loop::space::{instances, timed_hunting};
use crate::model::components::player::LastFolkNpc;
use crate::scripts::pagan_temple_manager as pagan;

const PLAYER: i32 = 4001;
/// Inside `giran_town_peace1`.
const GIRAN: (i32, i32, i32) = (78000, 148000, -3500);
const TEMPLE: i32 = 1021;

/// A level-90 player inside the temple through zone 28, 10M adena left.
fn inside() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x2000_0000..0x2000_1000;
    world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        Arc::new(crate::scripts::timed_hunting::TimedHunting),
        Arc::new(pagan::PaganTempleManager),
        Arc::new(crate::scripts::pagan_temple_npcs::PaganTempleEliNpc),
        Arc::new(crate::scripts::pagan_temple_npcs::PaganTempleJulNpc),
        Arc::new(crate::scripts::pagan_temple_monster_guard::PaganTempleMonsterGuard),
        Arc::new(crate::scripts::andreas_raid::PaganTempleAndreasVanHolterNormal),
        Arc::new(crate::scripts::andreas_raid::PaganTempleAndreasVanHolterBloody),
        Arc::new(crate::scripts::andreas_raid::PaganTempleAndreasAkolyth),
    ]));
    crate::game_loop::quests::dispatch::notify_load(&mut world);
    let (x, y, z) = GIRAN;
    let rx = ingame_player(&mut world, 1, PLAYER, x, y, z);
    set_level(&mut world, PLAYER, 90);
    // 10M left after the window's 10,000.
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 10_010_000);
    zones::revalidate_zone(&mut world, PLAYER, true);
    timed_hunting::handle_enter(&mut world, 1, &28i32.to_le_bytes());
    handle_appearing(&mut world, 1);
    assert_eq!(instance_of(&world, PLAYER), TEMPLE);
    (world, rx)
}

fn adena(world: &World) -> i64 {
    crate::game_loop::character::inventory::adena(world, PLAYER)
}

fn npcs_in_temple(world: &World, npc_id: i32) -> Vec<i32> {
    world
        .instances
        .get(TEMPLE)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .filter(|&o| {
            world.objects.has_component::<crate::model::npc::Npc>(&o)
                && crate::game_loop::npc::npc_id_of(world, o) == Some(npc_id)
        })
        .collect()
}

fn npc_of(world: &World, npc_id: i32) -> Option<i32> {
    npcs_in_temple(world, npc_id).first().copied()
}

/// Stand 50 east of `npc`.
fn stand_by(world: &mut World, npc: i32) {
    let p = *world.objects.get_component::<Position>(&npc).unwrap();
    let me = world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap();
    (me.x, me.y, me.z) = (p.x + 50, p.y, p.z);
}

/// Stand by Eli, read her first-talk page.
fn talk_eli(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> String {
    let eli = npc_of(world, 34379).expect("Eli");
    stand_by(world, eli);
    world.objects.add_components(&PLAYER, LastFolkNpc(eli));
    drain(rx);
    crate::game_loop::quests::notify_first_talk(world, 1, PLAYER, eli, 34379);
    served_html(rx).expect("html")
}

fn bypass(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    event: &str,
) -> Option<String> {
    drain(rx);
    crate::game_loop::client::bypass::handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("Script PaganTempleEliNpc {event}")),
    );
    handle_appearing(world, 1);
    served_html(rx)
}

fn pos(world: &World) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    (p.x, p.y)
}

/// `Instance.setStatus`: the parameter and every status listener.
fn set_status(world: &mut World, status: i32) {
    world.instances.set_status(TEMPLE, status);
    notify_instance(world, InstanceEvent::StatusChange(status), TEMPLE, 0);
}

fn hit_to_percent(world: &mut World, npc: i32, percent: f64) {
    let vitals = *world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&npc)
        .unwrap();
    let damage = vitals.cur_hp - f64::from(vitals.max_hp) * percent / 100.0;
    crate::game_loop::combat::npc_receive_damage(world, npc, PLAYER, damage, Default::default());
}

#[test]
fn eli_sells_the_temple_stops_and_the_second_option_ejects() {
    let (mut world, mut rx) = inside();
    if world.instances.status(TEMPLE) != pagan::NORMAL {
        return; // Friday night: Andreas is already up.
    }
    let html = talk_eli(&mut world, &mut rx);
    assert!(html.contains("Supreme Seer Eli"), "{html}");
    let html = bypass(&mut world, &mut rx, "ALTAR_REQUEST").expect("page");
    assert!(html.contains("I cannot move you to the Altar"), "{html}");

    talk_eli(&mut world, &mut rx);
    assert_eq!(bypass(&mut world, &mut rx, "TELEPORT_ME_TO 1"), None);
    assert_eq!(pos(&world), (-16385, -49975));
    assert_eq!(adena(&world), 10_000_000 - 500_000);

    // The altar before Andreas: no trip, no fee.
    talk_eli(&mut world, &mut rx);
    let html = bypass(&mut world, &mut rx, "TELEPORT_ME_TO 3").expect("page");
    assert!(html.contains("I cannot move you to the Altar"), "{html}");
    assert_eq!(adena(&world), 10_000_000 - 500_000);

    talk_eli(&mut world, &mut rx);
    bypass(&mut world, &mut rx, "TELEPORT_ME_TO 2");
    assert_eq!(instance_of(&world, PLAYER), 0);
}

#[test]
fn a_praetorian_raises_a_revelation_that_opens_the_altar() {
    let (mut world, mut rx) = inside();
    set_status(&mut world, pagan::ANDREAS_BOSS);
    talk_eli(&mut world, &mut rx);
    let html = bypass(&mut world, &mut rx, "TELEPORT_ME_TO 3").expect("page");
    assert!(
        html.contains("I cannot move you to the Altar"),
        "no Revelation yet: {html}"
    );

    let praetorians = npcs_in_temple(&world, 29226);
    for n in 1..=2 {
        let praetorian = praetorians[n as usize - 1];
        notify_kill(&mut world, PLAYER, praetorian, 29226, false);
        let group = instances::npcs_of_group(&world, TEMPLE, &format!("TRIOLS_REVALATION_{n}"));
        assert_eq!(group.len(), 1, "Revelation {n}");
        assert_eq!(
            world
                .objects
                .get_component::<crate::model::npc::Npc>(&group[0])
                .unwrap()
                .script_value,
            n
        );
    }

    let html = talk_eli(&mut world, &mut rx);
    assert!(
        !html.contains("party channels"),
        "not yet a fighter: {html}"
    );
    assert_eq!(bypass(&mut world, &mut rx, "TELEPORT_ME_TO 3"), None);
    assert_eq!(pos(&world), (-16387, -52229));
    assert_eq!(adena(&world), 10_000_000 - 1_500_000);
    assert_eq!(
        world
            .instances
            .get_var(TEMPLE, pagan::VARIABLE_TRIOLS_REVALATION_USES),
        1
    );
    assert_eq!(
        world
            .instances
            .int_list(TEMPLE, pagan::VARIABLE_PLAYERS_FIGHT_LIST),
        vec![PLAYER]
    );
    let html = talk_eli(&mut world, &mut rx);
    assert!(html.contains("party channels"), "{html}");
}

#[test]
fn a_hurt_priest_calls_five_guards_once_and_takes_them_when_it_dies() {
    let (mut world, _rx) = inside();
    let Some(priest) = npc_of(&world, 22651) else {
        return; // Closed for the weekend.
    };
    stand_by(&mut world, priest);
    let before = (
        npcs_in_temple(&world, 22657).len(),
        npcs_in_temple(&world, 22658).len(),
    );
    hit_to_percent(&mut world, priest, 70.0);
    let guards = (
        npcs_in_temple(&world, 22657).len() - before.0,
        npcs_in_temple(&world, 22658).len() - before.1,
    );
    assert_eq!(guards, (3, 2));
    hit_to_percent(&mut world, priest, 50.0);
    assert_eq!(npcs_in_temple(&world, 22657).len(), before.0 + 3, "once");

    notify_kill(&mut world, PLAYER, priest, 22651, false);
    assert_eq!(npcs_in_temple(&world, 22657).len(), before.0);
    assert_eq!(npcs_in_temple(&world, 22658).len(), before.1);
}

#[test]
fn andreas_calls_his_acolytes_and_his_death_clears_them() {
    let (mut world, _rx) = inside();
    set_status(&mut world, pagan::ANDREAS_BOSS);
    let (andreas, npc_id, group) = match (npc_of(&world, 29211), npc_of(&world, 29212)) {
        (Some(npc), None) => (npc, 29211, "NORMAL_ADREAS"),
        (None, Some(npc)) => (npc, 29212, "BLOODY_ADREAS"),
        other => panic!("one form: {other:?}"),
    };
    stand_by(&mut world, andreas);
    hit_to_percent(&mut world, andreas, 50.0);
    assert!(
        world
            .script_timers
            .has_shared("ANDREAS_BOSS_THINK_TASK 1021")
    );
    assert!(instances::npcs_of_group(&world, TEMPLE, "AKOLYTH_GUARD_01").is_empty());

    advance_ticks(&mut world, 20);
    let acolytes = instances::npcs_of_group(&world, TEMPLE, "AKOLYTH_GUARD_01");
    assert!(!acolytes.is_empty(), "the first beat");
    if npc_id == 29211 {
        assert_eq!(
            world
                .instances
                .get_var(TEMPLE, pagan::VARIABLE_ANDREAS_BOSS_GUARD_SPAWN_PERCENT),
            80
        );
    }

    notify_kill(&mut world, PLAYER, andreas, npc_id, false);
    assert_eq!(world.instances.status(TEMPLE), pagan::ANDREAS_DEAD);
    assert!(instances::npcs_of_group(&world, TEMPLE, group).is_empty());
    assert!(instances::npcs_of_group(&world, TEMPLE, "AKOLYTH_GUARD_01").is_empty());

    // Java's task outlives him, and a gone Andreas reads 0 %.
    advance_ticks(&mut world, 20);
    assert!(!instances::npcs_of_group(&world, TEMPLE, "AKOLYTH_GUARD_01").is_empty());
}

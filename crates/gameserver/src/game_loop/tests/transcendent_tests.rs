//! The TimedHunting script against the real Transcendent Instance Zone
//! (229): the manager, the first talk's skills, buff and timer, the waves,
//! the keeper rewards, the end of the waves, `FINISH` and leaving.

use super::*;
use crate::game_loop::combat::death::handle_appearing;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::space::{instances, timed_hunting};
use crate::network::server_packets::opcodes;

const PLAYER: i32 = 4001;
/// Inside `giran_town_peace1`.
const GIRAN: (i32, i32, i32) = (78000, 148000, -3500);
const GLADIATOR: i32 = 2;
const POWER_STRIKE: i32 = 3;
const TRANSCENDENT_POWER_STRIKE: i32 = 45199;
const BUFF: i32 = 45197;

/// A level-80 Gladiator who knows Power Strike and has just entered the
/// Transcendent Instance Zone from the window.
fn entered() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x2000_0000..0x2000_1000;
    world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        Arc::new(crate::scripts::timed_hunting::TimedHunting),
    ]));
    let (x, y, z) = GIRAN;
    let rx = ingame_player(&mut world, 1, PLAYER, x, y, z);
    set_level(&mut world, PLAYER, 80);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .class_id = GLADIATOR;
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(POWER_STRIKE, 1);
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 1_000_000);
    zones::revalidate_zone(&mut world, PLAYER, true);
    timed_hunting::handle_enter(&mut world, 1, &110i32.to_le_bytes());
    handle_appearing(&mut world, 1);
    let inst = instance_of(&world, PLAYER);
    assert_ne!(inst, 0);
    assert_eq!(world.instances.get(inst).unwrap().template_id, 229);
    (world, rx, inst)
}

fn manager(world: &World, inst: i32) -> (i32, i32) {
    world
        .instances
        .get(inst)
        .unwrap()
        .npcs
        .iter()
        .find_map(|&o| {
            crate::game_loop::npc::npc_id_of(world, o)
                .filter(|id| (34120..=34126).contains(id))
                .map(|id| (o, id))
        })
        .expect("a manager")
}

fn alive_npcs(world: &World, inst: i32) -> usize {
    world
        .instances
        .get(inst)
        .unwrap()
        .npcs
        .iter()
        .filter(|o| {
            world.objects.has_component::<crate::model::npc::Npc>(o)
                && !crate::game_loop::helpers::is_dead(world, **o)
        })
        .count()
}

fn knows(world: &World, skill_id: i32) -> bool {
    world
        .objects
        .get_component::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .contains_key(&skill_id)
}

/// The first talk to the manager: the skills, buff, timer and page.
fn first_talk(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, inst: i32) -> String {
    let (npc, npc_id) = manager(world, inst);
    drain(rx);
    crate::game_loop::quests::notify_first_talk(world, 1, PLAYER, npc, npc_id);
    served_html(rx).expect("html")
}

#[test]
fn entering_spawns_one_manager_and_waits_for_the_talk() {
    let (world, _rx, inst) = entered();
    let _ = manager(&world, inst);
    assert_eq!(alive_npcs(&world, inst), 1);
    assert!(knows(&world, POWER_STRIKE));
    assert_eq!(world.script_timers.len(), 0, "no waves before the talk");
}

#[test]
fn the_first_talk_swaps_the_skills_buffs_and_starts_ten_minutes() {
    let (mut world, mut rx, inst) = entered();
    let (npc, npc_id) = manager(&world, inst);
    drain(&mut rx);
    crate::game_loop::quests::notify_first_talk(&mut world, 1, PLAYER, npc, npc_id);
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| is_ex(p, opcodes::EX_CLIENT_EFFECT_INFO)));
    assert!(out.iter().any(|p| is_ex(p, opcodes::EX_SEND_UI_EVENT)));
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_SHOW_SCREEN_MESSAGE))
    );
    let html = out.iter().find_map(|p| decode_npc_html(p)).expect("html");
    assert!(html.contains("Gladiator"), "{html}");
    assert!(!html.contains("%replacedSkill%"));
    assert!(knows(&world, TRANSCENDENT_POWER_STRIKE));
    assert!(!knows(&world, POWER_STRIKE));
    assert_eq!(instances::remaining_ms(&world, inst), 600_000);
    advance_ticks(&mut world, 30);
    assert!(abnormal::has_buff(&world, PLAYER, BUFF));

    // A second talk only buffs and shows the page.
    first_talk(&mut world, &mut rx, inst);
    assert_eq!(instances::remaining_ms(&world, inst), 600_000 - 3000);
}

#[test]
fn waves_come_while_only_the_manager_stands_and_end_before_the_instance() {
    let (mut world, mut rx, inst) = entered();
    first_talk(&mut world, &mut rx, inst);
    advance_ticks(&mut world, 99);
    assert_eq!(alive_npcs(&world, inst), 1);
    advance_ticks(&mut world, 1);
    let first_wave = alive_npcs(&world, inst);
    assert!(first_wave > 1, "the 10-second beat spawns");
    advance_ticks(&mut world, 50);
    assert_eq!(alive_npcs(&world, inst), first_wave, "not while any stand");

    // 30 seconds before the end the attackables go and the waves stop.
    advance_ticks(&mut world, 5560);
    assert_eq!(alive_npcs(&world, inst), 1);
    assert_eq!(world.instances.get_var(inst, "TimedHuntingTaskFinished"), 1);
    advance_ticks(&mut world, 100);
    assert_eq!(alive_npcs(&world, inst), 1);
    let html = first_talk(&mut world, &mut rx, inst);
    assert!(html.contains("bypass -h Script TimedHunting FINISH"));
}

#[test]
fn finish_stamps_the_reentry_and_destroys_the_instance() {
    let (mut world, mut rx, inst) = entered();
    first_talk(&mut world, &mut rx, inst);
    let (npc, _) = manager(&world, inst);
    world
        .objects
        .add_components(&PLAYER, crate::model::components::player::LastFolkNpc(npc));
    crate::game_loop::client::bypass::handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("Script TimedHunting FINISH"),
    );
    assert!(world.instances.get(inst).is_none());
    assert!(instances::instance_time(&mut world, PLAYER, 229) > commons::util::now_millis() as i64);
    assert!(knows(&world, POWER_STRIKE), "leaving restored the skill");
    assert!(!knows(&world, TRANSCENDENT_POWER_STRIKE));
}

#[test]
fn a_keeper_pays_its_type_once() {
    let (mut world, _rx, inst) = entered();
    // SUPPLY.
    world.instances.set_var(inst, "KeeperType", 4);
    let kill = |world: &mut World| {
        let keeper = instances::spawn_npc(world, inst, 22292, -86000, -113900, -10614, 0).unwrap();
        crate::game_loop::quests::dispatch::notify_kill(world, PLAYER, keeper, 22292, false);
    };
    kill(&mut world);
    assert_eq!(inventory::count_of(&world, PLAYER, 3031), 650);
    assert_eq!(inventory::count_of(&world, PLAYER, 90907), 12);
    assert_eq!(inventory::count_of(&world, PLAYER, 93274), 75);
    kill(&mut world);
    assert_eq!(inventory::count_of(&world, PLAYER, 3031), 650);
}

#[test]
fn leaving_restores_the_skills_strips_the_buff_and_closes_the_zone() {
    let (mut world, mut rx, inst) = entered();
    first_talk(&mut world, &mut rx, inst);
    advance_ticks(&mut world, 30);
    assert!(abnormal::has_buff(&world, PLAYER, BUFF));
    drain(&mut rx);
    instances::exit(&mut world, PLAYER);
    assert!(!abnormal::has_buff(&world, PLAYER, BUFF));
    assert!(knows(&world, POWER_STRIKE));
    assert_eq!(world.instances.get_var(inst, "PlayerIsOut"), 1);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_TIME_RESTRICT_FIELD_USER_EXIT))
    );
}

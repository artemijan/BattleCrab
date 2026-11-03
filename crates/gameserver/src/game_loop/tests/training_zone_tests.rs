//! The Training Zone script (instance 228) against the real template: the
//! enter buff and timer, Grown's hunting grounds, the boss, Tind, leaving,
//! and the instance hooks and spawn-line respawn stop it runs on.

use super::*;
use crate::game_loop::combat::death::handle_appearing;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::space::{instances, timed_hunting};
use crate::model::components::player::LastFolkNpc;
use crate::model::components::space::InstanceSpawn;
use crate::network::server_packets::opcodes;

const PLAYER: i32 = 4001;
/// Inside `giran_town_peace1`.
const GIRAN: (i32, i32, i32) = (78000, 148000, -3500);
const GROWN: i32 = 34307;
const TIND: i32 = 34308;
const BOOJUDU: i32 = 25952;

/// A level-80 player who has just entered the Training Zone from the window.
fn entered() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        Arc::new(crate::scripts::timed_hunting::TimedHunting),
        Arc::new(crate::scripts::training_zone::TrainingZone),
    ]));
    let (x, y, z) = GIRAN;
    let rx = ingame_player(&mut world, 1, PLAYER, x, y, z);
    set_level(&mut world, PLAYER, 80);
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 1_000_000);
    zones::revalidate_zone(&mut world, PLAYER, true);
    timed_hunting::handle_enter(&mut world, 1, &108i32.to_le_bytes());
    handle_appearing(&mut world, 1);
    let inst = instance_of(&world, PLAYER);
    assert_ne!(inst, 0);
    (world, rx, inst)
}

/// Stand next to `npc` and make it the bypass origin.
fn talk_to(world: &mut World, npc: i32) {
    let p = *world.objects.get_component::<Position>(&npc).unwrap();
    let me = world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap();
    (me.x, me.y, me.z) = (p.x + 50, p.y, p.z);
    world.objects.add_components(&PLAYER, LastFolkNpc(npc));
}

fn script(world: &mut World, event: &str) {
    crate::game_loop::client::bypass::handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("Script TrainingZone {event}")),
    );
}

/// The instance's live NPCs of template group `name`.
fn group_npcs(world: &World, inst: i32, name: &str) -> usize {
    let template = world.data.instance_templates.get(228).unwrap();
    world
        .instances
        .get(inst)
        .unwrap()
        .npcs
        .iter()
        .filter(|oid| {
            world
                .objects
                .get_component::<InstanceSpawn>(oid)
                .is_some_and(|s| template.groups[s.group_idx].name == name)
        })
        .count()
}

fn has_buff(world: &World, skill_id: i32) -> bool {
    abnormal::has_buff(world, PLAYER, skill_id)
}

#[test]
fn entering_buffs_starts_the_timer_and_arms_the_boss() {
    let (mut world, mut rx, _) = entered();
    assert!(has_buff(&world, 48489), "Sayha Sustentation");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_SEND_UI_EVENT))
    );
    assert_eq!(world.script_timers.len(), 1, "SPAWN_BOSS");

    // Grown sees them, then shouts every 11 seconds; a second sighting does
    // not start a second chain.
    crate::game_loop::quests::handle_creature_see_sweep(&mut world);
    crate::game_loop::quests::handle_creature_see_sweep(&mut world);
    assert_eq!(world.script_timers.len(), 2, "npc_talk");
    let shouts = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx)
            .iter()
            .filter(|p| {
                p[0] == opcodes::NPC_SAY && i32::from_le_bytes(p[5..9].try_into().unwrap()) == 23
            })
            .count()
    };
    advance_ticks(&mut world, 25);
    assert_eq!(shouts(&mut rx), 1);
    advance_ticks(&mut world, 110);
    assert_eq!(shouts(&mut rx), 1);
}

#[test]
fn grown_swaps_the_hunting_ground_and_its_respawns() {
    let (mut world, _rx, inst) = entered();
    let grown = world
        .instances
        .get(inst)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .find(|&o| crate::game_loop::npc::npc_id_of(&world, o) == Some(GROWN));
    talk_to(&mut world, grown.unwrap());
    script(&mut world, "choose_zone 1");
    let first = group_npcs(&world, inst, "MOBS_1");
    assert!(first > 0, "`Mobs_1` matches `MOBS_1`");

    // One of them dies and waits on its 30-second respawn.
    let template = world.data.instance_templates.get(228).unwrap();
    let victim = world
        .instances
        .get(inst)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .find(|oid| {
            world
                .objects
                .get_component::<InstanceSpawn>(oid)
                .is_some_and(|s| template.groups[s.group_idx].name == "MOBS_1")
        });
    let victim = victim.unwrap();
    instances::schedule_respawn(&mut world, victim);
    crate::game_loop::npc::despawn_npc_by_oid(&mut world, victim);

    script(&mut world, "choose_zone 2");
    assert_eq!(group_npcs(&world, inst, "MOBS_1"), 0);
    assert!(group_npcs(&world, inst, "MOBS_2") > 0);
    advance_ticks(&mut world, 310);
    assert_eq!(
        group_npcs(&world, inst, "MOBS_1"),
        0,
        "the despawned line does not come back"
    );
    assert_eq!(world.instances.get_var(inst, "EndTime"), 2);
}

#[test]
fn the_boss_comes_after_fifty_minutes_and_stays_dead() {
    let (mut world, mut rx, inst) = entered();
    let grown = world
        .instances
        .get(inst)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .find(|&o| crate::game_loop::npc::npc_id_of(&world, o) == Some(GROWN));
    talk_to(&mut world, grown.unwrap());
    script(&mut world, "choose_zone 1");
    drain(&mut rx);
    advance_ticks(&mut world, 30_000);
    let boss = world
        .instances
        .get(inst)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .find(|&o| crate::game_loop::npc::npc_id_of(&world, o) == Some(BOOJUDU));
    let boss = boss.expect("Boojudu");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_SHOW_SCREEN_MESSAGE))
    );
    let spawn_id = world
        .objects
        .get_component::<InstanceSpawn>(&boss)
        .unwrap()
        .spawn_id;
    assert!(
        !world
            .instances
            .get(inst)
            .unwrap()
            .respawning
            .contains_key(&spawn_id),
        "stopRespawn"
    );
}

#[test]
fn tind_asks_for_a_ground_first() {
    let (mut world, mut rx, inst) = entered();
    let tind = world
        .instances
        .get(inst)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .find(|&o| crate::game_loop::npc::npc_id_of(&world, o) == Some(TIND));
    talk_to(&mut world, tind.unwrap());
    drain(&mut rx);
    crate::game_loop::quests::notify_first_talk(&mut world, 1, PLAYER, tind.unwrap(), TIND);
    let html = served_html(&mut rx).expect("html");
    assert!(html.contains("You did not decide where to train yet?"));

    let grown = world
        .instances
        .get(inst)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .find(|&o| crate::game_loop::npc::npc_id_of(&world, o) == Some(GROWN));
    talk_to(&mut world, grown.unwrap());
    script(&mut world, "choose_zone 1");
    talk_to(&mut world, tind.unwrap());
    drain(&mut rx);
    crate::game_loop::quests::notify_first_talk(&mut world, 1, PLAYER, tind.unwrap(), TIND);
    let html = served_html(&mut rx).expect("html");
    assert!(
        html.contains("teleport_to_farm_zone"),
        "the start-room Tind"
    );
    script(&mut world, "teleport_to_farm_zone");
    handle_appearing(&mut world, 1);
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    assert_eq!((p.x, p.y), (-56318, 13566));
    assert_eq!(instance_of(&world, PLAYER), inst);
}

#[test]
fn leaving_hides_the_timer_strips_the_buffs_and_closes_the_zone_twice() {
    let (mut world, mut rx, _) = entered();
    drain(&mut rx);
    instances::exit(&mut world, PLAYER);
    assert!(!has_buff(&world, 48489));
    let out = drain(&mut rx);
    let exits = out
        .iter()
        .filter(|p| is_ex(p, opcodes::EX_TIME_RESTRICT_FIELD_USER_EXIT))
        .count();
    assert!(exits >= 2, "onInstanceLeave is registered twice");
}

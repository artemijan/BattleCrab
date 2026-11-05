//! E12.4d: the Essence `ai/bosses` scripts on the real dist.

use super::*;
use crate::game_loop::quests;
use crate::model::components::combat::{CoreAiDisabled, Immobilized, NoReturnToSpawn};
use crate::model::components::player::AdminFlags;
use crate::model::grand_boss::GrandBoss;

const ME: i32 = 6601;
const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
/// 2026-11-01 00:00 UTC, a Sunday.
const SUNDAY: i64 = 1_793_491_200_000;

fn setup() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.quests = std::sync::Arc::new(crate::scripts::build_registry());
    world.id_pool = 0x4800_0000..0x4800_1000;
    let rx = ingame_player(&mut world, 1, ME, 125700, 116850, -3888);
    (world, rx)
}

fn npc_id_of(world: &World, oid: i32) -> i32 {
    game_loop::npc::npc_template(world, oid).map_or(0, |t| t.id)
}

fn invul(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&oid)
        .is_some_and(|f| f.invul)
}

fn my_count(world: &World, item_id: i32) -> i64 {
    crate::game_loop::character::inventory::count_of(world, ME, item_id)
}

fn my_xy(world: &World) -> (i32, i32) {
    let p = crate::game_loop::space::position::pos_of(world, ME).unwrap();
    (p.0, p.1)
}

fn kill(world: &mut World, oid: i32) {
    let npc_id = npc_id_of(world, oid);
    if let Some(v) = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&oid)
    {
        v.dead = true;
        v.cur_hp = 0.0;
    }
    quests::notify_kill(world, ME, oid, npc_id, false);
}

/// The grand-boss row as the DB hands it over, then the boot hook.
fn boot_antharas(world: &mut World, now: i64, status: i32, respawn_time: i64, hp: f64) {
    world.forced_now_millis = Some(now);
    world.grand_bosses.insert(
        29068,
        GrandBoss {
            boss_id: 29068,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time,
            current_hp: hp,
            current_mp: 0.0,
            status,
        },
    );
    quests::dispatch::notify_grand_bosses_loaded(world);
}

fn antharas(world: &World) -> i32 {
    world.antharas.antharas.expect("Antharas is up")
}

fn script_bypass(world: &mut World, npc: i32, cmd: &str) {
    world
        .objects
        .add_components(&ME, crate::model::components::player::LastFolkNpc(npc));
    handle_request_bypass_to_server(world, 1, &bypass_body(cmd));
}

fn html_of(sent: &[Vec<u8>]) -> String {
    sent.iter().filter_map(|p| decode_npc_html(p)).collect()
}

/// A Sunday-evening boot with the boss ALIVE: stage-1 Antharas at his spot,
/// invulnerable behind eight frozen eggs, rooted, and due to leave at 21:00.
#[test]
fn antharas_comes_up_at_boot_behind_eight_eggs() {
    let (mut world, _rx) = setup();
    boot_antharas(&mut world, SUNDAY + 20 * HOUR + 10 * 60_000, 0, 0, 0.0);
    let boss = antharas(&world);
    assert_eq!(npc_id_of(&world, boss), 29151);
    let p = crate::game_loop::space::position::pos_of(&world, boss).unwrap();
    assert_eq!((p.0, p.1), (125787, 126452));
    assert!(invul(&world, boss));
    assert!(world.objects.has_component::<NoReturnToSpawn>(&boss));
    assert_eq!(world.grand_boss_npcs.get(&29068), Some(&boss));

    let eggs = world.npcs_with_id(18654).to_vec();
    assert_eq!(eggs.len(), 8);
    for egg in &eggs {
        assert!(world.objects.has_component::<CoreAiDisabled>(egg));
        assert!(world.objects.has_component::<Immobilized>(egg));
    }
    assert!(world.script_timers.has_shared("DESPAWN_ANTHARAS"));
    assert!(world.script_timers.has_shared("SET_REGEN"));
    assert_eq!(
        crate::game_loop::upkeep::global_vars::get_i64(&world, "ANTHARAS_PREVIOUS_STAGE", 0),
        1
    );
}

/// A restart mid-fight at the same stage keeps his stored HP.
#[test]
fn a_restart_at_the_same_stage_keeps_his_hp() {
    let (mut world, _rx) = setup();
    crate::game_loop::upkeep::global_vars::set(&mut world, "ANTHARAS_PREVIOUS_STAGE", 1);
    boot_antharas(&mut world, SUNDAY + 20 * HOUR, 0, 0, 1234.0);
    let boss = antharas(&world);
    let hp = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&boss)
        .unwrap()
        .cur_hp;
    assert_eq!(hp, 1234.0);
}

/// Past 21:00 he is marked dead and waits for next Sunday 20:00. Any day
/// before 21:00 would have brought him up (the day check is commented out).
#[test]
fn a_late_boot_waits_for_next_sunday() {
    let (mut world, _rx) = setup();
    boot_antharas(&mut world, SUNDAY + 21 * HOUR + 60_000, 0, 0, 0.0);
    assert!(world.antharas.antharas.is_none());
    assert!(world.npcs_with_id(29151).is_empty());
    let row = world.grand_bosses.get(&29068).unwrap();
    assert_eq!(row.status, 1);
    assert_eq!(row.respawn_time, SUNDAY + 7 * DAY + 20 * HOUR);
    assert!(world.script_timers.has_shared("CLEAR_STATUS"));

    let (mut world, _rx) = setup();
    boot_antharas(&mut world, SUNDAY + 2 * DAY + 10 * HOUR, 1, 0, 0.0);
    assert!(world.antharas.antharas.is_some(), "a Tuesday boot");
    assert_eq!(world.grand_bosses.get(&29068).unwrap().status, 0);
}

/// Each egg calls a Tarask Dragon onto its killer; the last one lifts his
/// invulnerability.
#[test]
fn breaking_the_eggs_calls_dragons_and_drops_his_shield() {
    let (mut world, _rx) = setup();
    boot_antharas(&mut world, SUNDAY + 20 * HOUR, 0, 0, 0.0);
    let boss = antharas(&world);
    // The killer stands in the arena, by the eggs.
    crate::game_loop::combat::death::teleport_player(&mut world, ME, 125787, 126000, -3952);
    let eggs = world.npcs_with_id(18654).to_vec();
    kill(&mut world, eggs[0]);
    let dragons = world.npcs_with_id(29148).to_vec();
    assert_eq!(dragons.len(), 1);
    let hate = world
        .objects
        .get_component::<crate::model::npc::AggroList>(&dragons[0])
        .and_then(|a| a.0.get(&ME).map(|e| e.hate))
        .unwrap_or(0.0);
    assert!(hate >= 999.0, "hate {hate}");
    assert!(world.objects.has_component::<NoReturnToSpawn>(&dragons[0]));
    assert!(invul(&world, boss));
    for egg in &eggs[1..] {
        kill(&mut world, *egg);
    }
    assert_eq!(world.npcs_with_id(29148).len(), 8);
    assert!(!invul(&world, boss));
}

/// The kill: next stage, Herphah at the body, and her reward once per
/// eligible player.
#[test]
fn killing_antharas_brings_herphah_with_the_reward() {
    let (mut world, mut rx) = setup();
    boot_antharas(&mut world, SUNDAY + 20 * HOUR, 0, 0, 0.0);
    let boss = antharas(&world);
    kill(&mut world, boss);

    let row = world.grand_bosses.get(&29068).unwrap();
    assert_eq!(row.status, 1);
    assert_eq!(row.respawn_time, SUNDAY + 7 * DAY + 20 * HOUR);
    assert_eq!(
        crate::game_loop::upkeep::global_vars::get_i64(&world, "ANTHARAS_STAGE", 1),
        2
    );
    let herphah = world.npcs_with_id(34241).to_vec();
    assert_eq!(herphah.len(), 1);

    drain(&mut rx);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, herphah[0], 34241);
    assert_eq!(my_count(&world, 96350), 1);
    assert!(html_of(&drain(&mut rx)).is_empty(), "no page at the body");
    quests::dispatch::notify_first_talk(&mut world, 1, ME, herphah[0], 34241);
    assert_eq!(my_count(&world, 96350), 1, "once");
}

/// Herphah at the entrance: her page, the level gate and the vortex.
#[test]
fn herphah_at_the_entrance_sends_level_85s_into_the_fight() {
    let (mut world, mut rx) = setup();
    let herphah =
        game_loop::npc::spawn_npc_at(&mut world, 34241, 125680, 116822, -3888, 0).unwrap();
    drain(&mut rx);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, herphah, 34241);
    assert!(html_of(&drain(&mut rx)).contains("Shh, be quiet!"));

    set_level(&mut world, ME, 80);
    script_bypass(&mut world, herphah, "Script Antharas TELEPORT_INSIDE_LIST");
    assert!(html_of(&drain(&mut rx)).contains("too weak"));
    set_level(&mut world, ME, 85);
    script_bypass(&mut world, herphah, "Script Antharas TELEPORT_INSIDE_LIST");
    assert!(html_of(&drain(&mut rx)).contains("not the right time"));

    boot_antharas(&mut world, SUNDAY + 20 * HOUR, 0, 0, 0.0);
    script_bypass(&mut world, herphah, "Script Antharas TELEPORT_INSIDE_LIST");
    assert!(html_of(&drain(&mut rx)).contains("Move to 12 o'clock"));
    script_bypass(&mut world, herphah, "Script Antharas TELEPORT_12");
    let (x, y) = my_xy(&world);
    assert!(
        (x - 125912).abs() <= 50 && (y - 121272).abs() <= 50,
        "{x},{y}"
    );
}

/// Stepping into Dragon Valley's tax zone lights the vortex emitter.
#[test]
fn the_entrance_zone_lights_the_vortex() {
    let (mut world, mut rx) = setup();
    set_position(&mut world, ME, (83400, 148600, -3400));
    crate::game_loop::space::zones::revalidate_zone(&mut world, ME, true);
    drain(&mut rx);
    set_position(&mut world, ME, (125675, 116869, -3888));
    crate::game_loop::space::zones::revalidate_zone(&mut world, ME, true);
    let on = crate::network::enter_world::event_trigger(23210002, true);
    assert!(drain(&mut rx).iter().any(|p| p[..] == on[..]));
}

/// A melee hit lands the attacker on the script-wide threat table at
/// `damage × 1000` plus up to 3000.
#[test]
fn a_melee_hit_goes_on_the_threat_table() {
    let (mut world, _rx) = setup();
    boot_antharas(&mut world, SUNDAY + 20 * HOUR, 0, 0, 0.0);
    let boss = antharas(&world);
    world.quest_attack_damage = 10;
    quests::notify_attack(&mut world, ME, boss, 29151, None, false);
    let slot = world
        .antharas
        .attackers
        .iter()
        .find(|s| s.0 == ME)
        .copied()
        .expect("on the table");
    assert!((10_000..13_000).contains(&slot.1), "{}", slot.1);
}

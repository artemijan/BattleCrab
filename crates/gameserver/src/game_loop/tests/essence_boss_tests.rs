//! E12.4d and e: the Essence `ai/bosses` scripts and instances on the real
//! dist.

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

/// A grand-boss row as the DB hands it over.
fn boss_row(
    world: &mut World,
    boss_id: i32,
    status: i32,
    respawn_time: i64,
    loc: (i32, i32, i32),
    hp: f64,
) {
    world.grand_bosses.insert(
        boss_id,
        GrandBoss {
            boss_id,
            loc_x: loc.0,
            loc_y: loc.1,
            loc_z: loc.2,
            heading: 0,
            respawn_time,
            current_hp: hp,
            current_mp: 0.0,
            status,
        },
    );
}

/// The Antharas row, then the boot hook.
fn boot_antharas(world: &mut World, now: i64, status: i32, respawn_time: i64, hp: f64) {
    world.forced_now_millis = Some(now);
    boss_row(world, 29068, status, respawn_time, (0, 0, 0), hp);
    quests::dispatch::notify_grand_bosses_loaded(world);
}

/// One simple boss's row at `now`, then the boot hook.
fn boot_boss(
    world: &mut World,
    boss_id: i32,
    status: i32,
    respawn_time: i64,
    loc: (i32, i32, i32),
) {
    world.forced_now_millis = Some(SUNDAY);
    boss_row(world, boss_id, status, respawn_time, loc, 0.0);
    quests::dispatch::notify_grand_bosses_loaded(world);
}

fn the_one(world: &World, npc_id: i32) -> i32 {
    let all = world.npcs_with_id(npc_id).to_vec();
    assert_eq!(all.len(), 1, "one {npc_id}");
    all[0]
}

fn xy_of(world: &World, oid: i32) -> (i32, i32) {
    let p = crate::game_loop::space::position::pos_of(world, oid).unwrap();
    (p.0, p.1)
}

fn hours_until(world: &World, boss_id: i32) -> f64 {
    let row = world.grand_bosses.get(&boss_id).unwrap();
    (row.respawn_time - SUNDAY) as f64 / HOUR as f64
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

const CORE: i32 = 29006;
const CORE_MINIONS: [i32; 3] = [29007, 29008, 29011];

fn core_minions(world: &World) -> usize {
    CORE_MINIONS
        .iter()
        .map(|&id| world.npcs_with_id(id).len())
        .sum()
}

/// Core comes up rooted at his stored spot with nineteen script minions, plus
/// the seventeen `Privates` of his template.
#[test]
fn core_comes_up_with_nineteen_minions() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, CORE, 0, 0, (17726, 108915, -6480));
    let core = the_one(&world, CORE);
    assert_eq!(xy_of(&world, core), (17726, 108915));
    assert!(world.objects.has_component::<Immobilized>(&core));
    assert_eq!(world.grand_boss_npcs.get(&CORE), Some(&core));
    assert_eq!(core_minions(&world), 19 + 17);
    assert_eq!(world.core.minions.len(), 19);
    for m in &world.core.minions {
        assert!(
            world
                .objects
                .has_component::<game_loop::npc::minions::RaidMinion>(m)
        );
    }
}

/// A minion killed while Core lives comes back a minute later where it fell.
#[test]
fn a_core_minion_returns_where_it_fell() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, CORE, 0, 0, (17726, 108915, -6480));
    let victim = world.core.minions[0];
    let victim_id = npc_id_of(&world, victim);
    set_position(&mut world, victim, (17800, 109000, -6480));
    kill(&mut world, victim);
    assert_eq!(world.core.minions.len(), 18);
    advance_ticks(&mut world, 599);
    assert_eq!(world.core.minions.len(), 18, "not before the minute");
    advance_ticks(&mut world, 2);
    assert_eq!(world.core.minions.len(), 19);
    let back = *world.core.minions.last().unwrap();
    assert_eq!(npc_id_of(&world, back), victim_id);
    assert_eq!(xy_of(&world, back), (17800, 109000));
}

/// Core's death: two exit cubes, the 60 h ± 24 h window, and his minions gone
/// 20 s later.
#[test]
fn killing_core_opens_the_cubes_and_clears_the_minions() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, CORE, 0, 0, (17726, 108915, -6480));
    let core = the_one(&world, CORE);
    let minions = world.core.minions.clone();
    kill(&mut world, core);
    assert_eq!(world.npcs_with_id(899099).len(), 2);
    assert_eq!(world.grand_bosses.get(&CORE).unwrap().status, 1);
    let w = world.cfg.grand_boss.core;
    let h = hours_until(&world, CORE);
    let (lo, hi) = (
        f64::from(w.interval_hours - w.random_hours),
        f64::from(w.interval_hours + w.random_hours),
    );
    assert!((lo..=hi).contains(&h), "{h} h");
    assert!(world.script_timers.has_shared("core_unlock"));
    advance_ticks(&mut world, 199);
    assert!(
        world
            .objects
            .has_component::<crate::model::npc::Npc>(&minions[0])
    );
    advance_ticks(&mut world, 2);
    for m in minions {
        assert!(!world.objects.has_component::<crate::model::npc::Npc>(&m));
    }
    assert!(world.core.minions.is_empty());
}

const ZAKEN: i32 = 29022;

/// Zaken always comes up at his fixed point, whatever the row says; a window
/// still running waits, an elapsed one spawns him.
#[test]
fn zaken_spawns_at_his_point_or_waits_out_his_window() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, ZAKEN, 0, 0, (10, 20, 30));
    assert_eq!(xy_of(&world, the_one(&world, ZAKEN)), (42675, 207567));

    let (mut world, _rx) = setup();
    boot_boss(&mut world, ZAKEN, 1, SUNDAY + HOUR, (0, 0, 0));
    assert!(world.npcs_with_id(ZAKEN).is_empty());
    assert!(world.script_timers.has_shared("zaken_unlock"));

    let (mut world, _rx) = setup();
    boot_boss(&mut world, ZAKEN, 1, SUNDAY - 1, (0, 0, 0));
    the_one(&world, ZAKEN);
    assert_eq!(world.grand_bosses.get(&ZAKEN).unwrap().status, 0);

    let zaken = the_one(&world, ZAKEN);
    kill(&mut world, zaken);
    let h = hours_until(&world, ZAKEN);
    assert!((120.0..=216.0).contains(&h), "{h} h");
}

const ORFEN: i32 = 29014;

/// An attacker 300–1000 away can be dragged onto Orfen and paralysed.
#[test]
fn orfen_drags_a_distant_attacker() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, ORFEN, 0, 0, (55024, 17368, -5412));
    let orfen = the_one(&world, ORFEN);
    crate::game_loop::combat::death::teleport_player(&mut world, ME, 55524, 17368, -5412);
    world.forced_rolls.borrow_mut().extend([0, 0]);
    quests::notify_attack(&mut world, ME, orfen, ORFEN, None, false);
    let (x, y) = my_xy(&world);
    assert!(
        (x - 55024).abs() <= 150 && (y - 17368).abs() <= 150,
        "dragged to {x},{y}"
    );
}

/// A beneficial cast near her gets the same treatment.
#[test]
fn orfen_drags_a_nearby_buffer() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, ORFEN, 0, 0, (55024, 17368, -5412));
    let orfen = the_one(&world, ORFEN);
    let skill = crate::game_loop::skills::skill_by_id(&world, 8, 1).unwrap();
    assert!(skill.effect_point > 0);
    crate::game_loop::combat::death::teleport_player(&mut world, ME, 55824, 17368, -5412);
    world.forced_rolls.borrow_mut().extend([0, 3]);
    quests::dispatch::notify_skill_see(&mut world, ME, orfen, ORFEN, 8);
    let (x, y) = my_xy(&world);
    assert!(
        (x - 55024).abs() <= 150 && (y - 17368).abs() <= 150,
        "dragged to {x},{y}"
    );
}

const QUEEN_ANT: i32 = 29001;

/// A row the DB hands over brings the Queen up at her nest, whatever the
/// stored location (zone 12012 is the Interlude nest), with her nurses, her
/// guards and the larva.
#[test]
fn the_queen_comes_up_at_her_nest_with_her_brood() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SUNDAY);
    handle_db_event(
        &mut world,
        DbEvent::GrandBossesLoaded {
            bosses: vec![GrandBoss {
                boss_id: QUEEN_ANT,
                loc_x: 93000,
                loc_y: 9000,
                loc_z: -3904,
                heading: 0,
                respawn_time: 0,
                current_hp: 0.0,
                current_mp: 0.0,
                status: 0,
            }],
        },
    );
    let queen = the_one(&world, QUEEN_ANT);
    assert_eq!(xy_of(&world, queen), (93069, 8925));
    assert_eq!(world.queen_ant.queen, Some(queen));
    let larva = the_one(&world, 29002);
    assert_eq!(xy_of(&world, larva), (-21600, 179482));
    assert!(world.objects.has_component::<Immobilized>(&larva));
    assert_eq!(world.queen_ant.nurses.len(), 6);
    assert_eq!(world.npcs_with_id(29005).len(), 8);
    for n in &world.queen_ant.nurses {
        assert!(world.objects.has_component::<CoreAiDisabled>(n));
    }
    assert!(world.script_timers.has_shared("heal"));
}

/// Her death takes the larva and arms the 36 h ± 17 h window.
#[test]
fn killing_the_queen_takes_the_larva() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, QUEEN_ANT, 0, 0, (93069, 8925, -3904));
    let queen = the_one(&world, QUEEN_ANT);
    kill(&mut world, queen);
    assert!(world.npcs_with_id(29002).is_empty());
    assert!(world.queen_ant.queen.is_none());
    assert!(world.queen_ant.nurses.is_empty());
    assert!(world.script_timers.has_shared("queen_unlock"));
    assert!(!world.script_timers.has_shared("heal"));
    let h = hours_until(&world, QUEEN_ANT);
    assert!((19.0..=53.0).contains(&h), "{h} h");
}

/// A nurse killed while the Queen lives is back ten seconds later.
#[test]
fn a_dead_nurse_returns_in_ten_seconds() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, QUEEN_ANT, 0, 0, (93069, 8925, -3904));
    let nurse = world.queen_ant.nurses[0];
    kill(&mut world, nurse);
    assert_eq!(world.queen_ant.nurses.len(), 5);
    advance_ticks(&mut world, 101);
    assert_eq!(world.queen_ant.nurses.len(), 6);
}

/// `//respawnall` re-runs the boss scripts, so their bosses come back.
#[test]
fn respawnall_brings_the_script_bosses_back() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, ZAKEN, 0, 0, (0, 0, 0));
    world.data.admin = crate::data::AdminData::load_from(crate::data::DIST_GAME);
    let mut gm_rx = ingame_player_access(&mut world, 2, 7207, 100);
    drain(&mut gm_rx);
    on_packet(
        &mut world,
        2,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("respawnall"),
        ]
        .concat(),
    );
    on_packet(
        &mut world,
        2,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
    let texts: Vec<String> = drain(&mut gm_rx)
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert!(texts.iter().any(|t| t.contains("respawned")), "{texts:?}");
    the_one(&world, ZAKEN);
}

const BAIUM: i32 = 29020;
const BAIUM_STONE: i32 = 29025;
const ARCHANGEL: i32 = 29021;
/// Inside zone 70051, where the vortex drops a fabric bearer.
const ROOFTOP: (i32, i32, i32) = (114077, 15882, 10078);

fn baium_status(world: &World) -> i32 {
    world.grand_bosses.get(&BAIUM).unwrap().status
}

/// Boot: ALIVE puts the statue up, WAITING folds to ALIVE with nothing
/// spawned, DEAD waits out the window or brings the statue back.
#[test]
fn baium_boots_by_status() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, BAIUM, 0, 0, (0, 0, 0));
    assert_eq!(xy_of(&world, the_one(&world, BAIUM_STONE)), (116033, 17447));

    let (mut world, _rx) = setup();
    boot_boss(&mut world, BAIUM, 1, 0, (0, 0, 0));
    assert_eq!(baium_status(&world), 0);
    assert!(world.npcs_with_id(BAIUM_STONE).is_empty());

    let (mut world, _rx) = setup();
    boot_boss(&mut world, BAIUM, 3, SUNDAY + HOUR, (0, 0, 0));
    assert!(world.npcs_with_id(BAIUM_STONE).is_empty());
    assert!(world.script_timers.has_shared("CLEAR_STATUS"));

    let (mut world, _rx) = setup();
    boot_boss(&mut world, BAIUM, 3, SUNDAY - 1, (0, 0, 0));
    the_one(&world, BAIUM_STONE);
    assert_eq!(baium_status(&world), 0);
}

/// A crash mid-fight brings the live boss back where he stood, with his HP
/// and five archangels.
#[test]
fn a_fight_in_progress_is_restored_at_boot() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SUNDAY);
    boss_row(&mut world, BAIUM, 2, 0, (116000, 17400, 10107), 5000.0);
    quests::dispatch::notify_grand_bosses_loaded(&mut world);
    let baium = the_one(&world, BAIUM);
    assert_eq!(xy_of(&world, baium), (116000, 17400));
    let hp = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&baium)
        .unwrap()
        .cur_hp;
    assert_eq!(hp, 5000.0);
    assert_eq!(world.npcs_with_id(ARCHANGEL).len(), 5);
    assert_eq!(world.baium.baium, Some(baium));
}

/// The Angelic Vortex: dead, busy, no fabric, or across with the fabric
/// taken.
#[test]
fn the_vortex_takes_a_fabric_bearer_to_the_rooftop() {
    let (mut world, mut rx) = setup();
    boot_boss(&mut world, BAIUM, 0, 0, (0, 0, 0));
    let vortex = game_loop::npc::spawn_npc_at(&mut world, 31862, 125700, 116850, -3888, 0).unwrap();
    drain(&mut rx);
    script_bypass(&mut world, vortex, "Script Baium ENTER");
    assert!(html_of(&drain(&mut rx)).contains("some special object"));

    give_item(&mut world, ME, 0x4800_0F00, 4295, 2);
    script_bypass(&mut world, vortex, "Script Baium ENTER");
    assert_eq!(my_count(&world, 4295), 1);
    let (x, y) = my_xy(&world);
    assert!(
        (x - 114077).abs() <= 50 && (y - 15882).abs() <= 50,
        "{x},{y}"
    );

    crate::game_loop::combat::death::teleport_player(&mut world, ME, 125700, 116850, -3888);
    world.grand_bosses.get_mut(&BAIUM).unwrap().status = 2;
    drain(&mut rx);
    script_bypass(&mut world, vortex, "Script Baium ENTER");
    assert!(html_of(&drain(&mut rx)).contains("fighting with many people"));
    world.grand_bosses.get_mut(&BAIUM).unwrap().status = 3;
    script_bypass(&mut world, vortex, "Script Baium ENTER");
    assert!(html_of(&drain(&mut rx)).contains("no longer there"));
    assert_eq!(my_count(&world, 4295), 1);
}

/// Waking the statue: the live boss rises held still, the waker is pulled to
/// his feet 16 s in, and 27 s in the archangels arrive and he moves.
#[test]
fn waking_baium_plays_the_scene_and_brings_the_archangels() {
    let (mut world, _rx) = setup();
    boot_boss(&mut world, BAIUM, 0, 0, (0, 0, 0));
    crate::game_loop::combat::death::teleport_player(
        &mut world, ME, ROOFTOP.0, ROOFTOP.1, ROOFTOP.2,
    );
    let stone = the_one(&world, BAIUM_STONE);
    crate::game_loop::combat::death::teleport_player(&mut world, ME, 115950, 17400, 10107);
    script_bypass(&mut world, stone, "Script Baium WAKE_UP");
    assert_eq!(baium_status(&world), 2);
    assert!(world.npcs_with_id(BAIUM_STONE).is_empty());
    let baium = the_one(&world, BAIUM);
    assert!(world.objects.has_component::<CoreAiDisabled>(&baium));
    assert_eq!(world.grand_boss_npcs.get(&BAIUM), Some(&baium));

    advance_ticks(&mut world, 161);
    let (x, y) = my_xy(&world);
    assert!(
        (x - 115910).abs() <= 50 && (y - 17337).abs() <= 50,
        "{x},{y}"
    );
    assert!(world.npcs_with_id(ARCHANGEL).is_empty());
    advance_ticks(&mut world, 110);
    assert_eq!(world.npcs_with_id(ARCHANGEL).len(), 5);
    assert!(!world.objects.has_component::<CoreAiDisabled>(&baium));
}

/// A rooftop kill: DEAD, the exit cube, the 168 h ± 48 h window, and the
/// rooftop cleared when the cube goes. A kill from off the rooftop does
/// nothing.
#[test]
fn killing_baium_on_the_rooftop_opens_the_cube() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SUNDAY);
    boss_row(&mut world, BAIUM, 2, 0, (116033, 17447, 10107), 0.0);
    quests::dispatch::notify_grand_bosses_loaded(&mut world);
    let baium = the_one(&world, BAIUM);

    kill(&mut world, baium);
    assert_eq!(baium_status(&world), 2, "killer off the rooftop");
    assert!(world.npcs_with_id(31842).is_empty());

    crate::game_loop::combat::death::teleport_player(
        &mut world, ME, ROOFTOP.0, ROOFTOP.1, ROOFTOP.2,
    );
    kill(&mut world, baium);
    assert_eq!(baium_status(&world), 3);
    the_one(&world, 31842);
    let h = hours_until(&world, BAIUM);
    assert!((120.0..=216.0).contains(&h), "{h} h");
    assert!(world.script_timers.has_shared("CLEAR_STATUS"));
    assert!(world.script_timers.has_shared("CLEAR_ZONE"));

    advance_ticks(&mut world, 9001);
    assert!(world.npcs_with_id(ARCHANGEL).is_empty());
    let (x, y) = my_xy(&world);
    assert!(y < 23000 && x < 116000 && x > 108000, "sent home: {x},{y}");
}

/// Thirty minutes without a hit: everyone home, the statue back, ALIVE.
#[test]
fn an_idle_fight_puts_the_statue_back() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SUNDAY);
    boss_row(&mut world, BAIUM, 2, 0, (116033, 17447, 10107), 0.0);
    quests::dispatch::notify_grand_bosses_loaded(&mut world);
    crate::game_loop::combat::death::teleport_player(
        &mut world, ME, ROOFTOP.0, ROOFTOP.1, ROOFTOP.2,
    );
    world.forced_now_millis = Some(SUNDAY + 1_800_001);
    advance_ticks(&mut world, 601);
    assert!(world.npcs_with_id(BAIUM).is_empty());
    assert!(world.npcs_with_id(ARCHANGEL).is_empty());
    the_one(&world, BAIUM_STONE);
    assert_eq!(baium_status(&world), 0);
    let (x, _) = my_xy(&world);
    assert!(x < 116000, "sent home");
}

/// A melee hit goes on his three-slot table at `damage × 1000` plus up to
/// 3000.
#[test]
fn a_melee_hit_on_baium_goes_on_his_threat_table() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SUNDAY);
    boss_row(&mut world, BAIUM, 2, 0, (116033, 17447, 10107), 0.0);
    quests::dispatch::notify_grand_bosses_loaded(&mut world);
    let baium = the_one(&world, BAIUM);
    world.quest_attack_damage = 10;
    quests::notify_attack(&mut world, ME, baium, BAIUM, None, false);
    let t = world
        .objects
        .get_component::<crate::game_loop::npc::bosses::boss_threat::BossThreat>(&baium)
        .unwrap();
    let slot = t.slots.iter().find(|s| s.0 == ME).expect("on the table");
    assert!((10_000..13_000).contains(&slot.1), "{}", slot.1);
}

// ── E12.4d4: Frintezza ──────────────────────────────────────────────────

const TOMB: i32 = 205;
const HALL_ALARM: i32 = 18328;
const FRINTEZZA: i32 = 29045;
const SCARLET1: i32 = 29046;
const SCARLET2: i32 = 29047;
const CUBE: i32 = 31843;

/// An invulnerable `ME` inside a fresh tomb.
fn tomb(world: &mut World) -> i32 {
    crate::game_loop::helpers::update_admin_flags(world, ME, |f| f.invul = true);
    let inst = crate::game_loop::space::instances::create_from_template(world, TOMB, ME).unwrap();
    world.instances.add_allowed(inst, ME);
    crate::game_loop::space::instances::enter(world, ME, inst);
    inst
}

fn tomb_status(world: &World, inst: i32) -> i32 {
    world.instances.status(inst)
}

fn kill_all(world: &mut World, ids: &[i32]) {
    for &id in ids {
        for oid in world.npcs_with_id(id).to_vec() {
            if !dead(world, oid) {
                kill(world, oid);
            }
        }
    }
}

fn dead(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&oid)
        .is_none_or(|v| v.dead)
}

fn alive_with_id(world: &World, id: i32) -> Vec<i32> {
    world
        .npcs_with_id(id)
        .iter()
        .copied()
        .filter(|&o| !dead(world, o))
        .collect()
}

fn tomb_door_open(world: &World, inst: i32, door_id: i32) -> bool {
    let i = world.instances.get(inst).unwrap();
    i.doors.iter().any(|oid| {
        world
            .objects
            .get_component::<crate::model::door::Door>(oid)
            .is_some_and(|d| d.door_id == door_id)
            && world
                .objects
                .get_component::<crate::model::components::space::InstanceDoorOpen>(oid)
                .is_some_and(|o| o.0)
    })
}

/// The alarm, the first room, the choir and the second room, down to the
/// minute before the intro.
fn clear_to_frintezza(world: &mut World) -> i32 {
    let inst = tomb(world);
    let alarm = the_one(world, HALL_ALARM);
    kill(world, alarm);
    kill_all(world, &[18329, 18330, 18331, 18332, 18333]);
    kill_all(world, &[18339]);
    kill_all(world, &[18334, 18335, 18336, 18337, 18338]);
    inst
}

/// The minute's wait and the 82 s intro.
fn through_the_intro(world: &mut World) -> i32 {
    let inst = clear_to_frintezza(world);
    advance_ticks(world, 600 + 830);
    inst
}

fn hp_to(world: &mut World, oid: i32, ratio: f64) {
    if let Some(v) = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&oid)
    {
        v.cur_hp = f64::from(v.max_hp) * ratio;
    }
}

/// Parme's tomb opens room by room: the alarm (rooted, no AI) wakes the
/// first room's guards and doors, each cleared stage brings the next, and the
/// second room's fall opens the route and starts the minute's wait.
#[test]
fn the_tomb_opens_room_by_room() {
    let (mut world, _rx) = setup();
    let inst = tomb(&mut world);
    let alarm = the_one(&world, HALL_ALARM);
    assert!(world.objects.has_component::<Immobilized>(&alarm));
    assert!(world.objects.has_component::<CoreAiDisabled>(&alarm));
    assert!(!tomb_door_open(&world, inst, 17130051));

    kill(&mut world, alarm);
    assert_eq!(tomb_status(&world, inst), 1);
    assert!(tomb_door_open(&world, inst, 17130051));
    assert!(!alive_with_id(&world, 18329).is_empty());

    kill_all(&mut world, &[18329, 18330, 18331, 18332, 18333]);
    assert_eq!(tomb_status(&world, inst), 2);
    assert!(tomb_door_open(&world, inst, 17130042));
    assert!(!alive_with_id(&world, 18339).is_empty());

    kill_all(&mut world, &[18339]);
    assert_eq!(tomb_status(&world, inst), 3);
    assert!(tomb_door_open(&world, inst, 17130061));

    kill_all(&mut world, &[18334, 18335, 18336, 18337, 18338]);
    assert_eq!(tomb_status(&world, inst), 4);
    assert!(tomb_door_open(&world, inst, 17130045));
    assert!(world.script_timers.has_event("FRINTEZZA_INTRO_START"));
}

/// The suicidal soldier blowing itself up counts for nothing (Java's
/// `onKill(npc, null)` throws).
#[test]
fn a_self_destructed_soldier_does_not_count() {
    let (mut world, _rx) = setup();
    let inst = tomb(&mut world);
    let alarm = the_one(&world, HALL_ALARM);
    kill(&mut world, alarm);
    let before = world.instances.get_var(inst, "monstersCount");
    let soldier = alive_with_id(&world, 18333)[0];
    quests::dispatch::notify_spell_finished(&mut world, soldier, 18333, 4614, ME);
    assert_eq!(world.instances.get_var(inst, "monstersCount"), before);
}

/// The intro leaves Frintezza invulnerable and AI-less, Scarlet's first form
/// armed with 8204 and fighting, four portraits, their four demons, the
/// cube at the first room's centre and the members free again; the song and
/// demon timers run.
#[test]
fn the_intro_raises_frintezza_and_scarlet() {
    let (mut world, _rx) = setup();
    through_the_intro(&mut world);
    let frintezza = the_one(&world, FRINTEZZA);
    assert!(invul(&world, frintezza));
    assert!(world.objects.has_component::<CoreAiDisabled>(&frintezza));
    let scarlet = the_one(&world, SCARLET1);
    assert!(!invul(&world, scarlet));
    assert!(!world.objects.has_component::<Immobilized>(&scarlet));
    let n = world
        .objects
        .get_component::<crate::model::npc::Npc>(&scarlet)
        .unwrap();
    assert_eq!(n.rhand_override, Some(8204));
    assert_eq!(
        world.npcs_with_id(29048).len() + world.npcs_with_id(29049).len(),
        4
    );
    assert_eq!(
        world.npcs_with_id(29050).len() + world.npcs_with_id(29051).len(),
        4
    );
    assert!(world.npcs_with_id(29052).is_empty() && world.npcs_with_id(29053).is_empty());
    assert_eq!(xy_of(&world, the_one(&world, CUBE)), (-87904, -141296));
    assert!(!world.objects.has_component::<Immobilized>(&ME));
    assert!(world.script_timers.has_event("PLAY_RANDOM_SONG"));
    assert!(world.script_timers.has_event("SPAWN_DEMONS"));
}

/// Every 20 s each standing portrait sends another demon.
#[test]
fn the_portraits_send_demons_every_twenty_seconds() {
    let (mut world, _rx) = setup();
    through_the_intro(&mut world);
    advance_ticks(&mut world, 205);
    assert_eq!(
        world.npcs_with_id(29050).len() + world.npcs_with_id(29051).len(),
        8
    );
}

/// Dewdrop of Destruction on a portrait kills it, and it sends no more
/// demons.
#[test]
fn a_dewdrop_breaks_a_portrait() {
    let (mut world, _rx) = setup();
    let inst = through_the_intro(&mut world);
    let portrait = world.npcs_with_id(29048)[0];
    quests::dispatch::notify_skill_see(&mut world, ME, portrait, 29048, 2276);
    assert!(dead(&world, portrait));
    assert_eq!(
        world.instances.get(inst).unwrap().lists["portraitIdx"].len(),
        3
    );
}

/// Below 80% the first form casts the morph and Frintezza sings; below 20%
/// the scene plays, she dies, and the final form rises where she stood with
/// 7903 in her left hand.
#[test]
fn scarlet_morphs_at_eighty_and_twenty() {
    let (mut world, _rx) = setup();
    through_the_intro(&mut world);
    let scarlet = the_one(&world, SCARLET1);
    let at = xy_of(&world, scarlet);
    hp_to(&mut world, scarlet, 0.7);
    quests::notify_attack(&mut world, ME, scarlet, SCARLET1, None, false);
    assert!(world.script_timers.has_event("SCARLET_FIRST_MORPH"));
    hp_to(&mut world, scarlet, 0.1);
    quests::notify_attack(&mut world, ME, scarlet, SCARLET1, None, false);
    assert!(world.script_timers.has_event("SCARLET_SECOND_MORPH"));
    advance_ticks(&mut world, 240);
    assert!(world.npcs_with_id(SCARLET1).is_empty());
    let second = the_one(&world, SCARLET2);
    let (x, y) = xy_of(&world, second);
    assert!((x - at.0).abs() < 300 && (y - at.1).abs() < 300);
    let n = world
        .objects
        .get_component::<crate::model::npc::Npc>(&second)
        .unwrap();
    assert_eq!(n.lhand_override, Some(7903));
    assert!(invul(&world, second), "still in the scene");
    advance_ticks(&mut world, 200);
    assert!(!invul(&world, second));
    assert!(!world.objects.has_component::<Immobilized>(&ME));
}

/// The final form's death: the portraits and demons fall, the instance
/// finishes, Frintezza dies in the scene and the doors reopen.
#[test]
fn the_final_form_ends_the_tomb() {
    let (mut world, _rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let inst = through_the_intro(&mut world);
    let scarlet = the_one(&world, SCARLET1);
    hp_to(&mut world, scarlet, 0.1);
    quests::notify_attack(&mut world, ME, scarlet, SCARLET1, None, false);
    quests::notify_attack(&mut world, ME, scarlet, SCARLET1, None, false);
    advance_ticks(&mut world, 440);
    let second = the_one(&world, SCARLET2);
    kill(&mut world, second);
    assert!(alive_with_id(&world, 29048).is_empty() && alive_with_id(&world, 29050).is_empty());
    assert!(world.instances.get(inst).unwrap().end_tick.is_some());
    advance_ticks(&mut world, 80);
    assert!(dead(&world, the_one(&world, FRINTEZZA)));
    advance_ticks(&mut world, 170);
    assert!(tomb_door_open(&world, inst, 17130070));
}

/// A member coming back once the route is open lands in Frintezza's room.
#[test]
fn a_returning_member_lands_in_frintezzas_room() {
    let (mut world, _rx) = setup();
    let inst = clear_to_frintezza(&mut world);
    crate::game_loop::space::instances::exit(&mut world, ME);
    crate::game_loop::combat::death::teleport_player(&mut world, ME, 125700, 116850, -3888);
    let guide = game_loop::npc::spawn_npc_at(&mut world, 34258, 125700, 116850, -3888, 0).unwrap();
    script_bypass(&mut world, guide, "Script LastImperialTomb ENTER");
    assert_eq!(crate::game_loop::helpers::instance_of(&world, ME), inst);
    assert_eq!(my_xy(&world), (-87773, -151624));
}

/// Once hit, Scarlet's skill AI ticks every 500 ms; the 5 s retarget always
/// comes back empty; her death stops both timers.
#[test]
fn scarlets_skill_ai_runs_while_she_is_fought() {
    let (mut world, _rx) = setup();
    through_the_intro(&mut world);
    let scarlet = the_one(&world, SCARLET1);
    quests::notify_attack(&mut world, ME, scarlet, SCARLET1, None, false);
    assert!(world.script_timers.has_shared("ATTACK"));
    assert!(world.script_timers.has_shared("RANDOM_TARGET"));
    advance_ticks(&mut world, 51);
    assert_eq!(world.scarlet_van_halisha.target, None);
    assert!(world.scarlet_van_halisha.skill.is_some());
    kill(&mut world, scarlet);
    assert!(!world.script_timers.has_shared("ATTACK"));
    assert!(!world.script_timers.has_shared("RANDOM_TARGET"));
}

// ── E12.4d5: the chaotic bosses ─────────────────────────────────────────

const CHAOTIC: [i32; 4] = [29170, 29171, 29172, 29173];
const SEAL_SPAWN: (i32, i32) = (191512, 21855);

fn seal_monster_count(world: &mut World, set: &str) -> usize {
    let groups = crate::game_loop::npc::spawn_scripts::template_groups_named(world, set);
    let mut n = 0;
    world
        .objects
        .for_each_mut::<&crate::model::npc::Npc>(|npc| {
            if groups.contains(&(npc.spawn_ref.0, npc.spawn_ref.1)) {
                n += 1;
            }
        });
    n
}

const SEAL_SETS: [&str; 4] = [
    "Seal of Shillien Core Monsters",
    "Seal of Shillien Orfen Monsters",
    "Seal of Shillien Queen Ant Monsters",
    "Seal of Shillien Zaken Monsters",
];

/// Boot one second before 20:00.
fn boot_seal(world: &mut World) {
    world.forced_now_millis = Some(SUNDAY + 20 * HOUR - 1000);
    quests::dispatch::notify_load(world);
}

/// At boot no boss stands; one random boss's monster set is up and the
/// seal's look is that boss's.
#[test]
fn the_seal_boots_with_one_bosss_monsters() {
    let (mut world, _rx) = setup();
    boot_seal(&mut world);
    assert!(CHAOTIC.iter().all(|&b| world.npcs_with_id(b).is_empty()));
    let effect = world.chaotic_bosses.zone_effect;
    assert!((2..=5).contains(&effect));
    for (i, set) in SEAL_SETS.iter().enumerate() {
        let up = seal_monster_count(&mut world, set) > 0;
        assert_eq!(up, i as i32 + 2 == effect, "{set}");
    }
}

/// 20:00: a boss spawns at the seal, its set replaces the others, and the
/// look follows it.
#[test]
fn the_daily_boss_comes_at_twenty_hundred() {
    let (mut world, _rx) = setup();
    boot_seal(&mut world);
    world.forced_rolls.borrow_mut().extend([1]);
    advance_ticks(&mut world, 11);
    let boss = the_one(&world, 29171);
    assert_eq!(xy_of(&world, boss), SEAL_SPAWN);
    assert_eq!(world.chaotic_bosses.zone_effect, 3);
    assert!(seal_monster_count(&mut world, SEAL_SETS[1]) > 0);
    for set in [SEAL_SETS[0], SEAL_SETS[2], SEAL_SETS[3]] {
        assert_eq!(seal_monster_count(&mut world, set), 0, "{set}");
    }

    // The next day a standing boss is removed before the new roll.
    advance_ticks(&mut world, 863_980);
    world.forced_rolls.borrow_mut().extend([3]);
    advance_ticks(&mut world, 30);
    assert!(world.npcs_with_id(29171).is_empty());
    the_one(&world, 29173);
    assert!(seal_monster_count(&mut world, SEAL_SETS[3]) > 0);
}

/// A killed boss waits out the overflowed delay (500,654,080 ms); while it
/// waits, a day that rolls it brings no boss.
#[test]
fn a_killed_chaotic_boss_waits_out_the_overflowed_delay() {
    let (mut world, _rx) = setup();
    boot_seal(&mut world);
    world.forced_rolls.borrow_mut().extend([0]);
    advance_ticks(&mut world, 11);
    let core = the_one(&world, 29170);
    kill(&mut world, core);
    assert_eq!(world.chaotic_bosses.spawns.get(&29170), Some(&0));
    assert!(world.script_timers.has_shared("SCHEDULE_SPAWN_29170"));

    advance_ticks(&mut world, 863_980);
    world.forced_rolls.borrow_mut().extend([0]);
    advance_ticks(&mut world, 30);
    assert!(
        alive_with_id(&world, 29170).is_empty(),
        "the waiting spawn is handed back"
    );
    assert_eq!(world.chaotic_bosses.zone_effect, 2);
}

/// Entering the seal or its teleport circle shows the seal's current look.
#[test]
fn entering_the_seal_shows_its_look() {
    let (mut world, mut rx) = setup();
    boot_seal(&mut world);
    world.chaotic_bosses.zone_effect = 4;
    drain(&mut rx);
    set_position(&mut world, ME, (194018, 22904, -3600));
    crate::game_loop::space::zones::revalidate_zone(&mut world, ME, true);
    let look = crate::network::server_packets::ex_client_effect_info(0, 0, 4);
    assert!(drain(&mut rx).iter().any(|p| p[..] == look[..]));
}

// ── E12.4d6: the Tower of Insolence bosses ─────────────────────────────

const ANAIS: i32 = 29207;
const RAMDAL: i32 = 25444;
const MINUTE: i64 = 60_000;

/// Anais comes Monday 22:30 on the rooftop, and a kill waits for next
/// Monday.
#[test]
fn anais_comes_on_monday_night_and_a_kill_waits_a_week() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SUNDAY + DAY + 22 * HOUR + 29 * MINUTE);
    quests::dispatch::notify_load(&mut world);
    assert!(world.npcs_with_id(ANAIS).is_empty());
    assert!(world.script_timers.has_shared("respawn_anais"));
    advance_ticks(&mut world, 601);
    let anais = the_one(&world, ANAIS);
    assert_eq!(xy_of(&world, anais), (115213, 16623));
    assert!(world.npcs_with_id(29208).is_empty(), "Galaxia is Tuesday");

    kill(&mut world, anais);
    assert!(world.script_timers.has_shared("respawn_anais"));
}

/// Nobody kills her: she leaves a minute before next Monday 22:30 and
/// nothing brings her back.
#[test]
fn an_unkilled_anais_leaves_and_stays_gone() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SUNDAY + DAY + 22 * HOUR + 29 * MINUTE);
    quests::dispatch::notify_load(&mut world);
    world.forced_now_millis = Some(SUNDAY + DAY + 22 * HOUR + 30 * MINUTE + 1000);
    advance_ticks(&mut world, 601);
    the_one(&world, ANAIS);
    world.forced_now_millis = Some(SUNDAY + 8 * DAY + 22 * HOUR + 30 * MINUTE);
    advance_ticks(&mut world, 7 * 864_000);
    assert!(alive_with_id(&world, ANAIS).is_empty());
    assert!(!world.script_timers.has_shared("respawn_anais"));
}

/// Ramdal at 16:30; each climb boss's death brings the next one floor up,
/// and Galaxia at the top brings nothing.
#[test]
fn the_ramdal_climb_goes_floor_by_floor() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SUNDAY + 16 * HOUR + 29 * MINUTE);
    quests::dispatch::notify_load(&mut world);
    advance_ticks(&mut world, 601);
    let ramdal = the_one(&world, RAMDAL);
    assert_eq!(xy_of(&world, ramdal), (112565, 16055));
    kill(&mut world, ramdal);
    assert!(world.script_timers.has_shared("respawn_randal"));
    let hallate = the_one(&world, 25220);
    assert_eq!(xy_of(&world, hallate), (114635, 18179));
    let climb = [
        25220, 25968, 25447, 25970, 25092, 25973, 25054, 25976, 25126, 25979, 25143,
    ];
    for (i, &id) in climb.iter().enumerate() {
        let boss = the_one(&world, id);
        kill(&mut world, boss);
        let next = climb.get(i + 1).copied().unwrap_or(25450);
        assert_eq!(alive_with_id(&world, next).len(), 1, "after {id}");
    }
    let galaxia = the_one(&world, 25450);
    assert_eq!(xy_of(&world, galaxia), (113430, 14836));
    let before = world.npcs_by_id.values().map(Vec::len).sum::<usize>();
    kill(&mut world, galaxia);
    assert_eq!(
        world.npcs_by_id.values().map(Vec::len).sum::<usize>(),
        before
    );
}

// ── E12.4d6: Vulcan ─────────────────────────────────────────────────────

const VALATION: i32 = 29246;
const VULCAN: i32 = 29247;
const FIRE_SPIRIT: i32 = 34445;
const ENTRANCE: (i32, i32, i32) = (80251, 233769, -12601);

/// Valation's death brings Vulcan to his lair (unless one is already there)
/// and a Fire Spirit to the body.
#[test]
fn valation_brings_vulcan_and_a_fire_spirit() {
    let (mut world, _rx) = setup();
    let valation =
        game_loop::npc::spawn_npc_at(&mut world, VALATION, 215935, -83962, -14861, 0).unwrap();
    world.forced_rolls.borrow_mut().extend([50]);
    kill(&mut world, valation);
    let vulcan = the_one(&world, VULCAN);
    assert_eq!(xy_of(&world, vulcan), (212586, -115234));
    let spirit = the_one(&world, FIRE_SPIRIT);
    let (x, y) = xy_of(&world, spirit);
    assert!((x - 215935).abs() <= 100 && (y + 83962).abs() <= 100);

    let second =
        game_loop::npc::spawn_npc_at(&mut world, VALATION, 215935, -83962, -14861, 0).unwrap();
    kill(&mut world, second);
    assert_eq!(world.npcs_with_id(VULCAN).len(), 1);
    assert!(world.npcs_with_id(29252).is_empty());
    assert_eq!(world.npcs_with_id(FIRE_SPIRIT).len(), 2);
}

/// At the entrance the spirit offers the furnace; without 50,000 adena it
/// refuses with "Not enough adena", with it the fee goes and the player
/// lands in the furnace.
#[test]
fn the_fire_spirit_sells_the_furnace_passage() {
    let (mut world, mut rx) = setup();
    set_position(&mut world, ME, ENTRANCE);
    let spirit = game_loop::npc::spawn_npc_at(
        &mut world,
        FIRE_SPIRIT,
        ENTRANCE.0 + 50,
        ENTRANCE.1,
        ENTRANCE.2,
        0,
    )
    .unwrap();
    drain(&mut rx);
    script_bypass(&mut world, spirit, "Script FireSpirit ENTER_FURNACE");
    assert!(has_sm(
        &drain(&mut rx),
        crate::network::server_packets::sm_ids::NOT_ENOUGH_ADENA_2
    ));
    assert_eq!(my_xy(&world), (ENTRANCE.0, ENTRANCE.1));

    give_item(&mut world, ME, 0x4800_0F00, 57, 60_000);
    script_bypass(&mut world, spirit, "Script FireSpirit ENTER_FURNACE");
    assert_eq!(my_count(&world, 57), 10_000);
    assert_eq!(my_xy(&world), (216686, -75268));
}

/// Vulcan's first hit summons six souls a second later; the flags stay set
/// for good.
#[test]
fn vulcans_first_hit_summons_the_souls() {
    let (mut world, _rx) = setup();
    // Placed without a zone pass: the lair is a timed hunting zone, which
    // sends a player without a session back out.
    set_position(&mut world, ME, (212586, -115234, -6631));
    let vulcan =
        game_loop::npc::spawn_npc_at(&mut world, VULCAN, 212586, -115234, -6631, 0).unwrap();
    world.forced_rolls.borrow_mut().extend([50, 50]);
    quests::notify_attack(&mut world, ME, vulcan, VULCAN, None, false);
    assert!(world.vulcan.first_soul);
    advance_ticks(&mut world, 11);
    assert_eq!(world.npcs_with_id(34446).len(), 6);
    // The two souls 275 north and south are within 300, but Surveillance
    // has no effects on this datapack, so nothing lands (as in Java).
    let surveil = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&ME)
        .and_then(|b| {
            b.0.iter()
                .find(|e| e.skill_id == 48989)
                .map(|e| e.skill_level)
        });
    assert_eq!(surveil, None);
    assert!(world.vulcan.first_soul && !world.vulcan.second_soul);
}

// ── E12.4d7: Kuka, the Seven Signs raid bosses and Glakias ──────────────

const KUKA: i32 = 25926;
const JISRA: i32 = 25925;
const KHAMIN: i32 = 34173;

/// Booted at 01:30: Kuka comes at 02:50, and the despawn beat set off at
/// 02:00 takes him at 04:00, an hour and ten minutes later.
#[test]
fn kuka_comes_at_ten_to_and_leaves_on_the_boot_beat() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SUNDAY + HOUR + 30 * MINUTE);
    quests::dispatch::notify_load(&mut world);
    advance_ticks(&mut world, 48_001);
    let kuka = the_one(&world, KUKA);
    assert_eq!(xy_of(&world, kuka), (-58974, 135294));
    advance_ticks(&mut world, 41_000);
    the_one(&world, KUKA);
    advance_ticks(&mut world, 1_000);
    assert!(world.npcs_with_id(KUKA).is_empty());
}

/// Kuka's death: the proof for the killer, Jisra set on them, and Kuka due
/// back at the next even :50. Jisra's body goes at once.
#[test]
fn killing_kuka_brings_jisra() {
    let (mut world, _rx) = setup();
    world.forced_now_millis = Some(SUNDAY + 2 * HOUR + 49 * MINUTE);
    quests::dispatch::notify_load(&mut world);
    advance_ticks(&mut world, 601);
    let kuka = the_one(&world, KUKA);
    kill(&mut world, kuka);
    assert!(
        world
            .objects
            .get_component::<crate::model::components::skills::Buffs>(&ME)
            .is_some_and(|b| b.0.iter().any(|e| e.skill_id == 48185))
    );
    let jisra = the_one(&world, JISRA);
    assert_eq!(xy_of(&world, jisra), (-60496, 137347));
    assert!(world.script_timers.has_shared("RESPAWN_KUKA"));
    kill(&mut world, jisra);
    assert!(world.npcs_with_id(JISRA).is_empty());
}

/// Khamin opens the pathway while Kuka is up, and refuses it outside the
/// window with nobody up and no proof.
#[test]
fn khamin_opens_the_pathway_only_in_its_window() {
    let (mut world, mut rx) = setup();
    world.forced_now_millis = Some(SUNDAY + HOUR + 10 * MINUTE);
    set_position(&mut world, ME, (-48564, 140535, -2912));
    let khamin =
        game_loop::npc::spawn_npc_at(&mut world, KHAMIN, -48564, 140585, -2912, 0).unwrap();
    drain(&mut rx);
    script_bypass(&mut world, khamin, "Script Kuka teleport");
    assert!(html_of(&drain(&mut rx)).contains("Nobody can go through the secret pathway now."));
    assert_eq!(my_xy(&world), (-48564, 140535));

    let kuka = game_loop::npc::spawn_npc_at(&mut world, KUKA, -58974, 135294, -2392, 0).unwrap();
    world.kuka.kuka = Some(kuka);
    script_bypass(&mut world, khamin, "Script Kuka teleport");
    assert_eq!(my_xy(&world), (-57406, 136429));
}

const ANAKIM: i32 = 25286;
const LILITH: i32 = 25283;

/// Anakim's spirit lets a lone player in while Anakim is up; Lilith's spirit
/// does not run Anakim's event.
#[test]
fn the_anakim_spirit_lets_a_player_in_while_she_is_up() {
    let (mut world, _rx) = setup();
    let spirit = game_loop::npc::spawn_npc_at(&mut world, 31089, 125700, 116900, -3888, 0).unwrap();
    script_bypass(&mut world, spirit, "Script SevenSignsRBs ANAKIM_ENTER");
    assert_eq!(my_xy(&world), (125700, 116850), "Anakim is not up");

    game_loop::npc::spawn_npc_at(&mut world, ANAKIM, -6675, 18505, -5488, 0).unwrap();
    let wrong = game_loop::npc::spawn_npc_at(&mut world, 31087, 125700, 116800, -3888, 0).unwrap();
    script_bypass(&mut world, wrong, "Script SevenSignsRBs ANAKIM_ENTER");
    assert_eq!(my_xy(&world), (125700, 116850), "not this spirit's page");

    script_bypass(&mut world, spirit, "Script SevenSignsRBs ANAKIM_ENTER");
    assert_eq!(my_xy(&world), (-7283, 19086));
}

/// Anakim's death: an exit spirit at her body for ten minutes and, a second
/// later, Lilith invulnerable for five.
#[test]
fn anakims_death_shields_lilith() {
    let (mut world, _rx) = setup();
    let anakim = game_loop::npc::spawn_npc_at(&mut world, ANAKIM, -6675, 18505, -5488, 0).unwrap();
    let lilith = game_loop::npc::spawn_npc_at(&mut world, LILITH, 185059, -9610, -5488, 0).unwrap();
    kill(&mut world, anakim);
    assert_eq!(xy_of(&world, the_one(&world, 31088)), (-6664, 18501));
    advance_ticks(&mut world, 11);
    assert!(invul(&world, lilith));
    advance_ticks(&mut world, 3000);
    assert!(!invul(&world, lilith));
}

/// Slicing's Glakias in combat: the "below 45" table from the first hit (the
/// fraction is never above 45), slot 0 is Ice Storm Lv. 2.
#[test]
fn glakias_casts_from_the_low_table_at_full_hp() {
    let (mut world, _rx) = setup();
    let glakias =
        game_loop::npc::spawn_npc_at(&mut world, 29138, 125700, 116900, -3888, 0).unwrap();
    let tick = world.tick;
    world
        .objects
        .get_component_mut::<crate::model::components::combat::AttackState>(&glakias)
        .unwrap()
        .stance_until_tick = tick + 150;
    world.forced_rolls.borrow_mut().extend([0, 0]);
    quests::notify_attack(&mut world, ME, glakias, 29138, None, false);
    let casting = world
        .objects
        .get_component::<crate::model::components::combat::Casting>(&glakias)
        .map(|c| (c.0.skill_id, c.0.skill_level));
    assert_eq!(casting, Some((48381, 2)));
}

// ── E12.4e1: Golberg's Room, Queen Ant's Lair and Leona's Dungeon ───────

/// `ME` (invulnerable) inside a fresh instance of `template`.
fn instance_of_template(world: &mut World, template: i32) -> i32 {
    crate::game_loop::helpers::update_admin_flags(world, ME, |f| f.invul = true);
    let inst =
        crate::game_loop::space::instances::create_from_template(world, template, ME).unwrap();
    world.instances.add_allowed(inst, ME);
    crate::game_loop::space::instances::enter(world, ME, inst);
    inst
}

const SORA: i32 = 34091;
const GOLBERG: i32 = 18359;
const GOLBERG_CHEST: i32 = 18357;
const GOLBERG_KEY: i32 = 91636;

/// Sora wants a party, then a key; the key goes even though the room's
/// 18-member minimum turns the party away.
#[test]
fn sora_takes_the_key_before_the_room_refuses_a_party() {
    let (mut world, mut rx) = setup();
    let sora = game_loop::npc::spawn_npc_at(&mut world, SORA, 125750, 116850, -3888, 0).unwrap();
    drain(&mut rx);
    script_bypass(&mut world, sora, "Script GolbergRoom ENTER");
    assert!(html_of(&drain(&mut rx)).contains("at least 2 people"));

    let _rx2 = ingame_player(&mut world, 2, 6602, 125700, 116900, -3888);
    put_in_party(&mut world, ME, 6602);
    script_bypass(&mut world, sora, "Script GolbergRoom ENTER");
    assert!(html_of(&drain(&mut rx)).contains("Golberg Room Key"));

    give_item(&mut world, ME, 0x4800_0F00, GOLBERG_KEY, 1);
    script_bypass(&mut world, sora, "Script GolbergRoom ENTER");
    assert_eq!(my_count(&world, GOLBERG_KEY), 0);
    assert_eq!(crate::game_loop::helpers::instance_of(&world, ME), 0);
}

/// A party of three gets three chests, one a second, and Golberg's death
/// finishes the room.
#[test]
fn golbergs_death_drops_a_chest_a_second_by_party_size() {
    let (mut world, _rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let inst = instance_of_template(&mut world, 207);
    make_party(
        &mut world,
        &[ME, 6602, 6603],
        crate::model::party::LootRule::FindersKeepers,
    );
    let golberg = alive_with_id(&world, GOLBERG)[0];
    kill(&mut world, golberg);
    advance_ticks(&mut world, 60);
    assert_eq!(world.npcs_with_id(GOLBERG_CHEST).len(), 3);
    assert_eq!(world.instances.get_var(inst, "treasureCounter"), 3);
    assert!(world.instances.get(inst).unwrap().end_tick.is_some());
}

const QUEEN_ANT_LAIR: i32 = 217;
const LAIR_QUEEN: i32 = 18020;
const LAIR_NURSE: i32 = 18022;
const LAIR_ESCORT: i32 = 18023;
const JIO: i32 = 34185;

/// Each 10% band brings one wave of three escorts and six nurses.
#[test]
fn the_lair_queen_calls_one_wave_per_band() {
    let (mut world, _rx) = setup();
    instance_of_template(&mut world, QUEEN_ANT_LAIR);
    let queen = the_one(&world, LAIR_QUEEN);
    let escorts = world.npcs_with_id(LAIR_ESCORT).len();
    hp_to(&mut world, queen, 0.85);
    quests::notify_attack(&mut world, ME, queen, LAIR_QUEEN, None, false);
    advance_ticks(&mut world, 11);
    assert_eq!(world.npcs_with_id(LAIR_NURSE).len(), 6);
    assert_eq!(world.npcs_with_id(LAIR_ESCORT).len(), escorts + 3);
    quests::notify_attack(&mut world, ME, queen, LAIR_QUEEN, None, false);
    advance_ticks(&mut world, 11);
    assert_eq!(world.npcs_with_id(LAIR_NURSE).len(), 6);

    hp_to(&mut world, queen, 0.75);
    quests::notify_attack(&mut world, ME, queen, LAIR_QUEEN, None, false);
    advance_ticks(&mut world, 11);
    assert_eq!(world.npcs_with_id(LAIR_NURSE).len(), 12);
}

/// The Queen's death clears the lair and puts Jio by the throne.
#[test]
fn the_lair_queens_death_brings_jio() {
    let (mut world, _rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let inst = instance_of_template(&mut world, QUEEN_ANT_LAIR);
    let queen = the_one(&world, LAIR_QUEEN);
    kill(&mut world, queen);
    assert!(world.npcs_with_id(LAIR_ESCORT).is_empty());
    assert!(world.npcs_with_id(LAIR_QUEEN).is_empty());
    let jio = the_one(&world, JIO);
    assert_eq!(xy_of(&world, jio), (-22130, 182482));
    assert_eq!(crate::game_loop::helpers::instance_of(&world, jio), inst);
    assert!(world.instances.get(inst).unwrap().end_tick.is_some());
}

const LEONA: i32 = 34357;

/// `ME` in Leona's dungeon beside her.
fn leonas_dungeon(world: &mut World) -> (i32, i32) {
    let inst = instance_of_template(world, 236);
    let leona = the_one(world, LEONA);
    set_position(world, ME, (-49100, -245746, -7858));
    (inst, leona)
}

/// The first choice spawns its wave, locks the choice for a minute and
/// starts the run: 60 ranking points a minute. A change swaps the wave.
#[test]
fn leonas_first_difficulty_starts_the_run() {
    let (mut world, mut rx) = setup();
    world.forced_now_millis = Some(SUNDAY);
    let (inst, leona) = leonas_dungeon(&mut world);
    drain(&mut rx);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, leona, LEONA);
    assert!(html_of(&drain(&mut rx)).contains("This is Leona's Dungeon"));

    script_bypass(&mut world, leona, "Script LeonasDungeon setDifficulty1");
    let wave = |world: &World, name| {
        crate::game_loop::space::instances::npcs_of_group(world, inst, name).len()
    };
    assert_eq!(wave(&world, "MOBS_1"), 91);
    drain(&mut rx);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, leona, LEONA);
    assert!(html_of(&drain(&mut rx)).contains("once every 1 minute"));

    advance_ticks(&mut world, 600);
    assert_eq!(world.leonas_dungeon.points.get(&ME), Some(&60));

    world.forced_now_millis = Some(SUNDAY + 61_000);
    script_bypass(&mut world, leona, "Script LeonasDungeon setDifficulty2");
    assert_eq!(wave(&world, "MOBS_1"), 0);
    assert_eq!(wave(&world, "MOBS_2"), 91);
}

/// Leona lends her spear once, and sells her blessings for 50,000 adena.
#[test]
fn leona_lends_her_weapon_and_sells_her_blessings() {
    let (mut world, mut rx) = setup();
    let (_, leona) = leonas_dungeon(&mut world);
    drain(&mut rx);
    script_bypass(&mut world, leona, "Script LeonasDungeon getWeapon");
    assert!(html_of(&drain(&mut rx)).contains("I'll lend you my weapon"));
    assert_eq!(my_count(&world, 97508), 1);
    script_bypass(&mut world, leona, "Script LeonasDungeon getWeapon");
    assert!(html_of(&drain(&mut rx)).contains("You already have my weapon"));

    script_bypass(&mut world, leona, "Script LeonasDungeon getBuff");
    assert!(
        world
            .objects
            .get_component::<crate::model::components::skills::Buffs>(&ME)
            .is_none_or(|b| b.0.iter().all(|e| e.skill_id != 48640))
    );
    give_item(&mut world, ME, 0x4800_0F01, 57, 60_000);
    script_bypass(&mut world, leona, "Script LeonasDungeon getBuff");
    assert_eq!(my_count(&world, 57), 10_000);
    let level = |id| {
        world
            .objects
            .get_component::<crate::model::components::skills::Buffs>(&ME)
            .and_then(|b| b.0.iter().find(|e| e.skill_id == id).map(|e| e.skill_level))
    };
    assert_eq!(level(48640), Some(4));
    assert!(level(48836).is_some_and(|l| (1..=4).contains(&l)));
}

// ── E12.4e2: the Monster Arena and the Water Temple ─────────────────────

const KOLDRUT_JAY: i32 = 34169;
const ARENA_SUPPLIES: i32 = 30204;
const ARENA_CLAN: i32 = 77;

/// `ME` (a GM, level 40) leading clan 77 at `level` and a command channel
/// of one party, beside Koldrut Jay.
fn arena_leader(world: &mut World, level: i32) -> i32 {
    let mut clan = test_clan(ARENA_CLAN, ME);
    clan.level = level;
    clan.members.push(clan_member(ME, "M"));
    world.clans.insert(ARENA_CLAN, clan);
    {
        let p = world.objects.get_component_mut::<Player>(&ME).unwrap();
        p.clan_id = ARENA_CLAN;
        p.access_level = 100;
        p.level = 40;
    }
    let party = make_party(world, &[ME], crate::model::party::LootRule::FindersKeepers);
    world.command_channels.insert(
        1,
        crate::model::command_channel::CommandChannel {
            leader: ME,
            parties: vec![party],
            level: 40,
        },
    );
    game_loop::npc::spawn_npc_at(world, KOLDRUT_JAY, 125750, 116850, -3888, 0).unwrap()
}

/// Koldrut turns away a clan under level 3.
#[test]
fn koldrut_wants_a_level_3_clan() {
    let (mut world, _rx) = setup();
    let koldrut = arena_leader(&mut world, 2);
    script_bypass(
        &mut world,
        koldrut,
        "Script MonsterArena enter_monster_arena",
    );
    assert_eq!(crate::game_loop::helpers::instance_of(&world, ME), 0);
}

/// In the arena the clan's first boss comes after a minute; its death
/// raises the clan's progress and lays out the supplies, one box a minute
/// per player.
#[test]
fn the_arena_brings_the_clans_boss_and_its_supplies() {
    let (mut world, _rx) = setup();
    let koldrut = arena_leader(&mut world, 3);
    script_bypass(
        &mut world,
        koldrut,
        "Script MonsterArena enter_monster_arena",
    );
    let inst = crate::game_loop::helpers::instance_of(&world, ME);
    assert_ne!(inst, 0);
    assert_eq!(
        crate::game_loop::upkeep::global_vars::get_i64(&world, "MA_C77", 0),
        1
    );
    advance_ticks(&mut world, 601);
    assert_eq!(world.instances.status(inst), 1);
    let kutis = the_one(&world, 25794);
    kill(&mut world, kutis);
    assert_eq!(world.instances.status(inst), 2);
    assert_eq!(
        crate::game_loop::upkeep::global_vars::get_i64(&world, "MA_C77", 0),
        2
    );
    let boxes = alive_with_id(&world, ARENA_SUPPLIES);
    assert!(boxes.len() > 1);
    let (x, y) = xy_of(&world, boxes[0]);
    set_position(&mut world, ME, (x + 20, y, -3717));
    script_bypass(&mut world, boxes[0], "Script MonsterArena supply_reward");
    assert_eq!(my_count(&world, 90913), 1);
    assert!(dead(&world, boxes[0]));
    let (x, y) = xy_of(&world, boxes[1]);
    set_position(&mut world, ME, (x + 20, y, -3717));
    script_bypass(&mut world, boxes[1], "Script MonsterArena supply_reward");
    assert_eq!(my_count(&world, 90913), 1);
    assert!(!dead(&world, boxes[1]));
}

/// A clan past stage 4 lights Clan Exuberance at login at stage / 5;
/// leaving the clan takes it away.
#[test]
fn an_arena_clan_logs_in_with_clan_exuberance() {
    let (mut world, _rx) = setup();
    arena_leader(&mut world, 3);
    crate::game_loop::upkeep::global_vars::set(&mut world, "MA_C77", 10);
    quests::notify_login(&mut world, 1, ME);
    let held = |world: &World| {
        world
            .objects
            .get_component::<crate::model::components::skills::OptionSkills>(&ME)
            .and_then(|o| o.0.get(&1867).copied())
    };
    assert_eq!(held(&world), Some(2));
    crate::game_loop::clans::remove_clan_member(&mut world, ARENA_CLAN, ME, 0);
    assert_eq!(held(&world), None);
}

const AOS: i32 = 34464;
const WATER_SLIME: i32 = 19109;

/// The temple opens with Aos, and ten seconds later the first floor's
/// monsters replace her.
#[test]
fn the_water_temple_opens_with_aos() {
    let (mut world, _rx) = setup();
    let inst = instance_of_template(&mut world, 2008);
    assert_eq!(world.instances.get_var(inst, "stage"), 1);
    assert_eq!(alive_with_id(&world, AOS).len(), 1);
    advance_ticks(&mut world, 101);
    assert!(alive_with_id(&world, AOS).is_empty());
    assert!(!alive_with_id(&world, WATER_SLIME).is_empty());
}

fn swimming(world: &World) -> bool {
    world
        .objects
        .get_component::<crate::model::components::stats::Speeds>(&ME)
        .is_some_and(|s| s.swimming)
}

/// A first-floor kill floods the floor on a 5% roll, and switches the
/// floor's water on for this temple only.
#[test]
fn a_first_floor_kill_floods_the_temple() {
    let (mut world, _rx) = setup();
    let inst = instance_of_template(&mut world, 2008);
    advance_ticks(&mut world, 101);
    set_position(&mut world, ME, (71101, 242498, -8800));
    crate::game_loop::space::zones::revalidate_zone(&mut world, ME, true);
    assert!(!swimming(&world));

    let slime = alive_with_id(&world, WATER_SLIME)[0];
    world.forced_rolls.borrow_mut().extend([0]);
    kill(&mut world, slime);
    assert_eq!(world.instances.get_var(inst, "stage"), 2);
    assert!(alive_with_id(&world, WATER_SLIME).is_empty());
    crate::game_loop::space::zones::revalidate_zone(&mut world, ME, true);
    assert!(swimming(&world));

    // The same spot outside any instance is dry: the zone is the temple's.
    crate::game_loop::space::instances::exit(&mut world, ME);
    set_position(&mut world, ME, (71101, 242498, -8800));
    crate::game_loop::space::zones::revalidate_zone(&mut world, ME, true);
    assert!(!swimming(&world));
}

// ── E12.4e3: the Continued Raid ─────────────────────────────────────────

const CONTINUED_RAID: i32 = 2000;
const RAID_PORTAL: i32 = 15987;
const BEIRON: i32 = 34195;

/// Whether the instance was finished: its clock cut to the 5-minute finish
/// time (it starts at 20).
fn finished(world: &World, inst: i32) -> bool {
    crate::game_loop::space::instances::remaining_ms(world, inst) <= 300_000
}

/// Each lair boss's death raises the stage and opens its portal, whose zone
/// takes a player to the next lair.
#[test]
fn the_continued_raid_climbs_by_the_portals() {
    let (mut world, _rx) = setup();
    let inst = instance_of_template(&mut world, CONTINUED_RAID);
    assert_eq!(world.instances.get_var(inst, "continued_raid_stage"), 0);
    assert!(alive_with_id(&world, RAID_PORTAL).is_empty());
    let zaken = the_one(&world, 18909);
    kill(&mut world, zaken);
    assert_eq!(world.instances.get_var(inst, "continued_raid_stage"), 1);
    assert_eq!(alive_with_id(&world, RAID_PORTAL).len(), 1);

    set_position(&mut world, ME, (42325, 207883, -3759));
    crate::game_loop::space::zones::revalidate_zone(&mut world, ME, true);
    assert_eq!(xy_of(&world, ME), (-21612, 183106));
    assert_eq!(crate::game_loop::helpers::instance_of(&world, ME), inst);
}

/// Core's death brings the final boss a second later, the core portal
/// leads to it, and its death brings Beiron with the day's trial item.
#[test]
fn the_final_boss_leads_to_beirons_reward() {
    let (mut world, mut rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let inst = instance_of_template(&mut world, CONTINUED_RAID);
    for boss in [18909, 18910, 18911, 18912] {
        let boss = the_one(&world, boss);
        kill(&mut world, boss);
    }
    advance_ticks(&mut world, 11);
    let (boss, spot, trial) = match world.instances.get_var(inst, "finalLoc") {
        1 => (18913, (115432, 16396), 97784),
        2 => (18827, (114715, -114123), 97786),
        other => panic!("no final boss: finalLoc {other}"),
    };
    let final_boss = alive_with_id(&world, boss)[0];
    set_position(&mut world, ME, (18367, 109134, -6490));
    crate::game_loop::space::zones::revalidate_zone(&mut world, ME, true);
    assert_eq!(xy_of(&world, ME), spot);

    assert!(!finished(&world, inst));
    kill(&mut world, final_boss);
    assert_eq!(world.instances.get_var(inst, "continued_raid_stage"), 5);
    assert!(finished(&world, inst));
    let beiron = the_one(&world, BEIRON);
    assert_eq!(crate::game_loop::helpers::instance_of(&world, beiron), inst);

    let (x, y) = xy_of(&world, beiron);
    let z = crate::geo::distance::position_of(&world, beiron).unwrap().2;
    set_position(&mut world, ME, (x + 50, y, z));
    drain(&mut rx);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, beiron, BEIRON);
    assert!(html_of(&drain(&mut rx)).contains("ContinuedRaidBattle REWARD"));
    script_bypass(&mut world, beiron, "Script ContinuedRaidBattle REWARD");
    script_bypass(&mut world, beiron, "Script ContinuedRaidBattle REWARD");
    assert_eq!(my_count(&world, trial), 1);
}

/// Ten minutes after Zaken appears, a run still short of the final boss is
/// finished.
#[test]
fn a_slow_continued_raid_is_finished_after_ten_minutes() {
    let (mut world, _rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let inst = instance_of_template(&mut world, CONTINUED_RAID);
    advance_ticks(&mut world, 5990);
    assert!(!finished(&world, inst));
    advance_ticks(&mut world, 20);
    assert!(finished(&world, inst));
}

// ── E12.4e4: the Clan Dungeon ───────────────────────────────────────────

const CLAN_DUNGEON: i32 = 235;
const LANGDRE: i32 = 34219;
const ANDISH: i32 = 34423;
const BANDIT: i32 = 26078;
const RANKING_REWARD: i32 = 99886;

/// Koldrut turns a level-2 clan's leader away from the dungeon.
#[test]
fn the_clan_dungeon_wants_a_level_3_clan() {
    let (mut world, mut rx) = setup();
    let koldrut = arena_leader(&mut world, 2);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .access_level = 0;
    drain(&mut rx);
    script_bypass(&mut world, koldrut, "Script ClanDungeon ENTER");
    assert!(html_of(&drain(&mut rx)).contains("command channel"));
    assert_eq!(crate::game_loop::helpers::instance_of(&world, ME), 0);
}

/// `ME`, leading a one-party channel, in a fresh dungeon by the first
/// dungeon's Langdre.
fn clan_dungeon(world: &mut World) -> (i32, i32) {
    let inst = instance_of_template(world, CLAN_DUNGEON);
    let party = make_party(world, &[ME], crate::model::party::LootRule::FindersKeepers);
    world.command_channels.insert(
        1,
        crate::model::command_channel::CommandChannel {
            leader: ME,
            parties: vec![party],
            level: 40,
        },
    );
    set_position(world, ME, (82937, -16250, -1897));
    let langdre = alive_with_id(world, LANGDRE)
        .into_iter()
        .find(|&n| xy_of(world, n) == (82937, -16303))
        .unwrap();
    (inst, langdre)
}

/// The first talk to Langdre starts the run: the stage two seconds later,
/// the bandits four after, a ranking point a second for the leader and,
/// ten minutes in, the boss in the bandits' place.
#[test]
fn langdres_first_talk_starts_the_bandit_run() {
    let (mut world, _rx) = setup();
    let (inst, langdre) = clan_dungeon(&mut world);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, langdre, LANGDRE);
    assert_eq!(world.instances.get_var(inst, "SELECTED_ZONE_VAR"), 1);
    advance_ticks(&mut world, 21);
    assert_eq!(world.instances.get_var(inst, "clan_dungeon_stage"), 1);
    assert!(alive_with_id(&world, BANDIT).is_empty());
    advance_ticks(&mut world, 40);
    assert_eq!(alive_with_id(&world, BANDIT).len(), 31);
    advance_ticks(&mut world, 600);
    assert_eq!(world.clan_dungeon.points.get(&ME), Some(&60));
    advance_ticks(&mut world, 5400);
    assert!(alive_with_id(&world, BANDIT).is_empty());
    assert_eq!(alive_with_id(&world, 18558).len(), 1);
}

/// Every thirtieth bandit brings the dungeon back.
#[test]
fn thirty_bandits_bring_the_dungeon_back() {
    let (mut world, _rx) = setup();
    let (inst, langdre) = clan_dungeon(&mut world);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, langdre, LANGDRE);
    advance_ticks(&mut world, 61);
    for bandit in alive_with_id(&world, BANDIT).into_iter().take(29) {
        kill(&mut world, bandit);
    }
    assert_eq!(world.instances.get_var(inst, "BANDIT_KILL_COUNT"), 29);
    assert_eq!(alive_with_id(&world, BANDIT).len(), 2);
    let bandit = alive_with_id(&world, BANDIT)[0];
    kill(&mut world, bandit);
    assert_eq!(world.instances.get_var(inst, "BANDIT_KILL_COUNT"), 0);
    assert_eq!(alive_with_id(&world, BANDIT).len(), 32);
}

/// Without a ranking reward the boss's death finishes the dungeon.
#[test]
fn the_dungeon_boss_without_a_reward_finishes_it() {
    let (mut world, _rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let (inst, _) = clan_dungeon(&mut world);
    world.instances.set_var(inst, "SELECTED_ZONE_VAR", 1);
    crate::game_loop::space::instances::spawn_group(&mut world, inst, "DUNGEON_1_BOSS");
    let boss = the_one(&world, 18558);
    kill(&mut world, boss);
    assert_eq!(world.instances.get_var(inst, "clan_dungeon_stage"), 3);
    assert!(crate::game_loop::space::instances::remaining_ms(&world, inst) <= 300_000);
    assert!(alive_with_id(&world, ANDISH).is_empty());
}

/// With rewards in the leader's bag the boss brings Andish, who takes ten
/// for a chaotic boss; its death finishes the dungeon.
#[test]
fn andish_trades_rewards_for_a_bonus_boss() {
    let (mut world, mut rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let (inst, _) = clan_dungeon(&mut world);
    give_item(&mut world, ME, 0x4800_0F00, RANKING_REWARD, 12);
    world.instances.set_var(inst, "SELECTED_ZONE_VAR", 1);
    crate::game_loop::space::instances::spawn_group(&mut world, inst, "DUNGEON_1_BOSS");
    let boss = the_one(&world, 18558);
    kill(&mut world, boss);
    assert_eq!(world.instances.get_var(inst, "clan_dungeon_stage"), 4);
    let andish = the_one(&world, ANDISH);
    assert!(
        alive_with_id(&world, LANGDRE)
            .iter()
            .all(|&n| xy_of(&world, n) != (82937, -16303))
    );

    drain(&mut rx);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, andish, ANDISH);
    assert!(html_of(&drain(&mut rx)).contains("ClanDungeon BONUS"));
    script_bypass(
        &mut world,
        andish,
        "Script ClanDungeon BONUS_FINALBOSS_SPECIAL",
    );
    assert_eq!(my_count(&world, RANKING_REWARD), 2);
    let bonus: Vec<i32> = [29235, 29172]
        .iter()
        .flat_map(|&id| alive_with_id(&world, id))
        .collect();
    assert_eq!(bonus.len(), 1);
    script_bypass(
        &mut world,
        andish,
        "Script ClanDungeon BONUS_FINALBOSS_REGULAR",
    );
    assert_eq!(my_count(&world, RANKING_REWARD), 2);

    assert!(crate::game_loop::space::instances::remaining_ms(&world, inst) > 300_000);
    kill(&mut world, bonus[0]);
    assert!(crate::game_loop::space::instances::remaining_ms(&world, inst) <= 300_000);
}

/// The ranking's top list follows Java's `HashMap` order of the ids, and
/// the weekly reset mails the rewards by that order and empties it.
#[test]
fn the_clan_dungeon_ranking_ranks_in_hash_order() {
    use crate::game_loop::events::clan_dungeon;
    let (mut world, mut rx) = setup();
    // 0x1000_0001 folds to bucket 1 ^ 0x1000 & 15 = 1; 0x1000_0010 to 0.
    let (a, b, c) = (0x1000_0001, 0x1000_0010, 0x1000_0002);
    clan_dungeon::on_ranking_loaded(
        &mut world,
        vec![
            db::ClanDungeonRankingRow {
                char_id: a,
                points: 300,
                ..Default::default()
            },
            db::ClanDungeonRankingRow {
                char_id: b,
                points: 100,
                ..Default::default()
            },
            db::ClanDungeonRankingRow {
                char_id: c,
                points: 200,
                ..Default::default()
            },
        ],
    );
    assert_eq!(
        clan_dungeon::top_players(&world, 10),
        vec![(b, 100), (a, 300), (c, 200)]
    );
    assert_eq!(
        clan_dungeon::top_players(&world, 2),
        vec![(a, 300), (c, 200)]
    );
    assert_eq!(clan_dungeon::player_rank(&world, c), 2);
    assert_eq!(clan_dungeon::reward_for_rank(1), 10);

    // `ME` unranked: "my info" echoes the id with zeros; the list holds
    // all three, `b` first.
    drain(&mut rx);
    clan_dungeon::handle_my_info(&mut world, 1, &7i32.to_le_bytes());
    let mut want = vec![0xFE, 0x56, 0x03];
    want.extend(7i32.to_le_bytes());
    want.extend(0i64.to_le_bytes());
    want.extend([0u8; 8]);
    assert!(drain(&mut rx).contains(&want));
    clan_dungeon::handle_list(&mut world, 1, &[7, 0, 0, 0, 1, 2]);
    let list = drain(&mut rx)
        .into_iter()
        .find(|p| p.starts_with(&[0xFE, 0x57, 0x03]))
        .unwrap();
    assert_eq!(&list[3..13], &[7, 0, 0, 0, 1, 2, 3, 0, 0, 0]);

    clan_dungeon::handle_monday_reset(&mut world);
    assert!(world.clan_dungeon.points.is_empty());
}

// ── E12.4e5: the Dwelling of Spirits ────────────────────────────────────

const DWELLING: i32 = 214;
const SEALSTONE: i32 = 34178;
const ANIMAEL: i32 = 34176;
const RUIP: i32 = 22273;
const SPIRIT_KINGS: [i32; 4] = [29108, 29105, 29106, 29107];

/// `ME` in a dwelling whose Seal Stone has been talked to.
fn started_dwelling(world: &mut World) -> i32 {
    let inst = instance_of_template(world, DWELLING);
    let stone = the_one(world, SEALSTONE);
    quests::dispatch::notify_first_talk(world, 1, ME, stone, SEALSTONE);
    inst
}

/// The Seal Stone's first talk sets 30 minutes, takes the stone away and
/// brings the Ruips.
#[test]
fn the_seal_stone_starts_the_dwelling() {
    let (mut world, _rx) = setup();
    let inst = instance_of_template(&mut world, DWELLING);
    assert!(alive_with_id(&world, RUIP).is_empty());
    let stone = the_one(&world, SEALSTONE);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, stone, SEALSTONE);
    assert!(alive_with_id(&world, SEALSTONE).is_empty());
    assert!(!alive_with_id(&world, RUIP).is_empty());
    assert_eq!(world.instances.get_var(inst, "Running"), 1);
    let left = crate::game_loop::space::instances::remaining_ms(&world, inst);
    assert!(left > 29 * 60_000 && left <= 30 * 60_000);
}

/// Kills open one door at a time; from the central hall its zone takes a
/// player to the king, and the king's death opens the way back.
#[test]
fn a_ruip_kill_opens_a_door_to_its_king() {
    let (mut world, _rx) = setup();
    let inst = started_dwelling(&mut world);
    for ruip in alive_with_id(&world, RUIP) {
        kill(&mut world, ruip);
        if world.instances.status(inst) > 0 {
            break;
        }
    }
    assert_eq!(world.instances.status(inst), 1);
    let door = (0..4)
        .find(|d| world.instances.get_var(inst, &format!("portal{d}Opened")) == 1)
        .unwrap();
    let zones = [
        (202202, 202206),
        (202201, 202205),
        (202203, 202207),
        (202204, 202208),
    ];
    let to_king = [
        (222081, 190538),
        (202374, 168153),
        (222149, 168087),
        (212884, 178847),
    ];
    let king = alive_with_id(&world, SPIRIT_KINGS[door])[0];
    // Only one door beyond the kings killed.
    for ruip in alive_with_id(&world, RUIP) {
        kill(&mut world, ruip);
    }
    assert_eq!(world.instances.status(inst), 1);

    // Not from outside the hall.
    quests::dispatch::notify_enter_zone(&mut world, ME, zones[door].0);
    assert_ne!(xy_of(&world, ME), to_king[door]);
    quests::dispatch::notify_enter_zone(&mut world, ME, 21400000);
    quests::dispatch::notify_enter_zone(&mut world, ME, zones[door].0);
    assert_eq!(xy_of(&world, ME), to_king[door]);

    kill(&mut world, king);
    assert_eq!(world.instances.get_var(inst, "totalBossDefeatCount"), 1);
    quests::dispatch::notify_enter_zone(&mut world, ME, zones[door].1);
    assert_eq!(xy_of(&world, ME).1, -77262);
}

/// The fourth king's death brings Animael and clears the dwelling.
#[test]
fn the_fourth_king_brings_animael() {
    let (mut world, _rx) = setup();
    let inst = started_dwelling(&mut world);
    for d in 0..3 {
        world
            .instances
            .set_var(inst, &format!("bossOfPortal_{d}_defeat_count"), 1);
    }
    let wind = crate::game_loop::space::instances::spawn_npc(
        &mut world, inst, 29107, 212862, 179828, -15489, 0,
    )
    .unwrap();
    kill(&mut world, wind);
    assert_eq!(world.instances.get_var(inst, "totalBossDefeatCount"), 4);
    assert_eq!(alive_with_id(&world, ANIMAEL).len(), 1);
    assert!(alive_with_id(&world, RUIP).is_empty());
}

// ── E12.4e6: the Temple of Valakas ──────────────────────────────────────

const VALAKAS_TEMPLE: i32 = 230;
const PARME: i32 = 34258;
const OBSERVATION_DEVICE: i32 = 18730;
const FLAME_MONSTERS: [i32; 5] = [22490, 22491, 22492, 22493, 22494];
const SEALED_TOMB_STONE: i32 = 18727;
const SEAL_DEVICE: i32 = 18728;
const LAST_IFRIT: i32 = 25966;

fn flame_monsters(world: &World) -> Vec<i32> {
    FLAME_MONSTERS
        .iter()
        .flat_map(|&id| alive_with_id(world, id))
        .collect()
}

fn set_hp_percent(world: &mut World, oid: i32, percent: f64) {
    let v = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&oid)
        .unwrap();
    v.cur_hp = f64::from(v.max_hp) * percent / 100.0;
}

/// The temple opens on the hermit, one of each Flame monster on him inside
/// their 300 cylinder, and the tombstone with its device.
#[test]
fn the_temple_opens_on_the_hermit_and_its_attackers() {
    let (mut world, _rx) = setup();
    let inst = instance_of_template(&mut world, VALAKAS_TEMPLE);
    assert_eq!(world.instances.status(inst), 1);
    assert_eq!(world.instances.get_var(inst, "NPC_CENTER_MONSTERS"), 5);
    let attackers = flame_monsters(&world);
    assert_eq!(attackers.len(), 5);
    for &m in &attackers {
        let (x, y) = xy_of(&world, m);
        let (dx, dy) = (f64::from(x - 143960), f64::from(y + 148904));
        assert!((dx * dx + dy * dy).sqrt() <= 300.0, "{x},{y}");
    }
    assert_eq!(alive_with_id(&world, SEALED_TOMB_STONE).len(), 1);
    let device = the_one(&world, SEAL_DEVICE);
    assert_eq!(
        world.instances.get_var(inst, "DUMMY_STONE_OID"),
        device as i64
    );
    assert!(
        world
            .objects
            .get_component::<Immobilized>(&device)
            .is_some()
    );
    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&device)
            .is_some_and(|f| f.untargetable && f.undying)
    );
}

/// The hermit's attackers bring the center device; its death the gates'
/// monsters six seconds later, and the sixth center-gate kill the Ifrit.
/// The Ifrit's death brings the side devices, any monster's death then the
/// tomb's device, and that one's death starts the tomb.
#[test]
fn the_temple_climbs_from_the_hermit_to_the_tomb() {
    let (mut world, _rx) = setup();
    let inst = instance_of_template(&mut world, VALAKAS_TEMPLE);
    for m in flame_monsters(&world) {
        kill(&mut world, m);
    }
    assert_eq!(world.instances.status(inst), 2);
    let device = the_one(&world, OBSERVATION_DEVICE);
    let gates = alive_with_id(&world, 18729)
        .into_iter()
        .filter(|&g| crate::game_loop::helpers::instance_of(&world, g) == inst)
        .count();
    // Both `gate_of_legion_center` groups, beside the default last gate.
    assert_eq!(gates, 3);
    kill(&mut world, device);
    assert_eq!(world.instances.status(inst), 3);
    advance_ticks(&mut world, 59);
    assert!(flame_monsters(&world).is_empty());
    advance_ticks(&mut world, 2);
    assert_eq!(flame_monsters(&world).len(), 40);

    let center: Vec<i32> = flame_monsters(&world)
        .into_iter()
        .filter(|&m| {
            crate::game_loop::space::instances::group_name_of(&world, m).as_deref()
                == Some("monsters_from_gate_center")
        })
        .collect();
    assert_eq!(center.len(), 20);
    for &m in &center[..5] {
        kill(&mut world, m);
    }
    assert_eq!(world.instances.get_var(inst, "KillCount"), 5);
    assert_eq!(world.instances.status(inst), 3);
    kill(&mut world, center[5]);
    assert_eq!(world.instances.status(inst), 4);

    let ifrit = the_one(&world, 25964);
    kill(&mut world, ifrit);
    assert_eq!(world.instances.status(inst), 5);
    assert_eq!(alive_with_id(&world, OBSERVATION_DEVICE).len(), 2);
    kill(&mut world, center[6]);
    assert_eq!(world.instances.status(inst), 6);
    let devices = alive_with_id(&world, OBSERVATION_DEVICE);
    assert_eq!(devices.len(), 3);
    // A side device lets its gate out instead.
    let left = devices
        .iter()
        .copied()
        .find(|&d| {
            world
                .objects
                .get_component::<crate::model::npc::Npc>(&d)
                .unwrap()
                .script_value
                == 1
        })
        .unwrap();
    kill(&mut world, left);
    assert_eq!(world.instances.status(inst), 6);
    assert!(
        world
            .script_timers
            .has_event(&format!("SPAWN monsters_from_gate_left {inst}"))
    );
    let tomb = alive_with_id(&world, OBSERVATION_DEVICE)
        .into_iter()
        .find(|&d| {
            world
                .objects
                .get_component::<crate::model::npc::Npc>(&d)
                .unwrap()
                .script_value
                == 3
        })
        .unwrap();
    kill(&mut world, tomb);
    assert_eq!(world.instances.status(inst), 7);
}

/// The tombstone's chains break at 66% and 33%, its Ifrit comes at 50%, and
/// its death takes the device and brings the still Ifrit and the hermit.
#[test]
fn the_tombstone_breaks_its_chains_and_brings_the_ifrit() {
    let (mut world, _rx) = setup();
    let inst = instance_of_template(&mut world, VALAKAS_TEMPLE);
    let stone = the_one(&world, SEALED_TOMB_STONE);
    let device = the_one(&world, SEAL_DEVICE);
    let effect = |world: &World| {
        world
            .objects
            .get_component::<crate::model::npc::Npc>(&device)
            .unwrap()
            .display_effect
    };
    set_hp_percent(&mut world, stone, 66.5);
    quests::notify_attack(&mut world, ME, stone, SEALED_TOMB_STONE, None, false);
    assert_eq!(effect(&world), 0);

    world.instances.set_status(inst, 7);
    quests::notify_attack(&mut world, ME, stone, SEALED_TOMB_STONE, None, false);
    assert_eq!(effect(&world), 1);
    set_hp_percent(&mut world, stone, 50.2);
    quests::notify_attack(&mut world, ME, stone, SEALED_TOMB_STONE, None, false);
    assert_eq!(alive_with_id(&world, 25965).len(), 1);
    set_hp_percent(&mut world, stone, 33.9);
    quests::notify_attack(&mut world, ME, stone, SEALED_TOMB_STONE, None, false);
    assert_eq!(effect(&world), 2);

    kill(&mut world, stone);
    assert!(alive_with_id(&world, SEAL_DEVICE).is_empty());
    assert_eq!(world.instances.status(inst), 8);
    let ifrit = the_one(&world, LAST_IFRIT);
    assert!(world.objects.get_component::<Immobilized>(&ifrit).is_some());
    assert_eq!(alive_with_id(&world, 34337).len(), 2);
}

/// A player by the still Ifrit lights the circle; fifteen seconds later
/// they stand on a clone spot shown by a clone, fifteen more take the Ifrit
/// away and fifteen more bring the last one, whose death finishes the temple.
#[test]
fn the_last_ifrit_comes_through_the_circles() {
    let (mut world, _rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let inst = instance_of_template(&mut world, VALAKAS_TEMPLE);
    crate::game_loop::combat::death::teleport_player(&mut world, ME, 153100, -148441, -11560);
    world.instances.set_status(inst, 8);
    quests::dispatch::notify_instance(
        &mut world,
        quests::dispatch::InstanceEvent::StatusChange(8),
        inst,
        0,
    );
    let still = the_one(&world, LAST_IFRIT);
    advance_ticks(&mut world, 101);
    assert_eq!(world.instances.status(inst), 9);
    advance_ticks(&mut world, 150);
    assert_eq!(world.instances.status(inst), 10);
    assert_eq!(xy_of(&world, ME).1 / 1000, -148);
    let clones = alive_with_id(&world, 18732);
    assert_eq!(clones.len(), 7);
    let shown: Vec<i32> = clones
        .iter()
        .map(|c| {
            world
                .objects
                .get_component::<crate::model::npc::Npc>(c)
                .unwrap()
                .clone_obj_id
        })
        .filter(|&id| id > 0)
        .collect();
    assert_eq!(shown, vec![ME]);

    advance_ticks(&mut world, 150);
    assert!(dead(&world, still) || !world.objects.contains_id(&still));
    assert!(alive_with_id(&world, LAST_IFRIT).is_empty());
    assert_eq!(world.instances.get_var(inst, "IS_REMOVED_EVENTS"), 1);
    advance_ticks(&mut world, 150);
    let last = the_one(&world, LAST_IFRIT);
    assert!(world.objects.get_component::<Immobilized>(&last).is_none());
    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&last)
            .is_some_and(|f| f.undying)
    );
    kill(&mut world, last);
    assert_eq!(world.instances.status(inst), 11);
    assert!(finished(&world, inst));
}

/// Parme wants a command channel from a player; a GM goes in alone.
#[test]
fn parme_wants_a_command_channel() {
    let (mut world, mut rx) = setup();
    let parme = game_loop::npc::spawn_npc_at(&mut world, PARME, 125750, 116850, -3888, 0).unwrap();
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .access_level = 0;
    drain(&mut rx);
    script_bypass(
        &mut world,
        parme,
        "Script ValakasTempleTeleport VALAKAS_TEMPLE_ENTER_TO_INSTANCE",
    );
    let sent = drain(&mut rx);
    assert!(has_sm(
        &sent,
        crate::network::server_packets::sm_ids::COMMAND_CHANNEL_INQUIRY
    ));
    assert!(html_of(&sent).contains("The batle won't be easy"));
    assert_eq!(crate::game_loop::helpers::instance_of(&world, ME), 0);

    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .access_level = 100;
    script_bypass(
        &mut world,
        parme,
        "Script ValakasTempleTeleport VALAKAS_TEMPLE_ENTER_TO_INSTANCE",
    );
    let inst = crate::game_loop::helpers::instance_of(&world, ME);
    assert_eq!(
        world.instances.get(inst).unwrap().template_id,
        VALAKAS_TEMPLE
    );
}

// ── E12.4e7: the Dream Dungeon, Gustav's Manor and the Cat Guild's Lair ──

const DREAM_PRIESTESS: i32 = 34304;
const GUSTAVS_MANOR: i32 = 221;
const RASCAL: i32 = 34312;
const WOOD_HORSE: i32 = 18673;
const TELEPORTER_CAT: i32 = 34316;
const ELVEN_ELDER_CAT: i32 = 18677;
const MANOR_MONSTERS: [i32; 4] = [22391, 22392, 22393, 22394];
const CATS: [i32; 4] = [22407, 22408, 22409, 22410];

fn first_talk(world: &mut World, npc: i32) {
    let id = npc_id_of(world, npc);
    quests::dispatch::notify_first_talk(world, 1, ME, npc, id);
}

fn alive_in(world: &World, inst: i32, ids: &[i32]) -> Vec<i32> {
    ids.iter()
        .flat_map(|&id| alive_with_id(world, id))
        .filter(|&n| crate::game_loop::helpers::instance_of(world, n) == inst)
        .collect()
}

fn dream_watchers(world: &World, inst: i32, ids: &[i32]) -> Vec<i32> {
    alive_in(world, inst, ids)
        .into_iter()
        .filter(|n| {
            world
                .objects
                .get_component::<crate::model::npc::Npc>(n)
                .unwrap()
                .title_string
                == Some(1804448)
        })
        .collect()
}

fn not_gm(world: &mut World) {
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .access_level = 0;
}

/// A player alone is turned away; a party outside a channel is shown the
/// party page first, and its confirmation takes both into one dungeon.
#[test]
fn the_priestess_sends_a_confirmed_party_into_a_dream() {
    let (mut world, mut rx) = setup();
    not_gm(&mut world);
    set_level(&mut world, ME, 80);
    let priestess =
        game_loop::npc::spawn_npc_at(&mut world, DREAM_PRIESTESS, 125750, 116850, -3888, 0)
            .unwrap();
    drain(&mut rx);
    script_bypass(
        &mut world,
        priestess,
        "Script DreamPriestess enter_dream_dungeon",
    );
    assert!(html_of(&drain(&mut rx)).contains("you won't be able to navigate it alone"));

    let _rx2 = ingame_player(&mut world, 2, 6602, 125700, 116900, -3888);
    set_level(&mut world, 6602, 80);
    put_in_party(&mut world, ME, 6602);
    script_bypass(
        &mut world,
        priestess,
        "Script DreamPriestess enter_dream_dungeon",
    );
    assert!(html_of(&drain(&mut rx)).contains("not a command channel"));
    assert_eq!(crate::game_loop::helpers::instance_of(&world, ME), 0);

    script_bypass(
        &mut world,
        priestess,
        "Script DreamPriestess enter_dream_dungeon party_confirm",
    );
    let inst = crate::game_loop::helpers::instance_of(&world, ME);
    let template = world.instances.get(inst).unwrap().template_id;
    assert!((221..=224).contains(&template));
    assert_eq!(crate::game_loop::helpers::instance_of(&world, 6602), inst);
}

/// A GM picks the dungeon from the GM page.
#[test]
fn a_gm_picks_the_dream() {
    let (mut world, mut rx) = setup();
    let priestess =
        game_loop::npc::spawn_npc_at(&mut world, DREAM_PRIESTESS, 125750, 116850, -3888, 0)
            .unwrap();
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .access_level = 100;
    drain(&mut rx);
    script_bypass(
        &mut world,
        priestess,
        "Script DreamPriestess enter_dream_dungeon",
    );
    assert!(html_of(&drain(&mut rx)).contains("Enter to Gustav's Manor"));
    script_bypass(
        &mut world,
        priestess,
        "Script DreamPriestess enter_dream_dungeon 221",
    );
    let inst = crate::game_loop::helpers::instance_of(&world, ME);
    assert_eq!(
        world.instances.get(inst).unwrap().template_id,
        GUSTAVS_MANOR
    );
}

/// The manor at its boss fight, Gustav or his Steward up.
fn manor_at_the_boss(world: &mut World) -> i32 {
    let inst = instance_of_template(world, GUSTAVS_MANOR);
    world.instances.set_status(inst, 4);
    let horse = crate::game_loop::space::instances::spawn_npc(
        world, inst, WOOD_HORSE, 58709, -27503, 580, 0,
    )
    .unwrap();
    first_talk(world, horse);
    assert_eq!(world.instances.status(inst), 5);
    inst
}

fn the_manor_boss(world: &World, inst: i32) -> i32 {
    alive_in(world, inst, &[18678, 18679])[0]
}

/// Rascal starts the run at the gates; a Cursed Girl's death lets him open
/// the manor, four Dream Watchers bring the horse ten seconds later, and the
/// horse brings the boss.
#[test]
fn gustavs_manor_runs_from_rascal_to_the_horse() {
    let (mut world, _rx) = setup();
    let inst = instance_of_template(&mut world, GUSTAVS_MANOR);
    let rascal = alive_in(&world, inst, &[RASCAL])[0];
    first_talk(&mut world, rascal);
    assert_eq!(world.instances.status(inst), 1);
    assert!(crate::game_loop::space::instances::instance_time(&mut world, ME, GUSTAVS_MANOR) > 0);
    assert_eq!(alive_in(&world, inst, &MANOR_MONSTERS).len(), 8);
    let girl = alive_in(&world, inst, &[22394])[0];
    kill(&mut world, girl);
    assert_eq!(world.instances.status(inst), 2);

    let rascal = alive_in(&world, inst, &[RASCAL])[0];
    first_talk(&mut world, rascal);
    assert_eq!(world.instances.status(inst), 3);
    let watchers = dream_watchers(&world, inst, &MANOR_MONSTERS);
    assert_eq!(watchers.len(), 4);
    for w in watchers {
        kill(&mut world, w);
    }
    assert_eq!(world.instances.status(inst), 4);
    advance_ticks(&mut world, 101);
    assert!(alive_in(&world, inst, &MANOR_MONSTERS).is_empty());
    let horse = alive_in(&world, inst, &[WOOD_HORSE])[0];
    first_talk(&mut world, horse);
    assert_eq!(world.instances.status(inst), 5);
    assert_eq!(alive_in(&world, inst, &[18678, 18679]).len(), 1);
}

/// Three times in four the boss's death finishes the manor, and Rascal's
/// talk then closes it.
#[test]
fn the_manor_boss_finishes_the_manor() {
    let (mut world, _rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let inst = manor_at_the_boss(&mut world);
    let boss = the_manor_boss(&world, inst);
    world.forced_rolls.borrow_mut().push_back(25);
    kill(&mut world, boss);
    assert_eq!(world.instances.status(inst), 6);
    assert!(finished(&world, inst));
    let rascal = alive_in(&world, inst, &[RASCAL])[0];
    first_talk(&mut world, rascal);
    assert!(world.instances.get(inst).is_none());
}

/// The fourth time it opens the Cat Guild's Lair: its cat takes the party to
/// the lair, the lair's cat brings three packs with six Dream Watchers, four
/// of them the elder and an extra wave, the elder the Feline boss, and the
/// boss's death the cat that closes it.
#[test]
fn the_manor_boss_may_open_the_cat_lair() {
    let (mut world, _rx) = setup();
    let inst = manor_at_the_boss(&mut world);
    let boss = the_manor_boss(&world, inst);
    world.forced_rolls.borrow_mut().extend([24, 0]);
    kill(&mut world, boss);
    assert_eq!(world.instances.status(inst), 1000);
    let left = crate::game_loop::space::instances::remaining_ms(&world, inst);
    assert!(left > 59 * 60_000);

    let cat = alive_in(&world, inst, &[TELEPORTER_CAT])[0];
    first_talk(&mut world, cat);
    assert_eq!(world.instances.status(inst), 1001);
    assert_eq!(xy_of(&world, ME), (105464, 55000));
    let lair_cat = alive_in(&world, inst, &[TELEPORTER_CAT])
        .into_iter()
        .find(|&c| c != cat)
        .unwrap();
    assert_eq!(
        crate::game_loop::space::instances::group_name_of(&world, lair_cat).as_deref(),
        Some("CatLair_Npc_01")
    );
    first_talk(&mut world, lair_cat);
    assert_eq!(world.instances.status(inst), 1002);
    assert_eq!(alive_in(&world, inst, &CATS).len(), 72);
    let watchers = dream_watchers(&world, inst, &CATS);
    assert_eq!(watchers.len(), 6);
    for &w in &watchers[..4] {
        kill(&mut world, w);
    }
    assert_eq!(world.instances.status(inst), 1003);
    advance_ticks(&mut world, 101);
    assert_eq!(dream_watchers(&world, inst, &CATS).len(), 6);

    let elder = alive_in(&world, inst, &[ELVEN_ELDER_CAT])[0];
    first_talk(&mut world, elder);
    assert_eq!(world.instances.status(inst), 1004);
    // The lair's group isn't the dungeon's to despawn.
    assert_eq!(alive_in(&world, inst, &[ELVEN_ELDER_CAT]).len(), 1);
    let feline = alive_in(&world, inst, &[18686, 18687])[0];
    kill(&mut world, feline);
    assert_eq!(world.instances.status(inst), 1005);
    let closer = alive_in(&world, inst, &[TELEPORTER_CAT])
        .into_iter()
        .find(|&c| {
            crate::game_loop::space::instances::group_name_of(&world, c).as_deref()
                == Some("CatLair_Npc_03")
        })
        .unwrap();
    first_talk(&mut world, closer);
    assert!(world.instances.get(inst).is_none());
}

/// The group conditions: a lone player is told the dream's minimum, a party
/// outside a channel gets Leona's "no channel" page alone, and a channel's
/// member is too far from the NPC the entry came through.
#[test]
fn the_group_and_distance_conditions_gate_entry() {
    use crate::game_loop::space::instances::enter_instance;
    use crate::network::server_packets::sm_ids;
    let (mut world, mut rx) = setup();
    not_gm(&mut world);
    set_level(&mut world, ME, 80);
    drain(&mut rx);
    let mut html = None;
    assert_eq!(
        enter_instance(&mut world, ME, 0, GUSTAVS_MANOR, &mut html),
        None
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_MUST_HAVE_A_MINIMUM_OF_S1_PEOPLE_TO_ENTER_THIS_INSTANCE_ZONE
    ));
    assert_eq!(html, None);

    let _rx2 = ingame_player(&mut world, 2, 6602, 125700, 116900, -3888);
    set_level(&mut world, 6602, 80);
    let party = make_party(
        &mut world,
        &[ME, 6602],
        crate::model::party::LootRule::FindersKeepers,
    );
    assert_eq!(enter_instance(&mut world, ME, 0, 236, &mut html), None);
    assert_eq!(html.as_deref(), Some("no-cc.htm"));
    // The html alone: `showMessageAndHtml` is off.
    assert!(!has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_ENTER_BECAUSE_YOU_ARE_NOT_ASSOCIATED_WITH_THE_CURRENT_COMMAND_CHANNEL
    ));

    world.command_channels.insert(
        1,
        crate::model::command_channel::CommandChannel {
            leader: ME,
            parties: vec![party],
            level: 80,
        },
    );
    let far = game_loop::npc::spawn_npc_at(&mut world, 34258, 135750, 116850, -3888, 0).unwrap();
    assert_eq!(enter_instance(&mut world, ME, far, 236, &mut None), None);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::C1_IS_TOO_FAR_FROM_THE_INSTANCE_ZONE_ENTRANCE
    ));
    let near = game_loop::npc::spawn_npc_at(&mut world, 34258, 125750, 116850, -3888, 0).unwrap();
    assert!(enter_instance(&mut world, ME, near, 236, &mut None).is_some());
}

// ── E12.4e8: Benedict's Monastery, Ventus' Temple and Draconid Fortress ──

fn instance_door_open(world: &World, inst: i32, door_id: i32) -> bool {
    let oid = *world
        .instances
        .get(inst)
        .unwrap()
        .doors
        .iter()
        .find(|&&oid| {
            world
                .objects
                .get_component::<crate::model::door::Door>(&oid)
                .unwrap()
                .door_id
                == door_id
        })
        .unwrap();
    world
        .objects
        .get_component::<crate::model::components::space::InstanceDoorOpen>(&oid)
        .unwrap()
        .0
}

/// The dungeon's boss dies without opening the lair (a roll of 25).
fn kill_boss_finishing(world: &mut World, boss: i32) {
    world.forced_rolls.borrow_mut().push_back(25);
    kill(world, boss);
}

/// The monastery moves to the raider at once; his talk brings the
/// guardians with seven Dream Watchers, four of which bring him back to the
/// doors, the grail, and Gabrielle or her minion.
#[test]
fn benedicts_monastery_runs_from_the_raider_to_gabrielle() {
    const GUARDIANS: [i32; 4] = [22395, 22396, 22397, 22398];
    let (mut world, _rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let inst = instance_of_template(&mut world, 222);
    assert_eq!(world.instances.status(inst), 1);
    assert!(
        world
            .script_timers
            .has_event(&format!("FIRST_STRING {inst}"))
    );

    let raider = alive_in(&world, inst, &[34313])[0];
    first_talk(&mut world, raider);
    assert_eq!(world.instances.status(inst), 2);
    // The opening line comes now instead.
    assert!(
        !world
            .script_timers
            .has_event(&format!("FIRST_STRING {inst}"))
    );
    assert!(alive_in(&world, inst, &[34313]).is_empty());
    assert_eq!(alive_in(&world, inst, &GUARDIANS).len(), 93);
    let watchers = dream_watchers(&world, inst, &GUARDIANS);
    assert_eq!(watchers.len(), 7);
    for &w in &watchers[..4] {
        kill(&mut world, w);
    }
    assert_eq!(world.instances.status(inst), 3);

    let raider = alive_in(&world, inst, &[34313])[0];
    first_talk(&mut world, raider);
    assert_eq!(world.instances.status(inst), 4);
    assert!(instance_door_open(&world, inst, 23150003));
    let grail = alive_in(&world, inst, &[18674])[0];
    first_talk(&mut world, grail);
    assert_eq!(world.instances.status(inst), 5);
    assert!(alive_in(&world, inst, &[18674]).is_empty());
    let boss = alive_in(&world, inst, &[18680, 18681])[0];
    kill_boss_finishing(&mut world, boss);
    assert_eq!(world.instances.status(inst), 6);
    assert!(finished(&world, inst));
    first_talk(&mut world, raider);
    assert!(world.instances.get(inst).is_none());
}

/// The temple's maid brings the monsters and four captain Dream Watchers;
/// those bring her to Ventus' room, where being seen sets the room on her,
/// and the room's death the ballista, whose talk brings the boss.
#[test]
fn ventus_temple_runs_from_the_maid_to_the_ballista() {
    const ANCIENTS: [i32; 4] = [22399, 22400, 22401, 22402];
    let (mut world, _rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let inst = instance_of_template(&mut world, 223);
    assert_eq!(world.instances.status(inst), 1);
    let maid = alive_in(&world, inst, &[34314])[0];
    first_talk(&mut world, maid);
    assert_eq!(world.instances.status(inst), 2);
    assert!(dream_watchers(&world, inst, &ANCIENTS).is_empty());
    // 7 captains with the monsters and 22 in the first dream pack: the XML
    // comments out the other packs' headers.
    assert_eq!(alive_in(&world, inst, &[22402]).len(), 29);
    advance_ticks(&mut world, 6);
    let watchers = dream_watchers(&world, inst, &ANCIENTS);
    assert!((4..=7).contains(&watchers.len()), "{}", watchers.len());
    for &w in &watchers[..4] {
        kill(&mut world, w);
    }
    assert_eq!(world.instances.status(inst), 3);

    let maid = alive_in(&world, inst, &[34314])[0];
    let room: Vec<i32> = alive_in(&world, inst, &ANCIENTS)
        .into_iter()
        .filter(|&m| {
            crate::game_loop::space::instances::group_name_of(&world, m).as_deref()
                == Some("VentusMonsters_2")
        })
        .collect();
    assert_eq!(room.len(), 8);
    let (mx, my) = xy_of(&world, maid);
    let mz = crate::game_loop::space::position::maybe_position(&world, maid)
        .unwrap()
        .z;
    crate::game_loop::combat::death::teleport_player(&mut world, ME, mx + 50, my, mz);
    quests::dispatch::handle_creature_see_sweep(&mut world);
    assert_eq!(world.instances.status(inst), 4);
    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&maid)
            .is_some_and(|f| f.undying)
    );
    assert_eq!(
        world
            .instances
            .get_var(inst, "MONSTERS_ATTACK_MAID_COUNTER"),
        -8
    );
    for m in room {
        kill(&mut world, m);
    }
    assert_eq!(world.instances.status(inst), 5);

    first_talk(&mut world, maid);
    assert_eq!(world.instances.status(inst), 6);
    let ballista = alive_in(&world, inst, &[18675])[0];
    first_talk(&mut world, ballista);
    assert_eq!(world.instances.status(inst), 7);
    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&ballista)
            .is_some_and(|f| f.untargetable)
    );
    advance_ticks(&mut world, 26);
    assert!(alive_in(&world, inst, &[18675]).is_empty());
    let boss = alive_in(&world, inst, &[18682, 18683])[0];
    kill_boss_finishing(&mut world, boss);
    assert_eq!(world.instances.status(inst), 8);
    let maid = alive_in(&world, inst, &[34314])[0];
    first_talk(&mut world, maid);
    assert!(world.instances.get(inst).is_none());
}

/// The fortress opens shut; the traitor's talks lead through two packs of
/// Dream Watchers and both doors to the follower, whose death brings the
/// boss.
#[test]
fn draconid_fortress_runs_from_the_traitor_to_the_follower() {
    const DRACONIDS: [i32; 4] = [22403, 22404, 22405, 22406];
    let (mut world, _rx) = setup();
    world.cfg.general.instance_finish_time_min = 5;
    let inst = instance_of_template(&mut world, 224);
    for door in [12240028, 12240029, 12240030, 12240031] {
        assert!(!instance_door_open(&world, inst, door));
    }
    let traitor = alive_in(&world, inst, &[34315])[0];
    first_talk(&mut world, traitor);
    assert_eq!(world.instances.status(inst), 1);
    assert_eq!(alive_in(&world, inst, &DRACONIDS).len(), 40);
    let watchers = dream_watchers(&world, inst, &DRACONIDS);
    assert_eq!(watchers.len(), 4);
    for &w in &watchers[..3] {
        kill(&mut world, w);
    }
    assert_eq!(world.instances.get_var(inst, "DREAM_WATCHER_COUNTER"), 3);
    kill(&mut world, watchers[3]);
    assert_eq!(world.instances.status(inst), 2);

    let traitor = alive_in(&world, inst, &[34315])[0];
    first_talk(&mut world, traitor);
    assert_eq!(world.instances.status(inst), 3);
    assert!(instance_door_open(&world, inst, 12240030));
    let traitor = alive_in(&world, inst, &[34315])[0];
    first_talk(&mut world, traitor);
    assert_eq!(world.instances.status(inst), 4);
    assert!(instance_door_open(&world, inst, 12240031));
    let watchers = dream_watchers(&world, inst, &DRACONIDS);
    assert_eq!(watchers.len(), 4);
    for w in watchers {
        kill(&mut world, w);
    }
    assert_eq!(world.instances.status(inst), 5);
    let follower = alive_in(&world, inst, &[18676])[0];
    kill(&mut world, follower);
    assert_eq!(world.instances.status(inst), 6);
    let boss = alive_in(&world, inst, &[18684, 18685])[0];
    kill_boss_finishing(&mut world, boss);
    assert_eq!(world.instances.status(inst), 7);
    assert!(finished(&world, inst));
    let traitor = alive_in(&world, inst, &[34315])[0];
    first_talk(&mut world, traitor);
    assert!(world.instances.get(inst).is_none());
}

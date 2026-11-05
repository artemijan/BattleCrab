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

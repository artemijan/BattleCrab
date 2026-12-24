//! Round 21 parity: admin batch A4 — grand bosses, Gracia seeds, Olympiad,
//! cursed weapons, events, fight calculator and the quest editors
//! (`docs/salvation/parity-audit-2026-12-24-round21-admin-bosses-events-quests.md`).

use super::*;

use crate::game_loop::npc::bosses::{antharas, baium};
use crate::model::grand_boss::GrandBoss;
use crate::network::server_packets::sm_ids;

const GM: i32 = 8401;
const PL: i32 = 8402;
const ANTHARAS_OID: i32 = 8_410_001;
const BEHEMOTH_OID: i32 = 8_410_002;
const BAIUM_OID: i32 = 8_410_003;
/// Inside the Antharas nest (`antaras_no_restart`, 70050).
const LAIR_POINT: (i32, i32, i32) = (177_615, 114_941, -7_709);

/// A level-100 GM (client 1, "P8401") and a plain player (client 2, "P8402"),
/// drained, on the dist's admin table, htmls and zones.
fn gm_and_player() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _db_tx, _db_rx, _link) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    world.data.zone_data =
        crate::data::zone_data::ZoneData::load_from(crate::data::DIST_GAME).into();
    let mut gm = ingame_player_access(&mut world, 1, GM, 100);
    let mut pl = ingame_player_access(&mut world, 2, PL, 0);
    set_position(&mut world, GM, (1000, 1000, 0));
    set_position(&mut world, PL, (5000, 5000, 0));
    drain(&mut gm);
    drain(&mut pl);
    (world, gm, pl)
}

fn gm_cmd(world: &mut World, line: &str) {
    on_packet(world, 1, build_admin(line));
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| sysmsg_text(p)).collect()
}

fn html(pkts: &[Vec<u8>]) -> Option<String> {
    pkts.iter().find_map(|p| decode_npc_html(p))
}

fn boss_row(world: &mut World, boss_id: i32, status: i32) {
    world.grand_bosses.insert(
        boss_id,
        GrandBoss {
            boss_id,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time: 0,
            current_hp: 1.0,
            current_mp: 1.0,
            status,
        },
    );
}

fn boss_status(world: &World, boss_id: i32) -> i32 {
    world.grand_bosses.get(&boss_id).unwrap().status
}

// ---------------------------------------------------------------------------
// AdminGrandBoss
// ---------------------------------------------------------------------------

/// Java names a zone for Core, so its page counts the players there rather
/// than "Zone not found!"; the menu's Orfen button (29325) opens Orfen's page.
#[test]
fn the_grand_boss_pages_count_core_and_open_orfen() {
    let (mut world, mut gm, _pl) = gm_and_player();
    boss_row(&mut world, 29006, 0);
    boss_row(&mut world, 29014, 1);

    gm_cmd(&mut world, "grandboss 29006");
    let core = html(&drain(&mut gm)).expect("Core's page");
    assert!(!core.contains("Zone not found!"), "Core's zone is counted");
    assert!(core.contains("Alive"));

    gm_cmd(&mut world, "grandboss 29325");
    let out = drain(&mut gm);
    assert!(!texts(&out).iter().any(|t| t == "Wrong ID!"));
    let orfen = html(&out).expect("Orfen's page");
    assert!(orfen.contains("Dead"), "the 29014 row, dead");
}

/// `//grandboss_skip 29068` while the entry window runs: the fight starts now.
#[test]
fn skip_waiting_starts_the_antharas_fight() {
    let (mut world, mut gm, _pl) = gm_and_player();
    register_npc_hp(&mut world, antharas::ANTHARAS, "GrandBoss", 85, 10_000.0);
    boss_row(&mut world, antharas::ANTHARAS, antharas::WAITING);
    let (x, y, z) = antharas::ANTHARAS_HOME;
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        antharas::ANTHARAS,
        "GrandBoss",
        85,
        x,
        y,
        z,
    );

    gm_cmd(&mut world, "grandboss_skip 29068");
    let out = drain(&mut gm);
    assert!(
        texts(&out)
            .iter()
            .any(|t| t == "Antharas: Skipping waiting time ...")
    );
    assert!(html(&out).is_some(), "the page is redrawn");
    assert_eq!(boss_status(&world, antharas::ANTHARAS), antharas::IN_FIGHT);
}

/// `RESPAWN_ANTHARAS` brings a dead Antharas back, and the kill's armed
/// `CLEAR_ZONE` no longer deletes the new one (J, fixed).
#[test]
fn a_respawned_antharas_survives_the_kills_zone_clear() {
    let (mut world, _gm, _pl) = gm_and_player();
    boss_row(&mut world, antharas::ANTHARAS, antharas::DEAD);
    assert_eq!(
        antharas::admin_respawn(&mut world),
        "Antharas: Antharas has been respawned."
    );
    assert_eq!(boss_status(&world, antharas::ANTHARAS), antharas::DORMANT);
    assert_eq!(
        antharas::admin_respawn(&mut world),
        "Antharas: You can't respawn antharas while antharas is alive!"
    );

    register_npc_hp(&mut world, antharas::ANTHARAS, "GrandBoss", 85, 10_000.0);
    let (x, y, z) = LAIR_POINT;
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        antharas::ANTHARAS,
        "GrandBoss",
        85,
        x,
        y,
        z,
    );
    antharas::handle_clear_zone(&mut world);
    assert!(
        world
            .objects
            .has_component::<model::npc::Npc>(&ANTHARAS_OID),
        "the stale clear leaves the living Antharas alone"
    );
}

/// `ABORT_FIGHT`: back to rest, the adds gone, the players out — but not
/// the GM.
#[test]
fn abort_fight_empties_the_nest_but_the_gm() {
    let (mut world, _gm, _pl) = gm_and_player();
    register_npc_hp(&mut world, antharas::ANTHARAS, "GrandBoss", 85, 10_000.0);
    register_npc_hp(&mut world, antharas::BEHEMOTH, "Monster", 85, 10_000.0);
    boss_row(&mut world, antharas::ANTHARAS, antharas::IN_FIGHT);
    let (x, y, z) = LAIR_POINT;
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        antharas::ANTHARAS,
        "GrandBoss",
        85,
        x,
        y,
        z,
    );
    add_test_npc(
        &mut world,
        BEHEMOTH_OID,
        antharas::BEHEMOTH,
        "Monster",
        85,
        x,
        y,
        z,
    );
    set_position(&mut world, GM, LAIR_POINT);
    set_position(&mut world, PL, LAIR_POINT);

    assert_eq!(
        antharas::admin_abort(&mut world),
        "Antharas: Fight has been aborted!"
    );
    assert_eq!(boss_status(&world, antharas::ANTHARAS), antharas::DORMANT);
    assert!(
        !world
            .objects
            .has_component::<model::npc::Npc>(&BEHEMOTH_OID),
        "the add is gone"
    );
    let pos = |world: &World, oid: i32| {
        *world
            .objects
            .get_component::<model::components::space::Position>(&oid)
            .unwrap()
    };
    assert!(
        (79_800..=80_400).contains(&pos(&world, PL).x),
        "the player is out"
    );
    assert_eq!(pos(&world, GM).x, LAIR_POINT.0, "the GM stays");
    assert_eq!(
        antharas::admin_abort(&mut world),
        "Antharas: You can't abort fight right now!"
    );
}

/// Baium's `ABORT_FIGHT` puts the stone back, and his `RESPAWN_BAIUM` answers
/// only a refusal.
#[test]
fn baium_abort_and_respawn() {
    let (mut world, _db, _l) = combat_test_world();
    for (id, kind) in [
        (baium::BAIUM, "GrandBoss"),
        (baium::ARCHANGEL, "Monster"),
        (baium::BAIUM_STONE, "Folk"),
    ] {
        register_npc_vitals(&mut world, id, kind, 75, 100_000.0, 10_000.0);
    }
    boss_row(&mut world, baium::BAIUM, 2);
    add_test_npc(
        &mut world,
        BAIUM_OID,
        baium::BAIUM,
        "GrandBoss",
        75,
        116_033,
        17_447,
        10_107,
    );

    assert_eq!(baium::admin_abort(&mut world), "Baium: Aborting fight!");
    assert_eq!(boss_status(&world, baium::BAIUM), 0);
    assert_eq!(npc_count(&mut world, baium::BAIUM), 0, "the boss is gone");
    assert_eq!(
        npc_count(&mut world, baium::BAIUM_STONE),
        1,
        "the stone is back"
    );

    assert_eq!(
        baium::admin_respawn(&mut world),
        Some("Baium: You cannot respawn Baium while Baium is alive!")
    );
    world.grand_bosses.get_mut(&baium::BAIUM).unwrap().status = 3;
    assert_eq!(baium::admin_respawn(&mut world), None);
    assert_eq!(boss_status(&world, baium::BAIUM), 0);
}

/// The CHECK_ATTACK beat of a Baium who is no longer the live one stops, so a
/// fight woken right after an abort keeps one beat.
#[test]
fn a_stale_baium_check_attack_beat_stops() {
    let (mut world, _db, _l) = combat_test_world();
    register_npc_vitals(
        &mut world,
        baium::BAIUM,
        "GrandBoss",
        75,
        100_000.0,
        10_000.0,
    );
    boss_row(&mut world, baium::BAIUM, 2);
    add_test_npc(
        &mut world,
        BAIUM_OID,
        baium::BAIUM,
        "GrandBoss",
        75,
        116_033,
        17_447,
        10_107,
    );
    world.objects.add_components(
        &BAIUM_OID,
        crate::game_loop::npc::bosses::combat::BossCombat {
            last_attack_tick: world.tick,
            ..Default::default()
        },
    );
    let before = world.scheduler.len();
    baium::handle_check_attack(&mut world, BAIUM_OID + 1);
    assert_eq!(
        world.scheduler.len(),
        before,
        "the stale beat is not re-armed"
    );
    baium::handle_check_attack(&mut world, BAIUM_OID);
    assert_eq!(world.scheduler.len(), before + 1, "the live one is");
}

// ---------------------------------------------------------------------------
// AdminGraciaSeeds
// ---------------------------------------------------------------------------

/// `//set_sodstate` with no number throws in Java: the exception line, no page.
#[test]
fn set_sodstate_without_a_number_throws() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "set_sodstate");
    let out = drain(&mut gm);
    assert!(texts(&out).iter().any(|t| t
        == "Exception during execution of  'admin_set_sodstate': java.lang.NumberFormatException: For input string: \"\""));
    assert!(html(&out).is_none());
}

// ---------------------------------------------------------------------------
// AdminCursedWeapons
// ---------------------------------------------------------------------------

fn load_cursed(world: &mut World) {
    world.data.cursed_weapons =
        crate::data::CursedWeaponData::load_from(crate::data::DIST_GAME).into();
    world.cursed_weapons = game_loop::items::cursed_weapon::from_config(&world.data);
    world.id_pool = 0x3000_0000..0x3000_0100;
}

/// No argument is the usage line and "Unknown cursed weapon ID."; a name that
/// matches nothing only the latter.
#[test]
fn cursed_weapon_lookups_answer_like_java() {
    let (mut world, mut gm, _pl) = gm_and_player();
    load_cursed(&mut world);
    gm_cmd(&mut world, "cw_goto");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Usage: //cw_remove|//cw_goto|//cw_add <itemid|name>".to_string(),
            "Unknown cursed weapon ID.".to_string()
        ]
    );
    gm_cmd(&mut world, "cw_goto nothing_like_it");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Unknown cursed weapon ID.".to_string()]
    );
}

/// `//cw_add` to a target already cursed: the held weapon takes the stage
/// bonus and the new one is erased (`CursedWeaponsManager.activate`).
#[test]
fn cw_add_to_a_cursed_target_feeds_the_held_weapon() {
    let (mut world, mut gm, _pl) = gm_and_player();
    load_cursed(&mut world);
    crate::game_loop::admin::cursed_weapons::admin_cw_add(&mut world, 1, GM, &["8190"]);
    let held = crate::game_loop::admin::cursed_weapons::idx_by_item(&world, 8190).unwrap();
    assert!(world.cursed_weapons[held].is_activated);
    assert!(has_sm(&drain(&mut gm), sm_ids::YOU_HAVE_EARNED_S1));

    crate::game_loop::admin::cursed_weapons::admin_cw_add(&mut world, 1, GM, &["8689"]);
    let second = crate::game_loop::admin::cursed_weapons::idx_by_item(&world, 8689).unwrap();
    assert!(
        !world.cursed_weapons[second].is_activated,
        "the second is erased"
    );
    assert_eq!(
        world.cursed_weapons[held].nb_kills, world.cursed_weapons[held].stage_kills,
        "the held weapon reached its next stage"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&GM)
            .unwrap()
            .cursed_weapon_equipped_id,
        8190
    );
}

// ---------------------------------------------------------------------------
// AdminQuest / AdminShowQuests
// ---------------------------------------------------------------------------

/// `//quest_info` needs a name (Java's `startsWith("admin_quest_info ")`); a
/// named script fills `npc-quests.htm`; an unknown one has Java's line.
#[test]
fn quest_info_is_javas_page() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "quest_info");
    let out = drain(&mut gm);
    assert!(html(&out).is_none() && texts(&out).is_empty(), "nothing");

    gm_cmd(&mut world, "quest_info Q00903_TheCallOfAntharas");
    let page = html(&drain(&mut gm)).expect("the page");
    assert!(page.contains("<font color=00FF00>903</font>"), "{page}");
    assert!(page.contains("quests/Q00903_TheCallOfAntharas"), "the path");
    assert!(page.contains("ON_NPC_TALK"), "the listener types");
    assert!(page.contains("admin_quest_reload Q00903_TheCallOfAntharas"));

    gm_cmd(&mut world, "quest_info Nope");
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t == "Couldn't find quest or script with name Nope !")
    );
}

/// `//charquestmenu` without a player target is `INVALID_TARGET`, not the
/// GM's own menu; the by-number page offers Create, then shows the editor.
#[test]
fn charquestmenu_targets_and_the_by_number_page() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "charquestmenu");
    let out = drain(&mut gm);
    assert!(has_sm(&out, sm_ids::INVALID_TARGET) && html(&out).is_none());
    gm_cmd(&mut world, "charquestmenu Nobody");
    assert!(has_sm(&drain(&mut gm), sm_ids::INVALID_TARGET));

    gm_cmd(&mut world, "charquestmenu P8402 903 custom");
    let page = html(&drain(&mut gm)).expect("the by-number page");
    assert!(page.contains("N/A") && page.contains("admin_setcharquest P8402 903 state CREATE"));

    gm_cmd(&mut world, "setcharquest P8402 903 state CREATE");
    let out = drain(&mut gm);
    assert!(
        texts(&out).iter().any(String::is_empty),
        "Java's empty line"
    );
    let editor = html(&out).expect("the editor follows the edit");
    assert!(
        editor.contains("State: <font color=\"LEVEL\">STARTED"),
        "{editor}"
    );

    gm_cmd(&mut world, "charquestmenu P8402 903 custom");
    let page = html(&drain(&mut gm)).expect("the editor by number");
    assert!(page.contains("<td>cond</td><td>1</td>") && page.contains("width=100"));
}

/// `//setcharquest` with too few arguments says nothing; `state COMPLETED 1`
/// exits the quest as repeatable (it is forgotten); Create & Complete leaves
/// it COMPLETED.
#[test]
fn setcharquest_exits_and_completes() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "setcharquest P8402 903");
    let out = drain(&mut gm);
    assert!(texts(&out).is_empty() && html(&out).is_none(), "silence");

    gm_cmd(&mut world, "setcharquest P8402 903 state CREATE");
    gm_cmd(
        &mut world,
        "setcharquest P8402 Q00903_TheCallOfAntharas state COMPLETED 1",
    );
    let quests = |world: &World| {
        world
            .objects
            .get_component::<model::components::social::Quests>(&PL)
            .unwrap()
            .0
            .get("Q00903_TheCallOfAntharas")
            .map(|q| q.state)
    };
    assert_eq!(quests(&world), None, "a repeatable exit forgets the quest");

    gm_cmd(&mut world, "setcharquest P8402 903 state CC");
    assert_eq!(quests(&world), Some(model::quest::state::COMPLETED));
    drain(&mut gm);

    // A quest the player has no state for throws in Java.
    gm_cmd(
        &mut world,
        "setcharquest P8402 Q00906_TheCallOfValakas cond 2",
    );
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t.ends_with("java.lang.NullPointerException"))
    );
}

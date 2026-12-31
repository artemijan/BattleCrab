use super::*;

use crate::game_loop::npc::bosses::{antharas, baium};
use data::model::grand_boss::GrandBoss;
use network::server_packets::sm_ids;

const GM: i32 = 8401;
const PL: i32 = 8402;
const ANTHARAS_OID: i32 = 8_410_001;
const BEHEMOTH_OID: i32 = 8_410_002;
const BAIUM_OID: i32 = 8_410_003;
const LAIR_POINT: (i32, i32, i32) = (177_615, 114_941, -7_709);

fn gm_and_player() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, mut gm, mut pl) = with_gm_and_other(GM, PL);
    world.data.root = data::DIST_GAME.to_string();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    set_position(&mut world, GM, (1000, 1000, 0));
    set_position(&mut world, PL, (5000, 5000, 0));
    drain(&mut gm);
    drain(&mut pl);
    (world, gm, pl)
}

fn gm_cmd(world: &mut World, line: &str) {
    on_packet(world, 1, &build_admin(line));
}

fn boss_row(world: &mut World, boss_id: i32, status: i32) {
    world.grand_bosses.insert(
        boss_id,
        GrandBoss {
            current_hp: 1.0,
            current_mp: 1.0,
            status,
            ..test_grand_boss(boss_id)
        },
    );
}

fn boss_status(world: &World, boss_id: i32) -> i32 {
    world.grand_bosses.get(&boss_id).unwrap().status
}

#[test]
fn the_grand_boss_pages_count_core_and_open_orfen() {
    let (mut world, mut gm, _pl) = gm_and_player();
    boss_row(&mut world, 29006, 0);
    boss_row(&mut world, 29014, 1);

    gm_cmd(&mut world, "grandboss 29006");
    let core = html_among(&drain(&mut gm)).expect("Core's page");
    assert!(!core.contains("Zone not found!"), "Core's zone is counted");
    assert!(core.contains("Alive"));

    gm_cmd(&mut world, "grandboss 29325");
    let out = drain(&mut gm);
    assert!(!sm_texts(&out).iter().any(|t| t == "Wrong ID!"));
    let orfen = html_among(&out).expect("Orfen's page");
    assert!(orfen.contains("Dead"), "the 29014 row, dead");
}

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
        sm_texts(&out)
            .iter()
            .any(|t| t == "Antharas: Skipping waiting time ...")
    );
    assert!(html_among(&out).is_some(), "the page is redrawn");
    assert_eq!(boss_status(&world, antharas::ANTHARAS), antharas::IN_FIGHT);
}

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
    assert!(
        (79_800..=80_400).contains(&at(&world, PL).0),
        "the player is out"
    );
    assert_eq!(at(&world, GM).0, LAIR_POINT.0, "the GM stays");
    assert_eq!(
        antharas::admin_abort(&mut world),
        "Antharas: You can't abort fight right now!"
    );
}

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

#[test]
fn set_sodstate_without_a_number_throws() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "set_sodstate");
    let out = drain(&mut gm);
    assert!(sm_texts(&out).iter().any(|t| t
        == "Exception during execution of  'admin_set_sodstate': java.lang.NumberFormatException: For input string: \"\""));
    assert!(html_among(&out).is_none());
}

fn load_cursed(world: &mut World) {
    world.data.cursed_weapons = data::CursedWeaponData::load_from(data::DIST_GAME).into();
    world.cursed_weapons = game_loop::items::cursed_weapon::from_config(&world.data);
    world.id_pool = 0x3000_0000..0x3000_0100;
}

#[test]
fn cursed_weapon_lookups_answer_like_java() {
    let (mut world, mut gm, _pl) = gm_and_player();
    load_cursed(&mut world);
    gm_cmd(&mut world, "cw_goto");
    assert_eq!(
        sm_texts(&drain(&mut gm)),
        vec![
            "Usage: //cw_remove|//cw_goto|//cw_add <itemid|name>".to_string(),
            "Unknown cursed weapon ID.".to_string()
        ]
    );
    gm_cmd(&mut world, "cw_goto nothing_like_it");
    assert_eq!(
        sm_texts(&drain(&mut gm)),
        vec!["Unknown cursed weapon ID.".to_string()]
    );
}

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
    assert_eq!(world.player(GM).cursed_weapon_equipped_id, 8190);
}

#[test]
fn quest_info_is_javas_page() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "quest_info");
    let out = drain(&mut gm);
    assert!(
        html_among(&out).is_none() && sm_texts(&out).is_empty(),
        "nothing"
    );

    gm_cmd(&mut world, "quest_info Q00903_TheCallOfAntharas");
    let page = html_among(&drain(&mut gm)).expect("the page");
    assert!(page.contains("<font color=00FF00>903</font>"), "{page}");
    assert!(page.contains("quests/Q00903_TheCallOfAntharas"), "the path");
    assert!(page.contains("ON_NPC_TALK"), "the listener types");
    assert!(page.contains("admin_quest_reload Q00903_TheCallOfAntharas"));

    gm_cmd(&mut world, "quest_info Nope");
    assert!(
        sm_texts(&drain(&mut gm))
            .iter()
            .any(|t| t == "Couldn't find quest or script with name Nope !")
    );
}

#[test]
fn charquestmenu_targets_and_the_by_number_page() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "charquestmenu");
    let out = drain(&mut gm);
    assert!(has_sm(&out, sm_ids::INVALID_TARGET) && html_among(&out).is_none());
    gm_cmd(&mut world, "charquestmenu Nobody");
    assert!(has_sm(&drain(&mut gm), sm_ids::INVALID_TARGET));

    gm_cmd(&mut world, "charquestmenu P8402 903 custom");
    let page = html_among(&drain(&mut gm)).expect("the by-number page");
    assert!(page.contains("N/A") && page.contains("admin_setcharquest P8402 903 state CREATE"));

    gm_cmd(&mut world, "setcharquest P8402 903 state CREATE");
    let out = drain(&mut gm);
    assert!(
        sm_texts(&out).iter().any(String::is_empty),
        "Java's empty line"
    );
    let editor = html_among(&out).expect("the editor follows the edit");
    assert!(
        editor.contains("State: <font color=\"LEVEL\">STARTED"),
        "{editor}"
    );

    gm_cmd(&mut world, "charquestmenu P8402 903 custom");
    let page = html_among(&drain(&mut gm)).expect("the editor by number");
    assert!(page.contains("<td>cond</td><td>1</td>") && page.contains("width=100"));
}

#[test]
fn setcharquest_exits_and_completes() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "setcharquest P8402 903");
    let out = drain(&mut gm);
    assert!(
        sm_texts(&out).is_empty() && html_among(&out).is_none(),
        "silence"
    );

    gm_cmd(&mut world, "setcharquest P8402 903 state CREATE");
    gm_cmd(
        &mut world,
        "setcharquest P8402 Q00903_TheCallOfAntharas state COMPLETED 1",
    );
    let quests = |world: &World| {
        world
            .comp::<model::components::social::Quests>(PL)
            .0
            .get("Q00903_TheCallOfAntharas")
            .map(|q| q.state)
    };
    assert_eq!(quests(&world), None, "a repeatable exit forgets the quest");

    gm_cmd(&mut world, "setcharquest P8402 903 state CC");
    assert_eq!(quests(&world), Some(model::quest::state::COMPLETED));
    drain(&mut gm);

    gm_cmd(
        &mut world,
        "setcharquest P8402 Q00906_TheCallOfValakas cond 2",
    );
    assert!(
        sm_texts(&drain(&mut gm))
            .iter()
            .any(|t| t.ends_with("java.lang.NullPointerException"))
    );
}

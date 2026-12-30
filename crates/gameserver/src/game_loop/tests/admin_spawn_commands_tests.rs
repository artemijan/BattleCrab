//! The admin commands that spawn and delete NPCs, and the spawn files a
//! permanent spawn is written to.

use super::admin_player_commands_tests::{GM, PL, aim, gm_and_player, gm_cmd, gm_cmd_confirmed};
use super::*;

use data::model::npc::RuntimeSpawn;
use network::server_packets::opcodes::NPC_HTML_MESSAGE;
use network::server_packets::sm_ids;

const MOB_ID: i32 = 90_601;
const BOSS_ID: i32 = 90_702;

/// A named Monster template.
fn named_npc(world: &mut World, npc_id: i32, name: &str) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = "Monster".into();
    t.name = name.into();
    world.data.npc_data.insert_for_test(t);
}

/// A fresh scratch datapack root with `data/spawns/` in it.
fn scratch_root(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("l2r_admin_spawn_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data/spawns")).unwrap();
    dir
}

/// A spawn template of one `<npc>` line, with or without territories.
fn template(
    file: &str,
    name: &str,
    npc_id: i32,
    db_save: bool,
    territories: Vec<data::spawn_data::Territory>,
) -> data::spawn_data::SpawnTemplate {
    use data::spawn_data::{FixedLoc, NpcSpawnDef, SpawnGroup, SpawnTemplate};
    SpawnTemplate {
        name: Some(name.to_string()),
        file: file.to_string(),
        ai: None,
        parameters: Default::default(),
        territories: territories.clone(),
        banned_territories: Vec::new(),
        groups: vec![SpawnGroup {
            name: None,
            spawn_by_default: true,
            territories: Vec::new(),
            banned_territories: Vec::new(),
            npcs: vec![NpcSpawnDef {
                npc_id,
                count: 1,
                loc: territories.is_empty().then_some(FixedLoc {
                    x: 1200,
                    y: 1000,
                    z: 0,
                    heading: 0,
                }),
                respawn_secs: 60,
                respawn_random_secs: 0,
                chase_range: 0,
                db_save,
                locations: Vec::new(),
                minions: Vec::new(),
                parameters: Default::default(),
            }],
        }],
    }
}

// --- AdminSpawn ----------------------------------------------------------------

/// `//spawn` walks a multi-word name (the longest prefix the npc table knows)
/// and reads the count after it; the GM is told "Created NAME on OBJECTID",
/// the id being the anchor (the GM, with nothing targeted).
#[test]
fn spawn_walks_a_multi_word_name_then_reads_the_count() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    named_npc(&mut world, 90501, "Rotting Tree");
    gm_cmd(&mut world, "spawn Rotting Tree 2");
    assert_eq!(npc_count(&mut world, 90501), 2, "two spawned");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![format!("Created Rotting Tree on {GM}")]
    );
}

/// A count that does not parse is Java's catch (`spawns.htm`, nothing
/// spawned); a count of zero is `YOUR_TARGET_CANNOT_BE_FOUND`; the old
/// "doesnt exist" line is gone.
#[test]
fn spawn_failures_follow_java() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    named_npc(&mut world, 90502, "Imp");
    gm_cmd(&mut world, "spawn 90502 lots");
    let pkts = drain(&mut gm);
    assert!(has_opcode(&pkts, NPC_HTML_MESSAGE), "spawns.htm");
    assert!(texts(&pkts).is_empty());
    assert_eq!(npc_count(&mut world, 90502), 0);

    gm_cmd(&mut world, "spawn 90502 0");
    assert!(has_system_message(
        &drain(&mut gm),
        sm_ids::YOUR_TARGET_CANNOT_BE_FOUND
    ));
    assert_eq!(npc_count(&mut world, 90502), 0);
}

/// `//spawnat`: a bad number opens `spawns.htm` silently; a good line spawns
/// at the point and names the anchor.
#[test]
fn spawnat_parse_failure_opens_the_menu() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    named_npc(&mut world, 90503, "Bat");
    gm_cmd(&mut world, "spawnat 90503 10 x 0");
    let pkts = drain(&mut gm);
    assert!(has_opcode(&pkts, NPC_HTML_MESSAGE) && texts(&pkts).is_empty());

    gm_cmd(&mut world, "spawnat 90503 10 20 30");
    assert_eq!(texts(&drain(&mut gm)), vec![format!("Created Bat on {GM}")]);
    let oid = world.npcs_by_id[&90503][0];
    assert_eq!(at(&world, oid), (10, 20, 30));
}

/// `//list_spawns`: Java's line carries `Spawn.toString()`; an unknown npc
/// is "The specified teleport target does not exist."; a teleport says "You
/// have been teleported." and an index past the end does nothing.
#[test]
fn list_spawns_lines_and_teleport() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    named_npc(&mut world, 90504, "Wolf");
    add_test_npc(&mut world, NPC_OID + 401, 90504, "Monster", 1, 300, 400, 0);

    gm_cmd(&mut world, "list_spawns 90504");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["1 - Wolf (Spawn ID: 90504 X: 300 Y: 400 Z: 0 Heading: 0): 300 400 0".to_string()]
    );

    gm_cmd(&mut world, "list_spawns Nobody Here");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["The specified teleport target does not exist.".to_string()]
    );

    gm_cmd(&mut world, "list_spawns 90504 2");
    assert!(texts(&drain(&mut gm)).is_empty(), "past the end: silent");
    assert_eq!(at(&world, GM).0, 1000, "and nobody moved");

    gm_cmd(&mut world, "list_spawns 90504 1");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["You have been teleported.".to_string()]
    );
    assert_eq!(pos(&world, GM), (300, 400));
}

/// `//top_spawn_count`: Java's header and "NAME (ID): COUNT" lines, most
/// spawned first; zero answers nothing.
#[test]
fn top_spawn_count_lines() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.npcs_by_id.clear();
    named_npc(&mut world, 90505, "Ant");
    named_npc(&mut world, 90506, "Bee");
    add_test_npc(&mut world, NPC_OID + 411, 90505, "Monster", 1, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID + 412, 90506, "Monster", 1, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID + 413, 90506, "Monster", 1, 0, 0, 0);

    gm_cmd(&mut world, "top_spawn_count 2");
    let lines = texts(&drain(&mut gm));
    assert_eq!(lines[0], "Top 2 spawn count.");
    assert_eq!(lines[1], "Bee (90506): 2");
    assert_eq!(lines[2], "Ant (90505): 1");

    gm_cmd(&mut world, "top_spawn_count 0");
    assert!(drain(&mut gm).is_empty(), "zero answers nothing");
}

/// `//spawn_debug_print` writes to the server log only: no line for the GM;
/// no NPC targeted is `INVALID_TARGET`; the `_menu` form re-serves the page.
#[test]
fn spawn_debug_print_logs_without_a_chat_line() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "spawn_debug_print 1");
    assert!(has_system_message(&drain(&mut gm), sm_ids::INVALID_TARGET));

    add_test_npc(
        &mut world,
        NPC_OID + 421,
        90507,
        "Monster",
        1,
        1000,
        1000,
        0,
    );
    aim(&mut world, NPC_OID + 421);
    drain(&mut gm);
    gm_cmd(&mut world, "spawn_debug_print 1");
    assert!(drain(&mut gm).is_empty(), "the log, not the GM");
    gm_cmd(&mut world, "spawn_debug_print_menu 0");
    assert!(
        has_opcode(&drain(&mut gm), NPC_HTML_MESSAGE),
        "spawns_debug.htm"
    );
}

/// `//circlespawn` puts `count` NPCs round the GM at `radius` and answers
/// Java's glued line; an unknown npc and a bad number have their own lines.
#[test]
fn circlespawn_rings_the_gm() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    named_npc(&mut world, 90508, "Ghost");
    gm_cmd(&mut world, "circlespawn 90508 4 100");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Spawn circle created: 4Ghost".to_string()]
    );
    let mut spots: Vec<(i32, i32)> = world.npcs_by_id[&90508]
        .iter()
        .map(|&o| pos(&world, o))
        .collect();
    spots.sort_unstable();
    assert_eq!(
        spots,
        vec![(900, 1000), (1000, 900), (1000, 1100), (1100, 1000)]
    );

    gm_cmd(&mut world, "circlespawn Nobody 4 100");
    assert_eq!(texts(&drain(&mut gm)), vec!["NPC not found.".to_string()]);
    gm_cmd(&mut world, "circlespawn 90508 four 100");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Us: //circlespawn <npcId|name> <quantity> <radio> [respawn] [permanent]".to_string()]
    );
}

/// `//unspawnall`: every player gets `THE_NPC_SERVER_IS_NOT_OPERATING_AT_THIS_TIME`
/// and the GMs "NPC unspawn completed!".
#[test]
fn unspawnall_tells_everyone() {
    let (mut world, _db, mut gm, mut pl) = gm_and_player();
    add_test_npc(&mut world, NPC_OID + 431, 90509, "Monster", 1, 0, 0, 0);
    gm_cmd_confirmed(&mut world, "unspawnall");
    assert!(
        !world
            .objects
            .has_component::<model::npc::Npc>(&(NPC_OID + 431))
    );
    assert!(has_system_message(
        &drain(&mut pl),
        sm_ids::THE_NPC_SERVER_IS_NOT_OPERATING_AT_THIS_TIME
    ));
    assert!(texts(&drain(&mut gm)).contains(&"NPC unspawn completed!".to_string()));
}

/// `//spawn <id> 1 <delay>` comes back `delay` seconds after its corpse
/// decays; `//spawn_once` does not.
#[test]
fn a_permanent_admin_spawn_respawns() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    register_npc_vitals(&mut world, MOB_ID, "Monster", 1, 100.0, 50.0);
    gm_cmd(&mut world, &format!("spawn {MOB_ID} 1 5"));
    let first = world.npcs_with_id(MOB_ID).to_vec();
    assert_eq!(first.len(), 1);
    assert_eq!(world.comp::<RuntimeSpawn>(first[0]).respawn_secs, 5);
    crate::game_loop::npc::death::on_decay(&mut world, first[0]);
    assert!(world.npcs_with_id(MOB_ID).is_empty());
    advance_ticks(&mut world, 49);
    assert!(world.npcs_with_id(MOB_ID).is_empty(), "not before 5 s");
    advance_ticks(&mut world, 1);
    let again = world.npcs_with_id(MOB_ID).to_vec();
    assert_eq!(again.len(), 1, "back after 5 s");
    assert_eq!(pos(&world, again[0]), (1000, 1000), "on the spawn's point");

    gm_cmd(&mut world, &format!("spawn_once {MOB_ID}"));
    let both = world.npcs_with_id(MOB_ID).to_vec();
    assert_eq!(both.len(), 2);
    let once = *both.iter().find(|o| !again.contains(o)).unwrap();
    crate::game_loop::npc::death::on_decay(&mut world, once);
    advance_ticks(&mut world, 600);
    assert_eq!(
        world.npcs_with_id(MOB_ID),
        again,
        "a minute on, only the permanent one stands"
    );
}

/// `SpawnData.addNewSpawn` writes the `Others` tile file; `//delete` takes
/// the line out again and drops the emptied file.
#[test]
fn a_permanent_admin_spawn_is_written_and_deleted() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    let root = scratch_root("spawn_file");
    world.spawn_xml_root = Some(format!("{}/", root.display()));
    register_npc_vitals(&mut world, MOB_ID, "Monster", 1, 100.0, 50.0);
    gm_cmd(&mut world, &format!("spawn {MOB_ID} 2 30"));
    let file = root.join("data/spawns/Others/20_18.xml");
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        content.contains(&format!(
            "\t\t\t<npc id=\"{MOB_ID}\" count=\"2\" x=\"1000\" y=\"1000\" z=\"0\" respawnTime=\"30sec\" />"
        )),
        "{content}"
    );
    assert!(content.contains("<spawn name=\"20_18\">"));

    let npc = world.npcs_with_id(MOB_ID)[0];
    aim(&mut world, npc);
    drain(&mut gm);
    gm_cmd(&mut world, "delete");
    assert!(!file.exists(), "the emptied file is gone");
    let _ = std::fs::remove_dir_all(&root);
}

/// `//spawn_misc`: each template in a 200-unit grid of the misc room, rooted
/// and without its core AI; the GM goes to the next cell.
#[test]
fn spawn_misc_fills_the_misc_room() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    world.data.npc_data = data::NpcData::empty().into();
    register_npc_vitals(&mut world, 3, "Folk", 1, 100.0, 50.0);
    register_npc_vitals(&mut world, 5, "Monster", 1, 100.0, 50.0);
    register_npc_vitals(&mut world, 7, "GrandBoss", 1, 100.0, 50.0);
    gm_cmd_confirmed(&mut world, "spawn_misc");
    let a = world.npcs_with_id(3)[0];
    let b = world.npcs_with_id(5)[0];
    assert!(world.npcs_with_id(7).is_empty(), "no grand boss");
    assert_eq!(at(&world, a), (-128_670, -230_115, -15_536));
    assert_eq!(at(&world, b), (-128_470, -230_115, -15_536));
    assert!(
        world
            .objects
            .has_component::<data::model::components::combat::Immobilized>(&a)
    );
    assert!(
        world
            .objects
            .has_component::<data::model::components::combat::CoreAiDisabled>(&a)
    );
    assert_eq!(pos(&world, GM), (-128_270, -230_115));
}

// --- AdminDelete / AdminScan / AdminSummon -------------------------------------

/// `//delete`: no NPC targeted is "Incorrect target."; a numeric range takes
/// every NPC within it, each answered "Deleted NAME from OBJECTID.".
#[test]
fn delete_by_target_and_by_range() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "delete");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Incorrect target.".to_string()]
    );

    named_npc(&mut world, 90510, "Crab");
    add_test_npc(
        &mut world,
        NPC_OID + 441,
        90510,
        "Monster",
        1,
        1100,
        1000,
        0,
    );
    add_test_npc(
        &mut world,
        NPC_OID + 442,
        90510,
        "Monster",
        1,
        1000,
        1200,
        0,
    );
    add_test_npc(
        &mut world,
        NPC_OID + 443,
        90510,
        "Monster",
        1,
        1000,
        1900,
        0,
    );
    gm_cmd(&mut world, "delete 300");
    let mut lines = texts(&drain(&mut gm));
    lines.sort();
    assert_eq!(
        lines,
        vec![
            format!("Deleted Crab from {}.", NPC_OID + 441),
            format!("Deleted Crab from {}.", NPC_OID + 442),
        ]
    );
    assert!(
        world
            .objects
            .has_component::<model::npc::Npc>(&(NPC_OID + 443)),
        "out of range stays"
    );
}

/// The scan list's Delete link: an unset id is "objectId is not set or
/// invalid!"; a real one is "NAME has been deleted." and the list is not
/// redrawn.
#[test]
fn delete_npc_by_object_id_lines() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd_confirmed(&mut world, "deleteNpcByObjectId objectId=x");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["objectId is not set or invalid!".to_string()]
    );

    named_npc(&mut world, 90511, "Toad");
    add_test_npc(
        &mut world,
        NPC_OID + 451,
        90511,
        "Monster",
        1,
        1000,
        1000,
        0,
    );
    gm_cmd_confirmed(
        &mut world,
        &format!("deleteNpcByObjectId objectId={}", NPC_OID + 451),
    );
    let pkts = drain(&mut gm);
    assert_eq!(texts(&pkts), vec!["Toad has been deleted.".to_string()]);
    assert!(!has_opcode(&pkts, NPC_HTML_MESSAGE), "no redraw");
}

/// `//summon`: Java's usage and format lines; an id past 1000000 is a
/// temporary spawn of `id - 1000000`.
#[test]
fn summon_lines_and_temporary_spawn() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "summon");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Usage: //summon <id> [count]".to_string()]
    );
    gm_cmd(&mut world, "summon abc");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Incorrect format for command 'summon'".to_string()]
    );
    named_npc(&mut world, 90512, "Slime");
    gm_cmd(&mut world, "summon 1090512 1");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "This is only a temporary spawn.  The mob(s) will NOT respawn.".to_string(),
            format!("Created Slime on {GM}"),
        ]
    );
    assert_eq!(npc_count(&mut world, 90512), 1);
}

/// `//recall_npc` re-creates the targeted NPC at the GM, naming the old
/// object id; a player target is `INVALID_TARGET`.
#[test]
fn recall_npc_recreates_the_npc_at_the_gm() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    aim(&mut world, PL);
    drain(&mut gm);
    gm_cmd(&mut world, "recall_npc");
    assert!(has_system_message(&drain(&mut gm), sm_ids::INVALID_TARGET));

    named_npc(&mut world, 90513, "Deer");
    add_test_npc(
        &mut world,
        NPC_OID + 461,
        90513,
        "Monster",
        1,
        1500,
        1500,
        0,
    );
    aim(&mut world, NPC_OID + 461);
    drain(&mut gm);
    gm_cmd(&mut world, "recall_npc");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![format!("Created Deer on {}.", NPC_OID + 461)]
    );
    let oid = world.npcs_by_id[&90513][0];
    assert_ne!(oid, NPC_OID + 461);
    assert_eq!(pos(&world, oid), (1000, 1000));
}

/// `//delete` of a boss `DatabaseSpawnManager` holds: its record goes
/// (`deleteSpawn(spawn, true)`) — the row deleted, nothing left to save or
/// respawn.
#[test]
fn delete_of_a_db_boss_drops_its_record() {
    let (mut world, mut db, _gm, _pl) = gm_and_player();
    register_npc_vitals(&mut world, BOSS_ID, "RaidBoss", 60, 1000.0, 100.0);
    world
        .data
        .spawn_data
        .spawns
        .push(template("test/boss.xml", "boss", BOSS_ID, true, Vec::new()));
    crate::game_loop::npc::spawn::spawn_all(&mut world);
    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(&mut world, Vec::new());
    let boss = world.npcs_with_id(BOSS_ID)[0];
    assert!(world.boss_spawn_refs.contains_key(&BOSS_ID));
    drain_db(&mut db);
    aim(&mut world, boss);
    gm_cmd(&mut world, "delete");
    assert!(world.npcs_with_id(BOSS_ID).is_empty());
    assert!(!world.boss_spawn_refs.contains_key(&BOSS_ID), "forgotten");
    assert!(
        drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteNpcRespawn { npc_id: BOSS_ID })),
        "the row is deleted"
    );
}

/// `//delete` of a template-territory NPC takes its whole `<spawn>` out of
/// the file (J, fixed: Java's line skip leaves broken XML), and the other
/// spawns stay.
#[test]
fn delete_of_a_territory_npc_takes_its_spawn_out_of_the_file() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    let root = scratch_root("territory");
    world.spawn_xml_root = Some(format!("{}/", root.display()));
    let file = root.join("data/spawns/t.xml");
    let spawn = |name: &str| {
        format!(
            "\t<spawn name=\"{name}\">\n\t\t<territories>\n\t\t\t<territory name=\"{name}_t\" minZ=\"-100\" maxZ=\"100\">\n\
             \t\t\t\t<node x=\"-500\" y=\"-500\" />\n\t\t\t\t<node x=\"500\" y=\"500\" />\n\t\t\t</territory>\n\
             \t\t</territories>\n\t\t<npc id=\"{MOB_ID}\" count=\"1\" respawnTime=\"60sec\" />\n\t</spawn>\n"
        )
    };
    std::fs::write(
        &file,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<list>\n{}{}</list>\n",
            spawn("first"),
            spawn("second")
        ),
    )
    .unwrap();
    register_npc_vitals(&mut world, MOB_ID, "Monster", 1, 100.0, 50.0);
    for name in ["first", "second"] {
        world.data.spawn_data.spawns.push(template(
            "t.xml",
            name,
            MOB_ID,
            false,
            vec![test_territory()],
        ));
    }
    let second = world.data.spawn_data.spawns.len() - 1;
    let npc = crate::game_loop::npc::spawn::spawn_one(&mut world, second, 0, 0).unwrap();
    aim(&mut world, npc);
    gm_cmd(&mut world, "delete");
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(content.contains("<spawn name=\"first\">"), "{content}");
    assert!(!content.contains("second"), "{content}");
    assert_eq!(content.matches("</spawn>").count(), 1, "{content}");
    let _ = std::fs::remove_dir_all(&root);
}

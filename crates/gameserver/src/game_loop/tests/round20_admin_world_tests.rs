//! Round 20 parity: admin batch A3 — world.

use super::round18_admin_characters_tests::gm_cmd_confirmed;
use super::*;

use data::model::components::space::Position;
use network::server_packets::sm_ids;

const GM: i32 = 8301;
const PL: i32 = 8302;

/// A level-100 GM (client 1, "P8301") at (1000, 1000, 0) and a plain player
/// (client 2, "P8302") at (5000, 5000, 0), both drained. Teleports land on
/// the exact point (`OffsetOnTeleport` off).
fn gm_and_player() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _db_tx, db_rx, _link) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    world.cfg.character.offset_on_teleport_enabled = false;
    world.cfg.character.max_offset_on_teleport = 0;
    let mut gm = ingame_player_access(&mut world, 1, GM, 100);
    let mut pl = ingame_player_access(&mut world, 2, PL, 0);
    set_position(&mut world, GM, (1000, 1000, 0));
    set_position(&mut world, PL, (5000, 5000, 0));
    drain(&mut gm);
    drain(&mut pl);
    (world, db_rx, gm, pl)
}

fn gm_cmd(world: &mut World, line: &str) {
    on_packet(world, 1, build_admin(line));
}

/// Select `at` on the GM (`TargetRef` directly: the GM may target itself).
fn aim(world: &mut World, at: Option<i32>) {
    world
        .objects
        .add_components(&GM, data::model::components::combat::TargetRef(at));
}

fn has_html(pkts: &[Vec<u8>]) -> bool {
    pkts.iter()
        .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
}

fn pos_of(world: &World, oid: i32) -> (i32, i32, i32) {
    let p = world.objects.get_component::<Position>(&oid).unwrap();
    (p.x, p.y, p.z)
}

/// A named Monster template.
fn named_npc(world: &mut World, npc_id: i32, name: &str) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = "Monster".into();
    t.name = name.into();
    world.data.npc_data.insert_for_test(t);
}

fn live_count(world: &World, npc_id: i32) -> usize {
    world.npcs_by_id.get(&npc_id).map_or(0, Vec::len)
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
    assert_eq!(live_count(&world, 90501), 2, "two spawned");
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
    assert!(has_html(&pkts), "spawns.htm");
    assert!(texts(&pkts).is_empty());
    assert_eq!(live_count(&world, 90502), 0);

    gm_cmd(&mut world, "spawn 90502 0");
    assert!(has_system_message(
        &drain(&mut gm),
        sm_ids::YOUR_TARGET_CANNOT_BE_FOUND
    ));
    assert_eq!(live_count(&world, 90502), 0);
}

/// `//spawnat`: a bad number opens `spawns.htm` silently; a good line spawns
/// at the point and names the anchor.
#[test]
fn spawnat_parse_failure_opens_the_menu() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    named_npc(&mut world, 90503, "Bat");
    gm_cmd(&mut world, "spawnat 90503 10 x 0");
    let pkts = drain(&mut gm);
    assert!(has_html(&pkts) && texts(&pkts).is_empty());

    gm_cmd(&mut world, "spawnat 90503 10 20 30");
    assert_eq!(texts(&drain(&mut gm)), vec![format!("Created Bat on {GM}")]);
    let oid = world.npcs_by_id[&90503][0];
    assert_eq!(pos_of(&world, oid), (10, 20, 30));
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
    assert_eq!(pos_of(&world, GM).0, 1000, "and nobody moved");

    gm_cmd(&mut world, "list_spawns 90504 1");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["You have been teleported.".to_string()]
    );
    assert_eq!((pos_of(&world, GM).0, pos_of(&world, GM).1), (300, 400));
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
    aim(&mut world, Some(NPC_OID + 421));
    drain(&mut gm);
    gm_cmd(&mut world, "spawn_debug_print 1");
    assert!(drain(&mut gm).is_empty(), "the log, not the GM");
    gm_cmd(&mut world, "spawn_debug_print_menu 0");
    assert!(has_html(&drain(&mut gm)), "spawns_debug.htm");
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
        .map(|&o| (pos_of(&world, o).0, pos_of(&world, o).1))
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

// --- AdminDelete / AdminScan / AdminSummon ----------------------------------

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
    assert!(!has_html(&pkts), "no redraw");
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
    assert_eq!(live_count(&world, 90512), 1);
}

// --- AdminTeleport -------------------------------------------------------------

/// `//teleport` reads floats and truncates; anything else is "Wrong
/// coordinates!".
#[test]
fn teleport_reads_floats() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "teleport 100.7 200.2 300");
    let (x, y, _) = pos_of(&world, GM);
    assert_eq!((x, y), (100, 200));
    drain(&mut gm);
    gm_cmd(&mut world, "teleport 100 north 0");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Wrong coordinates!".to_string()]
    );
}

/// `//recall`: bare is silent, two names the usage line; a jailed player
/// stays; a recall tells both sides.
#[test]
fn recall_messages_and_jail() {
    let (mut world, _db, mut gm, mut pl) = gm_and_player();
    gm_cmd(&mut world, "recall");
    assert!(drain(&mut gm).is_empty(), "bare: nothing");
    gm_cmd(&mut world, "recall A B");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Usage: //recall <playername>".to_string()]
    );

    world
        .objects
        .get_component_mut::<Player>(&PL)
        .unwrap()
        .jailed = true;
    gm_cmd(&mut world, &format!("recall P{PL}"));
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![format!("Sorry, player P{PL} is in Jail.")]
    );
    assert_eq!(pos_of(&world, PL).0, 5000, "stays in jail");

    world
        .objects
        .get_component_mut::<Player>(&PL)
        .unwrap()
        .jailed = false;
    drain(&mut pl);
    gm_cmd(&mut world, &format!("recall P{PL}"));
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![format!("You have recalled P{PL}")]
    );
    assert!(texts(&drain(&mut pl)).contains(&"Admin is teleporting you.".to_string()));
    assert_eq!((pos_of(&world, PL).0, pos_of(&world, PL).1), (1000, 1000));
}

/// An offline name is Java's `changeCharacterPosition`: a DB update, then
/// one of its two lines.
#[test]
fn recall_of_an_offline_character_moves_the_stored_position() {
    let (mut world, mut db_rx, mut gm, _pl) = gm_and_player();
    drain_db(&mut db_rx);
    gm_cmd(&mut world, "recall Sleeper");
    let sent = drain_db(&mut db_rx).into_iter().any(|c| {
        matches!(c, db::DbCommand::MoveOfflineCharacter { ref char_name, x: 1000, y: 1000, z: 0, .. } if char_name == "Sleeper")
    });
    assert!(sent, "the DB is asked to move the row");

    handle_db_event(
        &mut world,
        db::DbEvent::OfflineCharacterMoved {
            client_id: 1,
            char_name: "Sleeper".into(),
            x: 1000,
            y: 1000,
            z: 0,
            moved: true,
        },
    );
    handle_db_event(
        &mut world,
        db::DbEvent::OfflineCharacterMoved {
            client_id: 1,
            char_name: "Ghost".into(),
            x: 1,
            y: 2,
            z: 3,
            moved: false,
        },
    );
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Player's [Sleeper] position is now set to (1000,1000,0).".to_string(),
            "Character not found or position unaltered.".to_string(),
        ]
    );
}

/// `//teleport_to_character` (Java `teleportToCharacter`): no player targeted
/// is `INVALID_TARGET`, yourself `YOU_CANNOT_USE_THIS_ON_YOURSELF`, a player
/// the jump and its line.
#[test]
fn teleport_to_character_guards_and_line() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "teleport_to_character");
    assert!(has_system_message(&drain(&mut gm), sm_ids::INVALID_TARGET));
    aim(&mut world, Some(GM));
    drain(&mut gm);
    gm_cmd(&mut world, "teleport_to_character");
    assert!(has_system_message(
        &drain(&mut gm),
        sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF
    ));
    aim(&mut world, Some(PL));
    drain(&mut gm);
    gm_cmd(&mut world, "teleport_to_character");
    assert!(texts(&drain(&mut gm)).contains(&format!("You have teleported to character P{PL}.")));
    assert_eq!((pos_of(&world, GM).0, pos_of(&world, GM).1), (5000, 5000));
}

/// `//go*` with an offset that does not parse is the usage line, not a 150
/// nudge.
#[test]
fn go_bad_offset_is_the_usage_line() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "gonorth far");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Usage: //go<north|south|east|west|up|down> [offset] (default 150)".to_string()]
    );
    assert_eq!(pos_of(&world, GM).1, 1000, "nobody moved");
}

/// `//sendhome`: two names is the usage line; a name not online is
/// `THAT_PLAYER_IS_NOT_ONLINE`.
#[test]
fn sendhome_usage_and_offline() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd_confirmed(&mut world, "sendhome A B");
    assert!(texts(&drain(&mut gm)).contains(&"Usage: //sendhome <playername>".to_string()));
    gm_cmd_confirmed(&mut world, "sendhome Nobody");
    assert!(has_system_message(
        &drain(&mut gm),
        sm_ids::THAT_PLAYER_IS_NOT_ONLINE
    ));
}

/// `//teleport_character`: no coordinates is Java's line; the GM themself is
/// refused; a player goes, with `//recall`'s lines (Java's null GM made this
/// throw — J, fixed).
#[test]
fn teleport_character_moves_the_targeted_player() {
    let (mut world, _db, mut gm, mut pl) = gm_and_player();
    gm_cmd(&mut world, "teleport_character");
    let lines = texts(&drain(&mut gm));
    assert_eq!(lines[0], "Wrong or no Coordinates given.");

    aim(&mut world, Some(GM));
    drain(&mut gm);
    gm_cmd(&mut world, "teleport_character 1 2 3");
    assert!(has_system_message(
        &drain(&mut gm),
        sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF
    ));

    aim(&mut world, Some(PL));
    drain(&mut gm);
    drain(&mut pl);
    gm_cmd(&mut world, "teleport_character 700 800 0");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![format!("You have recalled P{PL}")]
    );
    assert!(texts(&drain(&mut pl)).contains(&"Admin is teleporting you.".to_string()));
    assert_eq!((pos_of(&world, PL).0, pos_of(&world, PL).1), (700, 800));
}

/// `//recall_npc` re-creates the targeted NPC at the GM, naming the old
/// object id; a player target is `INVALID_TARGET`.
#[test]
fn recall_npc_recreates_the_npc_at_the_gm() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    aim(&mut world, Some(PL));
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
    aim(&mut world, Some(NPC_OID + 461));
    drain(&mut gm);
    gm_cmd(&mut world, "recall_npc");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![format!("Created Deer on {}.", NPC_OID + 461)]
    );
    let oid = world.npcs_by_id[&90513][0];
    assert_ne!(oid, NPC_OID + 461);
    assert_eq!((pos_of(&world, oid).0, pos_of(&world, oid).1), (1000, 1000));
}

// --- AdminDoorControl / AdminGeodata / AdminDebug -----------------------------

/// `//open <id>` answers nothing, even for an id that does not parse; only a
/// missing door target is "Incorrect target.".
#[test]
fn door_commands_are_silent() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "open abc");
    gm_cmd(&mut world, "openall");
    gm_cmd(&mut world, "closeall");
    assert!(texts(&drain(&mut gm)).is_empty());
    gm_cmd(&mut world, "open");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Incorrect target.".to_string()]
    );
}

/// `//geo_can_move` has its own lines; `//geo_can_see` answers "Can see
/// target.", or the client's own `CANNOT_SEE_TARGET` across a wall.
#[test]
fn geo_can_move_and_see_lines() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    install_wall_region(&mut world);
    aim(&mut world, Some(PL));
    set_position(&mut world, GM, (100, 100, 0));
    set_position(&mut world, PL, (100, 300, 0));
    drain(&mut gm);
    gm_cmd(&mut world, "geo_can_move");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Can move beeline.".to_string()]
    );
    gm_cmd(&mut world, "geo_can_see");
    assert_eq!(texts(&drain(&mut gm)), vec!["Can see target.".to_string()]);

    // The wall stands at x 160..176.
    set_position(&mut world, PL, (300, 100, 0));
    drain(&mut gm);
    gm_cmd(&mut world, "geo_can_move");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Can not move beeline!".to_string()]
    );
    gm_cmd(&mut world, "geo_can_see");
    let out = drain(&mut gm);
    assert!(texts(&out).is_empty());
    assert!(has_system_message(&out, sm_ids::CANNOT_SEE_TARGET));
}

/// `//debug` lower-cases its line and reads a value as "on" or off.
#[test]
fn debug_value_is_on_or_off() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "debug DOORS ON");
    assert!(
        crate::game_loop::admin::debug_draw::flags(&world, GM).0,
        "ON is on"
    );
    drain(&mut gm);
    gm_cmd(&mut world, "debug doors maybe");
    assert!(
        !crate::game_loop::admin::debug_draw::flags(&world, GM).0,
        "anything else is off"
    );
}

/// Movement debugging refuses to start while the GM is walking.
#[test]
fn movement_debug_refuses_while_moving() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    {
        let speeds = world
            .objects
            .get_component_mut::<data::model::components::stats::Speeds>(&GM)
            .unwrap();
        speeds.run_spd = 100.0;
        speeds.running = true;
    }
    gm_cmd(&mut world, "walk 1500 1000 0");
    assert!(
        world
            .objects
            .has_component::<data::model::components::space::Movement>(&GM)
    );
    drain(&mut gm);
    gm_cmd(&mut world, "debug movement on");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Cannot start debugging while moving.".to_string()]
    );
    assert!(!crate::game_loop::admin::debug_draw::flags(&world, GM).2);
}

// --- AdminZone / AdminShop -----------------------------------------------------

/// `//zone_check` serves `zone.htm` and then the region lines; the port-only
/// `//zones` alias is gone.
#[test]
fn zone_check_serves_the_page_and_region_lines() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "zone_check");
    let pkts = drain(&mut gm);
    assert!(has_html(&pkts), "zone.htm");
    let lines = texts(&pkts);
    assert!(lines[0].starts_with("MapRegion: x:20 y:18"), "{lines:?}");
    assert_eq!(lines[1], "GeoRegion: 20_18");
    assert_eq!(lines[2], "Closest Town: Aden Castle Town");

    gm_cmd(&mut world, "zones");
    let pkts = drain(&mut gm);
    assert!(!has_html(&pkts), "no alias");
    assert_eq!(
        texts(&pkts),
        vec!["Admin command 'zones' is not implemented yet.".to_string()]
    );
}

/// `//buy` with no such list is a bare `ActionFailed`; `//multisell` without
/// an id is Java's line.
#[test]
fn buy_and_multisell_failures() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "buy 999999");
    let pkts = drain(&mut gm);
    assert!(texts(&pkts).is_empty());
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
    gm_cmd(&mut world, "multisell");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Please specify multisell list ID.".to_string()]
    );
}

// --- AdminInstance / AdminInstanceZone -----------------------------------------

/// A bad template id is "Wrong parameters! Please try again."; teleport and
/// destroy of an unknown instance answer nothing.
#[test]
fn instance_commands_follow_java() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "instancecreate abc");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Wrong parameters! Please try again.".to_string()]
    );
    gm_cmd(&mut world, "instanceteleport 999");
    gm_cmd(&mut world, "instanceteleport");
    gm_cmd_confirmed(&mut world, "instancedestroy 999");
    assert!(texts(&drain(&mut gm)).is_empty());
}

/// `//instancezone` with a non-player target shows nothing; the clear's
/// failures carry Java's exception text.
#[test]
fn instancezone_target_and_clear_failures() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    add_test_npc(
        &mut world,
        NPC_OID + 471,
        90514,
        "Monster",
        1,
        1000,
        1000,
        0,
    );
    aim(&mut world, Some(NPC_OID + 471));
    drain(&mut gm);
    gm_cmd(&mut world, "instancezone");
    assert!(drain(&mut gm).is_empty(), "an NPC target: nothing");

    gm_cmd(&mut world, "instancezone_clear");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Failed clearing instance time: null".to_string(),
            "Usage: //instancezone_clear <playername> [instanceId]".to_string(),
        ]
    );
    gm_cmd(&mut world, &format!("instancezone_clear P{PL} x"));
    assert_eq!(
        texts(&drain(&mut gm))[0],
        "Failed clearing instance time: For input string: \"x\""
    );
}

// --- AdminPForge ---------------------------------------------------------------

/// Bare `//forge_values` / `//forge_send` miss Java's arms; a value that does
/// not parse is the usage line without "Not enough values!".
#[test]
fn pforge_bare_forms_and_bad_values() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "forge_values");
    gm_cmd(&mut world, "forge_send");
    assert!(drain(&mut gm).is_empty());
    gm_cmd(&mut world, "forge_send sc 0x2F d nope");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Usage: //forge_send sc|sb|cs opcode1[;opcode2[;opcode3]][ format value1 ... valueN] "
                .to_string()
        ]
    );
}

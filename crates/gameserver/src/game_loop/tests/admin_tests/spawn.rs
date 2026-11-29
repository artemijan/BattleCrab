//! `admin/spawn.rs`, `admin/npc_info.rs` — spawning,
//! despawning and listing NPCs, and the scan/show-quests panels.

use super::*;

/// **`//list_spawns` / `goSpawn` has to find territory spawns** (GitHub #3).
/// Java lists `SpawnTable.getSpawns(npcId)` — the live spawn objects — while
/// this walked the *loaded definitions* and kept only those with a fixed
/// `<npc>` location. Most of this dist spawns inside `<territory>` polygons,
/// where the definition carries no point, so the answer was always "No current
/// spawns found".
#[test]
fn list_spawns_finds_a_territory_spawned_npc() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7205, 100);
    drain(&mut gm_rx);

    // A live NPC with no fixed spawn definition behind it — exactly the shape a
    // territory spawn produces.
    let npc_oid = NPC_OID + 61;
    let npc_id = 90301;
    add_test_npc(
        &mut world, npc_oid, npc_id, "Monster", 1, 12_345, 23_456, 780,
    );

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body(&format!("list_spawns {npc_id}")),
        ]
        .concat(),
    );

    let lines = drain(&mut gm_rx);
    let texts: Vec<String> = lines
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert!(
        texts.iter().all(|t| !t.contains("No current spawns found")),
        "the territory spawn is found, not reported missing: {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("12345")),
        "and its location is listed: {texts:?}"
    );
}

/// `goSpawn` is `//list_spawns <id> 1` — the teleport form. It lands the GM on
/// the spawn it just listed, scattered (`teleToLocation(loc, true)`).
#[test]
fn gospawn_teleports_to_the_listed_spawn() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7206, 100);
    drain(&mut gm_rx);

    let npc_oid = NPC_OID + 62;
    let npc_id = 90302;
    add_test_npc(
        &mut world, npc_oid, npc_id, "Monster", 1, 54_321, 65_432, 900,
    );

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body(&format!("list_spawns {npc_id} 1")),
        ]
        .concat(),
    );

    let pos = *world
        .objects
        .get_component::<crate::model::components::space::Position>(&7206)
        .expect("gm position");
    let offset = world.cfg.character.teleport_offset();
    assert!(
        (pos.x - 54_321).abs() <= offset && (pos.y - 65_432).abs() <= offset,
        "goSpawn put the GM on the spawn: {pos:?}"
    );
}

/// **`//respawnall` has to make the NPCs visible** (GitHub #2). The boot spawn
/// pass places NPCs without announcing them — at boot there is nobody to
/// announce to — so a GM running it on a live world got a field that looked
/// empty until they walked out of the region and back.
#[test]
fn respawnall_shows_the_new_npcs_to_a_player_standing_there() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7203, 100);
    drain(&mut gm_rx);

    let gm_pos = *world
        .objects
        .get_component::<crate::model::components::space::Position>(&7203)
        .expect("gm position");
    let npc_id = 90201;
    register_npc_kind(&mut world, npc_id, "Monster");
    world
        .data
        .spawn_data
        .spawns
        .push(crate::data::spawn_data::SpawnTemplate {
            file: "test/respawnall.xml".to_string(),
            name: Some("test-respawnall".to_string()),
            ai: None,
            spawn_by_default: true,
            parameters: Default::default(),
            territories: Vec::new(),
            banned_territories: Vec::new(),
            groups: vec![crate::data::spawn_data::SpawnGroup {
                name: None,
                spawn_by_default: true,
                territories: Vec::new(),
                banned_territories: Vec::new(),
                npcs: vec![crate::data::spawn_data::NpcSpawnDef {
                    npc_id,
                    count: 1,
                    loc: Some(crate::data::spawn_data::FixedLoc {
                        x: gm_pos.x,
                        y: gm_pos.y,
                        z: gm_pos.z,
                        heading: 0,
                    }),
                    respawn_secs: 60,
                    respawn_random_secs: 0,
                    respawn_pattern: None,
                    chase_range: 0,
                    db_save: false,
                    locations: Vec::new(),
                    minions: Vec::new(),
                }],
            }],
        });

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("respawnall"),
        ]
        .concat(),
    );
    // `respawnall` is `confirmDlg="true"` — answer "yes".
    on_packet(
        &mut world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );

    let npc_infos = drain(&mut gm_rx)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::NPC_INFO)
        .count();
    assert!(
        npc_infos >= 1,
        "the respawned NPC announced itself to the GM standing on top of it"
    );
}

/// `//delete` despawns the targeted NPC and broadcasts DeleteObject.
#[test]
fn admin_delete_despawns_targeted_npc() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7601, 100);
    drain(&mut gm_rx);

    let npc_oid = game_loop::npc::FIRST_NPC_OBJECT_ID + 1;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 1, 2, 3, 100, 50);
    world
        .npc_regions
        .entry(extra.1.0)
        .or_default()
        .push(npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    world
        .objects
        .add_components(&7601, TargetRef(Some(npc_oid)));

    on_packet(&mut world, 1, build_admin("delete"));
    assert!(
        world
            .objects
            .get_component::<model::npc::Npc>(&npc_oid)
            .is_none(),
        "npc despawned by //delete"
    );
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::DELETE_OBJECT),
        "GM got DeleteObject"
    );
}

/// `//delete` with a non-NPC target (or none) warns and deletes nothing.
#[test]
fn admin_delete_without_npc_target_warns() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7603, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("delete"));
    assert_eq!(
        count_system_messages(&drain(&mut gm_rx)),
        1,
        "select-an-npc line"
    );
}

/// `//spawn` with an unknown NPC id: with fake players off the null
/// template's NPE lands in the command's `catch` (spawns.htm); with them on,
/// `new Spawn(null)` answers YOUR_TARGET_CANNOT_BE_FOUND.
#[test]
fn admin_spawn_rejects_unknown_npc() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7602, 100);
    drain(&mut gm_rx);

    world.cfg.fake_players.enabled = false;
    on_packet(&mut world, 1, build_admin("spawn 99999"));
    let pkts = drain(&mut gm_rx);
    assert_eq!(count_system_messages(&pkts), 0);
    assert!(last_admin_html(&pkts).is_some(), "spawns.htm");

    world.cfg.fake_players.enabled = true;
    on_packet(&mut world, 1, build_admin("spawn 99999"));
    assert_eq!(
        ids_after_opcode(&drain(&mut gm_rx), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::YOUR_TARGET_CANNOT_BE_FOUND]
    );
}

/// `//spawn <npcId>` creates the NPC at the GM's location and shows it to them.
#[test]
fn admin_spawn_creates_npc_at_gm() {
    let (mut world, ..) = admin_world();
    world.data.npc_data = dist::npcs_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7604, 100);
    drain(&mut gm_rx);
    set_position(&mut world, 7604, (100, 200, 300));

    let npc_oid = world.next_npc_object_id;
    on_packet(&mut world, 1, build_admin("spawn 30001")); // Lector, a Merchant (non-monster)
    assert_eq!(world.next_npc_object_id, npc_oid + 1, "one NPC spawned");
    let npc = world
        .objects
        .get_component::<model::npc::Npc>(&npc_oid)
        .expect("npc entity exists");
    assert_eq!(npc.npc_id, 30001);
    let pos = world.objects.get_component::<Position>(&npc_oid).unwrap();
    assert_eq!((pos.x, pos.y, pos.z), (100, 200, 300), "spawned at the GM");
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_INFO),
        "GM was shown the NPC"
    );
}

/// `//spawnat <id> <x> <y> <z>` spawns an NPC at explicit coordinates.
#[test]
fn admin_spawnat_creates_npc_at_coords() {
    let (mut world, ..) = admin_world();
    world.data.npc_data = dist::npcs_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8912, 100);
    drain(&mut gm_rx);
    let npc_oid = world.next_npc_object_id;
    on_packet(
        &mut world,
        1,
        build_admin("spawnat 30001 -84000 244000 -3700"),
    );
    assert_eq!(world.next_npc_object_id, npc_oid + 1, "one NPC spawned");
    let pos = world.objects.get_component::<Position>(&npc_oid).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (-84000, 244000, -3700),
        "spawned at the coords"
    );
}

/// `//spawn` with no arguments must not panic (it used to index `args[0]` on an
/// empty token list, killing the game thread) — it answers with the spawns menu,
/// Java's `catch`.
#[test]
fn admin_spawn_without_args_does_not_panic() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 5001, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("spawn"));
    let pkts = drain(&mut gm_rx);
    assert!(last_admin_html(&pkts).is_some(), "spawns.htm");
    assert_eq!(count_system_messages(&pkts), 0);
}

// --- `//scan` (AdminScan) ---------------------------------------------------

/// Spawn a scan-target NPC with a real name at an offset from the GM.
fn scan_world() -> (
    World,
    db::CmdTx,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
) {
    let (mut world, a, b, c) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    (world, a, b, c)
}

fn scan_html(pkts: &[Vec<u8>]) -> String {
    pkts.iter()
        .find_map(|p| decode_npc_html(p))
        .expect("scan html")
}

/// `//scan`'s range is a 3D sphere (Java `getVisibleObjectsInRange` measures
/// `calculateDistance3D`, default radius 1000): an NPC on a floor 2000 z away
/// is horizontally on top of the GM yet out of range — the Tower of Insolence
/// stairs case, where Java returns an empty list while the old Rust port
/// dumped every stacked floor into one client-crashing html.
#[test]
fn scan_range_is_a_3d_sphere() {
    let (mut world, ..) = scan_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 5001, 100);
    scan_npc(&mut world, NPC_OID, 5001, 300, 0, 0); // 3D 300: in
    scan_npc(&mut world, NPC_OID + 1, 5001, 200, 0, 2000); // 3D ~2010: out
    drain(&mut gm_rx);

    on_packet(
        &mut world,
        1,
        [vec![cop::SEND_BYPASS_BUILD_CMD], build_cmd_body("scan")].concat(),
    );
    let html = scan_html(&drain(&mut gm_rx));
    assert_eq!(
        html.matches("admin_move_to").count(),
        1,
        "only the same-floor NPC is listed: {html}"
    );
    assert!(html.contains("Scan Target"), "{html}");
    assert!(
        html.contains(&format!("objectId={NPC_OID}")),
        "delete link carries the object id: {html}"
    );
}

/// With nothing in range the list is empty — no rows at all (what the Java
/// version shows on the ToI 13F stairs).
#[test]
fn scan_with_nothing_in_range_is_empty() {
    let (mut world, ..) = scan_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 5001, 100);
    scan_npc(&mut world, NPC_OID, 5001, 3000, 0, 0); // beyond default 1000
    drain(&mut gm_rx);

    on_packet(
        &mut world,
        1,
        [vec![cop::SEND_BYPASS_BUILD_CMD], build_cmd_body("scan")].concat(),
    );
    let html = scan_html(&drain(&mut gm_rx));
    assert_eq!(html.matches("admin_move_to").count(), 0, "{html}");
}

/// The list pages at 15 rows (Java `PageBuilder`): 20 NPCs in range render 15
/// rows and a pager on the first page, and the remaining 5 on `page=1`. This
/// (with the radius) is what keeps the dialog under the client's html limit.
#[test]
fn scan_paginates_at_fifteen_rows() {
    let (mut world, ..) = scan_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 5001, 100);
    for i in 0..20 {
        scan_npc(&mut world, NPC_OID + i, 5001, 100 + i, 0, 0);
    }
    drain(&mut gm_rx);

    on_packet(
        &mut world,
        1,
        [vec![cop::SEND_BYPASS_BUILD_CMD], build_cmd_body("scan")].concat(),
    );
    let html = scan_html(&drain(&mut gm_rx));
    assert_eq!(html.matches("admin_move_to").count(), 15, "{html}");
    assert!(html.contains("Page: 1/2"), "pager rendered: {html}");
    // `NextPrevPageHandler`: the disabled arrows are their bare labels.
    assert!(
        html.contains("<td><<</td><td align=center> | </td><td><</td>"),
        "{html}"
    );
    assert!(
        html.contains("action=\"bypass -h admin_scan page=1\" value=\">\""),
        "next-page bypass: {html}"
    );

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("scan page=1"),
        ]
        .concat(),
    );
    let html = scan_html(&drain(&mut gm_rx));
    assert_eq!(
        html.matches("admin_move_to").count(),
        5,
        "second page holds the remainder: {html}"
    );
}

/// **Mobs don't notice an invisible GM** (Java `AttackableAI` drops invisible
/// targets; the aggro scan must skip them, with no raid exemption).
#[test]
fn npc_aggro_ignores_hidden_gm() {
    use model::components::player::AdminFlags;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7131, 100);
    drain(&mut gm_rx);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, 100, 0, 0);
    assert!(
        ai::notices_target(&world, NPC_OID, 7131),
        "a visible player is noticed"
    );
    let mut flags = world
        .objects
        .get_component::<AdminFlags>(&7131)
        .copied()
        .unwrap_or_default();
    flags.hidden = true;
    world.objects.add_components(&7131, flags);
    assert!(
        !ai::notices_target(&world, NPC_OID, 7131),
        "a hidden GM is never noticed"
    );
}

/// **`//unspawnall` clears every NPC and `//respawnall` puts the world
/// back** through the boot spawn pass.
#[test]
fn unspawnall_and_respawnall() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7701, 100);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, 100, 0, 0);
    drain(&mut gm_rx);

    // Both commands are `confirmDlg="true"` — each is answered "yes".
    on_packet(&mut world, 1, build_admin("unspawnall"));
    on_packet(
        &mut world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
    assert!(
        !world.objects.has_component::<model::npc::Npc>(&NPC_OID),
        "all NPCs despawned"
    );

    // The synthetic test world has an empty spawn table — respawnall reports 0.
    on_packet(&mut world, 1, build_admin("respawnall"));
    on_packet(
        &mut world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
    let msgs = drain(&mut gm_rx);
    assert!(!msgs.is_empty(), "respawnall answers");
}

// ---------------------------------------------------------------------------
// Server control, olympiad manual commands, quest admin
// ---------------------------------------------------------------------------

/// **`//show_quests` is `AdminQuest`'s NPC listing, not `//charquestmenu`.**
/// The two were aliased to the player quest-state editor, so the `Quests`
/// button on the shift-click admin NPC window answered `INVALID_TARGET`
/// instead of listing the scripts registered on the target NPC.
#[test]
fn show_quests_lists_the_target_npcs_scripts() {
    use crate::game_loop::quests;

    struct NpcQuestScript;
    impl quests::QuestScript for NpcQuestScript {
        fn id(&self) -> i32 {
            -42
        }
        fn name(&self) -> &'static str {
            "TestNpcQuest"
        }
        fn html_dir(&self) -> &'static str {
            ""
        }
        fn start_npcs(&self) -> &[i32] {
            &[30001]
        }
        fn talk_npcs(&self) -> &[i32] {
            &[30001]
        }
        fn on_talk(&self, _ctx: &mut quests::QuestCtx) -> Option<String> {
            None
        }
    }

    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    world.quests = Arc::new(quests::QuestRegistry::new(vec![Arc::new(NpcQuestScript)]));
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let mut gm_rx = ingame_player_access(&mut world, 1, 7830, 100);
    // Select the NPC — Java reads `activeChar.getTarget()`, ignoring the
    // template id the html passes as an argument.
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("show_quests 30001"));

    let html = drain(&mut gm_rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .next()
        .expect("npc-quests.htm served");
    assert!(
        html.contains("TestNpcQuest") && html.contains("admin_quest_info TestNpcQuest"),
        "the NPC's script is listed and links into //quest_info, got: {html}"
    );
    // The player-menu columns must NOT be what this button opens.
    assert!(
        !html.contains("CREATED") && !html.contains("STARTED"),
        "this is the NPC listing, not the player quest-state editor"
    );
}

// ---------------------------------------------------------------------------
// Tail polish: tradeoff, cond overrides, reload
// ---------------------------------------------------------------------------

/// `//instance_spawns <id>` lists an instance's live NPCs with a Go link, caps
/// the table at 50 rows and counts the rest as skipped.
#[test]
fn admin_instance_spawns_lists_the_instances_npcs() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, 7402, 100);
    drain(&mut rx);

    // Not an instance id at all → Java's "Invalid instance number."
    on_packet(&mut world, 1, build_admin("instance_spawns 0"));
    assert!(
        last_admin_html(&drain(&mut rx)).is_none(),
        "no page for a rejected id"
    );

    let instance_id = world.instances.create(136);
    {
        // `add_test_npc`'s 4th argument is the *type* name; the listing prints
        // the template's display name, so it is set here.
        let mut t = crate::data::npc_data::default_template(20001);
        t.name = "Imperial Guard".into();
        t.base_hp_max = 100.0;
        world.data.npc_data.insert_for_test(t);
    }
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 20, 100, 0, 0);
    world.instances.record_npc(instance_id, NPC_OID);
    on_packet(
        &mut world,
        1,
        build_admin(&format!("instance_spawns {instance_id}")),
    );
    let page = last_admin_html(&drain(&mut rx)).expect("spawn page");
    assert!(page.contains(&format!("Spawns for {instance_id}")));
    assert!(page.contains("Imperial Guard"), "the live NPC is listed");
    assert!(
        page.contains("bypass -h admin_move_to"),
        "with a Go link to its position"
    );
    assert!(page.contains("Skipped:</td><td>0"), "nothing was skipped");

    // An id with no instance behind it.
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin("instance_spawns 999"));
    assert!(last_admin_html(&drain(&mut rx)).is_none());
}

/// **`//list_spawns` takes a name as well as an id** (GitHub #4). Java
/// concatenates the middle words of the command and, when they aren't a
/// number, resolves them through `NpcData.getTemplateByName` — so typing a
/// name into the menu's box is meant to work. It answered with the usage line
/// instead.
#[test]
fn list_spawns_accepts_an_npc_name() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7701, 100);
    drain(&mut gm_rx);

    let npc_oid = NPC_OID + 71;
    let npc_id = 90401;
    let mut template = crate::data::npc_data::default_template(npc_id);
    template.type_name = "Monster".into();
    template.name = "Rotting Tree".into();
    world.data.npc_data.insert_for_test(template);
    add_test_npc(
        &mut world, npc_oid, npc_id, "Monster", 1, 31_337, 42_042, 100,
    );

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("list_spawns Rotting Tree"),
        ]
        .concat(),
    );

    let texts: Vec<String> = drain(&mut gm_rx)
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert!(
        texts.iter().all(|t| !t.contains("Command format")),
        "the name resolved rather than falling back to usage: {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("31337")),
        "and the spawn is listed: {texts:?}"
    );
}

/// **The quick box falls back to the target.** The main menu pastes `$qbox`
/// into the bypass, so "ListSpwn" with an empty box reaches the handler with no
/// argument at all — Java's usage line. With an NPC selected the GM means
/// *that* NPC, so it stands in for the missing token.
#[test]
fn list_spawns_with_an_empty_quick_box_uses_the_target() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7207, 100);
    drain(&mut gm_rx);

    let npc_oid = NPC_OID + 63;
    let npc_id = 90303;
    add_test_npc(&mut world, npc_oid, npc_id, "Monster", 1, 150, 160, 0);
    set_target(&mut world, 1, 7207, Some(npc_oid));
    assert_eq!(current(&world, 7207), Some(npc_oid), "target selected");
    drain(&mut gm_rx);

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("list_spawns"),
        ]
        .concat(),
    );

    let lines = drain(&mut gm_rx);
    let texts: Vec<String> = lines
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("150 160 0")),
        "the targeted NPC's spawn is listed: {texts:?}"
    );
    assert!(
        texts.iter().all(|t| !t.contains("Command format")),
        "and no usage line: {texts:?}"
    );
}

/// `goSpawn` on an empty quick box is `//list_spawns 1`. Java has no target
/// fallback: the lone `1` is the search, npc 1, which has no spawn and no
/// NPC in the world.
#[test]
fn gospawn_with_an_empty_quick_box_ignores_the_target() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7208, 100);
    drain(&mut gm_rx);

    let npc_oid = NPC_OID + 64;
    let npc_id = 90304;
    add_test_npc(&mut world, npc_oid, npc_id, "Monster", 1, 250, 260, 0);
    set_target(&mut world, 1, 7208, Some(npc_oid));
    assert_eq!(current(&world, 7208), Some(npc_oid), "target selected");

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("list_spawns 1"),
        ]
        .concat(),
    );

    let pos = *world
        .objects
        .get_component::<crate::model::components::space::Position>(&7208)
        .expect("gm position");
    assert_ne!((pos.x, pos.y), (250, 260), "not moved to the target");
    let texts: Vec<String> = drain(&mut gm_rx)
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert_eq!(texts, vec!["The specified teleport target does not exist."]);
}

/// The "Spawn" button on an empty quick box is a bare `//spawn_monster`:
/// spawns.htm, and the target is not copied.
#[test]
fn spawn_with_an_empty_quick_box_does_not_clone_the_target() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7209, 100);
    drain(&mut gm_rx);

    let npc_oid = NPC_OID + 65;
    let npc_id = 90305;
    add_test_npc(&mut world, npc_oid, npc_id, "Monster", 1, 350, 360, 0);
    set_target(&mut world, 1, 7209, Some(npc_oid));
    assert_eq!(current(&world, 7209), Some(npc_oid), "target selected");

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("spawn_monster"),
        ]
        .concat(),
    );

    assert_eq!(world.npcs_by_id.get(&npc_id).map_or(0, Vec::len), 1);
    assert!(last_admin_html(&drain(&mut gm_rx)).is_some(), "spawns.htm");
}

/// `AdminSpawn` against Java: runtime `Spawn` objects, their respawn, the
/// `addNewSpawn` file, name search, `//circlespawn` and the world sweeps.
mod against_java {
    use super::*;

    fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
        pkts.iter().filter_map(|p| system_message_text(p)).collect()
    }

    fn gm(world: &mut World, cmd: &str) {
        crate::game_loop::admin::use_admin_command(world, 1, cmd, false);
    }

    fn count(world: &World, npc_id: i32) -> usize {
        world.npcs_by_id.get(&npc_id).map_or(0, Vec::len)
    }

    fn setup(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
        let (mut world, ..) = admin_world();
        world.data.npc_data = dist::npcs_owned();
        let mut gm_rx = ingame_player_access(&mut world, 1, oid, 100);
        set_position(&mut world, oid, (100, 200, 300));
        drain(&mut gm_rx);
        (world, gm_rx)
    }

    /// A spawn with a positive respawn puts its NPC back after a delete;
    /// `//spawn_once` stops its respawn, so its NPC stays gone.
    #[test]
    fn spawn_respawns_and_spawn_once_does_not() {
        let (mut world, mut gm_rx) = setup(8401);
        gm(&mut world, "admin_spawn 30001 1 5");
        assert_eq!(texts(&drain(&mut gm_rx)).len(), 1, "Created … on …");
        let first = world.npcs_by_id[&30001][0];
        crate::game_loop::npc::despawn_npc_by_oid(&mut world, first);
        assert_eq!(count(&world, 30001), 0);
        advance_ticks(&mut world, 60);
        assert_eq!(count(&world, 30001), 1, "respawned after 5 s");

        gm(&mut world, "admin_spawn_once 30002");
        let once = world.npcs_by_id[&30002][0];
        crate::game_loop::npc::despawn_npc_by_oid(&mut world, once);
        advance_ticks(&mut world, 700);
        assert_eq!(count(&world, 30002), 0, "a one-off spawn stays gone");
    }

    /// A count of 0 registers the spawn and answers
    /// YOUR_TARGET_CANNOT_BE_FOUND (the `getLastSpawn()` NPE).
    #[test]
    fn a_zero_count_is_the_broadcast_npe() {
        let (mut world, mut gm_rx) = setup(8402);
        gm(&mut world, "admin_spawn 30001 0");
        assert_eq!(
            ids_after_opcode(&drain(&mut gm_rx), server_packets::opcodes::SYSTEM_MESSAGE),
            vec![server_packets::sm_ids::YOUR_TARGET_CANNOT_BE_FOUND]
        );
        assert_eq!(world.spawn_table.spawns.len(), 1);
    }

    /// A permanent spawn is written into its tile's file under
    /// `data/spawns/Others`, and the next one lands before `</group>`.
    #[test]
    fn a_permanent_spawn_is_written_to_its_tile_file() {
        let (mut world, _gm_rx) = setup(8403);
        let dir = std::env::temp_dir().join(format!("l2r_spawn_xml_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        world.spawn_table.spawns_dir = Some(dir.clone());
        gm(&mut world, "admin_spawn 30001 2 30");
        gm(&mut world, "admin_spawn 30002");
        let content = std::fs::read_to_string(dir.join("Others/20_18.xml")).expect("tile file");
        let _ = std::fs::remove_dir_all(&dir);
        let first = content.find(
            "<npc id=\"30001\" count=\"2\" x=\"100\" y=\"200\" z=\"300\" respawnTime=\"30sec\" />",
        );
        let second = content
            .find("<npc id=\"30002\" x=\"100\" y=\"200\" z=\"300\" respawnTime=\"60sec\" />");
        assert!(first.is_some() && second.is_some(), "{content}");
        assert!(
            first < second && second < content.find("</group>"),
            "{content}"
        );
        assert!(content.starts_with("<?xml"), "{content}");
    }

    /// The name search takes the longest run of words naming a template and
    /// reads the count after it.
    #[test]
    fn spawn_by_a_multi_word_name() {
        let (mut world, _gm_rx) = setup(8404);
        let (id, name) = world
            .data
            .npc_data
            .get(30001)
            .map(|t| (t.id, t.name.clone()))
            .unwrap();
        gm(&mut world, &format!("admin_spawn_once {name} 2"));
        assert_eq!(count(&world, id), 2, "{name} x2");
    }

    /// `//circlespawn`: `count` NPCs around the GM, Java's line with no space
    /// before the name, and the usage line on a missing number.
    #[test]
    fn circlespawn_outcomes() {
        let (mut world, mut gm_rx) = setup(8405);
        let name = world.data.npc_data.get(30001).unwrap().name.clone();
        gm(&mut world, "admin_circlespawn 30001 4 100 0");
        assert_eq!(count(&world, 30001), 4);
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec![format!("Spawn circle created: 4{name}")]
        );
        gm(&mut world, "admin_circlespawn 30001 4");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec!["Us: //circlespawn <npcId|name> <quantity> <radio> [respawn] [permanent]"]
        );
        gm(&mut world, "admin_circlespawn nobody_here 4 100");
        assert_eq!(texts(&drain(&mut gm_rx)), vec!["NPC not found."]);
    }

    /// `//unspawnall` tells everyone the NPC server is down, clears the world
    /// and drops the spawns it stopped; the GMs hear it is done.
    #[test]
    fn unspawnall_clears_the_world() {
        let (mut world, mut gm_rx) = setup(8406);
        gm(&mut world, "admin_spawn 30001 1 5");
        drain(&mut gm_rx);
        gm(&mut world, "admin_unspawnall");
        let pkts = drain(&mut gm_rx);
        assert!(
            ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE)
                .contains(&server_packets::sm_ids::THE_NPC_SERVER_IS_NOT_OPERATING_AT_THIS_TIME)
        );
        assert!(texts(&pkts).contains(&"NPC unspawn completed!".to_string()));
        assert_eq!(count(&world, 30001), 0);
        assert!(world.spawn_table.spawns.is_empty());
        advance_ticks(&mut world, 60);
        assert_eq!(count(&world, 30001), 0, "and it does not come back");
    }

    /// `//topspawncount 0` ends silently; the default lists five.
    #[test]
    fn top_spawn_count_lines() {
        let (mut world, mut gm_rx) = setup(8407);
        gm(&mut world, "admin_spawn_once 30001 3");
        drain(&mut gm_rx);
        gm(&mut world, "admin_topspawncount 0");
        assert!(drain(&mut gm_rx).is_empty());
        gm(&mut world, "admin_top_spawn_count");
        let name = world.data.npc_data.get(30001).unwrap().name.clone();
        let lines = texts(&drain(&mut gm_rx));
        assert_eq!(lines[0], "Top 5 spawn count.");
        assert!(lines.contains(&format!("{name} (30001): 3")), "{lines:?}");
    }
}

/// `AdminDelete`, `AdminScan`'s delete and `AdminSummon`, against Java.
mod delete_against_java {
    use super::*;
    use crate::data::spawn_data::{NpcSpawnDef, SpawnGroup, SpawnTemplate};

    fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
        pkts.iter().filter_map(|p| system_message_text(p)).collect()
    }

    fn gm(world: &mut World, cmd: &str) {
        crate::game_loop::admin::use_admin_command(world, 1, cmd, false);
    }

    fn count(world: &World, npc_id: i32) -> usize {
        world.npcs_by_id.get(&npc_id).map_or(0, Vec::len)
    }

    fn setup(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
        let (mut world, ..) = admin_world();
        world.data.npc_data = dist::npcs_owned();
        let mut gm_rx = ingame_player_access(&mut world, 1, oid, 100);
        set_position(&mut world, oid, (100, 200, 300));
        drain(&mut gm_rx);
        (world, gm_rx)
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("l2r_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// `//delete` on a runtime spawn: the NPC goes, its respawn with it, and
    /// the Others file loses the line. Two spawns in one file leave 7 lines
    /// before `</list>`, so Java deletes the whole file.
    #[test]
    fn delete_removes_the_spawn_and_its_file_line() {
        let (mut world, mut gm_rx) = setup(8501);
        let dir = temp_dir("delete_spawn");
        world.spawn_table.spawns_dir = Some(dir.clone());
        gm(&mut world, "admin_spawn 30001 1 60");
        gm(&mut world, "admin_spawn 30002");
        let file = dir.join("Others/20_18.xml");
        assert!(file.exists());
        let target = world.npcs_by_id[&30001][0];
        set_target(&mut world, 1, 8501, Some(target));
        drain(&mut gm_rx);

        gm(&mut world, "admin_delete");
        let name = world
            .data
            .npc_data
            .get(30001)
            .map(|t| t.name.clone())
            .unwrap();
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec![format!("Deleted {name} from {target}.")]
        );
        let gone = !file.exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(gone, "under 8 lines left: the file is deleted");
        assert_eq!(world.spawn_table.spawns.len(), 1);
        advance_ticks(&mut world, 700);
        assert_eq!(count(&world, 30001), 0, "no respawn");
    }

    /// No NPC target: "Incorrect target.", for both forms.
    #[test]
    fn delete_without_an_npc_target() {
        let (mut world, mut gm_rx) = setup(8502);
        gm(&mut world, "admin_delete");
        gm(&mut world, "admin_delete_group");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec!["Incorrect target.", "Incorrect target."]
        );
    }

    /// `//delete <range>` deletes every NPC within the range (3D), one line
    /// each; a non-numeric argument falls back to the target.
    #[test]
    fn delete_in_range() {
        let (mut world, mut gm_rx) = setup(8503);
        gm(&mut world, "admin_spawn_once 30001 3");
        drain(&mut gm_rx);
        gm(&mut world, "admin_delete x");
        assert_eq!(texts(&drain(&mut gm_rx)), vec!["Incorrect target."]);
        gm(&mut world, "admin_delete 500");
        assert_eq!(texts(&drain(&mut gm_rx)).len(), 3);
        assert_eq!(count(&world, 30001), 0);
    }

    /// A spawn line in a group territory: `//delete` re-dispatches
    /// `//delete_group`, which deletes the whole group and cuts the file from
    /// the territory's name to `</group>`.
    #[test]
    fn delete_on_a_territory_spawn_deletes_the_group() {
        let (mut world, mut gm_rx) = setup(8504);
        let dir = temp_dir("delete_group");
        world.spawn_table.spawns_dir = Some(dir.clone());
        let mut territory = test_territory();
        territory.name = Some("t_group".into());
        world.data.spawn_data.spawns.push(SpawnTemplate {
            name: Some("g".into()),
            file: "test/group.xml".into(),
            ai: None,
            spawn_by_default: true,
            parameters: Default::default(),
            territories: Vec::new(),
            banned_territories: Vec::new(),
            groups: vec![SpawnGroup {
                name: None,
                spawn_by_default: true,
                territories: vec![territory],
                banned_territories: Vec::new(),
                npcs: vec![NpcSpawnDef {
                    npc_id: 30001,
                    count: 2,
                    loc: None,
                    respawn_secs: 60,
                    respawn_random_secs: 0,
                    respawn_pattern: None,
                    chase_range: 0,
                    db_save: false,
                    locations: Vec::new(),
                    minions: Vec::new(),
                }],
            }],
        });
        let idx = world.data.spawn_data.spawns.len() - 1;
        std::fs::create_dir_all(dir.join("test")).unwrap();
        let file = dir.join("test/group.xml");
        std::fs::write(
            &file,
            "<?xml version=\"1.0\"?>\n<list>\n\t<spawn name=\"g\">\n\t\t<group>\n\t\t\t<territories>\n\t\t\t\t<territory name=\"t_group\" minZ=\"-1000\" maxZ=\"1000\">\n\t\t\t\t\t<node x=\"-500\" y=\"-500\" />\n\t\t\t\t</territory>\n\t\t\t</territories>\n\t\t\t<npc id=\"30001\" count=\"2\" respawnTime=\"60sec\" />\n\t\t</group>\n\t\t<group>\n\t\t\t<npc id=\"30002\" x=\"1\" y=\"2\" z=\"3\" />\n\t\t</group>\n\t</spawn>\n</list>\n",
        )
        .unwrap();
        let a = crate::game_loop::npc::spawn_one(&mut world, idx, 0, 0).unwrap();
        crate::game_loop::npc::spawn_one(&mut world, idx, 0, 0).unwrap();
        set_target(&mut world, 1, 8504, Some(a));
        drain(&mut gm_rx);

        // The re-dispatch goes through `delete_group`'s confirm dialog.
        gm(&mut world, "admin_delete");
        let pkts = drain(&mut gm_rx);
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0][0], server_packets::opcodes::CONFIRM_DLG);
        on_packet(
            &mut world,
            1,
            [
                vec![cop::DLG_ANSWER],
                dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
            ]
            .concat(),
        );
        let name = world
            .data
            .npc_data
            .get(30001)
            .map(|t| t.name.clone())
            .unwrap();
        let content = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec![format!("Deleted {name} group from {a}.")]
        );
        assert_eq!(count(&world, 30001), 0, "the whole group");
        assert!(!content.contains("t_group"), "{content}");
        assert!(
            content.contains("\t\t\t<territories>\n\t\t<group>\n\t\t\t<npc id=\"30002\""),
            "cut from the name line through </group>: {content}"
        );
    }

    /// `//deleteNpcByObjectId`: the usage line, the zero id, a non-NPC, and a
    /// plain message (not a list re-render) on success.
    #[test]
    fn delete_npc_by_object_id() {
        let (mut world, mut gm_rx) = setup(8505);
        gm(&mut world, "admin_spawn_once 30001");
        let npc = world.npcs_by_id[&30001][0];
        drain(&mut gm_rx);
        gm(&mut world, "admin_deleteNpcByObjectId");
        gm(&mut world, "admin_deleteNpcByObjectId objectId=x");
        gm(&mut world, "admin_deleteNpcByObjectId objectId=8505");
        gm(
            &mut world,
            &format!("admin_deleteNpcByObjectId objectId={npc}"),
        );
        let pkts = drain(&mut gm_rx);
        let name = world
            .data
            .npc_data
            .get(30001)
            .map(|t| t.name.clone())
            .unwrap();
        assert_eq!(
            texts(&pkts),
            vec![
                "Usage: //deletenpcbyobjectid objectId=<object_id>".to_owned(),
                "objectId is not set or invalid!".to_owned(),
                "NPC does not exist or object_id does not belong to an NPC".to_owned(),
                format!("{name} has been deleted."),
            ]
        );
        assert!(pkts.iter().all(|p| decode_npc_html(p).is_none()));
        assert_eq!(count(&world, 30001), 0);
    }

    /// `//scan`'s Delete link carries only the object id, and its pager
    /// drops the filter.
    #[test]
    fn scan_links_carry_no_filter() {
        let (mut world, mut gm_rx) = setup(8506);
        world.data.root = crate::data::DIST_GAME.to_string();
        gm(&mut world, "admin_spawn_once 30001 20");
        drain(&mut gm_rx);
        gm(&mut world, "admin_scan id=30001 radius=2000");
        let html = drain(&mut gm_rx)
            .iter()
            .find_map(|p| decode_npc_html(p))
            .unwrap();
        assert_eq!(html.matches("admin_move_to").count(), 15, "{html}");
        assert!(html.contains("bypass -h admin_scan page=1"), "{html}");
        assert!(!html.contains("id=30001"), "{html}");
        assert!(
            html.contains("bypass -h admin_deleteNpcByObjectId objectId="),
            "{html}"
        );
    }

    /// `//summon`: the usage lines, the parse error, and a temporary spawn
    /// announced (two spaces) before `//spawn_once` places it.
    #[test]
    fn summon_against_java() {
        let (mut world, mut gm_rx) = setup(8507);
        gm(&mut world, "admin_summon");
        gm(&mut world, "admin_summon2");
        gm(&mut world, "admin_summon x");
        gm(&mut world, "admin_summon 1000000");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec![
                "Usage: //summon <id> [count]",
                "Usage: //summon2 [count] <id>",
                "Incorrect format for command 'summon'",
                "This is only a temporary spawn.  The mob(s) will NOT respawn.",
            ]
        );
        gm(&mut world, "admin_summon2 2 1030001");
        assert_eq!(count(&world, 30001), 2);
    }
}

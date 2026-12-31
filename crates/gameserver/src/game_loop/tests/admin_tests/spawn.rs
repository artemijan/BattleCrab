use super::*;
use commons::number::ToNumber;

#[test]
fn list_spawns_takes_an_id_a_name_or_the_target() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7205, 100);
    let mut template = data::npc_data::default_template(90401);
    template.type_name = "Monster".into();
    template.name = "Rotting Tree".into();
    world.data.npc_data.insert_for_test(template);

    for (i, (label, command, npc_id, target, at)) in [
        (
            "id",
            "list_spawns 90301",
            90301,
            false,
            (12_345, 23_456, 780),
        ),
        (
            "name",
            "list_spawns Rotting Tree",
            90401,
            false,
            (31_337, 42_042, 100),
        ),
        ("target", "list_spawns", 90303, true, (150, 160, 0)),
    ]
    .into_iter()
    .enumerate()
    {
        let npc_oid = NPC_OID + 61 + i.to_i32();
        add_test_npc(&mut world, npc_oid, npc_id, "Monster", 1, at.0, at.1, at.2);
        if target {
            set_target(&mut world, 1, 7205, Some(npc_oid));
        }
        drain(&mut gm_rx);

        gm(&mut world, 1, command);

        let lines = texts(&drain(&mut gm_rx));
        assert_eq!(lines.len(), 1, "{label}: {lines:?}");
        assert!(
            lines[0].ends_with(&format!(": {} {} {}", at.0, at.1, at.2)),
            "{label}: {lines:?}"
        );
    }
}

#[test]
fn gospawn_teleports_to_the_spawn_of_the_id_or_the_target() {
    for (command, target, at) in [
        ("list_spawns 90302 1", false, (54_321, 65_432)),
        ("list_spawns 1", true, (250, 260)),
    ] {
        let (mut world, ..) = admin_world();
        world.cfg.character.offset_on_teleport_enabled = false;
        world.cfg.character.max_offset_on_teleport = 0;
        let _gm_rx = ingame_player_access(&mut world, 1, 7206, 100);
        let npc_oid = NPC_OID + 62;
        add_test_npc(&mut world, npc_oid, 90302, "Monster", 1, at.0, at.1, 0);
        if target {
            set_target(&mut world, 1, 7206, Some(npc_oid));
        }

        gm(&mut world, 1, command);

        assert_eq!(pos(&world, 7206), at, "{command}");
    }
}

#[test]
fn spawnnight_and_spawnday_force_the_phase() {
    const DAY_MOB: i32 = 24052;
    const NIGHT_MOB: i32 = 24055;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7204, 100);
    drain(&mut gm_rx);
    for npc_id in [DAY_MOB, NIGHT_MOB] {
        register_npc_kind(&mut world, npc_id, "Monster");
    }
    world
        .data
        .spawn_data
        .spawns
        .push(day_night_test_template(DAY_MOB, NIGHT_MOB));

    gm(&mut world, 1, "spawnnight");
    assert_eq!(npc_count(&mut world, NIGHT_MOB), 1, "night half is up");
    assert_eq!(npc_count(&mut world, DAY_MOB), 0, "day half is not");

    gm(&mut world, 1, "spawnday");
    assert_eq!(npc_count(&mut world, DAY_MOB), 1, "they traded places");
    assert_eq!(npc_count(&mut world, NIGHT_MOB), 0);
}

#[test]
fn respawnall_shows_the_new_npcs_to_a_player_standing_there() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7203, 100);
    drain(&mut gm_rx);

    let (x, y, z) = at(&world, 7203);
    let npc_id = 90201;
    register_npc_kind(&mut world, npc_id, "Monster");
    let mut line = spawn_line(npc_id);
    line.loc = Some(data::spawn_data::FixedLoc {
        x,
        y,
        z,
        heading: 0,
    });
    world.data.spawn_data.spawns.push(spawn_line_template(line));

    gm_cmd_confirmed(&mut world, "respawnall");

    assert!(
        has_opcode(&drain(&mut gm_rx), server_packets::opcodes::NPC_INFO),
        "the respawned NPC announced itself to the GM standing on top of it"
    );
}

#[test]
fn admin_delete_takes_the_targeted_npc_only() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7601, 100);
    let npc_oid = NPC_OID + 1;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 1, 1, 2, 3);
    drain(&mut gm_rx);

    gm(&mut world, 1, "delete");
    assert_eq!(texts(&drain(&mut gm_rx)), ["Incorrect target."]);
    assert!(world.objects.has_component::<model::npc::Npc>(&npc_oid));

    world
        .objects
        .add_components(&7601, TargetRef(Some(npc_oid)));
    gm(&mut world, 1, "delete");
    assert!(
        !world.objects.has_component::<model::npc::Npc>(&npc_oid),
        "npc despawned by //delete"
    );
    assert!(
        has_opcode(&drain(&mut gm_rx), server_packets::opcodes::DELETE_OBJECT),
        "GM got DeleteObject"
    );
}

#[test]
fn admin_spawn_without_a_known_npc_opens_the_menu() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7602, 100);
    let next = world.next_npc_object_id;
    for command in ["spawn 99999", "spawn"] {
        drain(&mut gm_rx);
        gm(&mut world, 1, command);
        let pkts = drain(&mut gm_rx);
        assert_eq!(count_system_messages(&pkts), 0, "{command}: no line");
        assert!(has_admin_html(&pkts), "{command}: the spawn menu");
        assert_eq!(world.next_npc_object_id, next, "{command}: none spawned");
    }
}

#[test]
fn admin_spawn_creates_npc_at_gm() {
    let (mut world, ..) = admin_world();
    register_npc_kind(&mut world, 81040, "Merchant");
    let mut gm_rx = ingame_player_access(&mut world, 1, 7604, 100);
    drain(&mut gm_rx);
    set_position(&mut world, 7604, (100, 200, 300));

    let npc_oid = world.next_npc_object_id;
    gm(&mut world, 1, "spawn 81040");
    assert_eq!(world.next_npc_object_id, npc_oid + 1, "one NPC spawned");
    let npc = world.comp::<model::npc::Npc>(npc_oid);
    assert_eq!(npc.npc_id, 81040);
    let pos = world.position(npc_oid);
    assert_eq!((pos.x, pos.y, pos.z), (100, 200, 300), "spawned at the GM");
    assert!(
        has_opcode(&drain(&mut gm_rx), server_packets::opcodes::NPC_INFO),
        "GM was shown the NPC"
    );
}

#[test]
fn admin_spawnat_creates_npc_at_coords() {
    let (mut world, ..) = admin_world();
    register_npc_kind(&mut world, 81040, "Merchant");
    let mut gm_rx = ingame_player_access(&mut world, 1, 8912, 100);
    drain(&mut gm_rx);
    let npc_oid = world.next_npc_object_id;
    gm(&mut world, 1, "spawnat 81040 -84000 244000 -3700");
    assert_eq!(world.next_npc_object_id, npc_oid + 1, "one NPC spawned");
    let pos = world.position(npc_oid);
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (-84000, 244_000, -3700),
        "spawned at the coords"
    );
}

#[test]
fn scan_range_is_a_3d_sphere() {
    let (mut world, mut gm_rx) = player_with_pages(5001, 100);
    let mut scan = |world: &mut World| {
        drain(&mut gm_rx);
        gm(world, 1, "scan");
        served_html(&mut gm_rx).expect("scan html")
    };
    scan_npc(&mut world, NPC_OID, 5001, 3000, 0, 0);
    scan_npc(&mut world, NPC_OID + 1, 5001, 200, 0, 2000);
    let html = scan(&mut world);
    assert_eq!(html.matches("admin_move_to").count(), 0, "{html}");

    scan_npc(&mut world, NPC_OID + 2, 5001, 300, 0, 0);
    let html = scan(&mut world);
    assert_eq!(
        html.matches("admin_move_to").count(),
        1,
        "only the same-floor NPC is listed: {html}"
    );
    assert!(html.contains("Scan Target"), "{html}");
    assert!(
        html.contains(&format!("objectId={}", NPC_OID + 2)),
        "delete link carries the object id: {html}"
    );
}

#[test]
fn scan_paginates_at_fifteen_rows() {
    let (mut world, mut gm_rx) = player_with_pages(5001, 100);
    for i in 0..20 {
        scan_npc(&mut world, NPC_OID + i, 5001, 100 + i, 0, 0);
    }
    drain(&mut gm_rx);

    gm(&mut world, 1, "scan");
    let html = served_html(&mut gm_rx).expect("scan html");
    assert_eq!(html.matches("admin_move_to").count(), 15, "{html}");
    assert!(html.contains("Page: 1/"), "pager rendered: {html}");
    assert!(
        html.contains("admin_scan page=1"),
        "next-page bypass: {html}"
    );

    gm(&mut world, 1, "scan page=1");
    let html = served_html(&mut gm_rx).expect("scan html");
    assert_eq!(
        html.matches("admin_move_to").count(),
        5,
        "second page holds the remainder: {html}"
    );
}

#[test]
fn npc_aggro_ignores_hidden_gm() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7131, 100);
    drain(&mut gm_rx);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, 100, 0, 0);
    assert!(
        ai::notices_target(&world, NPC_OID, 7131),
        "a visible player is noticed"
    );
    let flags = AdminFlags {
        hidden: true,
        ..Default::default()
    };
    world.objects.add_components(&7131, flags);
    assert!(
        !ai::notices_target(&world, NPC_OID, 7131),
        "a hidden GM is never noticed"
    );
}

#[test]
fn unspawnall_and_respawnall() {
    let (mut world, ..) = admin_world();
    let _gm_rx = ingame_player_access(&mut world, 1, 7701, 100);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, 100, 0, 0);
    register_npc_kind(&mut world, 20002, "Monster");
    add_spawn_point(&mut world, 20002, (200, 0), 60);
    game_loop::npc::spawn::spawn_one(&mut world, 0, 0, 0).expect("spawned");

    gm_cmd_confirmed(&mut world, "unspawnall");
    assert_eq!(npc_count(&mut world, 20001), 0, "all NPCs despawned");
    assert_eq!(npc_count(&mut world, 20002), 0, "all NPCs despawned");

    gm_cmd_confirmed(&mut world, "respawnall");
    assert_eq!(npc_count(&mut world, 20002), 1, "the spawn line is back");
    assert_eq!(npc_count(&mut world, 20001), 0, "the GM's own is not");
}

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
    world.data.root = data::DIST_GAME.to_string();
    world.quests = Arc::new(quests::QuestRegistry::new(vec![Arc::new(NpcQuestScript)]));
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let mut gm_rx = ingame_player_access(&mut world, 1, 7830, 100);
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    drain(&mut gm_rx);

    let html = window_of(&mut world, &mut gm_rx, "show_quests 30001");
    assert!(
        html.contains("TestNpcQuest") && html.contains("admin_quest_info TestNpcQuest"),
        "the NPC's script is listed and links into //quest_info, got: {html}"
    );
    assert!(
        !html.contains("CREATED") && !html.contains("STARTED"),
        "this is the NPC listing, not the player quest-state editor"
    );
}

#[test]
fn admin_instance_spawns_lists_the_instances_npcs() {
    let (mut world, [mut rx]) = admin_world_with([(7402, 100)]);

    gm(&mut world, 1, "instance_spawns 0");
    assert!(
        last_admin_html(&drain(&mut rx)).is_none(),
        "no page for a rejected id"
    );

    let instance_id = world.instances.create(136);
    {
        let mut t = data::npc_data::default_template(20001);
        t.name = "Imperial Guard".into();
        t.base_hp_max = 100.0;
        world.data.npc_data.insert_for_test(t);
    }
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 20, 100, 0, 0);
    world.instances.record_npc(instance_id, NPC_OID);
    gm(&mut world, 1, &format!("instance_spawns {instance_id}"));
    let page = last_admin_html(&drain(&mut rx)).expect("spawn page");
    assert_shows(
        &page,
        &[
            (&format!("Spawns for {instance_id}"), "the instance"),
            ("Imperial Guard", "the live NPC is listed"),
            ("bypass -h admin_move_to", "with a Go link to its position"),
            ("Skipped:</td><td>0", "nothing was skipped"),
        ],
    );

    drain(&mut rx);
    gm(&mut world, 1, "instance_spawns 999");
    assert!(last_admin_html(&drain(&mut rx)).is_none());
}

#[test]
fn spawn_with_an_empty_quick_box_clones_the_target() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7209, 100);
    drain(&mut gm_rx);

    let npc_oid = NPC_OID + 65;
    let template_id = 90305;
    add_test_npc(&mut world, npc_oid, template_id, "Monster", 1, 350, 360, 0);
    set_target(&mut world, 1, 7209, Some(npc_oid));
    assert_eq!(current(&world, 7209), Some(npc_oid), "target selected");

    gm(&mut world, 1, "spawn_monster");

    assert_eq!(
        world.npcs_by_id.get(&template_id).map_or(0, Vec::len),
        2,
        "a second copy of the targeted mob was spawned"
    );
}

use super::*;
use crate::game_loop;

/// The queue slot is last-click-wins, both ways: a skill click supersedes a
/// queued move (Java: the `stopCasting` skill launch makes the new cast
/// forget `_nextIntention`), and a later move click wipes a queued skill
/// (Java `MoveToLocation.runImpl`'s "remove queued skill upon move
/// request").
#[test]
fn queued_action_slot_is_last_click_wins() {
    use model::components::combat::QueuedAction;

    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    world
        .objects
        .get_component_mut::<Speeds>(&3001)
        .unwrap()
        .run_spd = 100.0;
    world
        .objects
        .get_component_mut::<Speeds>(&3001)
        .unwrap()
        .running = true;

    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    drain(&mut a_rx);

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&3001),
        Some(QueuedAction::Move { .. })
    ));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&3001),
        Some(QueuedAction::Skill { skill_id: 1015, .. })
    ));
    handle_move_to_location(&mut world, 1, &move_body((600, 0, 0), (0, 0, 0), 1));
    match world.objects.get_component::<QueuedAction>(&3001) {
        Some(&QueuedAction::Move { x, .. }) => {
            assert_eq!(x, 600, "move click wipes the queued skill")
        }
        other => panic!("expected the last move click in the slot: {other:?}"),
    }

    // Cast end: the last click (move) replays; no second cast starts.
    advance_ticks(&mut world, 45);
    assert!(!world.objects.has_component::<Casting>(&3001));
    let mv = world
        .objects
        .get_component::<Movement>(&3001)
        .expect("move started at cast end");
    assert_eq!((mv.0.dest_x, mv.0.dest_y), (600, 0));
}

/// `Action` selects a player target: the selector gets `MyTargetSelected`
/// + a `StatusUpdate` (target's HP) + the `ActionFailed` terminator; the
///   target itself gets `TargetSelected` (never `MyTargetSelected`). A
///   repeat click on the same target is a no-op (only `ActionFailed`).
///   `RequestTargetCanceld{target_lost:true}` clears it and broadcasts
///   `TargetUnselected` to everyone including the canceller (Java uses
///   includeSelf=true there; without it the client keeps its target).
#[test]
fn action_selects_switches_and_cancels_target() {
    let (mut world, ..) = test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);

    handle_action(&mut world, 1, &action_body(3002, 0));

    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(3002)
    );
    // `Player.setTarget`: `ValidateLocation` for any creature but oneself,
    // and the target's (here empty) buff row every time.
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::VALIDATE_LOCATION
    );
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MY_TARGET_SELECTED
    );
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::STATUS_UPDATE
    );
    assert!(
        is_ex(&a_rx.try_recv().unwrap(), 0xE6),
        "ExAbnormalStatusUpdateFromTarget"
    );
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
    assert!(a_rx.try_recv().is_err(), "no extra packets to the selector");

    assert_eq!(
        b_rx.try_recv().unwrap()[0],
        server_packets::opcodes::TARGET_SELECTED
    );
    assert!(
        b_rx.try_recv().is_err(),
        "target never gets MyTargetSelected"
    );

    // Re-click the same target: no-op besides the ActionFailed terminator.
    handle_action(&mut world, 1, &action_body(3002, 0));
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
    assert!(a_rx.try_recv().is_err());
    assert!(
        b_rx.try_recv().is_err(),
        "no TargetSelected rebroadcast on re-click"
    );

    // Cancel.
    handle_request_target_canceld(&mut world, 1, &target_canceld_body(true));
    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        None
    );
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::TARGET_UNSELECTED,
        "canceller must receive TargetUnselected too"
    );
    assert_eq!(
        b_rx.try_recv().unwrap()[0],
        server_packets::opcodes::TARGET_UNSELECTED
    );

    // Self-click: same select path as any other player target (Java
    // routes self-clicks through `PlayerAction` too).
    handle_action(&mut world, 1, &action_body(3001, 0));
    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(3001)
    );
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MY_TARGET_SELECTED
    );
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::STATUS_UPDATE
    );
    assert!(
        is_ex(&a_rx.try_recv().unwrap(), 0xE6),
        "ExAbnormalStatusUpdateFromTarget"
    );
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
    assert_eq!(
        b_rx.try_recv().unwrap()[0],
        server_packets::opcodes::TARGET_SELECTED
    );
}

/// Entering the world sends `NpcInfo` for NPCs in the 3×3 region block and
/// nothing for NPCs beyond it (Java `addVisibleObject` over the region grid).
#[test]
fn enter_world_sends_npc_info_for_nearby_npcs_only() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 500, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, 30002, "Folk", 5, 5 * 2048, 0, 0); // 5 regions east
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    visibility::on_enter_world(&world, 1, 3001);

    let packets = drain(&mut rx);
    let npc_infos: Vec<_> = packets
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::NPC_INFO)
        .collect();
    assert_eq!(npc_infos.len(), 1, "only the nearby NPC is described");
    let described = i32::from_le_bytes(npc_infos[0][1..5].try_into().unwrap());
    assert_eq!(described, NPC_OID);
}

/// Crossing a region boundary introduces NPCs entering the 3×3 block
/// (`NpcInfo`) and removes NPCs leaving it (`DeleteObject`), dropping a
/// dangling NPC target like Java's forget event does.
#[test]
fn region_cross_sends_npc_deltas_and_drops_npc_target() {
    let (mut world, ..) = test_world();
    // NPC in region (3, 0): visible from region (2, 0) but not (0, 0).
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 3 * 2048 + 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    // Step into region (2, 0): the NPC appears.
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 2 * 2048 + 10;
    visibility::update_region(&mut world, 3001);
    let packets = drain(&mut rx);
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_INFO),
        "NpcInfo on entering visibility range"
    );

    // Target it, then step back to region (0, 0): the dangling target is
    // released with an explicit TargetUnselected *before* the DeleteObject
    // (Java `switchRegion` runs `setTarget(null)` first, and the self-directed
    // TargetUnselected is what clears this client's ground ring).
    world
        .objects
        .get_component_mut::<TargetRef>(&3001)
        .unwrap()
        .0 = Some(NPC_OID);
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 10;
    visibility::update_region(&mut world, 3001);
    let packets = drain(&mut rx);
    let unselect_at = packets
        .iter()
        .position(|p| p[0] == server_packets::opcodes::TARGET_UNSELECTED)
        .expect("TargetUnselected for the dropped target");
    let delete_at = packets
        .iter()
        .position(|p| p[0] == server_packets::opcodes::DELETE_OBJECT)
        .expect("DeleteObject for the NPC leaving range");
    assert!(
        unselect_at < delete_at,
        "TargetUnselected must precede DeleteObject"
    );
    assert_eq!(
        i32::from_le_bytes(packets[unselect_at][1..5].try_into().unwrap()),
        3001,
        "payload carries the deselecting player"
    );
    assert_eq!(
        i32::from_le_bytes(packets[delete_at][1..5].try_into().unwrap()),
        NPC_OID
    );
    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        None,
        "dangling NPC target dropped"
    );

    // Walk back into range: the NPC re-enters via NpcInfo only — no selection
    // packets, and the target stays dropped (the walk-away-and-back ring bug).
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 2 * 2048 + 10;
    visibility::update_region(&mut world, 3001);
    let packets = drain(&mut rx);
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_INFO),
        "NpcInfo on re-entering visibility range"
    );
    assert!(
        !packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::TARGET_UNSELECTED
                || p[0] == server_packets::opcodes::MY_TARGET_SELECTED),
        "coming back must not touch target state"
    );
    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        None,
        "target stays dropped after returning"
    );
}

/// `Action` on an NPC: first click selects (`ValidateLocation` +
/// `MyTargetSelected` + HP `StatusUpdate` + `ActionFailed`); a second click
/// on a talkable non-monster in interaction range opens the chat window
/// (`NpcHtmlMessage`).
#[test]
fn action_on_npc_selects_then_second_click_opens_chat_window() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(NPC_OID)
    );
    assert_eq!(
        rx.try_recv().unwrap()[0],
        server_packets::opcodes::VALIDATE_LOCATION
    );
    let mts = rx.try_recv().unwrap();
    assert_eq!(mts[0], server_packets::opcodes::MY_TARGET_SELECTED);
    assert_eq!(
        i16::from_le_bytes(mts[9..11].try_into().unwrap()),
        0,
        "no level color on a Folk"
    );
    assert_eq!(
        rx.try_recv().unwrap()[0],
        server_packets::opcodes::STATUS_UPDATE
    );
    assert!(
        is_ex(&rx.try_recv().unwrap(), 0xE6),
        "ExAbnormalStatusUpdateFromTarget"
    );
    assert_eq!(
        rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
    assert!(rx.try_recv().is_err());

    // Second click within INTERACTION_DISTANCE: `NpcClick` turns the NPC to
    // the player (`MoveToPawn`), then the dialog opens (the html file itself
    // is absent in the synthetic world, so the "text is missing" stub is
    // served — the packet flow is what's under test).
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    assert_eq!(
        rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_PAWN
    );
    assert_eq!(
        rx.try_recv().unwrap()[0],
        server_packets::opcodes::NPC_HTML_MESSAGE
    );
    assert_eq!(
        rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
    assert!(rx.try_recv().is_err());
}

/// With `AltGameViewNpc` on, a shift-click (`Action`, action_id 1) on an NPC
/// opens the `NpcViewMod` info window instead of interacting — Java `Action`
/// case 1 → `Npc.onActionShift` → `NpcActionShift`'s `ALT_GAME_VIEWNPC`
/// branch, which sets the target first, then sends the html.
#[test]
fn shift_click_npc_opens_view_window_when_alt_game_view_npc() {
    let (mut world, ..) = test_world();
    world.cfg.npc.alt_game_view_npc = true;
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    handle_action(&mut world, 1, &action_body(NPC_OID, 1));

    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(NPC_OID),
        "target set like NpcActionShift"
    );
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::MY_TARGET_SELECTED),
        "target selected"
    );
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE),
        "info window opened"
    );
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "the info window must not start an attack/interact"
    );
}

/// The info pages print the NPC's own elements: the template's attack
/// attribute and its six defence values.
#[test]
fn the_npc_info_pages_read_the_templates_elements() {
    use data::model::stats::Element;
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let mut t = world.data.npc_data.get(30001).unwrap().clone();
    t.base_attack_element = Some((Element::Wind, 120));
    t.base_element_res = [10, 20, 30, 40, 50, 60];
    world.data.npc_data.insert_for_test(t);

    assert_eq!(
        crate::game_loop::skills::effects::damage::element_readout(&world, NPC_OID),
        ("WIND", 120, [10, 20, 30, 40, 50, 60])
    );
}

/// `<mpReward value="20" type="PER" ticks="10">`: the killer gains a fifth
/// of their max MP, a tenth of it each effect tick.
#[test]
fn a_monsters_death_drips_its_mp_reward_to_the_killer() {
    use data::model::components::stats::Vitals;
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut t = world.data.npc_data.get(20001).unwrap().clone();
    t.mp_reward = Some(data::npc_data::MpReward {
        value: 20,
        percent: true,
        ticks: 10,
        party: false,
    });
    world.data.npc_data.insert_for_test(t);
    let max_mp = {
        let v = world.objects.get_component_mut::<Vitals>(&3001).unwrap();
        v.max_mp = 1000;
        v.cur_mp = 0.0;
        f64::from(v.max_mp)
    };
    let mp = |world: &World| world.objects.get_component::<Vitals>(&3001).unwrap().cur_mp;

    crate::game_loop::npc::mp_reward::on_npc_death(&mut world, NPC_OID, 3001);
    assert_eq!(mp(&world), 0.0, "nothing at once");

    let period = data::model::ticks::ms_to_ticks(world.cfg.character.effect_tick_ratio_ms);
    advance_ticks(&mut world, period);
    assert!((mp(&world) - max_mp * 0.02).abs() < 1e-6, "one tick: 2%");
    advance_ticks(&mut world, period * 20);
    assert!(
        (mp(&world) - max_mp * 0.2).abs() < 1e-6,
        "all ten: 20%, then it stops"
    );
}

/// `<mpReward value type ticks affects/>`: `PER` is a percentage, anything
/// else flat, and `PARTY` shares it.
#[test]
fn an_mp_reward_is_read_from_its_tag() {
    use data::npc_data::{MpReward, NPCS_DIR, NpcData};
    let data = crate::game_loop::tests::effect_scope_tests::with_datapack_file(
        "mp_reward",
        NPCS_DIR,
        r#"<list>
            <npc id="90401" level="5" type="Monster" name="Shared">
                <mpReward value="20" type="PER" ticks="10" affects="PARTY" />
            </npc>
            <npc id="90402" level="5" type="Monster" name="Alone">
                <mpReward value="35" type="DIFF" ticks="4" affects="SOLO" />
            </npc>
            <npc id="90403" level="5" type="Monster" name="None" />
        </list>"#,
        NpcData::load_from,
    );
    let reward = |id: i32| data.get(id).expect("npc").mp_reward;
    assert_eq!(
        reward(90401),
        Some(MpReward {
            value: 20,
            percent: true,
            ticks: 10,
            party: true,
        })
    );
    assert_eq!(
        reward(90402),
        Some(MpReward {
            value: 35,
            percent: false,
            ticks: 4,
            party: false,
        })
    );
    assert_eq!(reward(90403), None);
}

/// Without `AltGameViewNpc` (the default), a shift-click on an NPC is just a
/// plain select (Java `onAction(player, false)`) — no info window.
#[test]
fn shift_click_npc_without_alt_game_view_npc_only_selects() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    handle_action(&mut world, 1, &action_body(NPC_OID, 1));

    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(NPC_OID)
    );
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE),
        "no info window without the config flag"
    );
}

/// A **GM**'s shift-click opens the admin `npcinfo.htm` window, not the player
/// view and not a plain select: Java `Action` case 1 sends every GM to
/// `Npc.onActionShift` → `NpcActionShift`'s `isGM()` branch, which is checked
/// *before* `ALT_GAME_VIEWNPC` — so the config is irrelevant here (it is left
/// at its default off to prove that).
#[test]
fn gm_shift_click_npc_opens_admin_npc_info_window() {
    let (mut world, ..) = admin_world();
    // The real npcinfo.htm, so the placeholder substitution is under test too.
    world.data.root = data::DIST_GAME.to_string();
    assert!(!world.cfg.npc.alt_game_view_npc, "GM path needs no config");
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let mut rx = ingame_player_access(&mut world, 1, 3001, 70);

    handle_action(&mut world, 1, &action_body(NPC_OID, 1));

    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(NPC_OID),
        "NpcActionShift sets the target before sending the html"
    );
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "the admin window must not start an attack/interact"
    );
    let pkts = drain(&mut rx);
    let html = pkts
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("admin npc info window");
    assert!(
        html.contains("<title>NPC Info</title>"),
        "npcinfo.htm served"
    );
    assert!(
        html.contains(&format!("bypass admin_show_quests {}", 30001)),
        "template id substituted into the Quests button"
    );
    assert!(html.contains(&NPC_OID.to_string()), "object id substituted");
    // Every `%token%` is substituted — a leftover would show raw in the client.
    // (`width="100%"` is a literal in the file, hence the "% followed by a
    // letter" shape rather than a bare '%' scan.)
    let leftover: Vec<&str> = html
        .match_indices('%')
        .filter(|(i, _)| html[i + 1..].starts_with(|c: char| c.is_ascii_alphabetic()))
        .map(|(i, _)| &html[i..(i + 20).min(html.len())])
        .collect();
    assert!(
        leftover.is_empty(),
        "unsubstituted placeholders: {leftover:?}"
    );
}

/// `%spawnfile%` names the XML the NPC was placed from — Java prints
/// `SpawnTemplate.getFile()` relative to `data/spawns/`, which is how a GM
/// finds the line to edit. An NPC with no spawn line behind it (minions,
/// `//spawn`, quest spawns) keeps Java's red `--`.
#[test]
fn gm_npc_info_names_the_spawn_file() {
    use data::spawn_data::{NpcSpawnDef, SpawnGroup, SpawnTemplate};

    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    // Index 0 is the `spawn_ref` sentinel a runtime spawn carries, so the line
    // under test has to sit past it for the "unreferenced" half to mean
    // anything — an unrelated template holds that slot.
    world.data.spawn_data.spawns.push(SpawnTemplate {
        file: "Other/Filler.xml".to_string(),
        name: None,
        ai: None,
        parameters: Default::default(),
        territories: Vec::new(),
        banned_territories: Vec::new(),
        groups: Vec::new(),
    });
    let template_idx = world.data.spawn_data.spawns.len();
    world.data.spawn_data.spawns.push(SpawnTemplate {
        file: "Giran/Giran.xml".to_string(),
        name: Some("Giran".to_string()),
        ai: None,
        parameters: Default::default(),
        territories: Vec::new(),
        banned_territories: Vec::new(),
        groups: vec![SpawnGroup {
            name: Some("dayTime".to_string()),
            spawn_by_default: true,
            territories: Vec::new(),
            banned_territories: Vec::new(),
            npcs: vec![NpcSpawnDef {
                npc_id: 30001,
                count: 1,
                loc: None,
                respawn_secs: 60,
                respawn_random_secs: 0,
                chase_range: 0,
                db_save: false,
                locations: Vec::new(),
                minions: Vec::new(),
                parameters: Default::default(),
            }],
        }],
    });
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let mut rx = ingame_player_access(&mut world, 1, 3001, 70);

    // A runtime spawn (the default `(0, 0, 0)` reference) shows the placeholder.
    handle_action(&mut world, 1, &action_body(NPC_OID, 1));
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("admin npc info window");
    assert!(
        !html.contains("Giran/Giran.xml"),
        "an unreferenced npc must not borrow another line's file"
    );

    // Point the NPC at the spawn line above: now the file, name and group all
    // resolve off that template.
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&NPC_OID)
        .unwrap()
        .spawn_ref = (template_idx, 0, 0);
    handle_action(&mut world, 1, &action_body(NPC_OID, 1));
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("admin npc info window");
    assert!(
        html.contains("Giran/Giran.xml"),
        "spawn file path shown in the GM window"
    );
    assert!(html.contains("dayTime"), "spawn group still resolves");
}

/// A non-GM never reaches the admin window even with `AltGameViewNpc` on —
/// Java's `NpcActionShift` gates it on `isGM()` and falls through to the
/// player-facing `NpcViewMod` view.
#[test]
fn non_gm_shift_click_gets_player_view_not_admin_window() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    world.cfg.npc.alt_game_view_npc = true;
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let mut rx = ingame_player_access(&mut world, 1, 3001, 0);

    handle_action(&mut world, 1, &action_body(NPC_OID, 1));

    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("player info window");
    assert!(
        !html.contains("<title>NPC Info</title>"),
        "admin window is GM-only"
    );
}

/// The admin window's `Skills` button (`bypass NpcViewMod skills <objId>`) —
/// Java `sendNpcSkillView`: one icon/name/id/level row per template skill,
/// through `Skills.htm`. The verb was unrouted, so the button did nothing.
#[test]
fn npc_view_skills_page_lists_the_npcs_skills() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    world.data.skill_data.insert_for_test(Skill {
        id: 4045,
        level: 1,
        name: "Resist Shock".into(),
        icon: "icon.skill4045".into(),
        ..Default::default()
    });
    let mut t = data::npc_data::default_template(30001);
    t.name = "Test Mob".into();
    t.type_name = "Monster".into();
    t.skill_list = vec![(4045, 1), (9999, 7)]; // the second id has no template
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let mut rx = ingame_player_access(&mut world, 1, 3001, 70);

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("NpcViewMod skills {NPC_OID}")),
    );

    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("skill view sent");
    assert!(html.contains("NPC Skill List"), "Skills.htm served");
    assert!(html.contains("Test Mob"), "%npc_name% substituted");
    assert!(
        html.contains("icon.skill4045") && html.contains("Resist Shock"),
        "the skill's real icon and name are rendered, got: {html}"
    );
    assert!(
        !html.contains("9999"),
        "an id with no skill template is skipped, like Java's null addSkill"
    );
}

/// The admin window's `AggroList` button (`bypass NpcViewMod aggrolist
/// <objId>`) — Java `sendAggroListView`: attacker name / hate / damage per
/// aggro entry. Also unrouted before.
#[test]
fn npc_view_aggro_page_lists_hate_and_damage() {
    use model::npc::{AggroInfo, AggroList};

    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let mut rx = ingame_player_access(&mut world, 1, 3001, 70);
    let mut list = AggroList::default();
    list.0.insert(
        3001,
        AggroInfo {
            hate: 123.0,
            damage: 456.0,
        },
    );
    // A stale attacker id (logged out / despawned) is Java's "NULL" row.
    list.0.insert(
        999_999,
        AggroInfo {
            hate: 7.0,
            damage: 0.0,
        },
    );
    world.objects.add_components(&NPC_OID, list);

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("NpcViewMod aggrolist {NPC_OID}")),
    );

    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("aggro view sent");
    assert!(html.contains("NPC Aggro List"), "AggroList.htm served");
    assert!(html.contains("P3001"), "the attacking player is named");
    assert!(
        html.contains("123") && html.contains("456"),
        "hate + damage"
    );
    assert!(html.contains("NULL"), "a vanished attacker renders as NULL");
    // The Refresh button re-issues the bypass against the object id.
    assert!(
        html.contains(&format!("NpcViewMod aggrolist {NPC_OID}")),
        "%objid% is the object id, not the template id"
    );
}

/// `view`/`skills`/`aggrolist` take an **optional** object id and fall back to
/// the player's current target (Java's shared `st.hasMoreElements()` prologue);
/// only `dropList` demands its arguments.
#[test]
fn npc_view_verbs_fall_back_to_the_current_target() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let mut rx = ingame_player_access(&mut world, 1, 3001, 70);
    handle_action(&mut world, 1, &action_body(NPC_OID, 0)); // select it
    drain(&mut rx);

    handle_request_bypass_to_server(&mut world, 1, &bypass_body("NpcViewMod skills"));

    assert!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| decode_npc_html(p))
            .any(|h| h.contains("NPC Skill List")),
        "the argument-less form uses the current target"
    );
}

/// The drop page is a **community-board** html (Java `Util.sendCBHtml`), each
/// row carrying the item's own icon and a `DecimalFormat("0.00##")` chance.
/// All three were wrong: it went out as an `NpcHtmlMessage`, every row used
/// the question-mark placeholder icon, and chances were truncated to two
/// decimals (so a 0.0123% drop read "0.01").
#[test]
fn npc_view_drop_page_uses_board_channel_real_icons_and_java_chance_format() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    world.cfg.rates.death_drop_chance_multiplier = 1.0;
    world.cfg.rates.death_drop_amount_multiplier = 1.0;
    world.data.item_data = crate::game_loop::tests::effect_scope_tests::with_datapack_file(
        "drop_page_icons",
        data::item_data::ITEMS_DIR,
        r#"<list>
            <item id="90501" type="EtcItem" name="Trinket"><set name="icon" val="icon.test_trinket" /></item>
            <item id="90502" type="EtcItem" name="Bauble"><set name="icon" val="icon.test_bauble" /></item>
        </list>"#,
        data::ItemData::load_from,
    )
    .into();
    let mut t = data::npc_data::default_template(30001);
    t.name = "Test Mob".into();
    t.type_name = "Monster".into();
    t.drop_list_death = vec![
        data::npc_data::DropHolder {
            item_id: 90501,
            min: 1,
            max: 1,
            chance: 0.0123,
            lucky: false,
        },
        data::npc_data::DropHolder {
            item_id: 90502,
            min: 10,
            max: 20,
            chance: 1.5,
            lucky: false,
        },
    ];
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let mut rx = ingame_player_access(&mut world, 1, 3001, 70);

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("NpcViewMod dropList DROP {NPC_OID}")),
    );

    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().all(|p| decode_npc_html(p).is_none()),
        "the drop list must not go out as an NPC dialog"
    );
    let board: Vec<_> = pkts
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SHOW_BOARD)
        .collect();
    assert_eq!(board.len(), 3, "sendCBHtml sends three ShowBoard chunks");
    let html = {
        let mut r = commons::network::PacketReader::new(&board[0][2..]);
        for _ in 0..8 {
            r.read_string().unwrap();
        }
        r.read_string().unwrap()
    };
    assert!(html.contains("Test Mob"), "%name% substituted");
    assert!(
        html.contains("icon.test_trinket") && html.contains("icon.test_bauble"),
        "each item's own icon is used, got: {html}"
    );
    assert!(
        html.contains("0.0123%"),
        "4-decimal chance kept (0.00## ), got: {html}"
    );
    assert!(
        html.contains("1.50%"),
        "trailing zeros trimmed only to 2 decimals, got: {html}"
    );
}

/// `Action` on a talkable NPC outside `INTERACTION_DISTANCE`: the second
/// click can't open the dialog immediately (`Npc.canInteract` fails), so the
/// player walks in first (`AI_INTENTION_INTERACT` / `Interact` intent) —
/// `MoveToPawn` goes out, then once movement ticks close the distance the
/// chat window opens on its own, with no further client click.
#[test]
fn action_on_far_npc_walks_in_then_opens_chat_window() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 2000, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Speeds>(&3001)
        .unwrap()
        .run_spd = 100.0;

    // First click: select (far away, selection itself isn't range-gated).
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    drain(&mut rx);

    // Second click: too far to talk (2000 > INTERACTION_DISTANCE=250) — walks
    // in instead of doing nothing.
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    let packets = drain(&mut rx);
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MOVE_TO_PAWN),
        "out-of-range talk click must start walking toward the NPC"
    );
    assert!(
        !packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE),
        "no dialog yet — still far away"
    );
    assert!(matches!(
        world.objects.get_component::<Intent>(&3001).copied(),
        Some(Intent(model::PlayerIntent::Interact { target_object_id })) if target_object_id == NPC_OID
    ));

    // Run the movement + combat-tick systems until the player arrives and
    // re-triggers the interact click on its own (Java: `EVT_ARRIVED` →
    // `thinkInteract` → `doInteract` re-dispatching `onAction`).
    advance_world(&mut world, 400);
    let packets = drain(&mut rx);
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE),
        "chat window must open once the walk-in arrives"
    );
    assert!(
        world.objects.get_component::<Intent>(&3001).is_none(),
        "interact intent consumed on arrival"
    );
}

/// Bypass plumbing (G11): `npc_<oid>_<verb>` parses, range-checks, and always
/// terminates with `ActionFailed`; malformed/empty/unknown commands drop
/// without a reply (and without a panic); clicking an NPC records it as
/// `LastFolkNpc`, which bare `Quest …` bypasses resolve through.
#[test]
fn bypass_routes_npc_commands_and_tracks_last_folk_npc() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    // Clicking the NPC records it as the last folk NPC (`NpcAction.action`).
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    assert_eq!(
        world.objects.get_component::<LastFolkNpc>(&3001),
        Some(&LastFolkNpc(NPC_OID)),
        "NPC click must set LastFolkNpc"
    );
    drain(&mut rx);

    // `npc_`-prefixed command on an in-range NPC whose verb has no handler
    // (log-drop): the `ActionFailed` terminator still arrives — Java sends it
    // from the `npc_` branch regardless of the outcome.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_NoSuchVerb")),
    );
    assert_eq!(
        rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
    assert!(rx.try_recv().is_err());

    // A handled verb answers before that terminator: `Chat 0` sends the NPC's
    // dialog page (here the "text is missing" stub — this world has no html
    // root), then `showChatWindow`'s own `ActionFailed`, then the bypass's.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Chat 0")),
    );
    assert_eq!(
        rx.try_recv().unwrap()[0],
        server_packets::opcodes::NPC_HTML_MESSAGE
    );
    for _ in 0..2 {
        assert_eq!(
            rx.try_recv().unwrap()[0],
            server_packets::opcodes::ACTION_FAIL
        );
    }
    assert!(rx.try_recv().is_err());

    // Malformed `npc_` forms never act but still terminate: missing command
    // tail, non-numeric id, unknown object id.
    for cmd in ["npc_12345", "npc_x_y", "npc_999_Chat 0"] {
        handle_request_bypass_to_server(&mut world, 1, &bypass_body(cmd));
        assert_eq!(
            rx.try_recv().unwrap()[0],
            server_packets::opcodes::ACTION_FAIL,
            "for {cmd}"
        );
        assert!(rx.try_recv().is_err(), "for {cmd}");
    }

    // Empty and unknown bare commands drop silently (deviation: Java
    // disconnects on empty; unhandled prefixes only log there too).
    handle_request_bypass_to_server(&mut world, 1, &bypass_body(""));
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("no_such_command"));
    assert!(rx.try_recv().is_err());

    // Bare `Quest` with no LastFolkNpc (fresh player who never clicked an
    // NPC): dropped, no packets, no panic.
    let mut rx2 = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    handle_request_bypass_to_server(&mut world, 2, &bypass_body("Script"));
    assert!(rx2.try_recv().is_err());
}

/// `bypasshandlers/ChatLink` end to end against the real datapack: talking to
/// A `Merchant` shows `merchant/<id>.htm`, and a `Chat N` button of it walks
/// to `merchant/<id>-<N>.htm`. Before the `Chat` verb was handled, that button
/// silently dropped and the page with the `Buy` buttons was unreachable.
#[test]
fn chat_bypass_walks_merchant_dialog_pages() {
    let (mut world, ..) = test_world();
    let root = std::env::temp_dir().join(format!("l2r_merchant_pages_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let pages = root.join("data/html/merchant");
    std::fs::create_dir_all(&pages).unwrap();
    for (file, body) in [
        (
            "81020.htm",
            r#"Landing<br><a action="bypass -h npc_%objectId%_Chat 2">Trade</a>"#,
        ),
        ("81020-1.htm", "First page"),
        (
            "81020-2.htm",
            r#"Second page<br><a action="bypass -h npc_%objectId%_Buy 8102001">Buy</a>"#,
        ),
    ] {
        std::fs::write(
            pages.join(file),
            format!("<html><body>{body}</body></html>"),
        )
        .unwrap();
    }
    world.data.root = format!("{}/", root.display());
    add_test_npc(&mut world, NPC_OID, 81020, "Merchant", 70, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    // Landing page (`Npc.showChatWindow(player, 0)`), via the NPC click.
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    let landing = drain(&mut rx).iter().find_map(|p| decode_npc_html(p));
    // The trade button: the page it names.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Chat 2")),
    );
    let page = drain(&mut rx).iter().find_map(|p| decode_npc_html(p));
    let _ = std::fs::remove_dir_all(&root);

    let landing = landing.expect("landing page");
    assert!(landing.contains("Landing"), "{landing}");
    assert!(
        landing.contains(&format!("npc_{NPC_OID}_Chat 2")),
        "trade button carries the objectId: {landing}"
    );
    let page = page.expect("page 2");
    assert!(page.contains("Second page"), "{page}");
    assert!(
        page.contains(&format!("npc_{NPC_OID}_Buy 8102001")),
        "buy button carries the objectId: {page}"
    );
}

/// Walking across a region boundary out of / back into an observer's 3×3
/// block sends `DeleteObject` / `CharInfo` (Java `World.switchRegion`), and a
/// newly visible mover is introduced mid-move (`describeStateToPlayer` →
/// `MoveToLocation`).
#[test]
fn region_crossing_exchanges_delete_object_and_char_info() {
    let (mut world, ..) = test_world();
    let mut mover_rx = ingame_player(&mut world, 1, 6201, 0, 0, 0);
    let mut watcher_rx = ingame_player(&mut world, 2, 6202, 3000, 0, 0); // region (1,0)
    world
        .objects
        .get_component_mut::<Speeds>(&6201)
        .unwrap()
        .run_spd = 500.0;
    world
        .objects
        .get_component_mut::<TargetRef>(&6202)
        .unwrap()
        .0 = Some(6201);

    // Walk west: region 0 → -1 → -2; (−1,0) is no longer adjacent to (1,0).
    handle_move_to_location(&mut world, 1, &move_body((-2500, 0, 0), (0, 0, 0), 1));
    assert_eq!(
        mover_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );
    assert_eq!(
        watcher_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );
    for _ in 0..100 {
        world.tick += 1;
        visibility::movement_tick(&mut world);
    }
    assert!(
        !world.objects.has_component::<Movement>(&6201),
        "move must have finished"
    );

    // The first movement tick also fires the watcher's initial zone
    // revalidate (ExSetCompassZoneCode) — unrelated to visibility, drop it.
    let to_watcher: Vec<_> = drain(&mut watcher_rx)
        .into_iter()
        .filter(|p| p[0] != server_packets::opcodes::EX)
        .collect();
    assert_eq!(
        to_watcher.len(),
        2,
        "TargetUnselected then DeleteObject after the move; got opcodes {:02x?}",
        to_watcher.iter().map(|p| p[0]).collect::<Vec<_>>()
    );
    assert_eq!(
        to_watcher[0][0],
        server_packets::opcodes::TARGET_UNSELECTED,
        "ring released before the delete"
    );
    assert_eq!(delete_object_id(&to_watcher[1]), 6201);
    // The arrival `MoveToLocation` (`updatePosition`, after the region
    // change) follows the delete.
    let to_mover: Vec<_> = drain(&mut mover_rx)
        .into_iter()
        .filter(|p| p[0] != server_packets::opcodes::EX)
        .collect();
    let (arrival, rest) = to_mover.split_last().unwrap();
    assert_eq!(arrival[0], server_packets::opcodes::MOVE_TO_LOCATION);
    assert_eq!(delete_object_id(rest.last().unwrap()), 6202);
    assert_eq!(
        world.objects.get_component::<TargetRef>(&6202).unwrap().0,
        None,
        "dangling target dropped"
    );

    // Walk back east: crossing into region 0 re-enters the watcher's block —
    // CharInfo, then the in-flight move (describeStateToPlayer).
    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (-2500, 0, 0), 1));
    assert_eq!(
        mover_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );
    for _ in 0..100 {
        world.tick += 1;
        visibility::movement_tick(&mut world);
    }
    // CharInfo, its paired RelationChanged (Java `sendInfo`), the in-flight
    // move, then the arrival `MoveToLocation`.
    let to_watcher = drain(&mut watcher_rx);
    assert_eq!(to_watcher.len(), 4);
    assert_eq!(char_info_object_id(&to_watcher[0]), 6201);
    assert_eq!(to_watcher[1][0], server_packets::opcodes::RELATION_CHANGED);
    assert_eq!(to_watcher[2][0], server_packets::opcodes::MOVE_TO_LOCATION);
    assert_eq!(to_watcher[3][0], server_packets::opcodes::MOVE_TO_LOCATION);
    let to_mover = drain(&mut mover_rx);
    assert_eq!(
        to_mover.len(),
        3,
        "watcher isn't moving → CharInfo + RelationChanged, then the mover's own arrival"
    );
    assert_eq!(to_mover[2][0], server_packets::opcodes::MOVE_TO_LOCATION);
    assert_eq!(char_info_object_id(&to_mover[0]), 6202);
    assert_eq!(to_mover[1][0], server_packets::opcodes::RELATION_CHANGED);
}

/// A shift-click is not an attack. `Action` case 1 sends a plain player to
/// `obj.onAction(player, false)` — `NpcAction` with **interact false**, which
/// selects an unselected NPC and skips the whole `else if (interact)` arm where
/// attacking and talking live. On an *already selected* monster that leaves
/// nothing to do at all, so only the handler's trailing `ActionFailed` comes
/// back. (There is no melee `dontMove` in Java to refuse with, either.)
#[test]
fn shift_click_via_action_packet_is_not_an_attack_at_all() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 34;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 200, 0, 0, 5000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);

    // Select the far monster (plain click just targets it).
    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    drain(&mut a_rx);

    // Shift-click it (Action, action_id = 1): swallowed whole.
    handle_action(&mut world, 1, &action_body(npc_oid, 1));
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "onActionShift never sets an attack intention"
    );
    assert!(
        !world.objects.has_component::<Movement>(&3001),
        "and never walks"
    );
    let packets = drain(&mut a_rx);
    assert!(
        !packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE),
        "no system message either — there is no refusal to report, the click \
         simply does not reach the attack handler"
    );
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "just the handler's trailing ActionFailed"
    );

    // A plain click on the already-selected target does engage and chase.
    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    assert!(
        matches!(
            world.objects.get_component::<Intent>(&3001),
            Some(Intent(model::PlayerIntent::Attack { .. }))
        ),
        "a non-shift click engages (and will chase)"
    );
}

/// `EnableRandomEnchantEffect` (True on this dist): every NPC instance rolls
/// its own visual weapon-enchant level in Java's `Rnd.get(4, 21)` range at
/// spawn, so mobs' blades glow. With the config off the template's
/// `<equipment weaponEnchant>` shows instead. Java `Npc` ctor:
/// `_currentEnchant = Config.ENABLE_RANDOM_ENCHANT_EFFECT ? Rnd.get(4, 21)
/// : getTemplate().getWeaponEnchant()`.
#[test]
fn npc_weapon_glow_rolls_per_instance_when_enabled() {
    const GLOWY: i32 = 20001;
    let (mut world, _db, _l) = combat_test_world();
    {
        let mut t = data::npc_data::default_template(GLOWY);
        t.type_name = "Monster".into();
        t.rhand = 2; // a weapon to glow on
        t.weapon_enchant = 3;
        world.data.npc_data.insert_for_test(t);
    }

    // Config off → the template value, verbatim.
    world.cfg.npc.enable_random_enchant_effect = false;
    let plain =
        game_loop::npc::spawn::spawn_npc_at(&mut world, GLOWY, 0, 0, 0, 0).expect("spawned");
    assert_eq!(
        world
            .objects
            .get_component::<model::npc::Npc>(&plain)
            .unwrap()
            .enchant_effect,
        3,
        "config off falls back to <equipment weaponEnchant>"
    );

    // Config on → a per-instance roll inside Java's inclusive 4..=21.
    world.cfg.npc.enable_random_enchant_effect = true;
    let mut seen = rustc_hash::FxHashSet::default();
    for _ in 0..60 {
        let oid =
            game_loop::npc::spawn::spawn_npc_at(&mut world, GLOWY, 0, 0, 0, 0).expect("spawned");
        let e = world
            .objects
            .get_component::<model::npc::Npc>(&oid)
            .unwrap()
            .enchant_effect;
        assert!(
            (4..=21).contains(&e),
            "roll {e} outside Java's Rnd.get(4, 21)"
        );
        seen.insert(e);
    }
    // Rolled per instance, not once per template: 60 draws over 18 values
    // practically never collapse to one (p < 18 * (1/18)^59).
    assert!(seen.len() > 1, "each instance rolls its own glow");
}

pub(super) fn spawn_line_template(
    def: data::spawn_data::NpcSpawnDef,
) -> data::spawn_data::SpawnTemplate {
    data::spawn_data::SpawnTemplate {
        file: "test/lines.xml".to_string(),
        name: None,
        ai: None,
        parameters: Default::default(),
        territories: Vec::new(),
        banned_territories: Vec::new(),
        groups: vec![data::spawn_data::SpawnGroup {
            name: None,
            spawn_by_default: true,
            territories: Vec::new(),
            banned_territories: Vec::new(),
            npcs: vec![def],
        }],
    }
}

pub(super) fn spawn_line(npc_id: i32) -> data::spawn_data::NpcSpawnDef {
    data::spawn_data::NpcSpawnDef {
        npc_id,
        count: 1,
        loc: None,
        respawn_secs: 60,
        respawn_random_secs: 0,
        chase_range: 0,
        db_save: false,
        locations: Vec::new(),
        minions: Vec::new(),
        parameters: Default::default(),
    }
}

/// `<locations>` (`NpcSpawnTemplate.getSpawnLocation`): a point is picked by
/// cumulative chance, so a 0% point is passed over and the 100% one taken.
#[test]
fn a_chance_location_line_spawns_where_its_roll_lands() {
    use data::spawn_data::{ChanceLoc, FixedLoc};
    let (mut world, ..) = admin_world();
    register_npc_kind(&mut world, 90301, "Folk");
    let at = |x: i32, chance: f64| ChanceLoc {
        loc: FixedLoc {
            x,
            y: 0,
            z: 0,
            heading: 0,
        },
        chance,
    };
    let mut def = spawn_line(90301);
    def.locations = vec![at(100, 0.0), at(2000, 100.0)];
    world.data.spawn_data.spawns.push(spawn_line_template(def));
    let idx = world.data.spawn_data.spawns.len() - 1;
    for _ in 0..5 {
        let oid = game_loop::npc::spawn::spawn_one(&mut world, idx, 0, 0).expect("spawned");
        let pos = world.objects.get_component::<Position>(&oid).unwrap();
        assert_eq!(pos.x, 2000);
    }
}

/// `<banned_territory>`: a territory spawn re-rolls points that land inside a
/// banned area. The square's west half is banned, so every spawn lands east.
#[test]
fn a_territory_spawn_avoids_its_banned_territory() {
    use data::spawn_data::{Territory, ZoneForm};
    let (mut world, ..) = admin_world();
    register_npc_kind(&mut world, 90302, "Folk");
    let square = |x1: i32, x2: i32| Territory {
        form: ZoneForm::Cuboid {
            x1,
            x2,
            y1: 0,
            y2: 1000,
        },
        min_z: -20000,
        max_z: 20000,
    };
    let mut t = spawn_line_template(spawn_line(90302));
    t.groups[0].territories = vec![square(0, 1000)];
    t.groups[0].banned_territories = vec![square(0, 500)];
    world.data.spawn_data.spawns.push(t);
    let idx = world.data.spawn_data.spawns.len() - 1;
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    for _ in 0..20 {
        let oid = game_loop::npc::spawn::spawn_one(&mut world, idx, 0, 0).expect("spawned");
        let pos = world.objects.get_component::<Position>(&oid).unwrap();
        // `Rectangle.contains`: the banned square's far edge (x = 500) is
        // outside it, so 500 itself is a legal point (the old `> 500` failed
        // about one run in fifty, on CI once).
        assert!(
            pos.x >= 500,
            "spawned inside the banned half at x={}",
            pos.x
        );
    }
}

/// Goblins have 127.x HP: spawned with the fraction, one stood "above" its whole
/// maximum, and `NpcInfo` left its HP out.
#[test]
fn an_npc_spawns_at_its_whole_maximum() {
    let (mut world, ..) = test_world();
    let mut t = data::npc_data::default_template(90303);
    t.type_name = "Monster".into();
    (t.base_hp_max, t.base_mp_max) = (127.6, 40.6);
    // No CON or MEN: the maximums are the template's own.
    (t.base_con, t.base_men) = (0, 0);
    world.data.npc_data.insert_for_test(t);
    let mob = game_loop::npc::spawn::spawn_npc_at(&mut world, 90303, 0, 0, 0, 0).expect("spawned");
    let v = world.objects.get_component::<Vitals>(&mob).unwrap();
    assert_eq!((v.max_hp, v.max_mp), (127, 40));
    assert_eq!((v.cur_hp, v.cur_mp), (127.0, 40.0));
}

// ---------------------------------------------------------------------------
// Round 8: the NPC side of the stat finalizers
// ---------------------------------------------------------------------------

/// One stat modifier as a skill effect would carry it.
fn npc_stat_mod(
    stat: data::model::stats::Stat,
    mode: data::model::stats::StatModifierType,
    amount: f64,
) -> data::model::skill::effects::StatModifierEffect {
    data::model::skill::effects::StatModifierEffect {
        stat,
        mode,
        amount,
        armor_condition: 0,
        weapon_condition: 0,
        qualifier: None,
        two_handed: false,
        hp_percent: 0,
    }
}

/// Round 8: the NPC finalizers Java runs and the port skipped or rounded.
/// A level-85 template with DEX 21, WIT 20 (the test world's stat bonus is
/// 1.0 everywhere):
/// - `PAccuracyFinalizer`: `sqrt(21)·5 + 85 + (85−69) + 1 + 2` = 126.91 →
///   `(int)` 126 (the port rounded to 127);
/// - `PEvasionRateFinalizer` (NPC): `sqrt(21)·5 + 85 + (16 + 2)` = 125.91 → 125;
/// - `MAccuracyFinalizer`: `sqrt(20)·3 + 85·2` = 183.42 → 183 (was 0);
/// - `MEvasionRateFinalizer` (NPC): 183.42 + 18 = 201.42 → 201 (was 0);
/// - `MCritRateFinalizer`: the template's 5 × 1 × 10 = 50 per mille (was 0).
#[test]
fn npc_finalizers_fill_the_magic_stats_and_truncate() {
    let (world, ..) = cast_test_world();
    let mut t = data::npc_data::default_template(90_801);
    t.type_name = "Monster".into();
    t.level = 85;
    t.base_dex = 21;
    t.base_wit = 20;
    let (cs, ..) = model::npc_stats::npc_finalized_stats(
        &world.data,
        &t,
        &data::model::components::skills::Buffs::default(),
        model::npc_stats::NpcStatMods::default(),
    );
    assert_eq!(cs.accuracy, 126);
    assert_eq!(cs.evasion, 125);
    assert_eq!(cs.magic_accuracy, 183);
    assert_eq!(cs.magic_evasion, 201);
    assert!((cs.m_crit_hit - 50.0).abs() < 1e-9, "{}", cs.m_crit_hit);
}

/// Round 8: buffs reach the NPC's magic stats and attack range, and the
/// defence floor is the raw template value × 0.2.
///
/// `PDefenseFinalizer` on a level-85 mob with `<defence physical=100>`:
/// `100 × 1.74` = 174, a −90 % debuff floors its mul at 0.5 → 87, −80 flat →
/// 7, and the floor is `getBaseValue(PHYSICAL_DEFENCE) × 0.2` = **20** — not
/// a fifth of the level-scaled 174 (34.8), which the port used.
/// `MCritRateFinalizer`: 50 × (1 + 100 %) = 100. `PRangeFinalizer`: 40 + 100.
/// `MEvasionRateFinalizer`: 201.42 − 50 = 151.42 → 151.
#[test]
fn npc_buffs_reach_magic_stats_range_and_the_raw_defence_floor() {
    use data::model::stats::{
        Stat,
        StatModifierType::{Diff, Per},
    };
    let (world, ..) = cast_test_world();
    let mut t = data::npc_data::default_template(90_802);
    t.type_name = "Monster".into();
    t.level = 85;
    t.base_wit = 20;
    t.base_p_def = 100.0;
    let buffs = data::model::components::skills::Buffs(vec![
        data::model::skill::active_buff::ActiveBuff::passive_pump(
            1,
            1,
            vec![
                npc_stat_mod(Stat::PhysicalDefence, Per, -90.0),
                npc_stat_mod(Stat::PhysicalDefence, Diff, -80.0),
                npc_stat_mod(Stat::MagicCriticalRate, Per, 100.0),
                npc_stat_mod(Stat::PhysicalAttackRange, Diff, 100.0),
                npc_stat_mod(Stat::MagicEvasionRate, Diff, -50.0),
            ],
        ),
    ]);
    let (cs, ..) = model::npc_stats::npc_finalized_stats(
        &world.data,
        &t,
        &buffs,
        model::npc_stats::NpcStatMods::default(),
    );
    assert!((cs.p_def - 20.0).abs() < 1e-9, "p_def {}", cs.p_def);
    assert!(
        (cs.m_crit_hit - 100.0).abs() < 1e-9,
        "m_crit {}",
        cs.m_crit_hit
    );
    assert_eq!(cs.atk_range, 140);
    assert_eq!(cs.magic_evasion, 151);
}

/// Round 8: a template with `<defence shield=148 shieldRate=20>` blocks only
/// while its left hand holds a shield; before, every NPC's shield stats were
/// zero. With the test world's CON bonus of 1 the rate stays 20.
#[test]
fn an_npc_with_a_shield_in_hand_has_its_template_shield_stats() {
    use data::item_data::kinds::{ArmorType, ItemKind};
    let (mut world, ..) = cast_test_world();
    let shield_id = 90_813;
    let sigil_id = 90_814;
    for id in [shield_id, sigil_id] {
        world
            .data
            .item_data
            .insert_for_test(data::item_data::template::ItemTemplate {
                item_id: id,
                name: "Test Shield".into(),
                kind: ItemKind::Armor,
                ..Default::default()
            });
    }
    world
        .data
        .item_data
        .set_armor_type_for_test(shield_id, ArmorType::Shield);
    world
        .data
        .item_data
        .set_armor_type_for_test(sigil_id, ArmorType::Sigil);
    let mut t = data::npc_data::default_template(90_803);
    t.type_name = "Monster".into();
    t.base_shld_def = 148.0;
    t.base_shld_rate = 20.0;
    world.data.npc_data.insert_for_test(t.clone());
    add_test_npc(&mut world, NPC_OID, 90_803, "Monster", 85, 0, 0, 0);
    assert_eq!(
        crate::game_loop::combat::shield_stats(&world, NPC_OID),
        (0.0, 0.0, 1.0, false),
        "no shield in hand, no block"
    );
    t.lhand = sigil_id;
    world.data.npc_data.insert_for_test(t.clone());
    assert_eq!(
        crate::game_loop::combat::shield_stats(&world, NPC_OID),
        (0.0, 0.0, 1.0, false),
        "a sigil is not a shield (`ArmorType.SIGIL`)"
    );
    t.lhand = shield_id;
    world.data.npc_data.insert_for_test(t);
    assert_eq!(
        crate::game_loop::combat::shield_stats(&world, NPC_OID),
        (148.0, 20.0, 1.0, true)
    );
}

/// `Player.setTarget`'s "/target exploiting" guard drops a target more than
/// 3000 away in Z (the port had 1000): a player 2000 above can be selected,
/// one 3500 above cannot, and the refused select clears the target as Java's
/// `newTarget = null` does.
#[test]
fn a_target_up_to_3000_away_in_z_can_be_selected() {
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 2000);
    let _c = ingame_player(&mut world, 3, 3003, 0, 0, 3500);
    game_loop::combat::target::set_target(&mut world, 1, 3001, Some(3002));
    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(3002)
    );
    game_loop::combat::target::set_target(&mut world, 1, 3001, Some(3003));
    assert_eq!(
        world
            .objects
            .get_component::<TargetRef>(&3001)
            .and_then(|t| t.0),
        None
    );
}

/// **`Action`'s own refusals.** An action id other than 0 (click) or 1
/// (shift-click) is answered with a bare `ActionFailed` and selects nothing;
/// so is a click on an object in another instance, and on an id nothing in
/// the world carries.
#[test]
fn action_refuses_bad_ids_and_other_instances() {
    let (mut world, ..) = test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    drain(&mut a_rx);
    let target = |w: &World| w.objects.get_component::<TargetRef>(&3001).unwrap().0;

    handle_action(&mut world, 1, &action_body(3002, 2));
    assert_eq!(target(&world), None, "action id 2 selects nothing");
    assert_eq!(
        drain(&mut a_rx).iter().map(|p| p[0]).collect::<Vec<_>>(),
        vec![server_packets::opcodes::ACTION_FAIL]
    );

    handle_action(&mut world, 1, &action_body(987_654, 0));
    assert_eq!(target(&world), None, "an unknown id selects nothing");
    drain(&mut a_rx);

    world
        .objects
        .add_components(&3002, data::model::components::space::InstanceId(7));
    handle_action(&mut world, 1, &action_body(3002, 0));
    assert_eq!(target(&world), None, "another instance is out of reach");

    world
        .objects
        .add_components(&3002, data::model::components::space::InstanceId(0));
    handle_action(&mut world, 1, &action_body(3002, 0));
    assert_eq!(target(&world), Some(3002), "the same click lands at home");
}

/// `SpawnData.init`: every spawnable line places its `count` NPCs at its
/// point; a line with no template, one of a type Java's parser skips, one of a
/// group a script owns and a `dbSave` one (left to `DBSpawnManager`) place
/// none. The region index holds each NPC once, in its own cell.
#[test]
fn the_boot_pass_places_every_spawnable_line() {
    use crate::game_loop::npc::{FIRST_NPC_OBJECT_ID, spawn::spawn_all};
    use data::model::components::space::RegionCell;
    use data::model::npc::Npc;
    use data::model::region::region_of;
    use data::spawn_data::FixedLoc;

    const GUIDE: i32 = 90311;
    const CROWD: i32 = 90312;
    const PET: i32 = 90313;
    const UNKNOWN: i32 = 90314;
    let (mut world, ..) = test_world();
    register_npc_kind(&mut world, GUIDE, "Folk");
    register_npc_kind(&mut world, CROWD, "Folk");
    register_npc_kind(&mut world, PET, "Pet");
    let line = |npc_id: i32, count: i32, (x, y, z, heading): (i32, i32, i32, i32)| {
        let mut def = spawn_line(npc_id);
        def.count = count;
        def.loc = Some(FixedLoc { x, y, z, heading });
        def
    };
    let mut boss = line(CROWD, 1, (0, 0, 0, 0));
    boss.db_save = true;
    let mut night = spawn_line_template(line(CROWD, 1, (0, 0, 0, 0)));
    night.groups[0].spawn_by_default = false;
    world.data.spawn_data.spawns = vec![
        spawn_line_template(line(UNKNOWN, 1, (0, 0, 0, 0))),
        spawn_line_template(line(PET, 1, (0, 0, 0, 0))),
        spawn_line_template(boss),
        night,
        spawn_line_template(line(GUIDE, 1, (47_984, 186_832, -3480, 42_000))),
        spawn_line_template(line(CROWD, 3, (-5000, 12_000, 100, 7))),
    ];

    assert_eq!(spawn_all(&mut world), 4);
    assert_eq!(world.objects.count::<Npc>(), 4);
    assert_eq!(world.pending_boss_spawns, [(2, 0, 0)]);
    assert_eq!(world.npcs_with_id(CROWD).len(), 3);

    let &[guide] = world.npcs_with_id(GUIDE) else {
        panic!("one guide");
    };
    let pos = world.objects.get_component::<Position>(&guide).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z, pos.heading),
        (47_984, 186_832, -3480, 42_000)
    );
    let cell = world.objects.get_component::<RegionCell>(&guide).unwrap();
    assert_eq!(cell.0, region_of(47_984, 186_832, -3480));

    let mut indexed: Vec<i32> = Vec::new();
    for (region, ids) in world.npc_regions.iter() {
        for id in ids {
            let cell = world.objects.get_component::<RegionCell>(id).unwrap();
            assert_eq!(cell.0, region);
            indexed.push(*id);
        }
    }
    // Distinct object ids from the NPC base up, each indexed once.
    indexed.sort_unstable();
    let ids: Vec<i32> = (FIRST_NPC_OBJECT_ID..FIRST_NPC_OBJECT_ID + 4).collect();
    assert_eq!(indexed, ids);
}

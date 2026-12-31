use super::*;
use crate::game_loop;

pub(crate) fn select(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, oid: i32) {
    handle_action(world, 1, &action_body(oid, 0));
    drain(rx);
}

#[track_caller]
pub(crate) fn next_packet(rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: u8) -> bytes::Bytes {
    let packet = rx.try_recv().expect("a packet is waiting");
    assert_eq!(packet[0], opcode);
    packet
}

/// Takes the packets a selection ends with and returns the level colour.
#[track_caller]
pub(crate) fn expect_selection(rx: &mut UnboundedReceiver<bytes::Bytes>) -> i16 {
    let selected = next_packet(rx, server_packets::opcodes::MY_TARGET_SELECTED);
    next_packet(rx, server_packets::opcodes::STATUS_UPDATE);
    assert!(
        is_ex(&rx.try_recv().unwrap(), 0xE6),
        "ExAbnormalStatusUpdateFromTarget"
    );
    next_packet(rx, server_packets::opcodes::ACTION_FAIL);
    i16::from_le_bytes(selected[9..11].try_into().unwrap())
}

#[track_caller]
pub(crate) fn second_click_walks_there(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc: &str,
) {
    handle_action(world, 1, &action_body(NPC_OID, 0));
    let packets = drain(rx);
    assert!(
        has_opcode(&packets, server_packets::opcodes::MOVE_TO_PAWN),
        "{npc}: the second click walks toward it"
    );
    assert!(
        !has_opcode(&packets, server_packets::opcodes::NPC_HTML_MESSAGE),
        "{npc}: no chat window"
    );
}

pub(crate) fn casting_at_another() -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, mut rxs) = with_two_casters(cast_test_world().0, 3001, 3002, 100);
    set_running(&mut world, 3001, 100.0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    assert!(world.objects.has_component::<Casting>(&3001));
    for rx in &mut rxs {
        drain(rx);
    }
    (world, rxs)
}

fn beside_a_folk() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    with_player(world, 3001)
}

fn gm_beside_a_monster(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    add_test_npc(world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    ingame_player_access(world, 1, 3001, 70)
}

#[track_caller]
pub(crate) fn window_after(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    command: &str,
) -> String {
    bypass(world, 1, command);
    served_html(rx).unwrap_or_else(|| panic!("{command} opens a page"))
}

#[track_caller]
pub(crate) fn assert_shows(html: &str, rows: &[(&str, &str)]) {
    for (text, what) in rows {
        assert!(html.contains(text), "{what}, got: {html}");
    }
}

#[test]
fn queued_action_slot_is_last_click_wins() {
    use model::components::combat::QueuedAction;

    let (mut world, _rxs) = casting_at_another();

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
            assert_eq!(x, 600, "move click wipes the queued skill");
        }
        other => panic!("expected the last move click in the slot: {other:?}"),
    }

    advance_ticks(&mut world, 45);
    assert!(!world.objects.has_component::<Casting>(&3001));
    let mv = move_of(&world, 3001);
    assert_eq!((mv.dest_x, mv.dest_y), (600, 0));
}

#[test]
fn action_selects_switches_and_cancels_target() {
    let (mut world, ..) = test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);

    handle_action(&mut world, 1, &action_body(3002, 0));

    assert_eq!(world.comp::<TargetRef>(3001).0, Some(3002));
    next_packet(&mut a_rx, server_packets::opcodes::VALIDATE_LOCATION);
    expect_selection(&mut a_rx);
    assert!(a_rx.try_recv().is_err(), "no extra packets to the selector");

    assert_eq!(
        b_rx.try_recv().unwrap()[0],
        server_packets::opcodes::TARGET_SELECTED
    );
    assert!(
        b_rx.try_recv().is_err(),
        "target never gets MyTargetSelected"
    );

    handle_action(&mut world, 1, &action_body(3002, 0));
    assert_only_action_failed(&mut a_rx);
    assert!(
        b_rx.try_recv().is_err(),
        "no TargetSelected rebroadcast on re-click"
    );

    handle_request_target_canceld(&mut world, 1, &target_canceld_body(true));
    assert_eq!(world.comp::<TargetRef>(3001).0, None);
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::TARGET_UNSELECTED,
        "canceller must receive TargetUnselected too"
    );
    assert_eq!(
        b_rx.try_recv().unwrap()[0],
        server_packets::opcodes::TARGET_UNSELECTED
    );

    handle_action(&mut world, 1, &action_body(3001, 0));
    assert_eq!(world.comp::<TargetRef>(3001).0, Some(3001));
    expect_selection(&mut a_rx);
    assert_eq!(
        b_rx.try_recv().unwrap()[0],
        server_packets::opcodes::TARGET_SELECTED
    );
}

#[test]
fn enter_world_sends_npc_info_for_nearby_npcs_only() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 500, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, 30002, "Folk", 5, 5 * 2048, 0, 0);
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

#[test]
fn region_cross_sends_npc_deltas_and_drops_npc_target() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 3 * 2048 + 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    let mut walk_to = |world: &mut World, x: i32| {
        world.position_mut(3001).x = x;
        visibility::update_region(world, 3001);
        drain(&mut rx)
    };

    let packets = walk_to(&mut world, 2 * 2048 + 10);
    assert!(
        has_opcode(&packets, server_packets::opcodes::NPC_INFO),
        "NpcInfo on entering visibility range"
    );

    // The dangling target is released with `TargetUnselected` before the
    // `DeleteObject`, which is what clears the client's ground ring.
    world.comp_mut::<TargetRef>(3001).0 = Some(NPC_OID);
    let packets = walk_to(&mut world, 10);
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
        world.comp::<TargetRef>(3001).0,
        None,
        "dangling NPC target dropped"
    );

    let packets = walk_to(&mut world, 2 * 2048 + 10);
    assert!(
        has_opcode(&packets, server_packets::opcodes::NPC_INFO),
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
        world.comp::<TargetRef>(3001).0,
        None,
        "target stays dropped after returning"
    );
}

#[test]
fn action_on_npc_selects_then_second_click_opens_chat_window() {
    let (mut world, mut rx) = beside_a_folk();

    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    assert_eq!(world.comp::<TargetRef>(3001).0, Some(NPC_OID));
    next_packet(&mut rx, server_packets::opcodes::VALIDATE_LOCATION);
    assert_eq!(expect_selection(&mut rx), 0, "no level color on a Folk");
    assert!(rx.try_recv().is_err());

    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    assert_eq!(
        rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_PAWN
    );
    assert_eq!(
        rx.try_recv().unwrap()[0],
        server_packets::opcodes::NPC_HTML_MESSAGE
    );
    assert_only_action_failed(&mut rx);
}

#[track_caller]
fn shift_click_a_monster(world: &mut World, access: i32, case: &str) -> Vec<Vec<u8>> {
    add_test_npc(world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let mut rx = ingame_player_access(world, 1, 3001, access);
    handle_action(world, 1, &action_body(NPC_OID, 1));
    let target = world.comp::<TargetRef>(3001).0;
    assert_eq!(target, Some(NPC_OID), "{case}: selected");
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "{case}: no attack or talk"
    );
    drain(&mut rx)
}

#[test]
fn a_players_shift_click_views_the_npc_only_when_configured() {
    for view_npc in [true, false] {
        let (mut world, ..) = admin_world();
        world.data.root = data::DIST_GAME.to_string();
        world.cfg.npc.alt_game_view_npc = view_npc;
        let pkts = shift_click_a_monster(&mut world, 0, &format!("view {view_npc}"));
        assert!(
            has_opcode(&pkts, server_packets::opcodes::MY_TARGET_SELECTED),
            "view {view_npc}"
        );
        let html = html_among(&pkts);
        assert_eq!(html.is_some(), view_npc, "the info window: {html:?}");
        assert!(
            !html.is_some_and(|h| h.contains("<title>NPC Info</title>")),
            "admin window is GM-only"
        );
    }
}

#[test]
fn the_npc_info_pages_read_the_templates_elements() {
    use data::model::stats::Element;
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    edit_npc(&mut world, 30001, |t| {
        t.base_attack_element = Some((Element::Wind, 120));
        t.base_element_res = [10, 20, 30, 40, 50, 60];
    });

    assert_eq!(
        crate::game_loop::skills::effects::damage::element_readout(&world, NPC_OID),
        ("WIND", 120, [10, 20, 30, 40, 50, 60])
    );
}

#[test]
fn a_monsters_death_drips_its_mp_reward_to_the_killer() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    edit_npc(&mut world, 20001, |t| {
        t.mp_reward = Some(data::npc_data::MpReward {
            value: 20,
            percent: true,
            ticks: 10,
            party: false,
        });
    });
    let max_mp = {
        let v = world.vitals_mut(3001);
        v.max_mp = 1000;
        v.cur_mp = 0.0;
        f64::from(v.max_mp)
    };
    crate::game_loop::npc::mp_reward::on_npc_death(&mut world, NPC_OID, 3001);
    assert_eq!(mp_of(&world, 3001), 0.0, "nothing at once");

    let period = data::model::ticks::ms_to_ticks(world.cfg.character.effect_tick_ratio_ms);
    advance_ticks(&mut world, period);
    assert!(
        (mp_of(&world, 3001) - max_mp * 0.02).abs() < 1e-6,
        "one tick: 2%"
    );
    advance_ticks(&mut world, period * 20);
    assert!(
        (mp_of(&world, 3001) - max_mp * 0.2).abs() < 1e-6,
        "all ten: 20%, then it stops"
    );
}

#[test]
fn an_mp_reward_is_read_from_its_tag() {
    use data::npc_data::{MpReward, NPCS_DIR, NpcData};
    let data = with_datapack_file(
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

#[test]
fn gm_shift_click_npc_opens_admin_npc_info_window() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    assert!(!world.cfg.npc.alt_game_view_npc, "GM path needs no config");
    let pkts = shift_click_a_monster(&mut world, 70, "a GM");
    let html = html_among(&pkts).expect("admin npc info window");
    assert_shows(
        &html,
        &[
            ("<title>NPC Info</title>", "npcinfo.htm served"),
            (
                "bypass admin_show_quests 30001",
                "template id substituted into the Quests button",
            ),
            (NPC_OID.to_string().as_str(), "object id substituted"),
        ],
    );
    // `width="100%"` is literal in the file, so only `%` followed by a letter
    // is a leftover token.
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

#[test]
fn gm_npc_info_names_the_spawn_file() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    // Index 0 is the `spawn_ref` of a runtime spawn, so an unrelated template
    // takes that slot and the line under test sits past it.
    let filler = spawn_line_template(spawn_line(30002));
    world.data.spawn_data.spawns.push(filler);
    let template_idx = world.data.spawn_data.spawns.len();
    let mut line = spawn_line_template(spawn_line(30001));
    line.file = "Giran/Giran.xml".into();
    line.groups[0].name = Some("dayTime".into());
    world.data.spawn_data.spawns.push(line);
    let mut rx = gm_beside_a_monster(&mut world);

    handle_action(&mut world, 1, &action_body(NPC_OID, 1));
    let html = served_html(&mut rx).expect("admin npc info window");
    assert!(
        !html.contains("Giran/Giran.xml"),
        "an unreferenced npc must not borrow another line's file"
    );

    world.comp_mut::<model::npc::Npc>(NPC_OID).spawn_ref = (template_idx, 0, 0);
    handle_action(&mut world, 1, &action_body(NPC_OID, 1));
    let html = served_html(&mut rx).expect("admin npc info window");
    assert!(
        html.contains("Giran/Giran.xml"),
        "spawn file path shown in the GM window"
    );
    assert!(html.contains("dayTime"), "spawn group still resolves");
}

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
    register_npc_kind(&mut world, 30001, "Monster");
    edit_npc(&mut world, 30001, |t| {
        t.name = "Test Mob".into();
        t.skill_list = vec![(4045, 1), (9999, 7)];
    });
    let mut rx = gm_beside_a_monster(&mut world);

    let command = format!("NpcViewMod skills {NPC_OID}");
    let html = window_after(&mut world, &mut rx, &command);
    assert_shows(
        &html,
        &[
            ("NPC Skill List", "Skills.htm served"),
            ("Test Mob", "%npc_name% substituted"),
            ("icon.skill4045", "the skill's real icon is rendered"),
            ("Resist Shock", "the skill's real name is rendered"),
        ],
    );
    assert!(
        !html.contains("9999"),
        "an id with no skill template is skipped, like Java's null addSkill"
    );

    select(&mut world, &mut rx, NPC_OID);
    bypass(&mut world, 1, "NpcViewMod skills");
    assert_eq!(
        served_html(&mut rx),
        Some(html),
        "the argument-less form uses the current target"
    );
}

#[test]
fn npc_view_aggro_page_lists_hate_and_damage() {
    use model::npc::{AggroInfo, AggroList};

    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut rx = gm_beside_a_monster(&mut world);
    let mut list = AggroList::default();
    list.0.insert(
        3001,
        AggroInfo {
            hate: 123.0,
            damage: 456.0,
        },
    );
    list.0.insert(
        999_999,
        AggroInfo {
            hate: 7.0,
            damage: 0.0,
        },
    );
    world.objects.add_components(&NPC_OID, list);

    let command = format!("NpcViewMod aggrolist {NPC_OID}");
    let html = window_after(&mut world, &mut rx, &command);
    assert_shows(
        &html,
        &[
            ("NPC Aggro List", "AggroList.htm served"),
            ("P3001", "the attacking player is named"),
            ("123", "hate"),
            ("456", "damage"),
            ("NULL", "a vanished attacker renders as NULL"),
            (
                command.as_str(),
                "%objid% is the object id, not the template id",
            ),
        ],
    );
}

#[test]
fn npc_view_drop_page_uses_board_channel_real_icons_and_java_chance_format() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    world.cfg.rates.death_drop_chance_multiplier = 1.0;
    world.cfg.rates.death_drop_amount_multiplier = 1.0;
    world.data.item_data = with_datapack_file(
        data::item_data::ITEMS_DIR,
        r#"<list>
            <item id="90501" type="EtcItem" name="Trinket"><set name="icon" val="icon.test_trinket" /></item>
            <item id="90502" type="EtcItem" name="Bauble"><set name="icon" val="icon.test_bauble" /></item>
        </list>"#,
        data::ItemData::load_from,
    )
    .into();
    register_npc_kind(&mut world, 30001, "Monster");
    edit_npc(&mut world, 30001, |t| {
        t.name = "Test Mob".into();
        t.drop_list_death = drop_lines([(90501, 1, 1, 0.0123), (90502, 10, 20, 1.5)]);
    });
    let mut rx = gm_beside_a_monster(&mut world);

    bypass(
        &mut world,
        1,
        &format!("NpcViewMod dropList DROP {NPC_OID}"),
    );

    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().all(|p| decode_npc_html(p).is_none()),
        "the drop list must not go out as an NPC dialog"
    );
    let show_board = server_packets::opcodes::SHOW_BOARD;
    assert_eq!(
        count_opcode(&pkts, show_board),
        3,
        "sendCBHtml sends three ShowBoard chunks"
    );
    assert_shows(
        &cb_content(packet_of(&pkts, show_board)),
        &[
            ("Test Mob", "%name% substituted"),
            ("icon.test_trinket", "each item's own icon is used"),
            ("icon.test_bauble", "each item's own icon is used"),
            ("0.0123%", "4-decimal chance kept (0.00## )"),
            ("1.50%", "trailing zeros trimmed only to 2 decimals"),
        ],
    );
}

#[test]
fn action_on_far_npc_walks_in_then_opens_chat_window() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 2000, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.comp_mut::<Speeds>(3001).run_spd = 100.0;

    select(&mut world, &mut rx, NPC_OID);

    second_click_walks_there(&mut world, &mut rx, "a far Folk");
    assert!(matches!(
        world.objects.get_component::<Intent>(&3001).copied(),
        Some(Intent(model::PlayerIntent::Interact { target_object_id })) if target_object_id == NPC_OID
    ));

    advance_world(&mut world, 400);
    let packets = drain(&mut rx);
    assert!(
        has_opcode(&packets, server_packets::opcodes::NPC_HTML_MESSAGE),
        "chat window must open once the walk-in arrives"
    );
    assert!(
        world.objects.get_component::<Intent>(&3001).is_none(),
        "interact intent consumed on arrival"
    );
}

#[test]
fn bypass_routes_npc_commands_and_tracks_last_folk_npc() {
    let (mut world, mut rx) = beside_a_folk();

    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    assert_eq!(
        world.objects.get_component::<LastFolkNpc>(&3001),
        Some(&LastFolkNpc(NPC_OID)),
        "NPC click must set LastFolkNpc"
    );
    drain(&mut rx);

    bypass(&mut world, 1, &format!("npc_{NPC_OID}_NoSuchVerb"));
    assert_only_action_failed(&mut rx);

    // `Chat 0` answers with the page and the chat window's own `ActionFailed`,
    // then the bypass sends another.
    bypass(&mut world, 1, &format!("npc_{NPC_OID}_Chat 0"));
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

    for cmd in ["npc_12345", "npc_x_y", "npc_999_Chat 0"] {
        bypass(&mut world, 1, cmd);
        assert_eq!(
            rx.try_recv().unwrap()[0],
            server_packets::opcodes::ACTION_FAIL,
            "for {cmd}"
        );
        assert!(rx.try_recv().is_err(), "for {cmd}");
    }

    bypass(&mut world, 1, "");
    bypass(&mut world, 1, "no_such_command");
    assert!(rx.try_recv().is_err());

    let mut rx2 = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    bypass(&mut world, 2, "Script");
    assert!(rx2.try_recv().is_err());
}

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
    let mut rx = player_at_clicked_npc(&mut world, 81020, "Merchant", 70);
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    let landing = served_html(&mut rx);
    bypass(&mut world, 1, &format!("npc_{NPC_OID}_Chat 2"));
    let page = served_html(&mut rx);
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

fn walk(world: &mut World) {
    for _ in 0..100 {
        world.tick += 1;
        visibility::movement_tick(world);
    }
}

#[test]
fn region_crossing_exchanges_delete_object_and_char_info() {
    let (mut world, ..) = test_world();
    let mut mover_rx = ingame_player(&mut world, 1, 6201, 0, 0, 0);
    let mut watcher_rx = ingame_player(&mut world, 2, 6202, 3000, 0, 0);
    world.comp_mut::<Speeds>(6201).run_spd = 500.0;
    world.comp_mut::<TargetRef>(6202).0 = Some(6201);

    handle_move_to_location(&mut world, 1, &move_body((-2500, 0, 0), (0, 0, 0), 1));
    assert_eq!(
        mover_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );
    assert_eq!(
        watcher_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );
    walk(&mut world);
    assert!(
        !world.objects.has_component::<Movement>(&6201),
        "move must have finished"
    );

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
    let to_mover: Vec<_> = drain(&mut mover_rx)
        .into_iter()
        .filter(|p| p[0] != server_packets::opcodes::EX)
        .collect();
    let (arrival, rest) = to_mover.split_last().unwrap();
    assert_eq!(arrival[0], server_packets::opcodes::MOVE_TO_LOCATION);
    assert_eq!(delete_object_id(rest.last().unwrap()), 6202);
    assert_eq!(
        world.comp::<TargetRef>(6202).0,
        None,
        "dangling target dropped"
    );

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (-2500, 0, 0), 1));
    assert_eq!(
        mover_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );
    walk(&mut world);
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

#[test]
fn shift_click_via_action_packet_is_not_an_attack_at_all() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 34;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 200, 0, 0);

    select(&mut world, &mut a_rx, npc_oid);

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
        !has_opcode(&packets, server_packets::opcodes::SYSTEM_MESSAGE),
        "no system message either — there is no refusal to report, the click \
         simply does not reach the attack handler"
    );
    assert!(
        has_opcode(&packets, server_packets::opcodes::ACTION_FAIL),
        "just the handler's trailing ActionFailed"
    );

    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    assert_attacking(&world, 3001, "a non-shift click engages (and will chase)");
}

#[test]
fn npc_weapon_glow_rolls_per_instance_when_enabled() {
    const GLOWY: i32 = 20001;
    let (mut world, _db, _l) = combat_test_world();
    {
        let mut t = data::npc_data::default_template(GLOWY);
        t.type_name = "Monster".into();
        t.rhand = 2;
        t.weapon_enchant = 3;
        world.data.npc_data.insert_for_test(t);
    }

    world.cfg.npc.enable_random_enchant_effect = false;
    let plain =
        game_loop::npc::spawn::spawn_npc_at(&mut world, GLOWY, 0, 0, 0, 0).expect("spawned");
    assert_eq!(
        world.comp::<model::npc::Npc>(plain).enchant_effect,
        3,
        "config off falls back to <equipment weaponEnchant>"
    );

    world.cfg.npc.enable_random_enchant_effect = true;
    let mut seen = rustc_hash::FxHashSet::default();
    for _ in 0..60 {
        let oid =
            game_loop::npc::spawn::spawn_npc_at(&mut world, GLOWY, 0, 0, 0, 0).expect("spawned");
        let e = world.comp::<model::npc::Npc>(oid).enchant_effect;
        assert!(
            (4..=21).contains(&e),
            "roll {e} outside Java's Rnd.get(4, 21)"
        );
        seen.insert(e);
    }
    assert!(seen.len() > 1, "each instance rolls its own glow");
}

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
        let pos = world.position(oid);
        assert_eq!(pos.x, 2000);
    }
}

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
        let pos = world.position(oid);
        // The banned square's far edge (x = 500) is outside it, so 500 itself
        // is a legal point.
        assert!(
            pos.x >= 500,
            "spawned inside the banned half at x={}",
            pos.x
        );
    }
}

#[test]
fn an_npc_spawns_at_its_whole_maximum() {
    let (mut world, ..) = test_world();
    let mut t = data::npc_data::default_template(90303);
    t.type_name = "Monster".into();
    (t.base_hp_max, t.base_mp_max) = (127.6, 40.6);
    (t.base_con, t.base_men) = (0, 0);
    world.data.npc_data.insert_for_test(t);
    let mob = game_loop::npc::spawn::spawn_npc_at(&mut world, 90303, 0, 0, 0, 0).expect("spawned");
    let v = world.vitals(mob);
    assert_eq!((v.max_hp, v.max_mp), (127, 40));
    assert_eq!((v.cur_hp, v.cur_mp), (127.0, 40.0));
}

/// All truncated: P.Acc 126.91, P.Eva 125.91, M.Acc sqrt(20)·3 + 85·2 = 183.42,
/// M.Eva 201.42; M.Crit 5 × 10 = 50 per mille.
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

/// P.Def 174, mul floored at 0.5 = 87, −80 = 7, floored at 0.2 × the raw 100 =
/// 20 (not of 174); M.Crit 100, range 140, M.Eva 151.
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
                stat_modifier(Stat::PhysicalDefence, Per, -90.0),
                stat_modifier(Stat::PhysicalDefence, Diff, -80.0),
                stat_modifier(Stat::MagicCriticalRate, Per, 100.0),
                stat_modifier(Stat::PhysicalAttackRange, Diff, 100.0),
                stat_modifier(Stat::MagicEvasionRate, Diff, -50.0),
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

#[test]
fn a_target_up_to_3000_away_in_z_can_be_selected() {
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 2000);
    let _c = ingame_player(&mut world, 3, 3003, 0, 0, 3500);
    game_loop::combat::target::set_target(&mut world, 1, 3001, Some(3002));
    assert_eq!(world.comp::<TargetRef>(3001).0, Some(3002));
    game_loop::combat::target::set_target(&mut world, 1, 3001, Some(3003));
    assert_eq!(world.comp::<TargetRef>(3001).0, None);
}

#[test]
fn action_refuses_bad_ids_and_other_instances() {
    let (mut world, ..) = test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    drain(&mut a_rx);
    let target = |w: &World| w.comp::<TargetRef>(3001).0;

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
    let pos = world.position(guide);
    assert_eq!(
        (pos.x, pos.y, pos.z, pos.heading),
        (47_984, 186_832, -3480, 42_000)
    );
    let cell = world.comp::<RegionCell>(guide);
    assert_eq!(cell.0, region_of(47_984, 186_832, -3480));

    let mut indexed: Vec<i32> = Vec::new();
    for (region, ids) in world.npc_regions.iter() {
        for id in ids {
            let cell = world.comp::<RegionCell>(*id);
            assert_eq!(cell.0, region);
            indexed.push(*id);
        }
    }
    indexed.sort_unstable();
    let ids: Vec<i32> = (FIRST_NPC_OBJECT_ID..FIRST_NPC_OBJECT_ID + 4).collect();
    assert_eq!(indexed, ids);
}

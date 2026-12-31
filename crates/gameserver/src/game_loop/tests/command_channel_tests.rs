use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::items::ground_items;
use crate::game_loop::party;
use crate::game_loop::party::command_channel;
use crate::game_loop::party::rooms;
use crate::game_loop::social::chat;
use network::server_packets::opcodes;
use network::server_packets::sm_ids;

const STRATEGY_GUIDE: i32 = 8871;

/// The receivers go leader then member, party by party, on clients 1 and up.
pub(super) fn parties_of_two(
    world: &mut World,
    leaders: &[i32],
) -> Vec<UnboundedReceiver<bytes::Bytes>> {
    // The bare `test_world` id pool is empty, and `add_inventory_item` needs
    // ids.
    world.id_pool = 0x2000_0000..0x2000_1000;
    let players = leaders.iter().flat_map(|&leader| [leader, leader + 1]);
    let mut rxs: Vec<_> = (1..)
        .zip(players)
        .map(|(client_id, oid)| ingame_player(world, client_id, oid, 0, 0, 0))
        .collect();
    for &leader in leaders {
        make_party(world, &[leader, leader + 1], LootRule::FindersKeepers);
    }
    for rx in &mut rxs {
        drain(rx);
    }
    rxs
}

fn two_parties(world: &mut World) -> Vec<UnboundedReceiver<bytes::Bytes>> {
    parties_of_two(world, &[3001, 3003])
}

fn world_with_a_channel() -> (World, Vec<UnboundedReceiver<bytes::Bytes>>) {
    let (mut world, ..) = test_world();
    let mut rxs = two_parties(&mut world);
    form_channel(&mut world);
    for rx in &mut rxs {
        drain(rx);
    }
    (world, rxs)
}

fn form_channel(world: &mut World) {
    inventory::add_inventory_item(world, 3001, STRATEGY_GUIDE, 1);
    send_ex(
        world,
        1,
        cp::ex_opcodes::REQUEST_EX_ASK_JOIN_MPCC,
        &name_body("P3004"),
    );
    send_ex(
        world,
        3,
        cp::ex_opcodes::REQUEST_EX_ACCEPT_JOIN_MPCC,
        &int_body(1),
    );
}

#[test]
fn ask_accept_forms_a_channel_with_the_right_packets() {
    let (mut world, ..) = test_world();
    let mut rxs = two_parties(&mut world);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_EX_ASK_JOIN_MPCC,
        &name_body("P3003"),
    );
    assert!(has_sm(&drain(&mut rxs[0]), sm_ids::COMMAND_CHANNELS_CAN_ONLY_BE_FORMED_BY_A_PARTY_LEADER_WHO_IS_ALSO_THE_LEADER_OF_A_LEVEL_5_CLAN));
    commons::assert_empty!(drain(&mut rxs[2]));

    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_EX_ASK_JOIN_MPCC,
        &name_body("P3003"),
    );
    assert!(has_sm(
        &drain(&mut rxs[1]),
        sm_ids::YOU_DO_NOT_HAVE_AUTHORITY_TO_INVITE_SOMEONE_TO_THE_COMMAND_CHANNEL
    ));

    inventory::add_inventory_item(&mut world, 3001, STRATEGY_GUIDE, 1);
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_EX_ASK_JOIN_MPCC,
        &name_body("P3004"),
    );
    let leader_pkts = drain(&mut rxs[2]);
    assert!(
        leader_pkts
            .iter()
            .any(|p| is_ex(p, opcodes::EX_ASK_JOIN_MPCC)),
        "ExAskJoinMPCC lands on the target party's leader"
    );
    assert!(has_sm(
        &leader_pkts,
        sm_ids::C1_IS_INVITING_YOU_TO_A_COMMAND_CHANNEL_DO_YOU_ACCEPT
    ));
    assert!(
        drain(&mut rxs[3]).is_empty(),
        "the clicked member gets nothing"
    );

    send_ex(
        &mut world,
        3,
        cp::ex_opcodes::REQUEST_EX_ACCEPT_JOIN_MPCC,
        &int_body(1),
    );
    assert_eq!(world.command_channels.len(), 1);
    let cc = world.command_channels.values().next().unwrap();
    assert_eq!(cc.leader, 3001);
    assert_eq!(cc.parties.len(), 2);

    let a_pkts = drain(&mut rxs[0]);
    assert!(has_sm(&a_pkts, sm_ids::THE_COMMAND_CHANNEL_HAS_BEEN_FORMED));
    assert!(a_pkts.iter().any(|p| is_ex(p, opcodes::EX_OPEN_MPCC)));
    assert!(
        a_pkts
            .iter()
            .any(|p| is_ex(p, opcodes::EX_MPCC_PARTY_INFO_UPDATE))
    );
    let b_pkts = drain(&mut rxs[2]);
    assert!(has_sm(&b_pkts, sm_ids::YOU_HAVE_JOINED_THE_COMMAND_CHANNEL));
    assert!(b_pkts.iter().any(|p| is_ex(p, opcodes::EX_OPEN_MPCC)));

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_EX_ASK_JOIN_MPCC,
        &name_body("P3003"),
    );
    assert!(has_sm(
        &drain(&mut rxs[0]),
        sm_ids::C1_S_PARTY_IS_ALREADY_A_MEMBER_OF_THE_COMMAND_CHANNEL
    ));
}

#[test]
fn ousting_the_second_party_disbands_the_channel() {
    let (mut world, mut rxs) = world_with_a_channel();

    send_ex(
        &mut world,
        3,
        cp::ex_opcodes::REQUEST_EX_OUST_FROM_MPCC,
        &name_body("P3001"),
    );
    assert!(has_sm(
        &drain(&mut rxs[2]),
        sm_ids::YOUR_TARGET_CANNOT_BE_FOUND
    ));
    assert_eq!(world.command_channels.len(), 1);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_EX_OUST_FROM_MPCC,
        &name_body("P3004"),
    );
    assert!(world.command_channels.is_empty());
    let b_pkts = drain(&mut rxs[3]);
    assert!(b_pkts.iter().any(|p| is_ex(p, opcodes::EX_CLOSE_MPCC)));
    assert!(has_sm(
        &b_pkts,
        sm_ids::YOU_WERE_DISMISSED_FROM_THE_COMMAND_CHANNEL
    ));
    let a_pkts = drain(&mut rxs[0]);
    assert!(has_sm(
        &a_pkts,
        sm_ids::THE_COMMAND_CHANNEL_HAS_BEEN_DISBANDED
    ));
    assert!(a_pkts.iter().any(|p| is_ex(p, opcodes::EX_CLOSE_MPCC)));
}

#[test]
fn party_collapse_of_the_leading_party_kills_the_channel() {
    let (mut world, mut rxs) = world_with_a_channel();

    party::remove_party_member(&mut world, 1, 3002, party::LeaveType::Left);
    assert!(world.command_channels.is_empty());
    assert!(
        drain(&mut rxs[2])
            .iter()
            .any(|p| is_ex(p, opcodes::EX_CLOSE_MPCC))
    );
}

#[test]
fn roster_query_answers_with_the_party_members() {
    let (mut world, mut rxs) = world_with_a_channel();

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_EX_MPCC_SHOW_PARTY_MEMBERS_INFO,
        &int_body(3003),
    );
    let pkts = drain(&mut rxs[0]);
    let info = pkts
        .iter()
        .find(|p| is_ex(p, opcodes::EX_MPCC_SHOW_PARTY_MEMBER_INFO))
        .expect("roster answer");
    let mut r = commons::network::PacketReader::new(&info[3..]);
    assert_eq!(r.read_i32().unwrap(), 2, "two members in party B");
    assert_eq!(r.read_string().unwrap(), "P3003", "leader first");
}

#[test]
fn cc_chat_channels_gate_on_leadership() {
    let (mut world, mut rxs) = world_with_a_channel();
    let commander = data::enums::ChatType::PartyroomCommander.client_id();
    let all = data::enums::ChatType::PartyroomAll.client_id();

    chat::handle_say2(&mut world, 1, &say2_body("go", commander, None));
    for rx in &mut rxs {
        assert!(
            drain(rx).iter().any(|p| p[0] == opcodes::SAY2),
            "every CC member hears the commander line"
        );
    }
    chat::handle_say2(&mut world, 3, &say2_body("no", commander, None));
    assert!(
        drain(&mut rxs[0]).is_empty(),
        "a party leader who isn't the CC leader can't use channel 15"
    );

    chat::handle_say2(&mut world, 3, &say2_body("ok", all, None));
    assert!(drain(&mut rxs[1]).iter().any(|p| p[0] == opcodes::SAY2));
    for rx in &mut rxs {
        drain(rx);
    }
    chat::handle_say2(&mut world, 4, &say2_body("no", all, None));
    assert!(drain(&mut rxs[0]).is_empty(), "member may not speak on 16");
}

fn party_match_config() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PARTY_MATCH_CONFIG);
    w.write_i32(1);
    w.write_i32(-1);
    w.write_i32(1);
    w.into_bytes()
}

fn channel_and_a_solo_player(world: &mut World) -> Vec<UnboundedReceiver<bytes::Bytes>> {
    let mut rxs = two_parties(world);
    form_channel(world);
    rxs.push(ingame_player(world, 5, 3005, 0, 0, 0));
    for rx in &mut rxs {
        drain(rx);
    }
    rxs
}

#[track_caller]
fn assert_sees_the_room(pkts: &[Vec<u8>]) {
    for (sub, what) in [
        (opcodes::EX_MPCC_ROOM_INFO, "the room info"),
        (opcodes::EX_MPCC_ROOM_MEMBER, "the member list"),
    ] {
        assert!(pkts.iter().any(|p| is_ex(p, sub)), "{what}");
    }
}

#[test]
fn opening_the_board_creates_the_channels_room() {
    let (mut world, ..) = test_world();
    let mut rxs = channel_and_a_solo_player(&mut world);

    on_packet(&mut world, 3, &party_match_config());
    assert!(has_sm(
        &drain(&mut rxs[2]),
        sm_ids::THE_COMMAND_CHANNEL_AFFILIATED_PARTY_S_PARTY_MEMBER_CANNOT_USE_THE_MATCHING_SCREEN
    ));

    on_packet(&mut world, 1, &party_match_config());
    let leader_pkts = drain(&mut rxs[0]);
    assert!(has_sm(
        &leader_pkts,
        sm_ids::THE_COMMAND_CHANNEL_MATCHING_ROOM_WAS_CREATED
    ));
    assert_sees_the_room(&leader_pkts);
    // Creating the room adds the leader (room info, member list) before the
    // creation message.
    let at = |found: &dyn Fn(&Vec<u8>) -> bool| leader_pkts.iter().position(found);
    let created =
        at(&|p| sysmsg_id(p) == Some(sm_ids::THE_COMMAND_CHANNEL_MATCHING_ROOM_WAS_CREATED));
    assert!(at(&|p| is_ex(p, opcodes::EX_MPCC_ROOM_INFO)) < created);

    let room_id = world.matching_rooms.room_id_of(3001).expect("room exists");
    assert_eq!(
        world.matching_rooms.get(room_id).unwrap().kind,
        model::matching_room::RoomKind::CommandChannel
    );
    assert_eq!(
        world.matching_rooms.get(room_id).unwrap().max_members,
        50,
        "hardcoded CC-room cap"
    );

    commons::assert_empty!(world.matching_rooms.find_rooms(
        -1,
        model::matching_room::RoomLevelFilter::All,
        1,
        |_| 0
    ));

    let leader_location = rooms::location_of(&world, 3001);
    on_packet(
        &mut world,
        5,
        &ex_packet(cp::ex_opcodes::REQUEST_EX_LIST_MPCC_WAITING, &{
            let mut w = PacketWriter::new();
            w.write_i32(1); // page
            w.write_i32(leader_location);
            w.write_i32(1); // level filter value
            w.into_bytes()
        }),
    );
    let list = drain(&mut rxs[4])
        .into_iter()
        .find(|p| is_ex(p, opcodes::EX_LIST_MPCC_WAITING))
        .expect("CC room list");
    let mut r = commons::network::PacketReader::new(&list[3..]);
    assert_eq!(r.read_i32().unwrap(), 1, "one room total");
}

#[test]
fn a_solo_player_joins_the_channels_room_until_it_is_dismissed() {
    let (mut world, ..) = test_world();
    let mut rxs = channel_and_a_solo_player(&mut world);
    on_packet(&mut world, 1, &party_match_config());
    drain(&mut rxs[0]);
    let room_id = world.matching_rooms.room_id_of(3001).expect("room exists");

    send_ex(
        &mut world,
        5,
        cp::ex_opcodes::REQUEST_EX_JOIN_MPCC_ROOM,
        &int_body(room_id),
    );
    let joiner_pkts = drain(&mut rxs[4]);
    assert_sees_the_room(&joiner_pkts);
    let leader_pkts = drain(&mut rxs[0]);
    assert!(
        leader_pkts
            .iter()
            .any(|p| is_ex(p, opcodes::EX_MANAGE_PARTY_ROOM_MEMBER))
    );
    assert!(has_sm(
        &leader_pkts,
        sm_ids::C1_ENTERED_THE_COMMAND_CHANNEL_MATCHING_ROOM
    ));

    // Member types: 3 is the CC leader, 6 a player with no party.
    let member_pkt = joiner_pkts
        .iter()
        .find(|p| is_ex(p, opcodes::EX_MPCC_ROOM_MEMBER))
        .unwrap();
    let mut r = commons::network::PacketReader::new(&member_pkt[3..]);
    assert_eq!(r.read_i32().unwrap(), 6, "recipient type: no party");
    assert_eq!(r.read_i32().unwrap(), 2, "two in the room");

    send_ex(
        &mut world,
        5,
        cp::ex_opcodes::REQUEST_EX_WITHDRAW_MPCC_ROOM,
        &[],
    );
    assert!(has_sm(
        &drain(&mut rxs[4]),
        sm_ids::YOU_EXITED_FROM_THE_COMMAND_CHANNEL_MATCHING_ROOM
    ));
    assert!(world.matching_rooms.is_waiting(3005));
    drain(&mut rxs[0]);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_EX_DISMISS_MPCC_ROOM,
        &[],
    );
    let pkts = drain(&mut rxs[0]);
    assert!(has_sm(
        &pkts,
        sm_ids::THE_COMMAND_CHANNEL_MATCHING_ROOM_WAS_CANCELLED
    ));
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, opcodes::EX_DISSMISS_MPCC_ROOM))
    );
    assert!(world.matching_rooms.room_id_of(3001).is_none());
}

fn spawn_dropper(
    world: &mut World,
    npc_oid: i32,
    template_id: i32,
    type_name: &str,
    drop_item: i32,
) {
    let mut t = data::npc_data::default_template(template_id);
    t.type_name = type_name.into();
    t.level = 20;
    t.base_hp_max = 100.0;
    t.base_mp_max = 50.0;
    t.drop_groups.push(data::npc_data::DropGroup {
        chance: 100.0,
        items: vec![data::npc_data::DropHolder {
            item_id: drop_item,
            min: 1,
            max: 1,
            chance: 100.0,
            lucky: false,
        }],
    });
    world.data.npc_data.insert_for_test(t);
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id: drop_item,
            name: "Raid Loot".into(),
            kind: data::item_data::kinds::ItemKind::Etc,
            is_stackable: false,
            is_infinite: false,
            is_sellable: true,
            is_freightable: false,
            price: 10,
            ..Default::default()
        });
    add_test_npc(world, npc_oid, template_id, type_name, 20, 0, 0, 0);
}

#[track_caller]
fn kill_for_the_drop(
    world: &mut World,
    npc: i32,
    killer: i32,
) -> (i32, model::components::commerce::GroundItem) {
    combat::npc_receive_damage(world, npc, killer, 1_000_000.0, combat::DamageHit::SKILL);
    let ground = the_ground_item(world);
    let item = world.comp::<model::components::commerce::GroundItem>(ground);
    (ground, item.clone())
}

fn the_ground_item(world: &World) -> i32 {
    let ids: Vec<i32> = world
        .ground_item_regions
        .values()
        .flat_map(|v| v.iter().copied())
        .collect();
    assert_eq!(ids.len(), 1, "exactly one ground drop expected");
    ids[0]
}

/// `AutoLootRaids` off overrides `AutoLoot` on, so a raid's drop lies on the
/// ground, owned by the channel leader.
#[test]
fn raid_loot_rights_protect_the_drop_for_the_channel() {
    let (mut world, ..) = test_world();
    world.cfg.character.auto_loot = true;
    world.cfg.character.auto_loot_raids = false;
    world.cfg.character.raid_loot_rights_cc_size = 4;
    let mut rxs = two_parties(&mut world);
    form_channel(&mut world);
    let mut outsider_rx = ingame_player(&mut world, 5, 3005, 0, 0, 0);
    spawn_dropper(&mut world, 9100, 39100, "RaidBoss", 9550);
    for rx in &mut rxs {
        drain(rx);
    }
    drain(&mut outsider_rx);

    combat::npc_receive_damage(&mut world, 9100, 3004, 10.0, combat::DamageHit::SKILL);
    assert_eq!(
        command_channel::loot_rights_cc(&world, 9100),
        command_channel::party_id_of(&world, 3001)
            .and_then(|pid| command_channel::cc_id_of_party(&world, pid)),
        "the channel holds the claim"
    );
    for rx in &mut rxs {
        let pkts = drain(rx);
        let say = pkts
            .iter()
            .find(|p| p[0] == opcodes::SAY2)
            .expect("looting-rights announcement");
        let (oid, ty, _, text, _) = parse_creature_say(say);
        assert_eq!((oid, ty), (0, 16), "sender 0 on PARTYROOM_ALL");
        assert_eq!(text, "You have looting rights!");
    }

    let (ground, g) = kill_for_the_drop(&mut world, 9100, 3004);
    assert_eq!(g.owner_id, 3001, "owned by the CC leader");
    assert!(g.owner_until_tick > world.tick);
    for rx in &mut rxs {
        drain(rx);
    }

    ground_items::pickup_ground_item(&mut world, 5, 3005, ground);
    let pkts = drain(&mut outsider_rx);
    assert!(pkts.iter().any(|p| p[0] == opcodes::ACTION_FAIL));
    assert!(has_sm(&pkts, sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1));
    assert!(
        world
            .objects
            .get_component::<model::components::commerce::GroundItem>(&ground)
            .is_some()
    );

    ground_items::pickup_ground_item(&mut world, 4, 3004, ground);
    assert!(
        world
            .objects
            .get_component::<model::components::commerce::GroundItem>(&ground)
            .is_none()
    );
    assert_eq!(count_of_item(&world, 3004, 9550), 1);
}

#[test]
fn ordinary_drop_is_killer_protected_for_15s() {
    let (mut world, ..) = test_world();
    world.cfg.character.auto_loot = false;
    world.id_pool = 0x2100_0000..0x2100_1000;
    let mut killer_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut stranger_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    spawn_dropper(&mut world, 9101, 39101, "Monster", 9551);
    drain(&mut killer_rx);
    drain(&mut stranger_rx);

    let (ground, g) = kill_for_the_drop(&mut world, 9101, 3001);
    assert_eq!(g.owner_id, 3001, "killer-owned");
    assert_eq!(g.owner_until_tick, world.tick + 150, "15 s protection");

    ground_items::pickup_ground_item(&mut world, 2, 3002, ground);
    assert!(has_sm(
        &drain(&mut stranger_rx),
        sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1
    ));
    advance_ticks(&mut world, 151);
    ground_items::pickup_ground_item(&mut world, 2, 3002, ground);
    assert_eq!(count_of_item(&world, 3002, 9551), 1);
}

#[test]
fn same_command_channel_members_cannot_attack_each_other() {
    use crate::game_loop::combat::pvp::is_player_auto_attackable;

    let (mut world, ..) = test_world();
    let _rxs = two_parties(&mut world);

    // 3003 is a PK, so he is attackable for a reason unrelated to zones or
    // parties.
    world
        .objects
        .get_component_mut::<Player>(&3003)
        .unwrap()
        .reputation = -100;
    assert!(
        is_player_auto_attackable(&world, 3001, 3003),
        "a PK in another party is attackable before the channel forms"
    );

    form_channel(&mut world);
    assert!(
        !is_player_auto_attackable(&world, 3001, 3003),
        "two parties in the same command channel are friends"
    );
    world.cfg.character.alt_command_channel_friends = false;
    assert!(
        is_player_auto_attackable(&world, 3001, 3003),
        "turning the key off restores the attack"
    );
}

//! The clan warehouse and the privilege that gates withdrawal.

use super::*;

/// Who may take items out of the clan warehouse is decided by
/// `SendWareHouseWithDrawList`, not by the window (any member with the
/// warehouse privilege may look): with `AltMembersCanWithdrawFromClanWH` off
/// only the leader, with it on whoever holds the privilege.
#[test]
fn a_member_takes_from_the_clan_warehouse_only_with_the_key_and_the_privilege() {
    use data::model::components::commerce::ActiveWarehouse;
    use network::server_packets::sm_ids::ITEMS_LEFT_AT_THE_CLAN_HALL_WAREHOUSE_CAN_ONLY_BE_RETRIEVED_BY_THE_CLAN_LEADER_DO_YOU_WANT_TO_CONTINUE as LEADER_ONLY;
    const CLAN: i32 = 0x7000_0009;
    const LEADER: i32 = 3001;
    const MEMBER: i32 = 3002;
    const STACK: i32 = 0x4100_0001;

    let (mut world, _tx, _db_rx, _lrx) = admin_world();
    insert_adena_template(&mut world);
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut member_rx = ingame_player_access(&mut world, 2, MEMBER, 0);
    let mut clan = test_clan(CLAN, LEADER);
    clan.members = vec![clan_member_p(LEADER), clan_member_p(MEMBER)];
    clan.warehouse
        .0
        .add_item(&world.data.item_data, STACK, 57, 500);
    world.clans.insert(CLAN, clan);
    let set_privs = |world: &mut World, privs: i32| {
        let p = world.objects.get_component_mut::<Player>(&MEMBER).unwrap();
        p.clan_id = CLAN;
        p.clan_privs = privs;
    };
    set_privs(&mut world, model::clan::CL_VIEW_WAREHOUSE);
    stand_at_warehouse_keeper(&mut world, MEMBER, NPC_OID);

    // Looking needs only the privilege, whatever the key says.
    assert!(!world.cfg.character.alt_members_can_withdraw_from_clan_wh);
    drain(&mut member_rx);
    warehouse::open_clan(&mut world, 2, MEMBER, true);
    assert!(
        has_opcode(
            &drain(&mut member_rx),
            server_packets::opcodes::WAREHOUSE_WITHDRAW_LIST
        ),
        "a privileged member may look while the key is off"
    );
    assert!(world.objects.has_component::<ActiveWarehouse>(&MEMBER));

    // The member asks for 200 of the 500: what was said, and what is where.
    let mut withdraw = |world: &mut World| {
        world.tick += 20; // past the transaction flood protector
        let mut w = PacketWriter::new();
        w.write_u8(cop::SEND_WARE_HOUSE_WITH_DRAW_LIST);
        w.write_i32(1);
        w.write_i32(STACK);
        w.write_i64(200);
        on_packet(world, 2, w.into_bytes());
        (
            has_sm(&drain(&mut member_rx), LEADER_ONLY),
            world.clans[&CLAN].warehouse.0.count_of(57),
            count_of_item(world, MEMBER, 57),
        )
    };
    assert_eq!(
        withdraw(&mut world),
        (true, 500, 0),
        "key off: the leader alone, and the member is told so"
    );

    world.cfg.character.alt_members_can_withdraw_from_clan_wh = true;
    set_privs(&mut world, 0);
    assert_eq!(
        withdraw(&mut world),
        (false, 500, 0),
        "key on, no privilege: a silent refusal"
    );

    set_privs(&mut world, model::clan::CL_VIEW_WAREHOUSE);
    assert_eq!(
        withdraw(&mut world),
        (false, 300, 200),
        "key on and the privilege: the 200 change hands"
    );
}

#[test]
fn clan_warehouse_shared_deposit_withdraw_and_privilege() {
    use data::model::clan::Clan;
    use data::model::inventory::Inventory;
    let (mut world, _tx, mut db_rx, _lrx) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut leader_rx = ingame_player_access(&mut world, 1, 3001, 0);
    let mut member_rx = ingame_player_access(&mut world, 2, 3002, 0);
    drain(&mut leader_rx);
    drain(&mut member_rx);

    // A level-1 clan: 3001 leader, 3002 plain member (no privileges).
    let clan_id = 0x7000_0001;
    world.clans.insert(
        clan_id,
        Clan {
            id: clan_id,
            name: "WhClan".into(),
            leader_id: 3001,
            level: 1,
            reputation_score: 0,
            castle_id: 0,
            members: vec![clan_member_p(3001), clan_member_p(3002)],
            skills: Default::default(),
            sub_pledge_skills: Default::default(),
            warehouse: Default::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: Default::default(),
            new_leader_id: 0,
            sub_pledges: Default::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            blood_oath_count: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            variables: Default::default(),
            mastery_skill_tasks: Vec::new(),
            blood_alliance_count: 0,
        },
    );
    for oid in [3001, 3002] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .clan_id = clan_id;
    }
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .clan_privs = model::clan::ALL_CLAN_PRIVILEGES;
    world
        .objects
        .get_component_mut::<Player>(&3002)
        .unwrap()
        .clan_privs = 0;

    // Leader deposits 500 adena into the shared clan warehouse, paying the
    // 30-adena fee from the rest.
    inventory::add_inventory_item(&mut world, 3001, 57, 530).unwrap();
    stand_at_warehouse_keeper(&mut world, 3001, NPC_OID);
    let adena_oid = item_oid(&world, 3001, 57);
    warehouse::open_clan(&mut world, 1, 3001, false); // keeper bypass → active = clan
    let deposit = {
        let mut w = PacketWriter::new();
        w.write_u8(cop::SEND_WARE_HOUSE_DEPOSIT_LIST);
        w.write_i32(1);
        w.write_i32(adena_oid);
        w.write_i64(500);
        w.into_bytes()
    };
    on_packet(&mut world, 1, deposit);
    assert_eq!(
        world.clans[&clan_id].warehouse.0.count_of(57),
        500,
        "deposited into clan warehouse"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&3001)
            .unwrap()
            .count_of(57),
        0,
        "left leader inventory"
    );
    // Persistence flush emitted for the clan.
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(|c| matches!(c, db::DbCommand::StoreClanWarehouse { clan_id: cid, items } if *cid == clan_id && items.iter().any(|r| r.item_id == 57 && r.count == 500 && r.loc == "CLANWH"))), "clan warehouse persisted");

    // An unprivileged member cannot open the withdraw window.
    drain(&mut member_rx);
    warehouse::open_clan(&mut world, 2, 3002, true);
    let denied = drain(&mut member_rx);
    assert!(
        !denied
            .iter()
            .any(|p| p[0] == server_packets::opcodes::WAREHOUSE_WITHDRAW_LIST),
        "member without CL_VIEW_WAREHOUSE is denied"
    );

    // The leader withdraws 200 back — the shared container drops to 300.
    let wh_oid = world.clans[&clan_id]
        .warehouse
        .0
        .items()
        .iter()
        .find(|it| it.item_id == 57)
        .unwrap()
        .object_id;
    warehouse::open_clan(&mut world, 1, 3001, true);
    world.tick += 20; // past the transaction flood protector
    let withdraw = {
        let mut w = PacketWriter::new();
        w.write_u8(cop::SEND_WARE_HOUSE_WITH_DRAW_LIST);
        w.write_i32(1);
        w.write_i32(wh_oid);
        w.write_i64(200);
        w.into_bytes()
    };
    on_packet(&mut world, 1, withdraw);
    assert_eq!(
        world.clans[&clan_id].warehouse.0.count_of(57),
        300,
        "300 remains in clan warehouse"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&3001)
            .unwrap()
            .count_of(57),
        200,
        "200 withdrawn to leader"
    );
}

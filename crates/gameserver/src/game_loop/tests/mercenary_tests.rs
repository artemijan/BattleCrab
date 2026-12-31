use super::*;
use crate::game_loop::character::inventory;

use crate::game_loop::siege::{handle_mercenary_confirm, use_mercenary_ticket};
use data::castle_siege_guards::SiegeGuardHolder;
use data::model::Player;
use data::model::clan::Clan;

const CASTLE: i32 = 3;
const LORD: i32 = 9601;
const CID: u32 = 1;
const CLAN: i32 = 77;
const TICKET: i32 = 6038;
const GUARD_NPC: i32 = 35030;

fn merc_world(max_npc_amount: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (world, rx, _db) = merc_world_db(max_npc_amount);
    (world, rx)
}

fn merc_world_db(max_npc_amount: i32) -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, _tx, db_rx, _link) = test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4600_0000..0x4600_0200;
    insert_siege_zone(&mut world, CASTLE, -2000, 2000, -2000, 2000);
    world
        .data
        .castle_siege_guards
        .insert_holder_for_test(SiegeGuardHolder {
            castle_id: CASTLE,
            item_id: TICKET,
            npc_id: GUARD_NPC,
            max_npc_amount,
            stationary: true,
        });
    world.castles = vec![castle_row(CASTLE, "Giran")];
    let clan = Clan {
        castle_id: CASTLE,
        ..test_clan(CLAN, LORD)
    };
    world.clans.insert(CLAN, clan);

    let rx = ingame_player(&mut world, CID, LORD, 0, 0, 0);
    if let Some(p) = world.objects.get_component_mut::<Player>(&LORD) {
        p.clan_id = CLAN;
    }
    inventory::add_inventory_item(&mut world, LORD, TICKET, 5).unwrap();
    (world, rx, db_rx)
}

fn ticket_oid(world: &World) -> i32 {
    item_oid(world, LORD, TICKET)
}

fn place(world: &mut World) {
    let obj = ticket_oid(world);
    use_mercenary_ticket(world, CID, LORD, obj, TICKET);
    handle_mercenary_confirm(world, LORD, true);
}

#[test]
fn a_confirmed_ticket_posts_a_mercenary() {
    let (mut world, mut rx) = merc_world(5);
    drain(&mut rx);

    let obj = ticket_oid(&world);
    use_mercenary_ticket(&mut world, CID, LORD, obj, TICKET);

    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::CONFIRM_DLG),
        "the placement is confirmed first"
    );
    assert!(
        world
            .mercenaries
            .get(&CASTLE)
            .is_none_or(std::vec::Vec::is_empty),
        "and nothing is posted until it is answered"
    );

    handle_mercenary_confirm(&mut world, LORD, true);

    let posted = world.mercenaries.get(&CASTLE).expect("posted");
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].npc_id, GUARD_NPC, "the guard the ticket names");
    assert_ne!(posted[0].ticket_oid, 0, "the ticket marks the spot");
    assert_eq!(world.bag(LORD).count_of(TICKET), 4, "one ticket spent");
}

#[test]
fn a_declined_ticket_is_kept() {
    let (mut world, _rx) = merc_world(5);
    let obj = ticket_oid(&world);

    use_mercenary_ticket(&mut world, CID, LORD, obj, TICKET);
    handle_mercenary_confirm(&mut world, LORD, false);

    assert!(
        world
            .mercenaries
            .get(&CASTLE)
            .is_none_or(std::vec::Vec::is_empty)
    );
    assert_eq!(
        world.bag(LORD).count_of(TICKET),
        5,
        "the ticket is still in the bag"
    );
}

#[test]
fn mercenaries_cannot_be_posted_on_top_of_each_other() {
    let (mut world, _rx) = merc_world(5);
    place(&mut world);
    assert_eq!(world.mercenaries[&CASTLE].len(), 1);

    place(&mut world);
    assert_eq!(
        world.mercenaries[&CASTLE].len(),
        1,
        "the second posting is too close"
    );

    world.position_mut(LORD).x = 30;
    place(&mut world);
    assert_eq!(world.mercenaries[&CASTLE].len(), 2, "far enough apart");
}

#[test]
fn a_no_next_to_another_ticket_still_hears_it_is_too_close() {
    let (mut world, mut rx) = merc_world(5);
    place(&mut world);
    world.position_mut(LORD).x = 30;
    let obj = ticket_oid(&world);
    use_mercenary_ticket(&mut world, CID, LORD, obj, TICKET);
    world.position_mut(LORD).x = 0;
    drain(&mut rx);

    handle_mercenary_confirm(&mut world, LORD, false);

    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::POSITIONING_CANNOT_BE_DONE_HERE_BECAUSE_THE_DISTANCE_BETWEEN_MERCENARIES_IS_TOO_SHORT
    ));
    assert_eq!(world.mercenaries[&CASTLE].len(), 1);
}

#[test]
fn the_guard_row_caps_how_many_can_be_posted() {
    let (mut world, _rx) = merc_world(1);
    place(&mut world);

    world.position_mut(LORD).x = 500;
    place(&mut world);

    assert_eq!(
        world.mercenaries[&CASTLE].len(),
        1,
        "npcMaxAmount = 1 means one"
    );
}

#[test]
fn posting_needs_the_owning_clan_and_the_privilege() {
    use data::model::clan::CS_MERCENARIES;
    for (who, clan_id, privs, may) in [
        ("an outsider", 0, CS_MERCENARIES, false),
        ("a member without it", CLAN, !CS_MERCENARIES, false),
        ("another clan's member", CLAN + 1, CS_MERCENARIES, false),
        ("a member with it", CLAN, CS_MERCENARIES, true),
    ] {
        let (mut world, mut rx) = merc_world(5);
        world.clans.get_mut(&CLAN).unwrap().leader_id = LORD + 1;
        world.clans.insert(CLAN + 1, test_clan(CLAN + 1, LORD + 2));
        if let Some(p) = world.objects.get_component_mut::<Player>(&LORD) {
            p.clan_id = clan_id;
            p.clan_privs = privs;
        }
        drain(&mut rx);

        place(&mut world);

        let out = drain(&mut rx);
        assert_eq!(
            has_opcode(&out, server_packets::opcodes::CONFIRM_DLG),
            may,
            "{who}: the prompt"
        );
        assert_eq!(
            has_sm(
                &out,
                server_packets::sm_ids::YOU_DO_NOT_HAVE_THE_AUTHORITY_TO_POSITION_MERCENARIES
            ),
            !may,
            "{who}: the refusal"
        );
        assert_eq!(
            world.mercenaries.get(&CASTLE).map_or(0, std::vec::Vec::len),
            usize::from(may),
            "{who}: the posting"
        );
    }
}

#[test]
fn mercenaries_cannot_be_posted_once_the_siege_starts() {
    let (mut world, _rx) = merc_world(5);
    let mut siege = model::siege::Siege::new(CASTLE);
    siege.in_progress = true;
    world.sieges.insert(CASTLE, siege);

    place(&mut world);

    assert!(
        world
            .mercenaries
            .get(&CASTLE)
            .is_none_or(std::vec::Vec::is_empty)
    );
}

#[test]
fn posted_mercenaries_spawn_when_the_siege_starts() {
    let (mut world, _rx) = merc_world(5);
    let mut t = data::npc_data::default_template(GUARD_NPC);
    t.type_name = "Defender".into();
    t.name = "Mercenary".into();
    t.level = 60;
    t.base_hp_max = 3000.0;
    world.data.npc_data.insert_for_test(t);
    // `start_siege` does nothing without a registered siege for the castle, and
    // calls the siege off without an attacker.
    world.sieges.insert(CASTLE, siege_with_attacker(CASTLE));
    place(&mut world);
    let spot = *world.position(LORD);

    let before = npc_count(&mut world, GUARD_NPC);
    crate::game_loop::siege::start_siege(&mut world, CASTLE, 0);

    assert_eq!(
        npc_count(&mut world, GUARD_NPC),
        before + 1,
        "the hired mercenary is on the field"
    );
    // The siege spawn uses the row's z: the `z + 20` lift belongs only to the
    // preview at posting time.
    let mut placed = None;
    world
        .objects
        .for_each_mut::<(&model::npc::Npc, &Position)>(|(npc, pos)| {
            if npc.npc_id == GUARD_NPC {
                placed = Some(*pos);
            }
        });
    let placed = placed.expect("spawned");
    assert_eq!(
        (placed.x, placed.y),
        (spot.x, spot.y),
        "where it was posted"
    );
    assert_eq!(placed.z, spot.z, "at the posted height");
}

#[test]
fn a_change_of_ownership_clears_the_postings() {
    let (mut world, _rx) = merc_world(5);
    place(&mut world);
    let ticket_ground_oid = world.mercenaries[&CASTLE][0].ticket_oid;
    assert!(
        world
            .objects
            .has_component::<model::components::commerce::GroundItem>(&ticket_ground_oid),
        "the ticket is on the ground"
    );

    let mut siege = siege_with_attacker(CASTLE);
    siege.add_clan(CLAN, model::siege::SiegeClanType::Owner);
    siege.in_progress = true;
    world.sieges.insert(CASTLE, siege);
    world.clans.insert(
        SIEGE_FIXTURE_ATTACKER,
        test_clan(SIEGE_FIXTURE_ATTACKER, LORD + 1),
    );
    crate::game_loop::siege::capture(&mut world, CASTLE, SIEGE_FIXTURE_ATTACKER);

    assert_eq!(world.clans[&SIEGE_FIXTURE_ATTACKER].castle_id, CASTLE);
    assert!(
        world
            .mercenaries
            .get(&CASTLE)
            .is_none_or(std::vec::Vec::is_empty),
        "postings gone"
    );
    assert!(
        !world
            .objects
            .has_component::<model::components::commerce::GroundItem>(&ticket_ground_oid),
        "and the ticket with them"
    );
}

#[test]
fn an_owned_castle_fights_with_its_mercenaries_alone() {
    const GARRISON_NPC: i32 = 35085;
    let (mut world, _rx, mut db_rx) = merc_world_db(5);
    let mut t = data::npc_data::default_template(GUARD_NPC);
    t.type_name = "Defender".into();
    world.data.npc_data.insert_for_test(t);
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(GARRISON_NPC));
    world.siege_guards.insert(
        CASTLE,
        vec![model::siege::StationedGuard {
            spawn: model::siege::SiegeSpawn {
                npc_id: GARRISON_NPC,
                x: 500,
                y: 500,
                z: 0,
                heading: 0,
            },
            respawn_delay: 60,
        }],
    );
    world.sieges.insert(CASTLE, siege_with_attacker(CASTLE));
    place(&mut world);
    let ticket = world.mercenaries[&CASTLE][0].ticket_oid;

    crate::game_loop::siege::start_siege(&mut world, CASTLE, 0);

    assert_eq!(npc_count(&mut world, GARRISON_NPC), 0, "no NPC garrison");
    assert_eq!(npc_count(&mut world, GUARD_NPC), 1, "the mercenary stands");
    let merc = world.sieges[&CASTLE].guards[0].oid;
    assert!(
        world
            .objects
            .has_component::<model::components::combat::Immobilized>(&merc),
        "a stationary ticket's mercenary does not walk"
    );
    assert!(
        !world
            .objects
            .has_component::<model::components::commerce::GroundItem>(&ticket),
        "the ticket left the ground"
    );
    assert!(!world.sieges[&CASTLE].guards[0].do_respawn);

    drain_db(&mut db_rx);
    crate::game_loop::siege::end_siege(&mut world, CASTLE);
    assert!(
        drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            db::DbCommand::ClearHiredSiegeGuards { castle_id: CASTLE }
        )),
        "the hired rows are spent"
    );
}

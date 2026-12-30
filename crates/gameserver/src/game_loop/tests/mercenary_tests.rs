//! Mercenary posting (`handlers/itemhandlers/MercTicket` +
//! `SiegeGuardManager`'s hired half).
//!
//! The 499 posting tickets across the nine castles were inert: `MercTicket` was
//! not in `ItemHandler`'s name match, so a ticket used on your own castle
//! grounds was consumed as a no-op and no defender ever appeared.

use super::*;
use crate::game_loop::character::inventory;

use crate::game_loop::siege::{handle_mercenary_confirm, use_mercenary_ticket};
use data::castle_siege_guards::SiegeGuardHolder;
use data::model::Player;
use data::model::clan::Clan;
use data::zone_data::{Zone, ZoneKind};

const CASTLE: i32 = 3;
const LORD: i32 = 9601;
const CID: u32 = 1;
const CLAN: i32 = 77;
/// Gludio's "Greater Mercenary Posting Ticket (Sword/Stationary)" pair.
const TICKET: i32 = 6038;
const GUARD_NPC: i32 = 35030;

fn siege_zone(castle_id: i32) -> Zone {
    Zone {
        id: 0,
        name: format!("test_siege_{castle_id}"),
        kind: ZoneKind::Siege,
        territory: Territory {
            form: data::spawn_data::ZoneForm::Cuboid {
                x1: -2000,
                x2: 2000,
                y1: -2000,
                y2: 2000,
            },
            min_z: -2000,
            max_z: 2000,
        },
        castle_id,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        sayune_shut: false,
        rules: Default::default(),
        teleport: None,
    }
}

/// A castle owned by `CLAN`, its siege zone, one guard row, and a lord standing
/// inside with a ticket and the `CS_MERCENARIES` privilege.
fn merc_world(max_npc_amount: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (world, rx, _db) = merc_world_db(max_npc_amount);
    (world, rx)
}

/// [`merc_world`], keeping the DB command receiver.
fn merc_world_db(max_npc_amount: i32) -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, _tx, db_rx, _link) = test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4600_0000..0x4600_0200;
    world.data.zone_data.insert(siege_zone(CASTLE));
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
    // Ownership lives on the clan (`Clan.castle_id`), which is what the
    // handler's `owns` check reads.
    world.clans.insert(
        CLAN,
        Clan {
            id: CLAN,
            name: "Owners".into(),
            leader_id: LORD,
            level: 5,
            reputation_score: 0,
            castle_id: CASTLE,
            members: Vec::new(),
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

/// **The posting loop.** Using a ticket asks for confirmation; answering yes
/// records the mercenary, drops the ticket that marks the spot, and spends one
/// from the bag.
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
        world.mercenaries.get(&CASTLE).is_none_or(|v| v.is_empty()),
        "and nothing is posted until it is answered"
    );

    handle_mercenary_confirm(&mut world, LORD, true);

    let posted = world.mercenaries.get(&CASTLE).expect("posted");
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].npc_id, GUARD_NPC, "the guard the ticket names");
    assert_ne!(posted[0].ticket_oid, 0, "the ticket marks the spot");
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&LORD)
            .unwrap()
            .count_of(TICKET),
        4,
        "one ticket spent"
    );
}

/// Declining leaves everything as it was — Java destroys the item only on the
/// yes branch.
#[test]
fn a_declined_ticket_is_kept() {
    let (mut world, _rx) = merc_world(5);
    let obj = ticket_oid(&world);

    use_mercenary_ticket(&mut world, CID, LORD, obj, TICKET);
    handle_mercenary_confirm(&mut world, LORD, false);

    assert!(world.mercenaries.get(&CASTLE).is_none_or(|v| v.is_empty()));
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&LORD)
            .unwrap()
            .count_of(TICKET),
        5,
        "the ticket is still in the bag"
    );
}

/// `isTooCloseToAnotherTicket` — 25 units. Two postings cannot share a spot.
#[test]
fn mercenaries_cannot_be_posted_on_top_of_each_other() {
    let (mut world, _rx) = merc_world(5);
    place(&mut world);
    assert_eq!(world.mercenaries[&CASTLE].len(), 1);

    // Same position → refused.
    place(&mut world);
    assert_eq!(
        world.mercenaries[&CASTLE].len(),
        1,
        "the second posting is too close"
    );

    // 30 units away → accepted.
    if let Some(p) = world.objects.get_component_mut::<Position>(&LORD) {
        p.x = 30;
    }
    place(&mut world);
    assert_eq!(world.mercenaries[&CASTLE].len(), 2, "far enough apart");
}

/// Round 10: `MercTicket`'s answer runs the too-close check before it looks
/// at the answer, so a "no" given next to another ticket still hears it.
#[test]
fn a_no_next_to_another_ticket_still_hears_it_is_too_close() {
    let (mut world, mut rx) = merc_world(5);
    place(&mut world);
    if let Some(p) = world.objects.get_component_mut::<Position>(&LORD) {
        p.x = 30;
    }
    let obj = ticket_oid(&world);
    use_mercenary_ticket(&mut world, CID, LORD, obj, TICKET);
    if let Some(p) = world.objects.get_component_mut::<Position>(&LORD) {
        p.x = 0;
    }
    drain(&mut rx);

    handle_mercenary_confirm(&mut world, LORD, false);

    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::POSITIONING_CANNOT_BE_DONE_HERE_BECAUSE_THE_DISTANCE_BETWEEN_MERCENARIES_IS_TOO_SHORT
    ));
    assert_eq!(world.mercenaries[&CASTLE].len(), 1);
}

/// `isAtNpcLimit` — the `<guard>` row's `npcMaxAmount` caps how many of that
/// ticket a castle may field.
#[test]
fn the_guard_row_caps_how_many_can_be_posted() {
    let (mut world, _rx) = merc_world(1);
    place(&mut world);

    if let Some(p) = world.objects.get_component_mut::<Position>(&LORD) {
        p.x = 500;
    }
    place(&mut world);

    assert_eq!(
        world.mercenaries[&CASTLE].len(),
        1,
        "npcMaxAmount = 1 means one"
    );
}

/// Only the owning clan, and only with `CS_MERCENARIES`: a member without it is
/// refused whatever else their rank allows, and one with it alone may post.
#[test]
fn posting_needs_the_owning_clan_and_the_privilege() {
    use data::model::clan::CS_MERCENARIES;
    for (who, clan_id, privs, may) in [
        ("an outsider", 0, CS_MERCENARIES, false),
        ("a member without it", CLAN, !CS_MERCENARIES, false),
        ("a member with it", CLAN, CS_MERCENARIES, true),
    ] {
        let (mut world, mut rx) = merc_world(5);
        // The leader has every privilege, so somebody else leads.
        world.clans.get_mut(&CLAN).unwrap().leader_id = LORD + 1;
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
            world.mercenaries.get(&CASTLE).map_or(0, |v| v.len()),
            usize::from(may),
            "{who}: the posting"
        );
    }
}

/// `castle.getSiege().isInProgress()` — postings are a between-sieges activity.
#[test]
fn mercenaries_cannot_be_posted_once_the_siege_starts() {
    let (mut world, _rx) = merc_world(5);
    let mut siege = model::siege::Siege::new(CASTLE);
    siege.in_progress = true;
    world.sieges.insert(CASTLE, siege);

    place(&mut world);

    assert!(world.mercenaries.get(&CASTLE).is_none_or(|v| v.is_empty()));
}

/// **The payoff.** A posting is only a row and a ticket on the ground until the
/// siege starts; then the mercenary stands up beside the stationed garrison
/// (`SiegeGuardManager.spawnSiegeGuard`'s hired half).
#[test]
fn posted_mercenaries_spawn_when_the_siege_starts() {
    let (mut world, _rx) = merc_world(5);
    let mut t = data::npc_data::default_template(GUARD_NPC);
    t.type_name = "Defender".into();
    t.name = "Mercenary".into();
    t.level = 60;
    t.base_hp_max = 3000.0;
    world.data.npc_data.insert_for_test(t);
    // `start_siege` is a no-op without a registered siege for the castle,
    // and calls the siege off without an attacker.
    world.sieges.insert(CASTLE, siege_with_attacker(CASTLE));
    place(&mut world);
    let spot = *world.objects.get_component::<Position>(&LORD).unwrap();

    let before = npc_count(&mut world, GUARD_NPC);
    crate::game_loop::siege::start_siege(&mut world, CASTLE, 0);

    assert_eq!(
        npc_count(&mut world, GUARD_NPC),
        before + 1,
        "the hired mercenary is on the field"
    );
    // `loadSiegeGuard`'s `spawn.setXYZ(row)` — the `z + 20` lift belongs to the
    // 3-second preview at posting time, not to the siege spawn.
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

/// A change of ownership in a siege wipes the former lord's postings — the
/// tickets on the ground and the map entry (`deleteTickets` +
/// `removeSiegeGuards`; the database rows are in
/// `a_capture_clears_the_old_owners_castle`).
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

    // The bell would already have cleared the tickets, so the siege is put
    // under way by hand.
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
        world.mercenaries.get(&CASTLE).is_none_or(|v| v.is_empty()),
        "postings gone"
    );
    assert!(
        !world
            .objects
            .has_component::<model::components::commerce::GroundItem>(&ticket_ground_oid),
        "and the ticket with them"
    );
}

/// Audits 4.1, 4.3, 4.4: a player-held castle is defended by its posted
/// mercenaries only — not the NPC garrison (`isHired = ownerId > 0`) — the
/// stationary ones stand still, the tickets leave the ground at the bell, and
/// the hired rows are spent when the siege ends.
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
    // A mercenary does not respawn.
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

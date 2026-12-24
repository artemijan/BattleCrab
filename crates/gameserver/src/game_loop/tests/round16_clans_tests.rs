//! Round 16, core-model batch 17: clans — the reputation zero crossing,
//! `ClanMember.calculatePledgeClass` (low and high clan levels, level-6
//! knights, the noble and hero floors), `Clan.setNewLeader` (the complete
//! mask, the clan window, the roster name), the village master's
//! `change_clan_leader` (no name, instant activation), the clan hall's stale
//! lease check, and the command channel room's creation order.

use super::*;

use crate::game_loop::clans;
use crate::network::server_packets::sm_ids;

fn install_clan(world: &mut World, clan_id: i32, member_oids: &[i32]) {
    let mut clan = test_clan(clan_id, member_oids[0]);
    clan.level = 5;
    clan.members = member_oids
        .iter()
        .map(|&o| {
            let mut m = clan_member_p(o);
            if o == member_oids[0] {
                m.power_grade = 1;
            }
            m
        })
        .collect();
    world.clans.insert(clan_id, clan);
    for (i, &oid) in member_oids.iter().enumerate() {
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.clan_id = clan_id;
            p.clan_leader = i == 0;
            p.clan_privs = if i == 0 {
                model::clan::ALL_CLAN_PRIVILEGES
            } else {
                0
            };
        }
    }
}

fn sm_ids_of(pkts: &[Vec<u8>]) -> Vec<i16> {
    ids_after_opcode(pkts, server_packets::opcodes::SYSTEM_MESSAGE)
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

// ---------------------------------------------------------------------------
// Reputation
// ---------------------------------------------------------------------------

/// `Clan.setReputationScore`: crossing below 0 tells the members their clan
/// skills are de-activated, climbing back to 0 or more that they are active
/// again; a move that stays on one side says nothing.
#[test]
fn the_reputation_zero_crossing_is_announced() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    world.clans.get_mut(&5000).unwrap().reputation_score = 100;
    drain(&mut rx);

    clans::add_clan_reputation(&mut world, 5000, -200);
    assert!(sm_ids_of(&drain(&mut rx)).contains(
        &sm_ids::SINCE_THE_CLAN_REPUTATION_HAS_DROPPED_BELOW_0_YOUR_CLAN_SKILL_S_WILL_BE_DE_ACTIVATED
    ));

    clans::add_clan_reputation(&mut world, 5000, -50);
    let ids = sm_ids_of(&drain(&mut rx));
    assert!(
        !ids.contains(
            &sm_ids::SINCE_THE_CLAN_REPUTATION_HAS_DROPPED_BELOW_0_YOUR_CLAN_SKILL_S_WILL_BE_DE_ACTIVATED
        ),
        "already below 0"
    );

    clans::add_clan_reputation(&mut world, 5000, 150);
    assert!(sm_ids_of(&drain(&mut rx)).contains(
        &sm_ids::CLAN_SKILLS_WILL_NOW_BE_ACTIVATED_SINCE_THE_CLAN_REPUTATION_IS_1_OR_HIGHER
    ));
    assert_eq!(world.clans[&5000].reputation_score, 0);
}

// ---------------------------------------------------------------------------
// Pledge class
// ---------------------------------------------------------------------------

/// `calculatePledgeClass`: a clan below level 4 takes the `default` arm (1);
/// levels 12-15 share level 11's row; level 6 has no knights, so a knight
/// member keeps 0 and a knight captain reads as a plain member.
#[test]
fn the_pledge_class_table_covers_every_clan_level() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002, 3003, 3004]);
    {
        let c = world.clans.get_mut(&5000).unwrap();
        c.members[2].pledge_type = model::clan::SUBUNIT_KNIGHT1;
        c.sub_pledges.insert(
            model::clan::SUBUNIT_KNIGHT2,
            model::clan::SubPledge {
                id: model::clan::SUBUNIT_KNIGHT2,
                name: "K".into(),
                leader_id: 3004,
            },
        );
    }
    let class = |world: &World, level: i32, oid: i32| {
        let mut c = world.clans[&5000].clone();
        c.level = level;
        c.pledge_class_of(oid)
    };
    for level in 0..=3 {
        assert_eq!(class(&world, level, 3001), 1, "level {level} leader");
        assert_eq!(class(&world, level, 3002), 1, "level {level} member");
    }
    for level in 12..=15 {
        assert_eq!(class(&world, level, 3001), 11, "level {level} leader");
        assert_eq!(class(&world, level, 3002), 8, "level {level} member");
        assert_eq!(class(&world, level, 3003), 6, "level {level} knight");
        assert_eq!(class(&world, level, 3004), 9, "level {level} captain");
    }
    assert_eq!(class(&world, 6, 3003), 0, "no knights at level 6");
    assert_eq!(class(&world, 6, 3004), 3, "a level-6 knight captain");
}

/// The tail of `calculatePledgeClass` (and `Player.restore` for the
/// clanless): a noble holds at least 5, a hero at least 8.
#[test]
fn nobles_and_heroes_keep_their_pledge_class_floor() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    world.clans.get_mut(&5000).unwrap().level = 2;
    world
        .objects
        .get_component_mut::<Player>(&3002)
        .unwrap()
        .is_noble = true;
    assert_eq!(clans::pledge_class_in(&world, 5000, 3001), 1);
    assert_eq!(clans::pledge_class_in(&world, 5000, 3002), 5, "noble");
    world
        .objects
        .get_component_mut::<Player>(&3002)
        .unwrap()
        .is_hero = true;
    assert_eq!(clans::pledge_class_in(&world, 5000, 3002), 8, "hero");
    assert_eq!(clans::pledge_class_in(&world, 0, 3002), 8, "clanless hero");
}

// ---------------------------------------------------------------------------
// setNewLeader
// ---------------------------------------------------------------------------

/// `Clan.setNewLeader`: the new leader holds `enableAll()` (the 24-bit
/// complete mask, not every bit), the clan window is reset, and the message
/// names the successor from the roster even when he is offline.
#[test]
fn a_leader_handover_resets_the_clan_window_and_names_the_successor() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002, 3009]);
    drain(&mut rx);

    assert!(clans::force_new_leader(&mut world, 5000, 3002));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3002)
            .unwrap()
            .clan_privs,
        model::clan::ALL_CLAN_PRIVILEGES
    );
    let pkts = drain(&mut rx);
    assert!(
        pkts.contains(&server_packets::pledge_show_member_list_delete_all()),
        "broadcastClanStatus"
    );

    drain(&mut rx);
    assert!(clans::force_new_leader(&mut world, 5000, 3009));
    let named = drain(&mut rx).into_iter().any(|p| {
        p[0] == server_packets::opcodes::SYSTEM_MESSAGE
            && i16::from_le_bytes([p[1], p[2]])
                == sm_ids::CLAN_LEADER_PRIVILEGES_HAVE_BEEN_TRANSFERRED_TO_C1
            && contains(&p, &utf16("P3009"))
    });
    assert!(named, "the offline successor is named");
}

/// `VillageMaster`'s `change_clan_leader` with no name asks for one, before
/// even the leader check.
#[test]
fn change_clan_leader_without_a_name_asks_for_one() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    drain(&mut rx);
    clans::handle_change_clan_leader(&mut world, 2, 3002, 0, "");
    assert_eq!(
        sm_ids_of(&drain(&mut rx)),
        vec![sm_ids::PLEASE_CREATE_YOUR_CLAN_NAME]
    );
}

/// `AltClanLeaderInstantActivation`: the village master hands the clan over
/// at once instead of stamping a nominee.
#[test]
fn instant_activation_hands_the_clan_over_at_once() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    world.cfg.character.alt_clan_leader_instant_activation = true;
    clans::handle_change_clan_leader(&mut world, 1, 3001, 0, "P3002");
    let clan = &world.clans[&5000];
    assert_eq!(clan.leader_id, 3002);
    assert_eq!(clan.new_leader_id, 0);
    assert!(
        world
            .objects
            .get_component::<Player>(&3002)
            .unwrap()
            .clan_leader
    );
}

// ---------------------------------------------------------------------------
// Clan hall lease
// ---------------------------------------------------------------------------

/// A lease check that fires before the due date is left over from an earlier
/// owner or arming (Java cancels it); it charges nothing.
#[test]
fn a_lease_check_before_the_due_date_charges_nothing() {
    const HALL: i32 = 27;
    let (mut world, _db, _l) = quest_test_world();
    world.clan_halls = crate::data::clan_hall_data::load_clan_halls(crate::data::DIST_GAME);
    let now = 1_800_000_000_000;
    world.forced_now_millis = Some(now);
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    let oid = world.alloc_object_id().unwrap();
    let catalog = &world.data.item_data;
    world.clans.get_mut(&5000).unwrap().warehouse.0.add_item(
        catalog,
        oid,
        crate::data::item_data::ADENA_ID,
        100_000_000,
    );
    let due = now + 5 * 86_400_000;
    {
        let h = world.clan_halls.get_mut(&HALL).unwrap();
        h.owner_id = 5000;
        h.paid_until = due;
    }

    clans::hall_auction::handle_lease_check(&mut world, HALL);
    assert_eq!(world.clan_halls[&HALL].paid_until, due);
    assert_eq!(
        world.clans[&5000]
            .warehouse
            .0
            .count_of(crate::data::item_data::ADENA_ID),
        100_000_000
    );

    world.forced_now_millis = Some(due);
    clans::hall_auction::handle_lease_check(&mut world, HALL);
    assert!(world.clan_halls[&HALL].paid_until > due, "due: charged");
}

// ---------------------------------------------------------------------------
// Command channel matching room
// ---------------------------------------------------------------------------

/// `CommandChannelMatchingRoom`'s constructor runs `addMember(leader)` (room
/// info, member list) before `onRoomCreation`'s message.
#[test]
fn a_cc_room_opens_its_window_before_the_created_message() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let party = make_party(&mut world, &[3001, 3002], LootRule::FindersKeepers);
    drain(&mut rx);
    crate::game_loop::party::command_channel::create_cc_room(&mut world, 3001, party);
    let pkts = drain(&mut rx);
    let info = pkts
        .iter()
        .position(|p| {
            p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_MPCC_ROOM_INFO
        })
        .expect("room info");
    let created = pkts
        .iter()
        .position(|p| {
            p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && i16::from_le_bytes([p[1], p[2]])
                    == sm_ids::THE_COMMAND_CHANNEL_MATCHING_ROOM_WAS_CREATED
        })
        .expect("created message");
    assert!(info < created);
}

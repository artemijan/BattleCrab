use super::*;
use commons::number::ToNumber;

use crate::game_loop::siege::{
    RegisterOutcome, check_can_register, is_registration_over, register,
};
use data::model::clan::Clan;
use data::model::siege::{Siege, SiegeClanType};
use data::siege_data::SiegeScheduleEntry;

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;
/// Epoch day is a Thursday (3), so a Sunday 16:00 slot is about 3.7 days out
/// and registration is open at `now = 0`.
const OPEN_NOW: i64 = 0;

const CASTLE: i32 = 1;
const OTHER_CASTLE: i32 = 2;

fn mk_clan(id: i32, level: i32, castle_id: i32, ally_id: i32) -> Clan {
    Clan {
        level,
        castle_id,
        ally_id,
        ..test_clan(id, id * 10)
    }
}

fn siege_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world.castles = vec![
        castle_row(CASTLE, "Gludio"),
        castle_row(OTHER_CASTLE, "Dion"),
    ];
    for id in [CASTLE, OTHER_CASTLE] {
        world.sieges.insert(id, Siege::new(id));
        world.data.siege_schedule.insert(
            id,
            SiegeScheduleEntry {
                weekday: 6,
                hour: 16,
                enabled: true,
            },
        );
    }
    (world, db, l)
}

fn attackers(world: &World, castle_id: i32) -> Vec<i32> {
    world.sieges[&castle_id]
        .clans
        .iter()
        .filter(|c| c.kind == SiegeClanType::Attacker)
        .map(|c| c.clan_id)
        .collect()
}

#[test]
fn each_registration_refusal_names_its_reason() {
    type SetUp = fn(&mut World);
    let alone: SetUp = |_| {};
    let registered_here: SetUp = |world| {
        register(world, CASTLE, 10, true, OPEN_NOW);
    };
    let registered_elsewhere: SetUp = |world| {
        register(world, OTHER_CASTLE, 10, true, OPEN_NOW);
    };
    let ally_owns_it: SetUp = |world| {
        world.clans.insert(99, mk_clan(99, 5, CASTLE, 7));
    };
    let rows = [
        (
            "level 4",
            alone,
            (4, 0, 0),
            true,
            RegisterOutcome::ClanTooLow,
            vec![],
        ),
        (
            "owns this castle",
            alone,
            (5, CASTLE, 0),
            true,
            RegisterOutcome::OwnerAutoRegistered,
            vec![],
        ),
        (
            "owns another castle",
            alone,
            (5, OTHER_CASTLE, 0),
            true,
            RegisterOutcome::OwnsAnotherCastle,
            vec![],
        ),
        (
            "registered here already",
            registered_here,
            (5, 0, 0),
            true,
            RegisterOutcome::AlreadyRegistered,
            vec![10],
        ),
        (
            "registered for the other Sunday castle",
            registered_elsewhere,
            (5, 0, 0),
            true,
            RegisterOutcome::AlreadyRegisteredSameDay,
            vec![],
        ),
        (
            "allied with the owner",
            ally_owns_it,
            (5, 0, 7),
            true,
            RegisterOutcome::AllianceWithOwner,
            vec![],
        ),
        (
            "defending an NPC's castle",
            alone,
            (5, 0, 0),
            false,
            RegisterOutcome::DefendingNpcCastle,
            vec![],
        ),
    ];
    for (label, set_up, (level, castle_id, ally_id), attacker, refusal, listed) in rows {
        let (mut world, _db, _l) = siege_world();
        world
            .clans
            .insert(10, mk_clan(10, level, castle_id, ally_id));
        set_up(&mut world);

        assert_eq!(
            check_can_register(&world, CASTLE, 10, attacker, OPEN_NOW),
            refusal,
            "{label}"
        );
        assert_eq!(
            register(&mut world, CASTLE, 10, attacker, OPEN_NOW),
            refusal,
            "{label}: registering"
        );
        assert_eq!(attackers(&world, CASTLE), listed, "{label}: the attackers");
    }
}

#[test]
fn registration_closes_24h_before_the_siege() {
    let (world, _db, _l) = siege_world();
    let slot = 3 * DAY_MS + 16 * HOUR_MS;

    assert!(
        !is_registration_over(&world, CASTLE, slot - 25 * HOUR_MS),
        "open 25 h before"
    );
    assert!(
        is_registration_over(&world, CASTLE, slot - 12 * HOUR_MS),
        "closed 12 h before"
    );
}

const LEADER: i32 = 8100;

fn join_body(castle_id: i32, attacker: i32, joining: i32) -> Vec<u8> {
    packet_body(&[&castle_id, &attacker, &joining])
}

/// Disable the schedules: the packet handlers read the real wall clock, and
/// this keeps registration open.
fn keep_registration_open(world: &mut World) {
    for e in world.data.siege_schedule.values_mut() {
        e.enabled = false;
    }
}

fn world_with_leader() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = siege_world();
    keep_registration_open(&mut world);
    world.clans.insert(10, mk_clan(10, 5, 0, 0));
    world.clans.get_mut(&10).unwrap().leader_id = LEADER;
    let rx = ingame_player(&mut world, 5, LEADER, 0, 0, 0);
    let p = world.player_mut(LEADER);
    p.clan_id = 10;
    p.clan_privs = 0;
    (world, rx)
}

fn sent_opcode(rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: u8) -> bool {
    drain_count(rx, opcode) > 0
}

#[test]
fn a_leader_registers_and_cancels_through_the_packet() {
    let (mut world, mut rx) = world_with_leader();

    crate::game_loop::siege::handle_request_join_siege(&mut world, 5, &join_body(CASTLE, 1, 1));
    assert_eq!(
        attackers(&world, CASTLE),
        vec![10],
        "registered as attacker"
    );
    assert!(
        sent_opcode(&mut rx, 0xC9),
        "the SiegeInfo window was sent back"
    );

    crate::game_loop::siege::handle_request_join_siege(&mut world, 5, &join_body(CASTLE, 1, 0));
    assert!(attackers(&world, CASTLE).is_empty(), "cancelled");
}

#[test]
fn a_join_request_without_the_privilege_is_not_authorized() {
    for clanless in [false, true] {
        let (mut world, mut rx) = world_with_leader();
        if clanless {
            world.player_mut(LEADER).clan_id = 0;
        } else {
            world.clans.get_mut(&10).unwrap().leader_id = 9999;
        }
        drain(&mut rx);

        crate::game_loop::siege::handle_request_join_siege(&mut world, 5, &join_body(CASTLE, 1, 1));

        assert!(
            has_system_message(
                &drain(&mut rx),
                server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT
            ),
            "clanless {clanless}"
        );
        assert!(
            attackers(&world, CASTLE).is_empty(),
            "clanless {clanless}: registered nothing"
        );
    }
}

fn confirm_body(castle_id: i32, clan_id: i32, approved: i32) -> Vec<u8> {
    packet_body(&[&castle_id, &clan_id, &approved])
}

#[test]
fn only_the_owner_decides_over_a_pending_defender() {
    for (label, owner, approved, after) in [
        ("approved", true, 1, Some(SiegeClanType::Defender)),
        ("refused", true, 0, None),
        (
            "not the owner",
            false,
            1,
            Some(SiegeClanType::DefenderPending),
        ),
    ] {
        let (mut world, _db, _l) = siege_world();
        keep_registration_open(&mut world);
        world.clans.insert(20, mk_clan(20, 5, CASTLE, 0));
        world.clans.get_mut(&20).unwrap().leader_id = LEADER;
        world.clans.insert(10, mk_clan(10, 5, 0, 0));
        assert_eq!(
            register(&mut world, CASTLE, 10, false, OPEN_NOW),
            RegisterOutcome::Approved,
            "{label}"
        );
        assert_eq!(
            siege_role(&world, CASTLE, 10),
            Some(SiegeClanType::DefenderPending),
            "{label}: a fresh defender waits for the owner"
        );
        if !owner {
            world.clans.get_mut(&20).unwrap().castle_id = 0;
        }
        let mut rx = ingame_player(&mut world, 5, LEADER, 0, 0, 0);
        world.player_mut(LEADER).clan_id = 20;

        crate::game_loop::siege::handle_request_confirm_siege_waiting_list(
            &mut world,
            5,
            &confirm_body(CASTLE, 10, approved),
        );

        assert_eq!(siege_role(&world, CASTLE, 10), after, "{label}");
        assert_eq!(
            sent_opcode(&mut rx, 0xCB),
            owner,
            "{label}: the defender list"
        );
    }
}

fn take_packet(rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: u8) -> Option<Vec<u8>> {
    drain(rx).into_iter().rfind(|p| p.first() == Some(&opcode))
}

#[test]
fn the_attacker_list_is_sent_on_request() {
    let (mut world, mut rx) = world_with_leader();
    register(&mut world, CASTLE, 10, true, OPEN_NOW);
    let _ = take_packet(&mut rx, 0);

    crate::game_loop::siege::handle_request_siege_attacker_list(&mut world, 5, &int_body(CASTLE));

    let pkt = take_packet(&mut rx, 0xCA).expect("attacker list sent");
    // Layout: opcode(1) + castleId,0,1,0 (16), so the clan count is at offset
    // 17.
    let count = i32::from_le_bytes(pkt[17..21].try_into().unwrap());
    assert_eq!(count, 1, "the one registered attacker is listed");

    crate::game_loop::siege::handle_request_siege_attacker_list(&mut world, 5, &int_body(99));
    assert!(
        take_packet(&mut rx, 0xCA).is_none(),
        "no attacker list for an unknown castle"
    );
}

fn set_time_body(castle_id: i32, time_secs: i32) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&castle_id.to_le_bytes());
    b.extend_from_slice(&time_secs.to_le_bytes());
    b
}

fn world_with_castle_owner() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = siege_world();
    world.clans.insert(10, mk_clan(10, 5, CASTLE, 0));
    world.clans.get_mut(&10).unwrap().leader_id = LEADER;
    let rx = ingame_player(&mut world, 5, LEADER, 0, 0, 0);
    world.player_mut(LEADER).clan_id = 10;
    world.castle_mut(CASTLE).unwrap().time_registration_over = false;
    (world, rx)
}

#[test]
fn only_the_owner_sets_the_siege_time_and_only_to_a_listed_hour() {
    use crate::game_loop::siege::next_siege_millis;
    for (label, owner, off, stored) in [
        ("a listed hour", true, 0, true),
        ("not on an allowed hour", true, 123_456, false),
        ("another clan's castle", false, 0, false),
    ] {
        let (mut world, mut rx) = world_with_castle_owner();
        if !owner {
            world.clans.get_mut(&10).unwrap().castle_id = 0;
            world.clans.insert(99, mk_clan(99, 5, CASTLE, 0));
        }
        let chosen = next_siege_millis(commons::util::now_millis(), 6, 16) + off;

        crate::game_loop::siege::handle_request_set_castle_siege_time(
            &mut world,
            5,
            &set_time_body(CASTLE, (chosen / 1000).to_i32()),
        );

        let castle = world.castle(CASTLE).unwrap();
        assert_eq!(
            castle.siege_date,
            if stored { chosen } else { 0 },
            "{label}: the stored date"
        );
        assert_eq!(
            castle.time_registration_over, stored,
            "{label}: the window closes with a choice only"
        );
        if stored {
            assert!(
                sent_opcode(&mut rx, 0xC9),
                "{label}: the SiegeInfo window was refreshed"
            );
        }
    }
}

#[test]
fn siege_info_offers_the_hour_list_when_open() {
    let (mut world, mut rx) = world_with_castle_owner();
    world.cfg.feature.siege_hour_list = vec![16, 20];
    let day = 20_000 * DAY_MS;
    let set = |world: &mut World, over: bool| {
        let castle = world.castle_mut(CASTLE).unwrap();
        castle.siege_date = day + 18 * HOUR_MS;
        castle.time_registration_over = over;
    };
    let mut dates = |world: &World| -> Vec<i64> {
        drain(&mut rx);
        crate::game_loop::siege::list_register_clan(world, 5, LEADER, CASTLE);
        let pkt = take_packet(&mut rx, 0xC9).expect("SiegeInfo sent");
        let mut r = commons::network::PacketReader::new(&pkt[1..]);
        assert_eq!(r.read_i32(), Some(CASTLE));
        assert_eq!(r.read_i32(), Some(1), "the owner may set the time");
        assert_eq!(r.read_i32(), Some(10), "the owning clan");
        r.read_string().unwrap();
        r.read_string().unwrap();
        r.read_i32().unwrap();
        r.read_string().unwrap();
        r.read_i32().unwrap();
        std::iter::from_fn(|| r.read_i32().map(i64::from)).collect()
    };

    set(&mut world, false);
    let at = |hour: i64| (day + hour * HOUR_MS) / 1000;
    assert_eq!(dates(&world), [0, 2, at(16), at(20)], "no date, two hours");
    set(&mut world, true);
    assert_eq!(dates(&world), [at(18), 0], "the date, no hours");
}

#[test]
fn the_death_window_offers_the_siege_restart_buttons() {
    use crate::game_loop::combat::death::die_options;
    use data::model::siege::{Siege, SiegeClanType};

    const DEF: i32 = 8801;
    const ATK: i32 = 8802;
    const POS: (i32, i32, i32) = (-17964, 110_730, -1000);

    let (mut world, _tx, _db, _l) = test_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    let (x, y, z) = POS;
    let _d = ingame_player(&mut world, 1, DEF, x, y, z);
    let _a = ingame_player(&mut world, 2, ATK, x, y, z);
    for oid in [DEF, ATK] {
        world.position_mut(oid).z = z;
    }
    world.player_mut(DEF).clan_id = 500;
    world.player_mut(ATK).clan_id = 700;

    assert!(!die_options(&world, DEF).to_castle);
    assert!(!die_options(&world, ATK).to_outpost);

    let mut siege = Siege::new(1);
    siege.in_progress = true;
    siege.add_clan(500, SiegeClanType::Defender);
    siege.add_clan(700, SiegeClanType::Attacker);
    world.sieges.insert(1, siege);

    let defender = die_options(&world, DEF);
    assert!(
        defender.to_castle,
        "a registered defender restarts at the castle"
    );
    assert!(!defender.to_outpost);

    assert!(
        !die_options(&world, ATK).to_outpost,
        "no base camp, no button"
    );
    world.sieges.get_mut(&1).unwrap().flags.push((700, 90_001));
    let attacker = die_options(&world, ATK);
    assert!(
        attacker.to_outpost,
        "with a flag planted, the HQ button appears"
    );
    assert!(
        !attacker.to_castle,
        "and an attacker is not offered the castle"
    );
}

#[test]
fn the_death_window_offers_the_ordinary_restart_buttons() {
    use crate::game_loop::combat::death::die_options;

    const OID: i32 = 8803;
    let (mut world, _tx, _db, _l) = test_world();
    let _p = ingame_player(&mut world, 1, OID, 0, 0, 0);

    let base = die_options(&world, OID);
    assert!(base.to_village, "the village button is the default");
    assert!(!base.to_clan_hall && !base.to_castle);

    world.player_mut(OID).revive_request = Some(model::ReviveRequest {
        reviver: 1,
        restore_percent: 50.0,
        hp_percent: 70,
        mp_percent: 70,
        cp_percent: 0,
        is_pet: false,
    });
    assert!(
        die_options(&world, OID).to_village,
        "canRevive() && !isPendingRevive()"
    );
    world.player_mut(OID).revive_request = None;

    world.player_mut(OID).clan_id = 500;
    world.clans.insert(500, mk_clan(500, 5, 3, 0));
    assert!(die_options(&world, OID).to_castle);

    assert!(!die_options(&world, OID).to_clan_hall);
    let mut halls = data::clan_hall_data::load_clan_halls(data::DIST_GAME);
    let first = *halls.keys().next().expect("the dist has clan halls");
    halls.get_mut(&first).unwrap().owner_id = 500;
    world.clan_halls = halls;
    assert!(
        die_options(&world, OID).to_clan_hall,
        "the clan owns a hall, so the hideout button appears"
    );
}

#[test]
fn a_spoiled_corpse_is_marked_sweepable_in_its_die_packet() {
    const KILLER: i32 = 8804;
    const MOB: i32 = 0x4000_0777;

    // The `sweepable` dword sits after the opcode, object id and the four
    // village/hall/castle/outpost flags.
    let sweepable_of = |pkts: &[Vec<u8>]| -> Option<i32> {
        pkts.iter()
            .find(|p| p[0] == server_packets::opcodes::DIE)
            .map(|p| i32::from_le_bytes(p[21..25].try_into().unwrap()))
    };

    let die_flag = |spoiled: bool, loot: Option<Vec<(i32, i64)>>| {
        let (mut world, _tx, _db, _l) = test_world();
        let mut rx = ingame_player(&mut world, 1, KILLER, 0, 0, 0);
        add_test_npc(&mut world, MOB, 20001, "Monster", 5, 0, 0, 0);
        if spoiled {
            // A plundered mob keeps what Plunder left instead of rolling its
            // spoil list again at death, which pins the loot here.
            let npc = world.comp_mut::<model::npc::Npc>(MOB);
            npc.spoiler_object_id = KILLER;
            npc.plundered = true;
            npc.sweep_items = loot;
        }
        drain(&mut rx);
        crate::game_loop::npc::death::npc_do_die(&mut world, MOB, KILLER);
        sweepable_of(&drain(&mut rx)).expect("a Die packet was broadcast")
    };

    assert_eq!(
        die_flag(false, None),
        0,
        "an unspoiled corpse is not sweepable"
    );
    assert_eq!(
        die_flag(true, Some(vec![(57, 1)])),
        1,
        "a spoiled one with loot waiting is"
    );
    assert_eq!(
        die_flag(true, None),
        0,
        "a spoiled one with nothing left to sweep is not"
    );
}

/// The battlefield spans x -500..500; only the part from 100 on is HQ ground.
fn start_siege_with_hq_ground(world: &mut World, clan: i32) {
    insert_siege_zone(world, CASTLE, -500, 500, -500, 500);
    world.data.zone_data.insert(data::zone_data::Zone {
        castle_id: CASTLE,
        ..cuboid_zone(data::zone_data::ZoneKind::Hq, (100, 500), (-500, 500))
    });
    let mut siege = Siege::new(CASTLE);
    siege.in_progress = true;
    siege.add_clan(clan, SiegeClanType::Attacker);
    world.sieges.insert(CASTLE, siege);
}

#[test]
fn a_headquarters_needs_an_hq_zone() {
    const LEADER: i32 = 8810;
    const CLAN: i32 = 700;

    let (mut world, _tx, _db, _l) = test_world();
    world.id_pool = 0x6000_0000..0x6000_1000;
    start_siege_with_hq_ground(&mut world, CLAN);
    let mut t = data::npc_data::default_template(35062);
    t.type_name = "Npc".into();
    t.base_hp_max = 100.0;
    world.data.npc_data.insert_for_test(t);

    let mut rx = ingame_player(&mut world, 1, LEADER, 0, 0, 0);
    world.player_mut(LEADER).clan_id = CLAN;
    let mut clan = mk_clan(CLAN, 5, 0, 0);
    clan.leader_id = LEADER;
    world.clans.insert(CLAN, clan);
    drain(&mut rx);

    assert!(
        !crate::game_loop::siege::place_siege_flag(&mut world, LEADER, false),
        "no camp outside an HQ zone"
    );
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOU_CANNOT_SET_UP_A_BASE_HERE),
        "and the client is told why"
    );
    assert_eq!(world.sieges[&CASTLE].flag_count(CLAN), 0);

    world.position_mut(LEADER).x = 200;
    assert!(crate::game_loop::siege::place_siege_flag(
        &mut world, LEADER, false
    ));
    assert_eq!(world.sieges[&CASTLE].flag_count(CLAN), 1, "camp planted");
}

#[test]
fn each_registration_refusal_sends_its_own_message() {
    use network::server_packets::sm_ids;

    let (mut world, mut rx) = world_with_leader();
    drain(&mut rx);
    crate::game_loop::siege::handle_request_join_siege(&mut world, 5, &join_body(CASTLE, 0, 1));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&sm_ids::S1_2),
        "the NPC-castle refusal is a text line, not a message id"
    );

    let (mut world, mut rx) = world_with_leader();
    world.clans.insert(99, mk_clan(99, 5, CASTLE, 7));
    world.clans.get_mut(&10).unwrap().ally_id = 7;
    drain(&mut rx);
    crate::game_loop::siege::handle_request_join_siege(&mut world, 5, &join_body(CASTLE, 1, 1));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &sm_ids::YOU_CANNOT_REGISTER_AS_AN_ATTACKER_BECAUSE_YOU_ARE_IN_AN_ALLIANCE_WITH_THE_CASTLE_OWNING_CLAN
        ),
        "the ally is told why"
    );

    let (mut world, mut rx) = world_with_leader();
    world.clans.get_mut(&10).unwrap().dissolving_expiry_time =
        commons::util::now_millis() + 86_400_000;
    drain(&mut rx);
    crate::game_loop::siege::handle_request_join_siege(&mut world, 5, &join_body(CASTLE, 1, 1));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &sm_ids::YOUR_CLAN_MAY_NOT_REGISTER_TO_PARTICIPATE_IN_A_SIEGE_WHILE_UNDER_A_GRACE_PERIOD_OF_THE_CLAN_S_DISSOLUTION
        ),
        "a dissolving clan is told why"
    );
    assert!(
        attackers(&world, CASTLE).is_empty(),
        "and is not registered"
    );
}

#[test]
fn falling_in_a_siege_brings_battleground_death_syndrome() {
    use crate::game_loop::combat::death::{do_revive, player_do_die};
    const FIGHTER: i32 = 8851;
    const ONLOOKER: i32 = 8852;
    const POS: (i32, i32, i32) = (-17964, 110_730, -1000);
    let (mut world, _tx, _db, _l) = test_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    world.data.skill_data = data::dist::skills_owned();
    for (client, oid) in [(1, FIGHTER), (2, ONLOOKER)] {
        let _rx = ingame_player(&mut world, client, oid, POS.0, POS.1, POS.2);
    }
    world.player_mut(FIGHTER).siege_side = CASTLE;
    let mut siege = Siege::new(CASTLE);
    siege.in_progress = true;
    world.sieges.insert(CASTLE, siege);
    let level = |w: &World, oid: i32| effects::maybe_buff_level(w, oid, 5660);

    player_do_die(&mut world, FIGHTER, ONLOOKER);
    assert_eq!(level(&world, FIGHTER), Some(1));
    do_revive(&mut world, FIGHTER);
    player_do_die(&mut world, FIGHTER, ONLOOKER);
    assert_eq!(level(&world, FIGHTER), Some(2));

    player_do_die(&mut world, ONLOOKER, FIGHTER);
    assert_eq!(level(&world, ONLOOKER), None, "not registered");
}

/// The third and fourth ints of the defender list (0xCB) are the page count and
/// this page: page 0 starts the list and the last page ends it, whatever the
/// castle's state.
#[test]
fn the_defender_list_is_one_page_of_the_owner_and_the_defenders() {
    let (mut world, mut rx) = world_with_leader();
    world.clans.get_mut(&10).unwrap().castle_id = CASTLE;
    world.clans.insert(20, mk_clan(20, 5, 0, 0));
    register(&mut world, CASTLE, 20, false, OPEN_NOW);
    for (owned, over) in [(true, false), (true, true), (false, true)] {
        world.clans.get_mut(&10).unwrap().castle_id = if owned { CASTLE } else { 0 };
        world.castle_mut(CASTLE).unwrap().time_registration_over = over;
        let _ = take_packet(&mut rx, 0);
        crate::game_loop::siege::handle_request_siege_defender_list(
            &mut world,
            5,
            &int_body(CASTLE),
        );
        let pkt = take_packet(&mut rx, 0xCB).expect("defender list sent");
        // Layout: opcode(1) + castleId,0,pages,page (16), then the clan count.
        let int = |at: usize| i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap());
        assert_eq!((int(9), int(13)), (1, 0), "owned {owned}, over {over}");
        assert_eq!(
            int(17),
            1 + i32::from(owned),
            "owned {owned}, over {over}: the pending defender, and the owner"
        );
    }
}

#[test]
fn the_headquarters_cast_is_refused_up_front() {
    use crate::game_loop::skills::conditions::{RefusalLine, check_cast};
    use data::model::skill::condition::SkillCondition;

    const LEADER: i32 = 8820;
    const MEMBER: i32 = 8821;
    const CLAN: i32 = 700;

    enum Verdict {
        Ok,
        Generic,
        NotHere,
        Other,
    }

    let (mut world, _tx, _db, _l) = test_world();
    start_siege_with_hq_ground(&mut world, CLAN);
    let _l_rx = ingame_player(&mut world, 1, LEADER, 0, 0, 0);
    let _m_rx = ingame_player(&mut world, 2, MEMBER, 200, 0, 0);
    for oid in [LEADER, MEMBER] {
        world.player_mut(oid).clan_id = CLAN;
    }
    let mut clan = mk_clan(CLAN, 5, 0, 0);
    clan.leader_id = LEADER;
    world.clans.insert(CLAN, clan);

    let skill = data::model::skill::Skill {
        conditions: vec![SkillCondition::BuildCamp],
        ..Default::default()
    };
    let verdict = |world: &World, caster: i32| match check_cast(world, caster, &skill, caster) {
        Ok(()) => Verdict::Ok,
        Err(r) => match r.0 {
            None => Verdict::Generic,
            Some(RefusalLine::Sm(id))
                if id == server_packets::sm_ids::YOU_CANNOT_SET_UP_A_BASE_HERE =>
            {
                Verdict::NotHere
            }
            Some(_) => Verdict::Other,
        },
    };

    assert!(
        matches!(verdict(&world, MEMBER), Verdict::Generic),
        "only the leader may build"
    );
    assert!(
        matches!(verdict(&world, LEADER), Verdict::NotHere),
        "not outside the HQ patch"
    );
    world.position_mut(LEADER).x = 200;
    assert!(
        matches!(verdict(&world, LEADER), Verdict::Ok),
        "on the patch"
    );
    world
        .sieges
        .get_mut(&CASTLE)
        .unwrap()
        .add_flag(CLAN, 0x6000_0001);
    assert!(
        matches!(verdict(&world, LEADER), Verdict::Generic),
        "one headquarters per clan (MaxFlags = 1)"
    );
}

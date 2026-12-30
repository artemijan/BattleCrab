//! Player-facing siege registration (G24) — the `checkIfCanRegister` ladder and
//! the register / approve / remove operations.

use super::*;

use crate::game_loop::siege::{
    RegisterOutcome, check_can_register, is_registration_over, register,
};
use data::model::clan::Clan;
use data::model::siege::{Siege, SiegeClanType};
use data::siege_data::SiegeScheduleEntry;

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;
/// Epoch is Thursday(3); a Sunday(6)@16:00 slot is ~3.7 days out, so with
/// `now = 0` registration is comfortably open.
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

/// A world with two Sunday@16:00 castles and their (empty) sieges.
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

/// `checkIfCanRegister`, one refusal a row: a clan below `Siege.ini
/// SiegeClanMinLevel` (5); the castle's owner, already on the defence; the owner
/// of another castle; a second registration; **a second siege on the same day**;
/// an ally of the castle's owner attacking; and the defence of a castle held by
/// an NPC, where there is no owner to side with. A refusal registers nothing.
#[test]
fn each_registration_refusal_names_its_reason() {
    type SetUp = fn(&mut World);
    let alone: SetUp = |_| {};
    let registered_here: SetUp = |world| {
        register(world, CASTLE, 10, true, OPEN_NOW);
    };
    let registered_there: SetUp = |world| {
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
            vec![10], // still just the one
        ),
        (
            "registered for the other Sunday castle",
            registered_there,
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

/// **Registration closes 24 h before the siege.** Open a day and a half out,
/// shut half a day out.
#[test]
fn registration_closes_24h_before_the_siege() {
    let (world, _db, _l) = siege_world();
    let slot = 3 * DAY_MS + 16 * HOUR_MS; // the first Sunday@16:00 after epoch

    assert!(
        !is_registration_over(&world, CASTLE, slot - 25 * HOUR_MS),
        "open 25 h before"
    );
    assert!(
        is_registration_over(&world, CASTLE, slot - 12 * HOUR_MS),
        "closed 12 h before"
    );
}

// ---------------------------------------------------------------------------
// Reachability — the RequestJoinSiege (0xAD) packet handler
// ---------------------------------------------------------------------------

const LEADER: i32 = 8100;

/// Build a `RequestJoinSiege` body: castleId, isAttacker, isJoining.
fn join_body(castle_id: i32, attacker: i32, joining: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(castle_id);
    w.write_i32(attacker);
    w.write_i32(joining);
    w.into_bytes()
}

/// Disable the schedules so `is_registration_over` (which reads the real
/// wall-clock in the packet handlers) is deterministically **open** — the 24 h
/// window is exercised separately by `registration_closes_24h_before_the_siege`.
fn keep_registration_open(world: &mut World) {
    for e in world.data.siege_schedule.values_mut() {
        e.enabled = false;
    }
}

/// A clan leader with `world`, a `SiegeInfo`-capable clan and an ingame session.
fn world_with_leader() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = siege_world();
    keep_registration_open(&mut world);
    world.clans.insert(10, mk_clan(10, 5, 0, 0));
    world.clans.get_mut(&10).unwrap().leader_id = LEADER; // the player is the leader
    let rx = ingame_player(&mut world, 5, LEADER, 0, 0, 0);
    let p = world.player_mut(LEADER);
    p.clan_id = 10;
    p.clan_privs = 0; // leader, so privileges are implicit
    // `_db`/`_l` drop here; the world's db sends then no-op (best-effort, as in
    // the production path).
    (world, rx)
}

fn sent_opcode(rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: u8) -> bool {
    drain_count(rx, opcode) > 0
}

/// **A clan leader registers through the packet**: `RequestJoinSiege` lands the
/// clan on the siege and the refreshed `SiegeInfo` window (0xC9) goes back;
/// `isJoining == 0` takes it off again.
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

/// `RequestJoinSiege`'s `hasAccess(CS_MANAGE_SIEGE)` comes first: a member who
/// neither leads the clan nor holds the privilege, and a clanless player, are
/// told `YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT`, and nothing is registered.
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

// ---------------------------------------------------------------------------
// Reachability — RequestConfirmSiegeWaitingList (0xAE), owner approval
// ---------------------------------------------------------------------------

/// Build a `RequestConfirmSiegeWaitingList` body: castleId, clanId, approved.
fn confirm_body(castle_id: i32, clan_id: i32, approved: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(castle_id);
    w.write_i32(clan_id);
    w.write_i32(approved);
    w.into_bytes()
}

fn kind_of(world: &World, castle_id: i32, clan_id: i32) -> Option<SiegeClanType> {
    world.sieges[&castle_id]
        .clans
        .iter()
        .find(|c| c.clan_id == clan_id)
        .map(|c| c.kind)
}

/// **The owner's leader decides over a pending defender through the packet.** A
/// clan that signs up for the defence only waits; approved, it becomes a full
/// defender, refused it is taken off, and either way the defender list (0xCB)
/// is sent. The leader of a clan that does not own the castle changes nothing.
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
        // Clan 20, led by the acting player, owns the castle while 10 signs up.
        world.clans.insert(20, mk_clan(20, 5, CASTLE, 0));
        world.clans.get_mut(&20).unwrap().leader_id = LEADER;
        world.clans.insert(10, mk_clan(10, 5, 0, 0));
        assert_eq!(
            register(&mut world, CASTLE, 10, false, OPEN_NOW),
            RegisterOutcome::Approved,
            "{label}"
        );
        assert_eq!(
            kind_of(&world, CASTLE, 10),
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

        assert_eq!(kind_of(&world, CASTLE, 10), after, "{label}");
        assert_eq!(
            sent_opcode(&mut rx, 0xCB),
            owner,
            "{label}: the defender list"
        );
    }
}

// ---------------------------------------------------------------------------
// Reachability — RequestSiegeAttackerList (0xAB) / RequestSiegeDefenderList (0xAC)
// ---------------------------------------------------------------------------

/// Drain `rx` and return the last packet with the given opcode, if any.
fn take_packet(rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: u8) -> Option<Vec<u8>> {
    drain(rx).into_iter().rfind(|p| p.first() == Some(&opcode))
}

/// **The attacker list (0xCA) answers a `RequestSiegeAttackerList` (0xAB)** with
/// the castle's registered attacker clans.
#[test]
fn the_attacker_list_is_sent_on_request() {
    let (mut world, mut rx) = world_with_leader();
    register(&mut world, CASTLE, 10, true, OPEN_NOW); // clan 10 attacks CASTLE
    let _ = take_packet(&mut rx, 0); // flush login/register chatter

    crate::game_loop::siege::handle_request_siege_attacker_list(&mut world, 5, &int_body(CASTLE));

    let pkt = take_packet(&mut rx, 0xCA).expect("attacker list sent");
    // Layout: opcode(1) + castleId,0,1,0 (16) → the clan count at offset 17.
    let count = i32::from_le_bytes(pkt[17..21].try_into().unwrap());
    assert_eq!(count, 1, "the one registered attacker is listed");

    // An unknown castle is ignored (Java's `getCastleById == null -> return`).
    crate::game_loop::siege::handle_request_siege_attacker_list(&mut world, 5, &int_body(99));
    assert!(
        take_packet(&mut rx, 0xCA).is_none(),
        "no attacker list for an unknown castle"
    );
}

// ---------------------------------------------------------------------------
// Owner set-siege-time (RequestSetCastleSiegeTime, 0xAF)
// ---------------------------------------------------------------------------

/// A `RequestSetCastleSiegeTime` body: castle id + the chosen time in seconds.
fn set_time_body(castle_id: i32, time_secs: i32) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&castle_id.to_le_bytes());
    b.extend_from_slice(&time_secs.to_le_bytes());
    b
}

/// The owner leader of CASTLE with the time-registration window open, ingame.
fn world_with_castle_owner() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = siege_world();
    world.clans.insert(10, mk_clan(10, 5, CASTLE, 0)); // clan 10 owns CASTLE
    world.clans.get_mut(&10).unwrap().leader_id = LEADER;
    let rx = ingame_player(&mut world, 5, LEADER, 0, 0, 0);
    world.player_mut(LEADER).clan_id = 10;
    // Open the window (default is closed).
    world.castle_mut(CASTLE).unwrap().time_registration_over = false;
    (world, rx)
}

/// **The owner picks the siege hour**: a `SIEGE_HOUR_LIST` slot is stored, the
/// window closes and the refreshed `SiegeInfo` (0xC9) goes back. Any other time,
/// or a leader whose clan does not own the castle, changes nothing.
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
        // CASTLE = the Sunday 16:00 slot.
        let chosen = next_siege_millis(commons::util::now_millis(), 6, 16) + off;

        crate::game_loop::siege::handle_request_set_castle_siege_time(
            &mut world,
            5,
            &set_time_body(CASTLE, (chosen / 1000) as i32),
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

/// **`SiegeInfo` offers the hour list while the window is open**: each
/// `SIEGE_HOUR_LIST` hour on the day of the siege, in place of the date. Once
/// the window closes the owner reads the fixed date.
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
    // The packet's fields past the owner's and the current time.
    let mut dates = |world: &World| -> Vec<i64> {
        drain(&mut rx);
        crate::game_loop::siege::list_register_clan(world, 5, LEADER, CASTLE);
        let pkt = take_packet(&mut rx, 0xC9).expect("SiegeInfo sent");
        let mut r = commons::network::PacketReader::new(&pkt[1..]);
        assert_eq!(r.read_i32(), Some(CASTLE));
        assert_eq!(r.read_i32(), Some(1), "the owner may set the time");
        assert_eq!(r.read_i32(), Some(10), "the owning clan");
        r.read_string().unwrap(); // clan name
        r.read_string().unwrap(); // its leader
        r.read_i32().unwrap(); // ally id
        r.read_string().unwrap(); // ally name
        r.read_i32().unwrap(); // now
        std::iter::from_fn(|| r.read_i32().map(i64::from)).collect()
    };

    set(&mut world, false);
    let at = |hour: i64| (day + hour * HOUR_MS) / 1000;
    assert_eq!(dates(&world), [0, 2, at(16), at(20)], "no date, two hours");
    set(&mut world, true);
    assert_eq!(dates(&world), [at(18), 0], "the date, no hours");
}

// ---------------------------------------------------------------------------
// The death window's restart buttons (Java `Die`'s constructor)
// ---------------------------------------------------------------------------

/// **The client only sends a `RequestRestartPoint` for a button it was told
/// exists.** Every flag in the `Die` packet was a hard-coded 0, which made
/// `clanhall_restart_location` and `siege_restart_location` — both fully
/// implemented — unreachable in play: a defender could never pick "to castle",
/// an attacker never "to siege HQ".
#[test]
fn the_death_window_offers_the_siege_restart_buttons() {
    use crate::game_loop::combat::death::die_options;
    use data::model::siege::{Siege, SiegeClanType};

    const DEF: i32 = 8801;
    const ATK: i32 = 8802;
    // Inside castle 1's siege zone.
    const POS: (i32, i32, i32) = (-17964, 110730, -1000);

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

    // No siege yet: neither button.
    assert!(!die_options(&world, DEF).to_castle);
    assert!(!die_options(&world, ATK).to_outpost);

    let mut siege = Siege::new(1);
    siege.in_progress = true;
    siege.add_clan(500, SiegeClanType::Defender);
    siege.add_clan(700, SiegeClanType::Attacker);
    world.sieges.insert(1, siege);

    // The defender is offered the castle even though their clan owns none.
    let d = die_options(&world, DEF);
    assert!(d.to_castle, "a registered defender restarts at the castle");
    assert!(!d.to_outpost);

    // The attacker gets the HQ button **only while a flag stands** — Java reads
    // `!siegeClan.getFlag().isEmpty()`, so a razed base camp removes it rather
    // than offering a respawn that would fail.
    assert!(
        !die_options(&world, ATK).to_outpost,
        "no base camp, no button"
    );
    world.sieges.get_mut(&1).unwrap().flags.push((700, 90_001));
    let a = die_options(&world, ATK);
    assert!(a.to_outpost, "with a flag planted, the HQ button appears");
    assert!(!a.to_castle, "and an attacker is not offered the castle");
}

/// The non-siege flags: `to_village` also while a resurrection is proposed
/// (`isPendingRevive` is the restart already chosen, not the dialog),
/// `to_clan_hall` when the clan owns a
/// hall, `to_castle` when it owns a castle anywhere on the map.
#[test]
fn the_death_window_offers_the_ordinary_restart_buttons() {
    use crate::game_loop::combat::death::die_options;

    const OID: i32 = 8803;
    let (mut world, _tx, _db, _l) = test_world();
    let _p = ingame_player(&mut world, 1, OID, 0, 0, 0);

    let base = die_options(&world, OID);
    assert!(base.to_village, "the village button is the default");
    assert!(!base.to_clan_hall && !base.to_castle);

    // A pending resurrection proposal leaves "to village" lit.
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

    // Owning a castle lights the castle button anywhere on the map.
    world.player_mut(OID).clan_id = 500;
    world.clans.insert(500, mk_clan(500, 5, 3, 0));
    assert!(die_options(&world, OID).to_castle);

    // …and owning a clan hall lights that one.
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

/// **A spoiled corpse advertises itself as sweepable.** Java's
/// `_isSweepable = isAttackable() && isSweepActive()`; the port wrote a hard 0,
/// so the client never knew the loot was there.
#[test]
fn a_spoiled_corpse_is_marked_sweepable_in_its_die_packet() {
    const KILLER: i32 = 8804;
    const MOB: i32 = 0x4000_0777;

    // The `sweepable` dword sits after the opcode, object id and the three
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
            // The flag is `isSweepActive()`, loot actually waiting.
            // A plundered mob keeps what Plunder left rather than rolling
            // its spoil list again at death, which pins the loot here.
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

/// `BuildCampSkillCondition`'s last gate: a headquarters may only be planted
/// inside one of the battlefield's marked HQ patches (`castle_hq.xml`, 19 of
/// them across the castles). The zone kind was never parsed, so a base camp
/// could previously go up anywhere on the field.
#[test]
fn a_headquarters_needs_an_hq_zone() {
    const LEADER: i32 = 8810;
    const CLAN: i32 = 700;

    let (mut world, _tx, _db, _l) = test_world();
    world.id_pool = 0x6000_0000..0x6000_1000;
    // The battlefield spans x −500..500; only its right half is HQ ground.
    insert_siege_zone(&mut world, CASTLE, -500, 500, -500, 500);
    insert_hq_zone(&mut world, CASTLE, 100, 500, -500, 500);
    // A live siege the clan is registered to attack.
    let mut siege = Siege::new(CASTLE);
    siege.in_progress = true;
    siege.add_clan(CLAN, SiegeClanType::Attacker);
    world.sieges.insert(CASTLE, siege);
    // The HQ flag NPC template.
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

    // Outside the HQ patch (x = 0): refused, with the message that names why.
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

    // Step onto the patch (x = 200) and it goes up.
    world.position_mut(LEADER).x = 200;
    assert!(crate::game_loop::siege::place_siege_flag(
        &mut world, LEADER, false
    ));
    assert_eq!(world.sieges[&CASTLE].flag_count(CLAN), 1, "camp planted");
}

// ---------------------------------------------------------------------------
// Refusal feedback — the player must be told *why* (G24)
// ---------------------------------------------------------------------------

/// **Every refusal now says something.** Five of Java's registration refusals
/// went out as silence: the window simply did not change, so a player could not
/// tell "the deadline passed" from "you are allied with the owner".
///
/// Two of the five are not plain SystemMessage ids, which is why they lagged —
/// the deadline message carries a **castle-name parameter**, and the NPC-castle
/// refusal is a `sendMessage` free-text line in Java with no id at all.
#[test]
fn each_registration_refusal_sends_its_own_message() {
    use network::server_packets::sm_ids;

    // Defending an NPC-held castle → Java's free-text line, delivered as
    // S1_2 because there is no message id for it.
    let (mut world, mut rx) = world_with_leader();
    drain(&mut rx);
    crate::game_loop::siege::handle_request_join_siege(&mut world, 5, &join_body(CASTLE, 0, 1));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&sm_ids::S1_2),
        "the NPC-castle refusal is a text line, not a message id"
    );

    // An ally of the castle owner, attacking → SM 690.
    let (mut world, mut rx) = world_with_leader();
    world.clans.insert(99, mk_clan(99, 5, CASTLE, 7)); // owner, ally 7
    world.clans.get_mut(&10).unwrap().ally_id = 7; // same alliance
    drain(&mut rx);
    crate::game_loop::siege::handle_request_join_siege(&mut world, 5, &join_body(CASTLE, 1, 1));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &sm_ids::YOU_CANNOT_REGISTER_AS_AN_ATTACKER_BECAUSE_YOU_ARE_IN_AN_ALLIANCE_WITH_THE_CASTLE_OWNING_CLAN
        ),
        "the ally is told why"
    );

    // A clan inside its dissolution grace period is refused before the ladder
    // is even consulted.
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

/// `SiegeZone.onDieInside`: a player who falls in a running siege they take
/// part in gets Battleground Death Syndrome (5660), a level more each time;
/// one who does not take part gets nothing.
#[test]
fn falling_in_a_siege_brings_battleground_death_syndrome() {
    use crate::game_loop::combat::death::{do_revive, player_do_die};
    const FIGHTER: i32 = 8851;
    const ONLOOKER: i32 = 8852;
    const POS: (i32, i32, i32) = (-17964, 110730, -1000);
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
    let level = |w: &World, oid: i32| {
        w.objects
            .get_component::<data::model::components::skills::Buffs>(&oid)
            .and_then(|b| {
                b.0.iter()
                    .find(|e| e.skill_id == 5660)
                    .map(|e| e.skill_level)
            })
    };

    player_do_die(&mut world, FIGHTER, ONLOOKER);
    assert_eq!(level(&world, FIGHTER), Some(1));
    do_revive(&mut world, FIGHTER);
    player_do_die(&mut world, FIGHTER, ONLOOKER);
    assert_eq!(level(&world, FIGHTER), Some(2));

    player_do_die(&mut world, ONLOOKER, FIGHTER);
    assert_eq!(level(&world, ONLOOKER), None, "not registered");
}

// ---------------------------------------------------------------------------
// The defender list's page, and the headquarters cast
// ---------------------------------------------------------------------------

/// **The defender list (0xCB) answers a `RequestSiegeDefenderList` (0xAC)** with
/// the owner, if a clan is one, and the registered defenders. Its third and
/// fourth ints are the page count and this page (Engine.dll 0x2033d5f0: page 0
/// starts the list, the last page ends it), whoever owns the castle and whether
/// or not the hour is fixed. Java writes its "registration is over" flag as the
/// page count.
#[test]
fn the_defender_list_is_one_page_of_the_owner_and_the_defenders() {
    let (mut world, mut rx) = world_with_leader();
    // Clan 10 owns the castle while clan 20 signs up for the defence.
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

/// `BuildCampSkillCondition` refuses the headquarters cast up front
/// — not the leader, or the clan at `MaxFlags`, with the generic refusal;
/// outside an HQ patch with `YOU_CANNOT_SET_UP_A_BASE_HERE` — so no Gemstones
/// or reuse are spent on a camp that cannot go up.
#[test]
fn the_headquarters_cast_is_refused_up_front() {
    use crate::game_loop::skills::conditions::{RefusalLine, check_cast};
    use data::model::skill::condition::SkillCondition;

    const LEADER: i32 = 8820;
    const MEMBER: i32 = 8821;
    const CLAN: i32 = 700;

    let (mut world, _tx, _db, _l) = test_world();
    insert_siege_zone(&mut world, CASTLE, -500, 500, -500, 500);
    insert_hq_zone(&mut world, CASTLE, 100, 500, -500, 500);
    let mut siege = Siege::new(CASTLE);
    siege.in_progress = true;
    siege.add_clan(CLAN, SiegeClanType::Attacker);
    world.sieges.insert(CASTLE, siege);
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
    enum Verdict {
        Ok,
        Generic,
        NotHere,
        Other,
    }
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

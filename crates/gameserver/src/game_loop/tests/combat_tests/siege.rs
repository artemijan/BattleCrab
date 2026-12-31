use super::*;

#[test]
fn siege_zone_makes_participants_attackable_only_during_siege() {
    let (mut world, ..) = test_world();
    insert_siege_zone(&mut world, 3, 0, 1000, 0, 1000);
    world.sieges.insert(3, model::siege::Siege::new(3));
    let _a = ingame_player(&mut world, 1, 4001, 500, 500, 0);
    let _b = ingame_player(&mut world, 2, 4002, 510, 510, 0);
    let attackable =
        |w: &World| crate::game_loop::combat::pvp::is_player_auto_attackable(w, 4001, 4002);

    assert!(!attackable(&world), "no siege PvP while the siege is idle");

    world.sieges.get_mut(&3).unwrap().in_progress = true;
    assert!(attackable(&world), "siege PvP once the siege starts");

    world.position_mut(4002).x = 5000;
    assert!(
        !attackable(&world),
        "outside the siege zone → not attackable"
    );
}

#[test]
fn siege_start_evicts_non_owners_to_town() {
    const ROOT: &str = data::DIST_GAME;
    let (mut world, ..) = test_world();
    world.data.map_region = data::MapRegionData::load_from(ROOT).into();
    insert_siege_zone(&mut world, 3, 0, 1000, 0, 1000);
    world.castles = vec![castle_row(3, "Giran")];
    world.sieges.insert(3, siege_with_attacker(3));
    world.clans.insert(
        500,
        Clan {
            castle_id: 3,
            members: vec![clan_leader(9002)],
            ..test_clan(500, 9002)
        },
    );
    let _o = ingame_player(&mut world, 1, 9002, 500, 500, 0);
    let _n = ingame_player(&mut world, 2, 9003, 600, 600, 0);
    world.player_mut(9002).clan_id = 500;

    crate::game_loop::siege::start_siege(&mut world, 3, 0);

    let op = *world.position(9002);
    assert_eq!(
        world.data.zone_data.siege_castle_at(op.x, op.y, op.z),
        Some(3),
        "owner clan holds the castle"
    );
    let np = *world.position(9003);
    assert_ne!(
        world.data.zone_data.siege_castle_at(np.x, np.y, np.z),
        Some(3),
        "non-owner evicted to town"
    );
}

#[test]
fn siege_spawns_and_despawns_the_stationed_guards() {
    use model::siege::{Siege, SiegeSpawn};
    let (mut world, ..) = test_world();
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(35085));
    let mut siege = Siege::new(3);
    siege.add_clan(700, model::siege::SiegeClanType::Attacker);
    world.sieges.insert(3, siege);
    let guard = |x| model::siege::StationedGuard {
        spawn: SiegeSpawn {
            npc_id: 35085,
            x,
            y: 100,
            z: 0,
            heading: 0,
        },
        respawn_delay: 0,
    };
    world.siege_guards.insert(3, vec![guard(100), guard(200)]);

    crate::game_loop::siege::start_siege(&mut world, 3, 0);
    let guard_oids = world.sieges[&3].spawned_npcs.clone();
    assert_eq!(guard_oids.len(), 2, "two stationed guards spawned");
    assert!(
        guard_oids
            .iter()
            .all(|oid| world.objects.has_component::<model::npc::Npc>(oid)),
        "guards are live NPCs"
    );

    crate::game_loop::siege::end_siege(&mut world, 3);
    assert!(
        world.sieges[&3].spawned_npcs.is_empty(),
        "guard list cleared"
    );
    assert!(
        guard_oids
            .iter()
            .all(|oid| !world.objects.has_component::<model::npc::Npc>(oid)),
        "guards despawned"
    );
}

/// "To castle" is not gated on the control-tower count.
#[test]
fn siege_defender_respawns_at_castle_on_to_castle() {
    use model::siege::Siege;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    with_town_at(&mut world, 0, (1000, 1000, 7));
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    world.data.residence_restart_points.insert(
        3,
        data::castle_zone_data::CastleRespawnPoints {
            spawn: vec![(500, 600, 100)],
            ..Default::default()
        },
    );
    world.clans.insert(
        700,
        Clan {
            castle_id: 3,
            members: vec![clan_leader(3001)],
            ..test_clan(700, 3001)
        },
    );
    let mut siege = Siege::new(3);
    siege.in_progress = true;
    world.sieges.insert(3, siege);

    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world.player_mut(3001).clan_id = 700;
    world.vitals_mut(3001).dead = true;

    assert_eq!(
        restart_at(&mut world, 2),
        (500, 600, 105),
        "defender respawns inside the castle (z +5)"
    );

    world.vitals_mut(3001).dead = true;
    world.force_roll(0);
    assert_eq!(
        restart_at(&mut world, 0),
        (1000, 1000, 12),
        "to-village goes to town, not the castle"
    );
}

fn siege_sides_world(
    a_kind: model::siege::SiegeClanType,
    b_kind: model::siege::SiegeClanType,
) -> World {
    siege_sides_world_rx(a_kind, b_kind).0
}

fn siege_sides_world_rx(
    a_kind: model::siege::SiegeClanType,
    b_kind: model::siege::SiegeClanType,
) -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    use model::siege::Siege;

    let (mut world, ..) = test_world();
    insert_siege_zone(&mut world, 3, 0, 1000, 0, 1000);
    world.castles = vec![castle_row(3, "Giran")];
    let mut siege = Siege::new(3);
    siege.add_clan(500, a_kind);
    siege.add_clan(700, b_kind);
    siege.in_progress = true;
    world.sieges.insert(3, siege);
    for (id, leader) in [(500, 4001), (700, 4002)] {
        let clan = Clan {
            members: vec![clan_leader(leader)],
            ..test_clan(id, leader)
        };
        world.clans.insert(id, clan);
    }
    let a = ingame_player(&mut world, 1, 4001, 500, 500, 0);
    let b = ingame_player(&mut world, 2, 4002, 510, 510, 0);
    world.player_mut(4001).clan_id = 500;
    world.player_mut(4002).clan_id = 700;
    (world, a, b)
}

#[test]
fn siege_sides_decide_who_may_attack_whom() {
    use model::siege::SiegeClanType::{Attacker, Defender, Owner};
    let attackable =
        |w: &World| crate::game_loop::combat::pvp::is_player_auto_attackable(w, 4001, 4002);

    assert!(attackable(&siege_sides_world(Attacker, Defender)));
    assert!(attackable(&siege_sides_world(Attacker, Owner)));

    assert!(
        !attackable(&siege_sides_world(Defender, Defender)),
        "two defender clans are on the same side"
    );
    assert!(
        !attackable(&siege_sides_world(Owner, Defender)),
        "the owner counts as a defender"
    );

    // Two attackers are allies until the castle is engraved.
    let mut world = siege_sides_world(Attacker, Attacker);
    assert!(
        !attackable(&world),
        "besiegers are allies before the first mid victory"
    );
    world
        .castles
        .iter_mut()
        .find(|c| c.id == 3)
        .unwrap()
        .first_mid_victory = true;
    assert!(
        attackable(&world),
        "once someone has engraved the castle, attackers may fight each other"
    );
}

#[test]
fn a_siege_stamps_and_clears_each_members_side() {
    use model::siege::SiegeClanType::{Attacker, Owner};
    let mut world = siege_sides_world(Owner, Attacker);
    let state = |w: &World, oid: i32| {
        w.objects
            .get_component::<Player>(&oid)
            .map(|p| (p.siege_state, p.siege_side))
            .unwrap()
    };
    assert_eq!(state(&world, 4001), (0, 0), "no side before the update");

    crate::game_loop::siege::update_player_siege_state_flags(&mut world, 3, false);
    assert_eq!(state(&world, 4001), (2, 3), "the owner defends castle 3");
    assert_eq!(state(&world, 4002), (1, 3), "the other clan attacks it");

    crate::game_loop::siege::update_player_siege_state_flags(&mut world, 3, true);
    assert_eq!(state(&world, 4001), (0, 0), "cleared when the siege ends");
    assert_eq!(state(&world, 4002), (0, 0));
}

#[test]
fn a_siege_field_kill_counts_for_both_clans() {
    use model::siege::SiegeClanType::{Attacker, Defender, Owner};
    let kill =
        |w: &mut World| crate::game_loop::combat::pvp::on_kill_update_pvp_reputation(w, 4001, 4002);

    let mut world = siege_sides_world(Owner, Attacker);
    kill(&mut world);
    kill(&mut world);
    assert_eq!(world.siege_kill_counts.get(&500), Some(&(2, 0)));
    assert_eq!(world.siege_kill_counts.get(&700), Some(&(0, 2)));

    world
        .objects
        .get_component_mut::<Player>(&4002)
        .unwrap()
        .clan_id = 0;
    kill(&mut world);
    assert_eq!(world.siege_kill_counts.get(&500), Some(&(2, 0)));

    let mut world = siege_sides_world(Owner, Defender);
    crate::game_loop::siege::update_player_siege_state_flags(&mut world, 3, false);
    kill(&mut world);
    assert!(world.siege_kill_counts.is_empty(), "friends do not count");
}

#[test]
fn ending_a_siege_clears_only_its_own_clans_counters() {
    use model::siege::SiegeClanType::{Attacker, DefenderPending, Owner};
    let mut world = siege_sides_world(Owner, Attacker);
    world.data.map_region = data::MapRegionData::load_from(data::DIST_GAME).into();
    world
        .sieges
        .get_mut(&3)
        .unwrap()
        .add_clan(800, DefenderPending);
    let mut other = model::siege::Siege::new(5);
    other.add_clan(900, Attacker);
    other.in_progress = true;
    world.sieges.insert(5, other);
    for clan in [500, 700, 800, 900, 950] {
        world.siege_kill_counts.insert(clan, (3, 1));
    }

    crate::game_loop::siege::end_siege(&mut world, 3);

    assert_eq!(
        world.siege_kill_counts.get(&500),
        None,
        "the owner defended"
    );
    assert_eq!(world.siege_kill_counts.get(&700), None, "the attacker");
    assert_eq!(
        world.siege_kill_counts.get(&800),
        Some(&(3, 1)),
        "a pending defender is on neither roster"
    );
    assert_eq!(
        world.siege_kill_counts.get(&900),
        Some(&(3, 1)),
        "the other siege is still running"
    );
    assert_eq!(
        world.siege_kill_counts.get(&950),
        Some(&(3, 1)),
        "an unregistered clan is never reset"
    );
}

fn owned_castle_before_the_bell() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    use model::siege::SiegeClanType::Attacker;
    let (mut world, owner_rx, attacker_rx) = siege_sides_world_rx(Attacker, Attacker);
    world.clans.get_mut(&500).unwrap().castle_id = 3;
    let siege = world.sieges.get_mut(&3).unwrap();
    siege.in_progress = false;
    siege.clans.retain(|c| c.clan_id != 500);
    (world, owner_rx, attacker_rx)
}

/// The castle owner is on the defending side though no `siege_clans` row names
/// it.
#[test]
fn the_castle_owner_defends_without_a_roster_row() {
    let (mut world, ..) = owned_castle_before_the_bell();
    assert!(!world.sieges[&3].is_defender(500));

    crate::game_loop::siege::start_siege(&mut world, 3, 0);

    let siege = &world.sieges[&3];
    assert!(siege.is_defender(500), "the owner defends");
    assert_eq!(siege.clans[0].kind, model::siege::SiegeClanType::Owner);
    assert_eq!(
        world.player(4001).siege_state,
        2,
        "its members are marked as defenders"
    );
}

/// Ending a siege clears the castle's roster and every row of its owner,
/// including the owner's rows at other castles.
#[test]
fn ending_a_siege_clears_the_roster() {
    let (mut world, _db_tx, mut db_rx, _link) = test_world();
    let (fixture, ..) = owned_castle_before_the_bell();
    world.castles = fixture.castles;
    world.clans = fixture.clans;
    world.sieges = fixture.sieges;
    let mut other = model::siege::Siege::new(5);
    other.add_clan(500, model::siege::SiegeClanType::DefenderPending);
    world.sieges.insert(5, other);

    crate::game_loop::siege::start_siege(&mut world, 3, 0);
    drain_db(&mut db_rx);
    crate::game_loop::siege::end_siege(&mut world, 3);

    assert!(world.sieges[&3].clans.is_empty(), "the roster is empty");
    assert!(
        !world.sieges[&5].is_registered(500),
        "the owner's other registration is gone too"
    );
    assert!(
        drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            db::DbCommand::ClearSiegeClans {
                castle_id: 3,
                owner_clan_id: 500
            }
        )),
        "and the rows are deleted"
    );
}

#[test]
fn a_siege_nobody_attacks_is_called_off() {
    use data::siege_data::SiegeScheduleEntry;
    const DAY: i64 = 86_400_000;
    const HOUR: i64 = 3_600_000;
    // 1970-01-04 was a Sunday; the bell rings at 16:00 that day.
    let bell = 3 * DAY + 16 * HOUR;
    for owned in [false, true] {
        let (mut world, _owner_rx, mut rx) = owned_castle_before_the_bell();
        if !owned {
            world.clans.get_mut(&500).unwrap().castle_id = 0;
        }
        world.sieges.get_mut(&3).unwrap().clans.clear();
        world.data.siege_schedule.insert(
            3,
            SiegeScheduleEntry {
                weekday: 6,
                hour: 16,
                enabled: true,
            },
        );
        world.castles[0].siege_date = bell;
        let before = world.clans[&500].blood_alliance_count;
        drain(&mut rx);

        crate::game_loop::siege::start_siege(&mut world, 3, bell + 1000);

        assert!(!world.sieges[&3].in_progress, "no siege runs");
        let pkts = drain(&mut rx);
        let expected = if owned {
            server_packets::sm_ids::S1_S_SIEGE_WAS_CANCELED_BECAUSE_THERE_WERE_NO_CLANS_THAT_PARTICIPATED
        } else {
            server_packets::sm_ids::THE_SIEGE_OF_S1_HAS_BEEN_CANCELED_DUE_TO_LACK_OF_INTEREST
        };
        assert!(has_system_message(&pkts, expected), "owned={owned}");
        assert!(
            has_system_message(
                &pkts,
                server_packets::sm_ids::S1_HAS_ANNOUNCED_THE_NEXT_CASTLE_SIEGE_TIME
            ),
            "the next date is announced"
        );
        assert_eq!(
            world.castles[0].siege_date,
            bell + 14 * DAY,
            "the next siege is two weeks on"
        );
        assert!(!world.castles[0].time_registration_over);
        assert_eq!(
            world.castles[0].siege_time_registration_end,
            bell + 1000 + DAY,
            "the owner has a day to pick the hour"
        );
        let paid = world.clans[&500].blood_alliance_count - before;
        assert_eq!(
            paid,
            if owned {
                world.data.siege_settings.blood_alliance_reward
            } else {
                0
            }
        );
    }
}

#[test]
fn both_sides_hear_the_end_of_siege_countdown() {
    use server_packets::sm_ids::{
        S1_HR_UNTIL_CASTLE_SIEGE_CONCLUSION, S1_MIN_UNTIL_CASTLE_SIEGE_CONCLUSION,
        THIS_CASTLE_SIEGE_WILL_END_IN_S1_SEC,
    };
    let (mut world, mut owner_rx, mut attacker_rx) = owned_castle_before_the_bell();
    crate::game_loop::siege::start_siege(&mut world, 3, 0);
    let end = world.sieges[&3].siege_end_tick;
    assert_eq!(end, world.tick + 120 * 60 * 10, "two hours of 100 ms ticks");

    let warning = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx)
            .into_iter()
            .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
            .map(|p| {
                (
                    i16::from_le_bytes([p[1], p[2]]),
                    i32::from_le_bytes([p[5], p[6], p[7], p[8]]),
                )
            })
            .find(|&(id, _)| {
                [
                    S1_HR_UNTIL_CASTLE_SIEGE_CONCLUSION,
                    S1_MIN_UNTIL_CASTLE_SIEGE_CONCLUSION,
                    THIS_CASTLE_SIEGE_WILL_END_IN_S1_SEC,
                ]
                .contains(&id)
            })
    };
    drain(&mut owner_rx);
    drain(&mut attacker_rx);
    for (now, expected) in [
        (world.tick + 10, (S1_HR_UNTIL_CASTLE_SIEGE_CONCLUSION, 2)),
        (end - 36_000, (S1_MIN_UNTIL_CASTLE_SIEGE_CONCLUSION, 60)),
        (end - 6_000, (S1_MIN_UNTIL_CASTLE_SIEGE_CONCLUSION, 10)),
        (end - 3_000, (S1_MIN_UNTIL_CASTLE_SIEGE_CONCLUSION, 5)),
        (end - 70, (THIS_CASTLE_SIEGE_WILL_END_IN_S1_SEC, 7)),
    ] {
        crate::game_loop::siege::run_end_task(&mut world, 3, now);
        assert_eq!(warning(&mut owner_rx), Some(expected), "defender at {now}");
        assert_eq!(
            warning(&mut attacker_rx),
            Some(expected),
            "attacker at {now}"
        );
        assert!(world.sieges[&3].in_progress);
    }
    crate::game_loop::siege::run_end_task(&mut world, 3, end);
    assert!(!world.sieges[&3].in_progress, "and then it is over");
}

#[test]
fn the_bell_leaves_the_jailed_and_observers_alone() {
    const ROOT: &str = data::DIST_GAME;
    let (mut world, ..) = owned_castle_before_the_bell();
    world.data.map_region = data::MapRegionData::load_from(ROOT).into();
    let _j = ingame_player(&mut world, 3, 4003, 600, 600, 0);
    let _o = ingame_player(&mut world, 4, 4004, 610, 610, 0);
    world.player_mut(4003).jailed = true;
    world.objects.add_components(
        &4004,
        data::model::components::player::Observing {
            return_pos: (610, 610, 0),
        },
    );

    crate::game_loop::siege::start_siege(&mut world, 3, 0);

    let at = |w: &World, oid| {
        let p = *w.position(oid);
        (p.x, p.y)
    };
    assert_eq!(at(&world, 4003), (600, 600), "the jailed player stays");
    assert_eq!(at(&world, 4004), (610, 610), "the observer stays");
    assert_ne!(at(&world, 4002), (510, 510), "the attacker is sent out");
}

/// The owner gets no sound at either bell, and at the end is told it left the
/// combat zone without being PvP-flagged.
#[test]
fn the_siege_bells_are_silent_and_the_end_flags_no_owner() {
    use data::model::components::combat::PvpState;
    let (mut world, mut rx, _attacker_rx) = owned_castle_before_the_bell();
    let rang = |pkts: &[Vec<u8>]| {
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::PLAY_SOUND)
    };
    drain(&mut rx);

    crate::game_loop::siege::start_siege(&mut world, 3, 0);
    assert!(!rang(&drain(&mut rx)), "no PlaySound at the start");

    crate::game_loop::siege::end_siege(&mut world, 3);
    let pkts = drain(&mut rx);
    assert!(!rang(&pkts), "none at the end");
    assert!(
        has_system_message(&pkts, server_packets::sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE),
        "the owner hears the zone close"
    );
    assert_eq!(
        world
            .objects
            .get_component::<PvpState>(&4001)
            .map_or(0, |s| s.flag),
        0,
        "and is not flagged"
    );
}

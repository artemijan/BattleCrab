//! Round 14 parity: pet templates, crests, the recruitment board's boot load,
//! the duel status broadcast and clan hall defaults
//! (`parity-audit-2026-12-24-round14-pets-clans-daily.md`).

use super::*;

use crate::game_loop::combat::duel;
use crate::model::clan::{CREST_TYPE_ALLY, CREST_TYPE_PLEDGE, CREST_TYPE_PLEDGE_LARGE, Crest};
use crate::model::clan_entry::PledgeRecruitInfo;

// ---------------------------------------------------------------------------
// PetData / PetLevelData
// ---------------------------------------------------------------------------

/// `(long) set.getDouble("exp")`: the rows whose `exp` carries a fraction
/// (every species' top rows) read their value, not 0, so the exp ladder keeps
/// climbing to the top of the table.
#[test]
fn pet_exp_rows_with_a_fraction_load() {
    let d = crate::data::dist::pets();
    for npc_id in [12077, 12313, 12528] {
        let t = d.get(npc_id).expect("pet loads");
        let (min, max) = (t.min_level(), t.max_level());
        for level in (min + 1)..=max {
            assert!(
                t.exp_for_level(level) > t.exp_for_level(level - 1),
                "pet {npc_id}: level {level}'s exp {} climbs past level {}'s {}",
                t.exp_for_level(level),
                level - 1,
                t.exp_for_level(level - 1)
            );
        }
    }
    let wolf = d.get(12077).unwrap();
    assert_eq!(
        wolf.exp_for_level(wolf.max_level()),
        35_216_482_660,
        "the Wolf's top row, `35216482660.8` truncated"
    );
}

/// `PetData`'s field defaults: a species with no `hungry_limit` is hungry
/// below 1% of its food bar (not never), and one with no `load` carries
/// 20000.
#[test]
fn pet_defaults_follow_java() {
    let d = crate::data::dist::pets();
    let fox = d.get(16043).expect("Fox Shaman loads");
    assert_eq!(fox.hungry_limit, 1);
    let rudolph = d.get(1538).expect("Baby Rudolph loads");
    assert_eq!((rudolph.hungry_limit, rudolph.load), (1, 20_000));
    let wolf = d.get(12077).unwrap();
    assert_eq!(wolf.hungry_limit, 55, "a declared limit still wins");
}

// ---------------------------------------------------------------------------
// ClanHallData
// ---------------------------------------------------------------------------

/// `parseEnum(…, ClanHallType.OTHER)`: a hall with no or an unknown type is
/// not up for auction.
#[test]
fn a_clan_hall_without_a_type_is_other() {
    use crate::model::clan_hall::ClanHallType;
    assert_eq!(ClanHallType::from_name(""), ClanHallType::Other);
    assert_eq!(ClanHallType::from_name("PROVISIONAL"), ClanHallType::Other);
    assert_eq!(
        ClanHallType::from_name("AUCTIONABLE"),
        ClanHallType::Auctionable
    );
    assert_eq!(
        ClanHallType::from_name("SIEGEABLE"),
        ClanHallType::Siegeable
    );
}

// ---------------------------------------------------------------------------
// CrestTable.load
// ---------------------------------------------------------------------------

fn crest(id: i32, kind: i32) -> Crest {
    Crest {
        id,
        data: vec![1, 2, 3],
        kind,
    }
}

/// A crest no clan uses is deleted (all but the newest id), a row of an
/// unknown type is dropped, and a clan pointing at a crest that is not there
/// has the id cleared and saved.
#[test]
fn boot_drops_unused_crests_and_clears_missing_ones() {
    let (mut world, mut db_rx, _l) = quest_test_world();
    let mut c1 = test_clan(1, 3001);
    c1.crest_id = 5;
    c1.crest_large_id = 7; // no such row
    let mut c2 = test_clan(2, 3002);
    c2.ally_crest_id = 6; // a row of an unknown type
    world.clans.insert(1, c1);
    world.clans.insert(2, c2);
    drain_db(&mut db_rx);

    crate::game_loop::clans::crests::load_crests(
        &mut world,
        vec![
            crest(9, CREST_TYPE_ALLY),
            crest(6, 9),
            crest(5, CREST_TYPE_PLEDGE),
            crest(3, CREST_TYPE_PLEDGE_LARGE),
        ],
    );

    let mut kept: Vec<i32> = world.crests.keys().copied().collect();
    kept.sort_unstable();
    assert_eq!(kept, vec![5, 9], "the used crest and the newest id stay");
    assert_eq!(world.next_crest_id, 10);
    assert_eq!(world.clans[&1].crest_id, 5);
    assert_eq!(
        world.clans[&1].crest_large_id, 0,
        "missing large crest cleared"
    );
    assert_eq!(
        world.clans[&2].ally_crest_id, 0,
        "unknown-type crest cleared"
    );

    let cmds = drain_db(&mut db_rx);
    let deleted: Vec<i32> = cmds
        .iter()
        .filter_map(|c| match c {
            db::DbCommand::DeleteCrest { id } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(deleted, vec![3], "only the unused, not-newest row goes");
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanCrestLarge {
            clan_id: 1,
            crest_large_id: 0
        }
    )));
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanAllyCrestSelf {
            clan_id: 2,
            ally_crest_id: 0
        }
    )));
    assert!(
        !cmds
            .iter()
            .any(|c| matches!(c, db::DbCommand::UpdateClanCrest { .. })),
        "the small crest exists and is left alone"
    );
}

// ---------------------------------------------------------------------------
// ClanEntryManager.load
// ---------------------------------------------------------------------------

/// A recruiting entry for a clan that is gone is dropped and its row deleted
/// (`removeFromClanList`).
#[test]
fn boot_deletes_recruit_rows_of_missing_clans() {
    let (mut world, mut db_rx, _l) = quest_test_world();
    world.clans.insert(1, test_clan(1, 3001));
    drain_db(&mut db_rx);
    let row = |clan_id| PledgeRecruitInfo {
        clan_id,
        karma: 0,
        information: String::new(),
        detailed_information: String::new(),
        application_type: 0,
        recruit_type: 0,
    };

    crate::game_loop::clans::recruit::load_recruit_clans(&mut world, vec![row(1), row(77)]);

    assert!(world.recruit_clans.contains_key(&1));
    assert!(!world.recruit_clans.contains_key(&77));
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::DeletePledgeRecruit { clan_id: 77 }))
    );
    assert!(
        !cmds
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeletePledgeRecruit { clan_id: 1 }))
    );
}

// ---------------------------------------------------------------------------
// DuelManager.broadcastToOppositTeam
// ---------------------------------------------------------------------------

const A: i32 = 2001;
const B: i32 = 2002;
const A_CID: u32 = 1;
const B_CID: u32 = 2;

fn duel_name(world: &World, oid: i32) -> String {
    world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .unwrap()
        .name
        .clone()
}

/// Once the duel is live, a duellist's status update reaches the opponent as
/// `ExDuelUpdateUserInfo`; during the countdown it does not, and the sender
/// never gets its own.
#[test]
fn a_duellists_bars_reach_the_opponent() {
    let (mut world, _db, _l) = cast_test_world();
    let mut oa = ingame_caster(&mut world, A_CID, A, 0, 0);
    let mut ob = ingame_caster(&mut world, B_CID, B, 100, 0);
    for oid in [A, B] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    let mut w = PacketWriter::new();
    w.write_string(&duel_name(&world, B));
    w.write_i32(0);
    duel::handle_request_duel_start(&mut world, A_CID, &w.into_bytes());
    let mut w = PacketWriter::new();
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(1);
    duel::handle_request_duel_answer(&mut world, B_CID, &w.into_bytes());
    drain(&mut ob);

    // Countdown: not in the duel yet (`isInDuel` is false).
    crate::game_loop::party::notify_party_vitals(&mut world, A);
    assert!(
        !drain(&mut ob)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DUEL_UPDATE_USER_INFO)),
        "nothing during the countdown"
    );

    advance_ticks(&mut world, 260);
    assert!(
        world.duels.values().all(|d| d.countdown <= 0),
        "duel is live"
    );
    drain(&mut oa);
    drain(&mut ob);

    // The panel follows a CP or HP move (round 16: not an MP-only one).
    world
        .objects
        .get_component_mut::<Vitals>(&A)
        .unwrap()
        .cur_hp -= 10.0;
    crate::game_loop::party::notify_party_vitals(&mut world, A);
    assert!(
        drain(&mut ob)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DUEL_UPDATE_USER_INFO)),
        "the opponent sees the update"
    );
    assert!(
        !drain(&mut oa)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DUEL_UPDATE_USER_INFO)),
        "the duellist does not get its own"
    );
}

// ---------------------------------------------------------------------------
// DailyResetManager.onSave
// ---------------------------------------------------------------------------

/// The 30-minute save writes the Olympiad's rows during the competition
/// period only, and re-arms itself either way.
#[test]
fn the_half_hour_save_stores_the_olympiad_in_its_period() {
    use crate::game_loop::upkeep::daily_tasks;
    use crate::scheduler::ScheduledTask;
    let (mut world, mut db_rx, _l) = quest_test_world();
    drain_db(&mut db_rx);

    world.olympiad.in_comp_period = false;
    daily_tasks::handle_save(&mut world);
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::SaveOlympiad { .. })),
        "outside the period nothing is written"
    );

    world.olympiad.in_comp_period = true;
    daily_tasks::handle_save(&mut world);
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::SaveOlympiad { .. })),
        "in the period the status and nobles are saved"
    );
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(|t| matches!(t, ScheduledTask::DailyResetSave)),
        "the save re-arms itself"
    );
}

//! Salvation clan contribution (pledge V2 ex 0x13E–0x140).

use super::*;
use crate::game_loop::clans::contribution;
use commons::number::ToNumber;
use data::model::clan::MemberContribution;
use data::model::clan::{
    CLAN_CONTRIBUTION, CLAN_CONTRIBUTION_PREVIOUS, CLAN_CONTRIBUTION_REWARDED_COUNT,
    CLAN_CONTRIBUTION_TOTAL, CLAN_CONTRIBUTION_TOTAL_PREVIOUS,
};
use network::client_packets::ex_opcodes as exop;

const CLAN: i32 = 5000;
const A: i32 = 3001;
const B: i32 = 3002;
const OFFLINE: i32 = 3009;

fn setup() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    // The reward sits on the Transaction flood slot; these fixtures claim
    // several times in one tick.
    world.cfg.flood_protector = data::config::FloodProtectorsConfig::disabled();
    let a = ingame_player(&mut world, 1, A, 0, 0, 0);
    let b = ingame_player(&mut world, 2, B, 0, 0, 0);
    install_clan(&mut world, CLAN, &[A, B]);
    let mut off = clan_member_p(OFFLINE);
    off.contribution = MemberContribution {
        current: 7,
        total: 40,
        previous: 3,
        total_previous: 30,
    };
    world.clans.get_mut(&CLAN).unwrap().members.push(off);
    drain_db(&mut db_rx);
    (world, db_rx, a, b)
}

fn vars(world: &World, oid: i32) -> MemberContribution {
    contribution::of_player(world, oid)
}

/// The weekly score stops at `ClanContributionRequired` (100), the total
/// does not; SM 1267 carries the full amount; nothing at the cap.
#[test]
fn increase_caps_the_weekly_score() {
    let (mut world, _db, mut a, _b) = setup();
    contribution::increase(&mut world, A, 60);
    contribution::increase(&mut world, A, 60);
    let v = vars(&world, A);
    assert_eq!((v.current, v.total), (100, 120));
    let pkts = drain(&mut a);
    assert_eq!(
        pkts.iter()
            .filter(|p| sysmsg_id(p)
                == Some(server_packets::sm_ids::YOUR_CONTRIBUTION_SCORE_HAS_INCREASED_BY_S1))
            .count(),
        2
    );
    contribution::increase(&mut world, A, 5);
    assert_eq!(vars(&world, A).total, 120);
    commons::assert_empty!(drain(&mut a));
}

fn contribution_info(pkts: &[Vec<u8>]) -> Option<Vec<i32>> {
    let p = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_CONTRIBUTION_INFO))?;
    Some(
        p[3..]
            .chunks(4)
            .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
            .collect(),
    )
}

/// Info for this cycle and the last; the reward pays fame up to five times
/// once the total reaches 100, then refuses.
#[test]
fn info_and_reward() {
    let (mut world, _db, mut a, _b) = setup();
    contribution::increase(&mut world, A, 50);
    helpers::set_player_var_int(&mut world, A, CLAN_CONTRIBUTION_PREVIOUS, 9);
    drain(&mut a);
    send_ex(&mut world, 1, exop::EX_PLEDGE_CONTRIBUTION_INFO, &[1]);
    assert_eq!(
        contribution_info(&drain(&mut a)),
        Some(vec![50, 50, 2000, -1, 0, 1300])
    );
    send_ex(&mut world, 1, exop::EX_PLEDGE_CONTRIBUTION_INFO, &[0]);
    assert_eq!(contribution_info(&drain(&mut a)).unwrap()[0], 9);

    // Total 50 < 100: silent.
    send_ex(&mut world, 1, exop::EX_PLEDGE_CONTRIBUTION_REWARD, &[]);
    commons::assert_empty!(drain(&mut a));

    helpers::set_player_var_int(&mut world, A, CLAN_CONTRIBUTION_TOTAL, 100);
    for n in 1..=5 {
        send_ex(&mut world, 1, exop::EX_PLEDGE_CONTRIBUTION_REWARD, &[]);
        let pkts = drain(&mut a);
        assert!(contribution_info(&pkts).is_some());
        assert_eq!(world.player(A).fame, 300 * n);
    }
    // After five claims the tier is computed: 15000 × 5, 10600 + 200.
    send_ex(&mut world, 1, exop::EX_PLEDGE_CONTRIBUTION_INFO, &[1]);
    let i = contribution_info(&drain(&mut a)).unwrap();
    assert_eq!((i[2], i[5]), (75_000, 10_800));
    send_ex(&mut world, 1, exop::EX_PLEDGE_CONTRIBUTION_REWARD, &[]);
    assert_eq!(
        texts(&drain(&mut a)),
        ["You have already been rewarded for this cycle."]
    );
}

/// The rank: every member, online ones from their variables and the offline
/// one from its record, names padded to 24. A cycle other than 1 reads as the
/// previous one (F11).
#[test]
fn rank_lists_online_and_offline_members() {
    let (mut world, _db, mut a, _b) = setup();
    contribution::increase(&mut world, B, 4);
    drain(&mut a);
    for (cycle, scores) in [
        (1, [(0, 0), (4, 4), (7, 40)]),
        (0, [(0, 0), (0, 0), (3, 30)]),
        (2, [(0, 0), (0, 0), (3, 30)]),
    ] {
        send_ex(&mut world, 1, exop::EX_PLEDGE_CONTRIBUTION_RANK, &[cycle]);
        let pkts = drain(&mut a);
        let p = pkts
            .iter()
            .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_CONTRIBUTION_RANK))
            .unwrap_or_else(|| panic!("no rank for cycle {cycle}"));
        let mut r = commons::network::PacketReader::new(&p[3..]);
        assert_eq!(r.read_u8(), Some(cycle));
        assert_eq!(r.read_i32(), Some(3), "cycle {cycle}");
        for (i, score) in scores.into_iter().enumerate() {
            assert_eq!(r.read_i32(), Some(i.to_i32() + 1), "cycle {cycle}");
            let name = r.read_string().unwrap();
            assert_eq!(name.chars().count(), 24, "{name:?}");
            let _pledge = r.read_i32().unwrap();
            assert_eq!(
                (r.read_i32().unwrap(), r.read_i32().unwrap()),
                score,
                "row {i}, cycle {cycle}"
            );
        }
    }
}

/// Wednesday: online and offline members alike move both scores to the
/// previous keys and clear the weekly one (F9); the claim counter clears for
/// everyone (F10).
#[test]
fn weekly_reset_moves_the_scores() {
    let (mut world, mut db_rx, _a, _b) = setup();
    contribution::increase(&mut world, A, 20);
    helpers::set_player_var_int(&mut world, A, CLAN_CONTRIBUTION_REWARDED_COUNT, 5);
    drain_db(&mut db_rx);
    contribution::weekly_reset(&mut world);
    let v = vars(&world, A);
    assert_eq!(
        (v.current, v.total, v.previous, v.total_previous),
        (0, 20, 20, 20)
    );
    assert_eq!(claims(&world, A), 0);
    let off = world.clans[&CLAN].member(OFFLINE).unwrap().contribution;
    assert_eq!(
        (off.current, off.total, off.previous, off.total_previous),
        (0, 40, 7, 40)
    );
    let cmds = drain_db(&mut db_rx);
    let stored = |key: &str, val: &str| {
        cmds.iter().any(|c| matches!(c,
            db::DbCommand::StoreCharVar { char_id: OFFLINE, var, value } if var == key && value == val))
    };
    assert!(stored(CLAN_CONTRIBUTION_PREVIOUS, "7"));
    assert!(stored(CLAN_CONTRIBUTION_TOTAL_PREVIOUS, "40"));
    assert!(cmds.iter().any(|c| matches!(c,
        db::DbCommand::DeleteCharVar { char_id: OFFLINE, var } if var == CLAN_CONTRIBUTION)));
    assert!(cmds.iter().any(|c| matches!(c,
        db::DbCommand::DeleteCharVarForAll { var } if var == CLAN_CONTRIBUTION_REWARDED_COUNT)));
    assert!(
        !cmds
            .iter()
            .any(|c| matches!(c, db::DbCommand::StoreCharVar { char_id: A, .. })),
        "online members keep theirs in memory"
    );
}

fn claims(world: &World, oid: i32) -> i32 {
    world
        .comp::<data::model::components::player::PlayerVariables>(oid)
        .get_int(CLAN_CONTRIBUTION_REWARDED_COUNT, 0)
}

/// Removing a member clears that member's pair only (F8): the other online
/// member and the offline record keep theirs.
#[test]
fn member_removal_clears_only_the_leaver() {
    let (mut world, mut db_rx, _a, _b) = setup();
    contribution::increase(&mut world, A, 10);
    contribution::increase(&mut world, B, 10);
    drain_db(&mut db_rx);
    crate::game_loop::clans::remove_clan_member(&mut world, CLAN, B, 0);
    assert_eq!(vars(&world, B).current, 0);
    assert_eq!(vars(&world, B).total, 0);
    assert_eq!(vars(&world, A).current, 10);
    let off = world.clans[&CLAN].member(OFFLINE).unwrap().contribution;
    assert_eq!((off.current, off.total), (7, 40));
    let cmds = drain_db(&mut db_rx);
    for key in [CLAN_CONTRIBUTION, CLAN_CONTRIBUTION_TOTAL] {
        assert!(cmds.iter().any(|c| matches!(c,
            db::DbCommand::DeleteCharVar { char_id: B, var } if var == key)));
    }
    assert!(
        !cmds
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteCharVarForAll { .. }))
    );
}

/// A clan-war kill credits the killer, not the victim (F7).
#[test]
fn war_kill_credits_the_killer() {
    let (mut world, _db, _a, _b) = setup();
    let _c = ingame_player(&mut world, 3, 3003, 0, 0, 0);
    install_clan(&mut world, 5001, &[3003]);
    world.clan_wars.push(data::model::clan::ClanWar::new(
        CLAN,
        5001,
        data::model::clan::ClanWarState::Mutual,
        1,
    ));
    crate::game_loop::clans::clan_war_on_kill(&mut world, 3003, A);
    assert_eq!(vars(&world, 3003).current, 1);
    assert_eq!(vars(&world, A).current, 0);
}

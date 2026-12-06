//! Salvation clan mastery: the tree, development points and the timed
//! mastery skills (pledge V2 ex 0x144–0x148).

use super::*;
use crate::data::clan_mastery_data::ClanMastery;
use crate::game_loop::clans::mastery;
use crate::model::clan::{CLAN_DEVELOPMENT_POINTS, CLAN_MASTERY_SKILL_TIME};
use crate::network::client_packets::ex_opcodes as exop;

const CLAN: i32 = 5000;
const LEADER: i32 = 3001;
const MEMBER: i32 = 3002;

fn node(id: i32, skill: i32, clan_level: i32, rep: i32, prev: i32, alt: i32) -> ClanMastery {
    ClanMastery {
        id,
        skills: vec![(skill, 1)],
        clan_level,
        clan_reputation: rep,
        previous_mastery: prev,
        previous_mastery_alt: alt,
    }
}

/// A clan at `level` with `rep` reputation, leader on client 1 and a member
/// on client 2, and a three-node tree: 1 (level 5), 2 after 1, and 4 after
/// 9 or 14.
fn setup(
    level: i32,
    rep: i32,
) -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let a = ingame_player(&mut world, 1, LEADER, 0, 0, 0);
    let b = ingame_player(&mut world, 2, MEMBER, 0, 0, 0);
    install_clan(&mut world, CLAN, &[LEADER, MEMBER]);
    {
        let c = world.clans.get_mut(&CLAN).unwrap();
        c.level = level;
        c.reputation_score = rep;
    }
    let m = &mut world.data.clan_masteries;
    m.insert_for_test(node(1, 19543, 5, 10_000, 0, 0));
    m.insert_for_test(node(2, 19544, 6, 10_000, 1, 0));
    m.insert_for_test(node(4, 19008, 11, 50_000, 9, 14));
    drain_db(&mut db_rx);
    (world, db_rx, a, b)
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

fn mastery_info(pkts: &[Vec<u8>]) -> Option<(i32, i32, Vec<(i32, u8)>)> {
    let p = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_MASTERY_INFO))?;
    let mut r = commons::network::PacketReader::new(&p[3..]);
    let used = r.read_i32()?;
    let total = r.read_i32()?;
    assert_eq!(r.read_i32()?, 16);
    let mut nodes = Vec::new();
    while let Some(id) = r.read_i32() {
        assert_eq!(r.read_i32()?, 0);
        nodes.push((id, r.read_u8()?));
    }
    Some((used, total, nodes))
}

fn set(world: &mut World, client: u32, id: i32) {
    on_packet(
        world,
        client,
        ex_packet(exop::EX_PLEDGE_MASTERY_SET, &id.to_le_bytes()),
    );
}

/// The info packet: points (level 6 → 2 total) and each node's state.
#[test]
fn mastery_info_reports_points_and_node_states() {
    let (mut world, _db, mut a, _b) = setup(6, 0);
    on_packet(&mut world, 1, ex_packet(exop::EX_PLEDGE_MASTERY_INFO, &[]));
    let (used, total, nodes) = mastery_info(&drain(&mut a)).expect("ExPledgeMasteryInfo");
    assert_eq!((used, total), (0, 2));
    assert_eq!(nodes, vec![(1, 1), (2, 0), (4, 0)]);
}

/// Learning node 1: reputation, the flag, a point and the skill, each
/// persisted; then the info shows 1 learned and 2 learnable. A second try
/// is refused, as is a node whose prerequisite is missing.
#[test]
fn mastery_set_learns_a_node() {
    let (mut world, mut db_rx, mut a, _b) = setup(6, 25_000);
    set(&mut world, 1, 1);
    let c = &world.clans[&CLAN];
    assert!(c.has_mastery(1));
    assert_eq!(c.used_development_points(), 1);
    assert_eq!(c.reputation_score, 15_000);
    assert_eq!(c.skills.get(&19543), Some(&1));
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(|c| matches!(c,
        db::DbCommand::SaveClanVariable { clan_id: CLAN, var, val } if var == "CLAN_MASTERY_1" && val == "true")));
    assert!(cmds.iter().any(|c| matches!(c,
        db::DbCommand::SaveClanVariable { clan_id: CLAN, var, val } if var == CLAN_DEVELOPMENT_POINTS && val == "1")));
    let (used, _, nodes) = mastery_info(&drain(&mut a)).unwrap();
    assert_eq!(used, 1);
    assert_eq!(nodes, vec![(1, 2), (2, 1), (4, 0)]);

    set(&mut world, 1, 1);
    assert_eq!(
        texts(&drain(&mut a)),
        vec!["This mastery is already available."]
    );
}

/// The refusals, in Java's order (non-leader, points, level, reputation,
/// prerequisites, the either-of wording for an alt pair), after the node
/// lookup (F1). An unknown id ends silently, even with no points.
#[test]
fn mastery_set_refusals() {
    let (mut world, _db, mut a, mut b) = setup(5, 0);
    set(&mut world, 2, 1);
    assert_eq!(
        texts(&drain(&mut b)),
        vec!["You do not have enough privileges to take this action."]
    );
    // Level 5: one point. Reputation 0 < 10000.
    set(&mut world, 1, 1);
    assert_eq!(
        texts(&drain(&mut a)),
        vec!["Your clan reputation is lower than the requirement."]
    );
    // Node 2 needs level 6.
    set(&mut world, 1, 2);
    assert_eq!(
        texts(&drain(&mut a)),
        vec!["Your clan level is lower than the requirement."]
    );
    // Level 4: no points at all.
    world.clans.get_mut(&CLAN).unwrap().level = 4;
    set(&mut world, 1, 1);
    assert_eq!(
        texts(&drain(&mut a)),
        vec!["Your clan development points are not sufficient."]
    );
    set(&mut world, 1, 99);
    assert!(texts(&drain(&mut a)).is_empty());
    // Node 4 with neither 9 nor 14.
    {
        let c = world.clans.get_mut(&CLAN).unwrap();
        c.level = 11;
        c.reputation_score = 100_000;
    }
    set(&mut world, 1, 4);
    assert_eq!(
        texts(&drain(&mut a)),
        vec!["You need to learn a previous mastery."]
    );
    // Node 2 without node 1.
    set(&mut world, 1, 2);
    assert_eq!(
        texts(&drain(&mut a)),
        vec!["You need to learn the previous mastery."]
    );
}

/// Reset: 10000 reputation, every flag and skill gone, the points back to 0.
#[test]
fn mastery_reset_clears_the_tree() {
    let (mut world, _db, mut a, _b) = setup(6, 30_000);
    set(&mut world, 1, 1);
    set(&mut world, 1, 2);
    assert_eq!(world.clans[&CLAN].used_development_points(), 2);
    drain(&mut a);

    on_packet(&mut world, 1, ex_packet(exop::EX_PLEDGE_MASTERY_RESET, &[]));
    let c = &world.clans[&CLAN];
    assert!(!c.has_mastery(1) && !c.has_mastery(2));
    assert_eq!(c.used_development_points(), 0);
    assert_eq!(c.reputation_score, 0);
    assert!(!c.skills.contains_key(&19543) && !c.skills.contains_key(&19544));
    assert_eq!(mastery_info(&drain(&mut a)).unwrap().0, 0);

    on_packet(&mut world, 1, ex_packet(exop::EX_PLEDGE_MASTERY_RESET, &[]));
    assert_eq!(
        texts(&drain(&mut a)),
        vec!["You need 10000 clan reputation."]
    );
}

fn skill_info(pkts: &[Vec<u8>]) -> Option<(i32, i32, i32, u8)> {
    let p = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_SKILL_INFO))?;
    let mut r = commons::network::PacketReader::new(&p[3..]);
    Some((r.read_i32()?, r.read_i32()?, r.read_i32()?, r.read_u8()?))
}

fn activate(world: &mut World, skill: i32) {
    on_packet(
        world,
        1,
        ex_packet(exop::EX_PLEDGE_SKILL_ACTIVATE, &skill.to_le_bytes()),
    );
}

/// 19538 needs node 4 and 40000 reputation; it runs 15 days, shows its
/// seconds left, and is removed when its timer fires.
#[test]
fn mastery_skill_activates_and_expires() {
    let (mut world, mut db_rx, mut a, _b) = setup(11, 30_000);
    let mut skill = clan_advent_test_skill();
    skill.id = 19538;
    skill.level = 1;
    world.data.skill_data.insert_for_test(skill);
    activate(&mut world, 19538);
    assert_eq!(
        texts(&drain(&mut a)),
        vec!["Your clan reputation is lower than the requirement."]
    );
    world.clans.get_mut(&CLAN).unwrap().reputation_score = 50_000;
    activate(&mut world, 19538);
    assert_eq!(
        texts(&drain(&mut a)),
        vec!["You need to learn the previous mastery."]
    );

    let info_body = [19538i32.to_le_bytes(), 1i32.to_le_bytes()].concat();
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_PLEDGE_SKILL_INFO, &info_body),
    );
    assert_eq!(skill_info(&drain(&mut a)), Some((19538, 1, -1, 0)));

    world
        .clans
        .get_mut(&CLAN)
        .unwrap()
        .variables
        .set("CLAN_MASTERY_4", "true".into());
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_PLEDGE_SKILL_INFO, &info_body),
    );
    assert_eq!(skill_info(&drain(&mut a)), Some((19538, 1, -1, 1)));

    drain_db(&mut db_rx);
    activate(&mut world, 19538);
    assert_eq!(skill_info(&drain(&mut a)), Some((19538, 1, 1_296_000, 2)));
    let c = &world.clans[&CLAN];
    assert_eq!(c.reputation_score, 10_000);
    assert_eq!(c.skills.get(&19538), Some(&1));
    assert_eq!(c.mastery_skill_tasks.len(), 1);
    let var = format!("{CLAN_MASTERY_SKILL_TIME}19538");
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(c,
        db::DbCommand::SaveClanVariable { clan_id: CLAN, var: v, .. } if *v == var)));

    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_PLEDGE_SKILL_INFO, &info_body),
    );
    let (_, _, secs, state) = skill_info(&drain(&mut a)).unwrap();
    assert_eq!(state, 2);
    assert!((1_295_990..=1_296_000).contains(&secs));

    // The timer fires.
    world.clans.get_mut(&CLAN).unwrap().mastery_skill_tasks[0].1 = 0;
    mastery::sweep(&mut world);
    let c = &world.clans[&CLAN];
    assert!(!c.skills.contains_key(&19538));
    assert!(c.variables.get(&var).is_none());
    assert!(c.mastery_skill_tasks.is_empty());
}

/// Switching a running skill off removes it at once, with no refund, even
/// without the activation price (F2), and answers the skill info. Its timer
/// goes with it (F3), so a later activation runs its full term.
#[test]
fn mastery_skill_switch_off_cancels_the_timer() {
    let (mut world, _db, mut a, _b) = setup(11, 100_000);
    let mut skill = clan_advent_test_skill();
    skill.id = 19538;
    skill.level = 1;
    world.data.skill_data.insert_for_test(skill);
    world
        .clans
        .get_mut(&CLAN)
        .unwrap()
        .variables
        .set("CLAN_MASTERY_4", "true".into());
    activate(&mut world, 19538);
    drain(&mut a);
    world.clans.get_mut(&CLAN).unwrap().reputation_score = 0;
    activate(&mut world, 19538);
    let c = &world.clans[&CLAN];
    assert!(!c.skills.contains_key(&19538));
    assert_eq!(c.reputation_score, 0);
    assert!(c.mastery_skill_tasks.is_empty());
    assert_eq!(skill_info(&drain(&mut a)), Some((19538, 1, -1, 1)));

    world.clans.get_mut(&CLAN).unwrap().reputation_score = 40_000;
    activate(&mut world, 19538);
    assert_eq!(world.clans[&CLAN].mastery_skill_tasks.len(), 1);
    mastery::sweep(&mut world);
    assert_eq!(world.clans[&CLAN].skills.get(&19538), Some(&1));
}

/// At load every stored end time gets a timer. One that ran out while the
/// server was down is due at once, and the first sweep removes it (F4).
#[test]
fn mastery_tasks_restore_at_load() {
    let (mut world, _db, _a, _b) = setup(11, 0);
    let now = commons::util::now_millis();
    {
        let v = &mut world.clans.get_mut(&CLAN).unwrap().variables;
        v.set("CLAN_MASTERY_SKILL_TIME_19539", (now + 60_000).to_string());
        v.set("CLAN_MASTERY_SKILL_TIME_19540", (now - 60_000).to_string());
    }
    mastery::restore_tasks(&mut world);
    assert_eq!(world.clans[&CLAN].mastery_skill_tasks.len(), 2);
    mastery::sweep(&mut world);
    let c = &world.clans[&CLAN];
    assert_eq!(c.mastery_skill_tasks.len(), 1);
    assert_eq!(c.mastery_skill_tasks[0].0, 19539);
    assert!(c.variables.get("CLAN_MASTERY_SKILL_TIME_19540").is_none());
    assert!(c.variables.get("CLAN_MASTERY_SKILL_TIME_19539").is_some());
}

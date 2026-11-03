//! `RankManager`'s character ranking: the crown, the chat tier, the ranking
//! window's character tabs and the history; the PvP and clan tabs.

use super::*;
use crate::db::{CharRankRow, DbCommand, RankingRows};
use crate::game_loop::upkeep::ranking;
use crate::network::server_packets::opcodes;
use crate::scheduler::{ScheduledTask, ms_to_ticks};

const PLAYER: i32 = 5101;
const CID: u32 = 1;

fn rank_world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, db_rx, _) = test_world();
    let rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.login.server_id = Some(2);
    (world, db_rx, rx)
}

fn row(char_id: i32, race: i32, race_rank: i32, class_rank: i32) -> CharRankRow {
    CharRankRow {
        char_id,
        name: format!("C{char_id}"),
        level: 80,
        class_id: 10,
        race,
        clan_id: 0,
        race_rank,
        class_rank,
    }
}

/// The exp list alone.
fn load(world: &mut World, rows: Vec<CharRankRow>) {
    ranking::on_loaded(
        world,
        RankingRows {
            chars: rows,
            ..Default::default()
        },
    );
}

/// `n` ranked characters 1..=n, the requester at `at` when given.
fn ranked(world: &mut World, n: i32, at: Option<i32>) {
    let rows = (1..=n)
        .map(|i| {
            let id = if Some(i) == at { PLAYER } else { 9000 + i };
            row(id, 0, i, i)
        })
        .collect();
    load(world, rows);
}

fn header(w: &mut PacketWriter, op: i16) {
    w.write_u8(0xFE);
    w.write_i16(op);
}

fn ranker(w: &mut PacketWriter, name: &str, clan: &str, race: i32) {
    w.write_sized_string(name);
    w.write_sized_string(clan);
    w.write_i32(2);
    w.write_i32(80);
    w.write_i32(10);
    w.write_i32(race);
}

fn rankers_request(world: &mut World, group: u8, scope: u8, race: i32, class: i32) {
    let mut b = vec![group, scope];
    b.extend(race.to_le_bytes());
    b.extend(class.to_le_bytes());
    on_packet(
        world,
        CID,
        ex_packet(cp::ex_opcodes::EX_RANKING_CHAR_RANKERS, &b),
    );
}

#[test]
fn the_update_starts_with_the_clans_and_repeats_every_half_hour() {
    let (mut world, mut db_rx, _rx) = rank_world();
    ranking::start(&mut world);
    let since = world.char_ranking.since;
    assert!(matches!(
        db_rx.try_recv(),
        Ok(DbCommand::LoadCharacterRanking { since: s }) if s == since
    ));
    assert!(world.scheduler.pending_for_test().contains(&(
        world.tick + ms_to_ticks(1_800_000i64),
        ScheduledTask::CharRankingUpdate
    )));
    let mut clan = test_clan(77, 9002);
    clan.name = "Wolves".into();
    world.clans.insert(77, clan);
    let mut r = row(9002, 1, 1, 1);
    r.clan_id = 77;
    load(&mut world, vec![row(9001, 0, 1, 1), r]);
    assert_eq!(world.char_ranking.list[1].clan_name, "Wolves");
    assert_eq!(world.char_ranking.list[0].clan_name, "");
}

#[test]
fn the_firsts_wear_the_crown_and_the_top_hundred_a_chat_tier() {
    let (mut world, ..) = rank_world();
    // The server's first, then a race's first in second place.
    load(
        &mut world,
        vec![row(PLAYER, 0, 1, 1), row(9002, 1, 1, 1), row(9003, 0, 2, 2)],
    );
    let r = &world.char_ranking;
    assert_eq!(
        (r.crown(PLAYER), r.crown(9002), r.crown(9003), r.crown(1)),
        (1, 2, 0, 0)
    );
    assert_eq!(
        crate::model::PlayerView::of_world(&world, PLAYER)
            .unwrap()
            .rank_crown,
        1
    );
    ranked(&mut world, 120, Some(1));
    let tier = |w: &World, id| w.char_ranking.chat_tier(id);
    assert_eq!(
        (
            tier(&world, PLAYER),
            tier(&world, 9011),
            tier(&world, 9051),
            tier(&world, 9101)
        ),
        (1, 2, 3, 0)
    );
}

#[test]
fn the_char_info_packet_repeats_the_ranks_as_the_snapshot() {
    let (mut world, _db, mut rx) = rank_world();
    load(&mut world, vec![row(9001, 0, 1, 1), row(PLAYER, 0, 2, 3)]);
    drain(&mut rx);
    on_packet(
        &mut world,
        CID,
        ex_packet(cp::ex_opcodes::EX_RANKING_CHAR_INFO, &[0]),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_RANKING_CHAR_INFO).unwrap();
    let mut w = PacketWriter::new();
    header(&mut w, opcodes::EX_RANKING_CHAR_INFO);
    for v in [2, 2, 3, 2, 3, 3, 0, 0, 0] {
        w.write_i32(v);
    }
    assert_eq!(pkt, w.into_bytes());
    // Unranked: six zeros.
    load(&mut world, vec![row(9001, 0, 1, 1)]);
    on_packet(
        &mut world,
        CID,
        ex_packet(cp::ex_opcodes::EX_RANKING_CHAR_INFO, &[0]),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_RANKING_CHAR_INFO).unwrap();
    assert_eq!(pkt.len(), 3 + 6 * 4);
}

#[test]
fn the_top_list_writes_every_ranker_past_its_count_of_150() {
    let (mut world, _db, mut rx) = rank_world();
    ranked(&mut world, 160, None);
    drain(&mut rx);
    rankers_request(&mut world, 0, 0, 0, 0);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_RANKING_CHAR_RANKERS).unwrap();
    let mut w = PacketWriter::new();
    header(&mut w, opcodes::EX_RANKING_CHAR_RANKERS);
    w.write_u8(0);
    w.write_u8(0);
    w.write_i32(0);
    let class_id = world
        .objects
        .get_component::<crate::model::Player>(&PLAYER)
        .unwrap()
        .class_id;
    w.write_i32(class_id);
    w.write_i32(150);
    for i in 1..=160 {
        ranker(&mut w, &format!("C{}", 9000 + i), "", 0);
        for v in [i, i, i, i] {
            w.write_i32(v);
        }
    }
    assert_eq!(pkt, w.into_bytes());
}

#[test]
fn around_the_requester_the_count_is_one_short_and_the_snapshot_is_theirs() {
    let (mut world, _db, mut rx) = rank_world();
    ranked(&mut world, 30, Some(15));
    drain(&mut rx);
    rankers_request(&mut world, 0, 1, 0, 0);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_RANKING_CHAR_RANKERS).unwrap();
    let class_id = world
        .objects
        .get_component::<crate::model::Player>(&PLAYER)
        .unwrap()
        .class_id;
    let mut w = PacketWriter::new();
    header(&mut w, opcodes::EX_RANKING_CHAR_RANKERS);
    w.write_u8(0);
    w.write_u8(1);
    w.write_i32(0);
    w.write_i32(class_id);
    // Places 6 to 25: twenty rows, counted as 19.
    w.write_i32(19);
    for i in 6..=25 {
        let name = if i == 15 {
            format!("C{PLAYER}")
        } else {
            format!("C{}", 9000 + i)
        };
        ranker(&mut w, &name, "", 0);
        w.write_i32(i);
        for v in [15, 15, 15] {
            w.write_i32(v);
        }
    }
    assert_eq!(pkt, w.into_bytes());
}

#[test]
fn a_friendless_requester_sees_only_themselves() {
    let (mut world, _db, mut rx) = rank_world();
    ranked(&mut world, 3, Some(2));
    drain(&mut rx);
    rankers_request(&mut world, 3, 0, 0, 0);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_RANKING_CHAR_RANKERS).unwrap();
    let p = world
        .objects
        .get_component::<crate::model::Player>(&PLAYER)
        .unwrap();
    let mut w = PacketWriter::new();
    header(&mut w, opcodes::EX_RANKING_CHAR_RANKERS);
    w.write_u8(3);
    w.write_u8(0);
    w.write_i32(0);
    w.write_i32(p.class_id);
    w.write_i32(1);
    w.write_sized_string(&p.name);
    w.write_sized_string("");
    w.write_i32(2);
    w.write_i32(p.level);
    w.write_i32(p.base_class_id);
    w.write_i32(p.race);
    w.write_i32(1);
    for v in [2, 2, 2] {
        w.write_i32(v);
    }
    assert_eq!(pkt, w.into_bytes());
}

#[test]
fn the_history_is_stored_and_read_once_then_kept_until_the_autosave_interval() {
    let (mut world, mut db_rx, mut rx) = rank_world();
    ranked(&mut world, 3, Some(3));
    let now = 20_000 * 86_400_000 + 5000;
    ranking::handle_char_history_at(&mut world, CID, now);
    match db_rx.try_recv() {
        Ok(DbCommand::StoreRankingHistory {
            char_id,
            day,
            ranking,
            oldest_day,
            ..
        }) => assert_eq!(
            (char_id, day, ranking, oldest_day),
            (PLAYER, 20_000, 3, 19_994)
        ),
        _ => panic!("expected the store"),
    }
    assert!(matches!(
        db_rx.try_recv(),
        Ok(DbCommand::LoadRankingHistory {
            client_id: CID,
            char_id: PLAYER
        })
    ));
    drain(&mut rx);
    ranking::on_history_loaded(&mut world, CID, PLAYER, vec![(20_000, 3, 77)]);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_RANKING_CHAR_HISTORY).unwrap();
    let mut w = PacketWriter::new();
    header(&mut w, opcodes::EX_RANKING_CHAR_HISTORY);
    w.write_i32(1);
    w.write_i32(20_001 * 86_400);
    w.write_i32(3);
    w.write_i64(77);
    let expected = w.into_bytes();
    assert_eq!(pkt, expected);
    // Within the interval: the kept rows, no reads.
    ranking::handle_char_history_at(&mut world, CID, now + 60_000);
    assert!(db_rx.try_recv().is_err());
    assert_eq!(
        find_ex_opcode(&mut rx, opcodes::EX_RANKING_CHAR_HISTORY).unwrap(),
        expected
    );
    // Past it: read again, without a store.
    let interval = world.cfg.character.character_data_store_interval_ticks as i64 * 100;
    ranking::handle_char_history_at(&mut world, CID, now + interval + 1);
    assert!(matches!(
        db_rx.try_recv(),
        Ok(DbCommand::LoadRankingHistory { .. })
    ));
}

fn bonus_world(race: crate::enums::Race) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, rx) = rank_world();
    world.data = dist::game_data_owned();
    let p = world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap();
    p.race = race.ordinal();
    p.base_class_id = 0;
    (world, rx)
}

fn buffs(world: &World) -> Vec<i32> {
    world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&PLAYER)
        .map(|b| b.0.iter().map(|b| b.skill_id).collect())
        .unwrap_or_default()
}

fn held(world: &World) -> Vec<i32> {
    let mut v: Vec<i32> = world
        .objects
        .get_component::<crate::model::components::skills::OptionSkills>(&PLAYER)
        .map(|o| o.0.keys().copied().collect())
        .unwrap_or_default();
    v.sort();
    v
}

#[test]
fn the_server_first_gets_every_bonus_and_the_buff_zone_clock() {
    let (mut world, mut rx) = bonus_world(crate::enums::Race::Human);
    load(&mut world, vec![row(PLAYER, 0, 1, 1)]);
    drain(&mut rx);
    ranking::apply_skill_bonuses(&mut world, CID, PLAYER);
    assert!(buffs(&world).contains(&60003));
    assert!(buffs(&world).contains(&60006));
    assert_eq!(held(&world), vec![54204, 60012, 60013, 60014, 60015]);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_RANKING_CHAR_BUFFZONE_NPC_INFO).unwrap();
    assert_eq!(&pkt[3..], &0i32.to_le_bytes());
}

#[test]
fn a_lower_rank_at_the_next_login_takes_the_old_bonuses_off() {
    let (mut world, _rx) = bonus_world(crate::enums::Race::Human);
    load(&mut world, vec![row(PLAYER, 0, 1, 1)]);
    ranking::apply_skill_bonuses(&mut world, CID, PLAYER);
    // Now 40th of the server and 2nd of the race.
    let mut rows: Vec<CharRankRow> = (1..=39).map(|i| row(9000 + i, 1, i, i)).collect();
    rows.push(row(PLAYER, 0, 2, 2));
    load(&mut world, rows);
    ranking::apply_skill_bonuses(&mut world, CID, PLAYER);
    let b = buffs(&world);
    assert!(b.contains(&60005) && !b.contains(&60003) && !b.contains(&60006));
    // The transformation stays for a race's first three.
    assert_eq!(held(&world), vec![54204, 60012]);
}

#[test]
fn the_sylph_and_high_elf_firsts_keep_their_race_buff_past_the_login() {
    let (mut world, _rx) = bonus_world(crate::enums::Race::Sylph);
    // A race's first outside the server's hundred.
    let mut rows: Vec<CharRankRow> = (1..=100).map(|i| row(9000 + i, 0, i, i)).collect();
    rows.push(row(PLAYER, 30, 1, 1));
    load(&mut world, rows);
    ranking::apply_skill_bonuses(&mut world, CID, PLAYER);
    assert!(buffs(&world).contains(&46033));
    assert_eq!(held(&world), vec![54226, 60015]);
    // Dropped to the race's fourth: the passive and the transformation go,
    // the buff stays.
    let mut rows: Vec<CharRankRow> = (1..=100).map(|i| row(9000 + i, 0, i, i)).collect();
    rows.push(row(PLAYER, 30, 4, 4));
    load(&mut world, rows);
    ranking::apply_skill_bonuses(&mut world, CID, PLAYER);
    assert!(buffs(&world).contains(&46033));
    assert_eq!(held(&world), vec![54226]);
}

// ---------------------------------------------------------------------------
// The PvP and clan lists
// ---------------------------------------------------------------------------

/// `n` PvP-ranked characters, the requester at `at`; every third of race 1
/// and in clan "Wolves".
fn pvp_ranked(world: &mut World, n: i32, at: i32) {
    let mut clan = test_clan(77, PLAYER);
    clan.name = "Wolves".into();
    world.clans.insert(77, clan);
    let pvp = (1..=n)
        .map(|i| crate::db::PvpRankRow {
            char_id: if i == at { PLAYER } else { 9000 + i },
            name: format!("P{i}"),
            level: 80,
            class_id: 10,
            race: i32::from(i % 3 == 0),
            clan_id: if i % 3 == 0 { 77 } else { 0 },
            kills: 100 - i,
            deaths: i,
            points: 50 - i,
            race_rank: i,
        })
        .collect();
    ranking::on_loaded(
        world,
        RankingRows {
            pvp,
            ..Default::default()
        },
    );
}

/// `ExPvpRankingList`'s rows as `(name, rank, kills)`, `None` when nothing
/// came.
fn pvp_list(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    tab: u8,
    kind: u8,
    race: i32,
) -> Option<Vec<(String, i32, i32)>> {
    drain(rx);
    let mut b = vec![1, tab, kind];
    b.extend(race.to_le_bytes());
    on_packet(
        world,
        CID,
        ex_packet(cp::ex_opcodes::EX_PVP_RANKING_LIST, &b),
    );
    let pkt = find_ex_opcode(rx, opcodes::EX_PVP_RANKING_LIST)?;
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(
        (r.read_u8(), r.read_u8(), r.read_u8(), r.read_i32()),
        (Some(1), Some(tab), Some(kind), Some(race))
    );
    let n = r.read_i32().unwrap();
    let rows = (0..n)
        .map(|_| {
            let name = r.read_sized_string().unwrap();
            r.read_sized_string().unwrap();
            r.read_i32_array::<3>().unwrap();
            r.read_i64().unwrap();
            let [rank, _race_rank, kills, _deaths] = r.read_i32_array::<4>().unwrap();
            (name, rank, kills)
        })
        .collect();
    assert!(r.read_u8().is_none(), "nothing past the rows");
    Some(rows)
}

#[test]
fn the_pvp_tabs_rank_by_kills_and_filter_like_the_character_tabs() {
    let (mut world, _db, mut rx) = rank_world();
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .clan_id = 77;
    pvp_ranked(&mut world, 30, 15);
    // The top: every row, ranked from 1.
    let top = pvp_list(&mut world, &mut rx, 0, 0, 0).unwrap();
    assert_eq!((top.len(), top[0].clone()), (30, ("P1".into(), 1, 99)));
    // Around the requester: the 10 above, the requester and the 9 below,
    // with their places in the whole list.
    let around = pvp_list(&mut world, &mut rx, 0, 1, 0).unwrap();
    let ranks: Vec<i32> = around.iter().map(|r| r.1).collect();
    assert_eq!(ranks, (5..=24).collect::<Vec<_>>());
    // A race: the client's race, ranked within it.
    let race = pvp_list(&mut world, &mut rx, 1, 0, 1).unwrap();
    assert_eq!(race.len(), 10);
    assert_eq!(race[1], ("P6".into(), 2, 94));
    // The clan: the requester's clan by name.
    let clan = pvp_list(&mut world, &mut rx, 3, 0, 0).unwrap();
    assert_eq!(clan.len(), 10);
    // A race of 255 is an empty list; a tab or race Java has no value for
    // sends nothing.
    assert_eq!(pvp_list(&mut world, &mut rx, 0, 0, 255), Some(vec![]));
    assert_eq!(pvp_list(&mut world, &mut rx, 5, 0, 0), None);
    assert_eq!(pvp_list(&mut world, &mut rx, 1, 0, 32), None);
}

#[test]
fn the_pvp_my_info_has_the_points_rank_kills_and_deaths() {
    let (mut world, _db, mut rx) = rank_world();
    let my_info = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx);
        on_packet(
            world,
            CID,
            ex_packet(cp::ex_opcodes::EX_PVP_RANKING_MY_INFO, &[]),
        );
        find_ex_opcode(rx, opcodes::EX_PVP_RANKING_MY_INFO).unwrap()
    };
    let expect = |points: i64, rest: [i32; 4]| {
        let mut w = PacketWriter::new();
        header(&mut w, opcodes::EX_PVP_RANKING_MY_INFO);
        w.write_i64(points);
        for v in rest {
            w.write_i32(v);
        }
        w.into_bytes()
    };
    assert_eq!(my_info(&mut world, &mut rx), expect(0, [0; 4]));
    pvp_ranked(&mut world, 5, 3);
    assert_eq!(my_info(&mut world, &mut rx), expect(47, [3, 3, 97, 3]));
}

/// `n` ranked clans 1..=n, the requester's (77) at `at`.
fn clans_ranked(world: &mut World, n: i32, at: i32) {
    let clans = (1..=n)
        .map(|i| crate::db::ClanRankRow {
            clan_id: if i == at { 77 } else { 500 + i },
            clan_name: format!("K{i}"),
            clan_level: 5,
            leader_name: format!("L{i}"),
            leader_level: 70,
            exp: i64::from(1000 - i),
        })
        .collect();
    ranking::on_loaded(
        world,
        RankingRows {
            clans,
            ..Default::default()
        },
    );
}

#[test]
fn the_clan_tabs_list_the_top_or_the_clans_around_the_requesters() {
    let (mut world, _db, mut rx) = rank_world();
    let mut clan = test_clan(77, PLAYER);
    clan.members.push(clan_member(PLAYER, "Me"));
    clan.exp = 4321;
    world.clans.insert(77, clan);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .clan_id = 77;
    clans_ranked(&mut world, 3, 2);
    drain(&mut rx);
    on_packet(
        &mut world,
        CID,
        ex_packet(cp::ex_opcodes::EX_PLEDGE_RANKING_LIST, &[1]),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_PLEDGE_RANKING_LIST).unwrap();
    let mut w = PacketWriter::new();
    header(&mut w, opcodes::EX_PLEDGE_RANKING_LIST);
    w.write_u8(1);
    w.write_i32(3);
    for i in 1..=3 {
        w.write_i32(i);
        w.write_i32(i);
        w.write_sized_string(&format!("K{i}"));
        w.write_i32(5);
        w.write_sized_string(&format!("L{i}"));
        w.write_i32(70);
        // Only the requester's clan is still in the table.
        w.write_i32(i32::from(i == 2));
        w.write_i32(1000 - i);
    }
    assert_eq!(pkt, w.into_bytes());

    on_packet(
        &mut world,
        CID,
        ex_packet(cp::ex_opcodes::EX_PLEDGE_RANKING_MY_INFO, &[]),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_PLEDGE_RANKING_MY_INFO).unwrap();
    let mut w = PacketWriter::new();
    header(&mut w, opcodes::EX_PLEDGE_RANKING_MY_INFO);
    for v in [2, 2, 4321] {
        w.write_i32(v);
    }
    assert_eq!(pkt, w.into_bytes());

    // Around a clan past the 11th: the ten above it and the nine below.
    clans_ranked(&mut world, 40, 20);
    on_packet(
        &mut world,
        CID,
        ex_packet(cp::ex_opcodes::EX_PLEDGE_RANKING_LIST, &[1]),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_PLEDGE_RANKING_LIST).unwrap();
    let mut r = commons::network::PacketReader::new(&pkt[4..]);
    assert_eq!(r.read_i32(), Some(20));
    assert_eq!(r.read_i32(), Some(10));
}

// ---------------------------------------------------------------------------
// The olympiad, hero and pet lists
// ---------------------------------------------------------------------------

/// Five nobles 1..=5 by points, the requester third; odd places of class 88,
/// even of 90.
fn nobles_ranked(world: &mut World) {
    let olympiad = (1..=5)
        .map(|i| crate::db::OlyRankRow {
            char_id: if i == 3 { PLAYER } else { 9000 + i },
            name: format!("N{i}"),
            level: 85,
            class_id: if i % 2 == 1 { 88 } else { 90 },
            points: 100 - i,
            hero_count: i32::from(i == 1),
            ..Default::default()
        })
        .collect();
    ranking::on_loaded(
        world,
        RankingRows {
            olympiad,
            ..Default::default()
        },
    );
}

/// `ExOlympiadRankingInfo`'s rows as `(name, rank, previous rank)`; `None`
/// when nothing came, `Some(None)` when it ended before the count.
fn oly_list(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    tab: u8,
    kind: u8,
    class_id: i32,
) -> Option<Option<Vec<(String, i32, i32)>>> {
    drain(rx);
    let mut b = vec![tab, kind, 1];
    b.extend(class_id.to_le_bytes());
    b.extend(0i32.to_le_bytes());
    on_packet(
        world,
        CID,
        ex_packet(cp::ex_opcodes::EX_OLYMPIAD_RANKING_INFO, &b),
    );
    let pkt = find_ex_opcode(rx, opcodes::EX_OLYMPIAD_RANKING_INFO)?;
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(
        (r.read_u8(), r.read_u8(), r.read_u8(), r.read_i32()),
        (Some(tab), Some(kind), Some(1), Some(class_id))
    );
    assert_eq!(r.read_i32_array::<3>(), Some([0, 933, 10]));
    let Some(n) = r.read_i32() else {
        return Some(None);
    };
    let rows = (0..n)
        .map(|_| {
            let name = r.read_sized_string().unwrap();
            r.read_sized_string().unwrap();
            let [rank, prev] = r.read_i32_array::<2>().unwrap();
            r.read_i32_array::<11>().unwrap();
            (name, rank, prev)
        })
        .collect();
    assert!(r.read_u8().is_none(), "nothing past the rows");
    Some(Some(rows))
}

#[test]
fn the_olympiad_tabs_show_the_top_or_the_requesters_place() {
    let (mut world, _db, mut rx) = rank_world();
    // Nothing ranked: the header alone.
    assert_eq!(oly_list(&mut world, &mut rx, 0, 0, 88), Some(None));
    nobles_ranked(&mut world);
    let row = |n: i32, rank, prev| (format!("N{n}"), rank, prev);
    // The top: ranked from 1, every previous rank 1.
    assert_eq!(
        oly_list(&mut world, &mut rx, 0, 0, 88),
        Some(Some(vec![
            row(1, 1, 1),
            row(2, 2, 1),
            row(3, 3, 1),
            row(4, 4, 1),
            row(5, 5, 1)
        ]))
    );
    // A class's top.
    assert_eq!(
        oly_list(&mut world, &mut rx, 1, 0, 90),
        Some(Some(vec![row(2, 1, 1), row(4, 2, 1)]))
    );
    // Around the requester, within the class: places in the whole list.
    assert_eq!(
        oly_list(&mut world, &mut rx, 1, 1, 88),
        Some(Some(vec![row(1, 1, 1), row(3, 3, 3), row(5, 5, 5)]))
    );
    // A tab past the class's, or a class Java does not know: nothing.
    assert_eq!(oly_list(&mut world, &mut rx, 2, 0, 88), None);
    assert_eq!(oly_list(&mut world, &mut rx, 1, 0, 9999), None);
}

#[test]
fn the_olympiad_my_info_reads_the_places_then_writes_them() {
    let (mut world, mut db_rx, mut rx) = rank_world();
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .base_class_id = 88;
    world.olympiad.current_cycle = 4;
    while db_rx.try_recv().is_ok() {}
    on_packet(
        &mut world,
        CID,
        ex_packet(cp::ex_opcodes::EX_OLYMPIAD_MY_RANKING_INFO, &[]),
    );
    assert!(matches!(
        db_rx.try_recv(),
        Ok(DbCommand::LoadOlympiadMyRanking {
            client_id: CID,
            char_id: PLAYER,
            class_id: 88
        })
    ));
    drain(&mut rx);
    ranking::on_olympiad_my_ranking_loaded(
        &mut world,
        CID,
        (2, 6, 1, 0, 80),
        (5, 3, 3, 1, 40),
        (2, 1),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_OLYMPIAD_MY_RANKING_INFO).unwrap();
    let (year, month, ..) = commons::util::civil_from_millis(commons::util::now_millis());
    let mut w = PacketWriter::new();
    header(&mut w, opcodes::EX_OLYMPIAD_MY_RANKING_INFO);
    // The cycle is `min(cycle - 1, 0)`: 0.
    for v in [
        year as i32,
        month as i32,
        0,
        2,
        6,
        1,
        80,
        5,
        3,
        3,
        1,
        10,
        40,
        2,
        1,
        0,
    ] {
        w.write_i32(v);
    }
    assert_eq!(pkt, w.into_bytes());
}

fn hero_row(name: &str, clan_id: i32) -> crate::db::HeroRankRow {
    crate::db::HeroRankRow {
        name: name.into(),
        clan_id,
        male: true,
        base_class: 88,
        level: 85,
        points: 50,
        ..Default::default()
    }
}

fn write_hero(w: &mut PacketWriter, name: &str, clan: &str, clan_level: i32) {
    w.write_sized_string(name);
    w.write_sized_string(clan);
    w.write_i32(2);
    w.write_i32(0);
    w.write_i32(1);
    w.write_i32(88);
    w.write_i32(85);
    for v in [0, 0, 0, 0, 50, clan_level] {
        w.write_i32(v);
    }
}

#[test]
fn the_hero_list_stops_at_a_hero_whose_clan_is_gone() {
    let (mut world, _db, mut rx) = rank_world();
    let mut clan = test_clan(77, PLAYER);
    clan.name = "Wolves".into();
    clan.level = 6;
    world.clans.insert(77, clan);
    let lists = || RankingRows {
        heroes: vec![
            hero_row("H1", 77),
            hero_row("H2", 0),
            hero_row("H3", 0),
            hero_row("H4", 555),
            hero_row("H5", 0),
        ],
        ..Default::default()
    };
    // No crowned heroes: the list is not read.
    ranking::on_loaded(&mut world, lists());
    assert!(world.char_ranking.heroes.is_empty());
    world.olympiad.heroes = vec![(1, 88), (2, 88)];
    ranking::on_loaded(&mut world, lists());
    assert_eq!(world.char_ranking.heroes.len(), 3);
    drain(&mut rx);
    on_packet(
        &mut world,
        CID,
        ex_packet(cp::ex_opcodes::EX_OLYMPIAD_HERO_AND_LEGEND_INFO, &[]),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_OLYMPIAD_HERO_AND_LEGEND_INFO).unwrap();
    let mut w = PacketWriter::new();
    header(&mut w, opcodes::EX_OLYMPIAD_HERO_AND_LEGEND_INFO);
    // The top hero after two bytes; the heroes now less one before the
    // rest, each followed by the list's count less one.
    w.write_u8(1);
    w.write_u8(1);
    write_hero(&mut w, "H1", "Wolves", 6);
    w.write_i32(1);
    write_hero(&mut w, "H2", "", 0);
    w.write_i32(2);
    write_hero(&mut w, "H3", "", 0);
    w.write_i32(2);
    assert_eq!(pkt, w.into_bytes());
}

const COLLAR: i32 = 93_000;

/// Three ranked pets: two of type 12 (the requester's collar 0x7100_0002
/// second) and one of type 15.
fn pets_ranked(world: &mut World) {
    for (npc_id, item_id, pet_type, index) in [(16_100, COLLAR, 12, 1), (16_101, 93_001, 15, 2)] {
        world
            .data
            .pet_data
            .insert_for_test(crate::data::pet_data::PetTemplate {
                npc_id,
                item_id,
                pet_type,
                index,
                ..Default::default()
            });
    }
    world
        .data
        .pet_types
        .insert_for_test(crate::data::pet_type_data::PetType {
            id: 12,
            name: "Swift".into(),
            skill: (49_001, 1),
        });
    world
        .data
        .pet_types
        .insert_for_test(crate::data::pet_type_data::PetType {
            id: 105,
            name: "Kitty".into(),
            skill: (0, 0),
        });
    let pet = |collar, item_id, name: &str| crate::db::PetRankRow {
        item_obj_id: collar,
        item_id,
        name: Some(name.into()),
        level: 50,
        owner_id: 9001,
        owner_name: "Owner".into(),
        owner_race: 1,
        owner_level: 80,
        clan_id: 0,
    };
    ranking::on_loaded(
        world,
        RankingRows {
            pets: vec![
                pet(0x7100_0001, 93_001, "Swift Kitty"),
                pet(0x7100_0003, COLLAR, "Rex"),
                pet(0x7100_0002, COLLAR, "Swift Kitty"),
            ],
            ..Default::default()
        },
    );
}

/// `ExPetRankingList`'s rows as `(name, npc, type, rank)`; `None` when
/// nothing came, `Some(None)` when it ended before the count.
fn pet_list(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    season: u8,
    tab: u8,
    kind: u8,
) -> Option<Option<Vec<(String, i32, i16, i32)>>> {
    drain(rx);
    let mut b = vec![season, tab, kind];
    b.extend(0x7100_0002i32.to_le_bytes());
    on_packet(
        world,
        CID,
        ex_packet(cp::ex_opcodes::EX_PET_RANKING_LIST, &b),
    );
    let pkt = find_ex_opcode(rx, opcodes::EX_PET_RANKING_LIST)?;
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(
        (r.read_u8(), r.read_u8(), r.read_i16(), r.read_i32()),
        (
            Some(season),
            Some(tab),
            Some(i16::from(kind)),
            Some(0x7100_0002)
        )
    );
    let Some(n) = r.read_i32() else {
        return Some(None);
    };
    let rows = (0..n)
        .map(|_| {
            let name = r.read_sized_string().unwrap();
            assert_eq!(r.read_sized_string().as_deref(), Some("Owner"));
            r.read_sized_string().unwrap();
            let npc = r.read_i32().unwrap();
            let pet_type = r.read_i16().unwrap();
            assert_eq!(
                (r.read_i16(), r.read_i16(), r.read_i16()),
                (Some(50), Some(1), Some(80))
            );
            let [rank, snapshot] = r.read_i32_array::<2>().unwrap();
            assert_eq!(rank, snapshot);
            (name, npc, pet_type, rank)
        })
        .collect();
    assert!(r.read_u8().is_none(), "nothing past the rows");
    Some(Some(rows))
}

#[test]
fn the_pet_tabs_rank_by_exp_and_never_find_the_requester() {
    let (mut world, _db, mut rx) = rank_world();
    pets_ranked(&mut world);
    // The name is the type's skill and the name's id: "Rex" has no type.
    let kitty = "49001;1;105".to_string();
    assert_eq!(
        pet_list(&mut world, &mut rx, 0, 0, 0),
        Some(Some(vec![
            (kitty.clone(), 1_016_101, 15, 1),
            (String::new(), 1_016_100, 12, 2),
            (kitty.clone(), 1_016_100, 12, 3),
        ]))
    );
    // A pet type.
    assert_eq!(
        pet_list(&mut world, &mut rx, 0, 1, 12),
        Some(Some(vec![
            (String::new(), 1_016_100, 12, 1),
            (kitty, 1_016_100, 12, 2),
        ]))
    );
    // "Around the requester" finds nobody; the class tab writes no count;
    // the friends tab throws in Java.
    assert_eq!(pet_list(&mut world, &mut rx, 1, 0, 0), Some(Some(vec![])));
    assert_eq!(pet_list(&mut world, &mut rx, 0, 2, 0), Some(None));
    assert_eq!(pet_list(&mut world, &mut rx, 0, 4, 0), None);
}

#[test]
fn the_pet_my_info_ranks_the_collar_among_its_type() {
    let (mut world, _db, mut rx) = rank_world();
    pets_ranked(&mut world);
    let my_info = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, pet_id: i32| {
        drain(rx);
        on_packet(
            world,
            CID,
            ex_packet(
                cp::ex_opcodes::EX_PET_RANKING_MY_INFO,
                &pet_id.to_le_bytes(),
            ),
        );
        find_ex_opcode(rx, opcodes::EX_PET_RANKING_MY_INFO).unwrap()
    };
    let expect = |pet_id: i32, ranks: [i32; 4]| {
        let mut w = PacketWriter::new();
        header(&mut w, opcodes::EX_PET_RANKING_MY_INFO);
        w.write_i32(pet_id);
        w.write_i16(1);
        w.write_i32(-1);
        w.write_i32(0);
        for v in ranks {
            w.write_i32(v);
        }
        w.into_bytes()
    };
    // A collar the requester holds no evolve or item of: index 0, which no
    // species has, so type 0 and no type rank.
    assert_eq!(
        my_info(&mut world, &mut rx, 0x7100_0002),
        expect(0x7100_0002, [3, 3, 0, 0])
    );
    // Evolved to index 1 (type 12): second of its type.
    let row = crate::db::PetRow {
        collar_object_id: 0x7100_0002,
        name: String::new(),
        level: 50,
        cur_hp: 0.0,
        cur_mp: 0.0,
        exp: 0,
        sp: 0,
        fed: 0,
        restore: false,
        evolve: Some((1, 1)),
        skills: Vec::new(),
    };
    world.objects.add_components(
        &PLAYER,
        crate::model::components::summons::PlayerPets([(0x7100_0002, row)].into()),
    );
    assert_eq!(
        my_info(&mut world, &mut rx, 0x7100_0002),
        expect(0x7100_0002, [3, 3, 2, 2])
    );
    assert_eq!(my_info(&mut world, &mut rx, 0), expect(0, [0; 4]));
}

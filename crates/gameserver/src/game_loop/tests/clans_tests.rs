mod ally;
mod announce;
mod clan_warehouse;
mod contribution;
mod crests;
mod mastery;
mod membership;
mod mission;
mod mission_handlers;
mod ranks;
mod recruit;
mod residence;
mod shop;
mod skills;
mod subunits;
mod war;

use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::character::subclass;
use crate::game_loop::clans::academy;
use crate::game_loop::clans::clan_skills::reapply_clan_advent_on_profession_change;
use crate::game_loop::combat::pvp;
use crate::game_loop::commerce::warehouse;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::social::chat;
use crate::game_loop::{clans, helpers};

/// Build a level-1 clan of `members` (first is leader) directly in the world
/// and wire the members' Player clan fields — the fixture every lifecycle test
/// starts from.
pub(super) fn install_clan(world: &mut World, clan_id: i32, member_oids: &[i32]) {
    world.clans.insert(
        clan_id,
        Clan {
            level: 1,
            members: member_oids
                .iter()
                .map(|&o| {
                    let mut m = clan_member_p(o);
                    if o == member_oids[0] {
                        m.power_grade = 1; // leader
                    }
                    m
                })
                .collect(),
            ..test_clan(clan_id, member_oids[0])
        },
    );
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

/// Clan 5000 of its leader 3001 on client 1 and the plain member `other` on
/// client 2; no database command waits.
fn clan_of_two(other: i32) -> (World, db::CmdRx, [UnboundedReceiver<bytes::Bytes>; 2]) {
    clan_of(&[3001, other], other)
}

/// The same without `other` in the clan.
fn leader_and_clanless(other: i32) -> (World, db::CmdRx, [UnboundedReceiver<bytes::Bytes>; 2]) {
    clan_of(&[3001], other)
}

/// Clan 5000 of `members`, 3001 and `other` being online.
fn clan_of(
    members: &[i32],
    other: i32,
) -> (World, db::CmdRx, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let rxs = [(1, 3001), (2, other)].map(|(n, oid)| ingame_player(&mut world, n, oid, 0, 0, 0));
    install_clan(&mut world, 5000, members);
    drain_db(&mut db_rx);
    (world, db_rx, rxs)
}

/// Clan 5000 led by 3001 on client 1, and clan 5001 led by 3003 on client 2.
pub(super) fn two_clans() -> (World, db::CmdRx, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, db_rx, rxs) = leader_and_clanless(3003);
    install_clan(&mut world, 5001, &[3003]);
    (world, db_rx, rxs)
}

fn invite_body(target_oid: i32, pledge_type: i32) -> Vec<u8> {
    packet_body(&[&target_oid, &pledge_type])
}

pub(super) fn pad_clan(world: &mut World, clan_id: i32, to: usize) {
    let c = world.clans.get_mut(&clan_id).unwrap();
    let mut i = 0;
    while c.members.len() < to {
        c.members.push(model::clan::ClanMember {
            level: 40,
            ..clan_member(90_000 + clan_id + i, &format!("Pad{clan_id}x{i}"))
        });
        i += 1;
    }
}

/// `RequestExPledgeMissionReward` holds a `RewardRequest` for 300 ms; a
/// claim arriving inside it is dropped, and one after it is paid.
#[test]
fn a_mission_claim_holds_the_reward_lock_for_300_ms() {
    use data::daily_mission_data::{DailyMission, MissionHandler};

    const PLAYER: i32 = 9170;
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world.clans.insert(77, test_clan(77, PLAYER));
    world.player_mut(PLAYER).clan_id = 77;
    // Two open missions, paying 10 and 20 clan reputation (item -200).
    for (id, reputation) in [(1, 10), (2, 20)] {
        world.data.daily_missions.insert_for_test(DailyMission {
            id,
            required_completions: 1,
            rewards: vec![(-200, reputation)],
            class_restriction: vec![],
            handler: MissionHandler::JoinClan,
            min_level: 0,
            max_level: 127,
            win_only: false,
            daily_reset: false,
            is_one_time: true,
            is_main_class_only: false,
            is_dual_class_only: false,
            is_displayed_when_not_available: true,
        });
    }
    clans::mission::on_clan_join(&mut world, PLAYER);
    let reputation_after_claim = |world: &mut World, id: i32| {
        send_ex(
            world,
            1,
            cp::ex_opcodes::EX_PLEDGE_MISSION_REWARD,
            &id.to_le_bytes(),
        );
        world.clans[&77].reputation_score
    };

    assert_eq!(reputation_after_claim(&mut world, 1), 10, "paid");
    assert_eq!(reputation_after_claim(&mut world, 2), 10, "locked");
    advance_ticks(&mut world, 2);
    assert_eq!(reputation_after_claim(&mut world, 2), 10, "200 ms: locked");
    advance_ticks(&mut world, 1);
    assert_eq!(reputation_after_claim(&mut world, 2), 30, "300 ms: paid");
}

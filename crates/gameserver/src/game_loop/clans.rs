use crate::game_loop::helpers::{player_name_or_empty, send_to_client, send_to_player};
use commons::network::PacketReader;
use commons::number::ToNumber;
use data::model::clan::ClanVariables;
use data::model::clan::MemberContribution;
use data::model::inventory::Warehouse;
use std::collections::BTreeMap;
use std::collections::HashMap;
use tracing::warn;

use crate::game_loop::world::World;
use data::model::Player;
use data::model::clan::{ALL_CLAN_PRIVILEGES, Clan, ClanMember};
use db::DbCommand;
use network::server_packets::{self, SmParam, sm_ids};

use super::helpers::client_for_player;

pub(crate) mod academy;
pub(crate) mod alliance;
pub(crate) mod announce;
pub mod clan_skills;
pub(crate) mod contribution;
pub(crate) mod crests;
pub(crate) mod hall_auction;
pub(crate) mod hall_function;
pub(crate) mod mastery;
mod membership;
pub(crate) mod mission;
mod ranks;
pub(crate) mod recruit;
pub(crate) mod roster;
pub(crate) mod shop;
pub(crate) mod wars;

pub(crate) use alliance::{
    ally_clan_ids, handle_ally_dismiss, handle_ally_leave, handle_create_ally,
    handle_dissolve_ally, handle_request_ally_info, handle_request_answer_join_ally,
    handle_request_dismiss_ally, handle_request_join_ally,
};

pub(crate) use clan_skills::{
    add_clan_skill, apply_clan_advent_on_login, apply_clan_skills_to_member,
    apply_siege_skills_to_leader, force_new_leader, give_clan_skills, online_members,
    remove_clan_advent, remove_clan_skill, remove_clan_skills_from_member,
    set_residential_skills_of_clan,
};
#[cfg(test)]
pub(crate) use clan_skills::{give_residential_skills, remove_residential_skills};
pub(crate) use crests::{
    handle_request_ally_crest, handle_request_ex_pledge_crest_large,
    handle_request_ex_set_pledge_crest_large, handle_request_pledge_crest,
    handle_request_set_ally_crest, handle_request_set_pledge_crest,
};
pub(crate) use membership::{
    add_clan_member, handle_clan_dissolve_task, handle_dissolve_clan, handle_recover_clan,
    handle_request_answer_join_pledge, handle_request_clan_ask_join_by_name,
    handle_request_join_pledge, handle_request_oust_pledge_member,
    handle_request_withdrawal_pledge, remove_clan_member, schedule_clan_dissolve,
};
pub(crate) use ranks::{
    broadcast_clan_status, handle_cancel_clan_leader_change, handle_change_clan_leader,
    handle_ex_pledge_level_up, handle_increase_clan_level, handle_request_give_nick_name,
    handle_request_pledge_member_info, handle_request_pledge_member_list,
    handle_request_pledge_member_power_info, handle_request_pledge_power,
    handle_request_pledge_power_grade_list, handle_request_pledge_reorganize_member,
    handle_request_pledge_set_member_power_grade, handle_request_pledge_skill_info,
};
pub(crate) use recruit::{
    handle_request_pledge_draft_list_apply, handle_request_pledge_draft_list_search,
    handle_request_pledge_recruit_board_access, handle_request_pledge_recruit_board_detail,
    handle_request_pledge_recruit_board_search,
    handle_request_pledge_sign_in_for_open_joining_method, handle_request_pledge_waiting_applied,
    handle_request_pledge_waiting_apply, handle_request_pledge_waiting_list,
    handle_request_pledge_waiting_user, handle_request_pledge_waiting_user_accept,
};
#[cfg(test)]
pub(crate) use wars::war_between;
pub(crate) use wars::{
    at_war_between, clan_is_at_war, clan_war_on_kill, delete_clan_wars, handle_clan_war_timeout,
    handle_request_pledge_war_list, handle_request_start_pledge_war,
    handle_request_stop_pledge_war, handle_request_surrender_pledge_war, mutual_war_between,
    rearm_clan_wars_at_boot, war_relation_bits,
};

use crate::game_loop::helpers;
pub(crate) use commons::util::now_millis;

/// Case-insensitive: players type clan names in any case.
pub(crate) fn by_name<'w>(world: &'w World, name: &str) -> Option<&'w Clan> {
    data::model::named::find_named(world.clans.values(), name)
}

/// Goes through [`by_name`] so that a name that cannot be created is exactly a
/// name that can be found.
pub(crate) fn name_taken(world: &World, name: &str) -> bool {
    by_name(world, name).is_some()
}

pub(crate) fn clan_create_cooldown_ms(world: &World) -> i64 {
    i64::from(world.cfg.character.alt_clan_create_days) * super::time::MILLIS_PER_DAY
}

pub(crate) fn clan_join_penalty_ms(world: &World) -> i64 {
    i64::from(world.cfg.character.alt_clan_join_days) * super::time::MILLIS_PER_DAY
}

pub(crate) fn clan_dissolve_delay_ms(world: &World) -> i64 {
    i64::from(world.cfg.character.alt_clan_dissolve_days) * super::time::MILLIS_PER_DAY
}

pub(crate) const CLAN_ADVENT_SKILL_ID: i32 = 19009;
pub(crate) const CLAN_ADVENT_SKILL_LEVEL: i32 = 1;

pub(crate) fn handle_create_clan(world: &mut World, client_id: u32, player_oid: i32, args: &str) {
    let mut tokens = args.split(' ').filter(|t| !t.is_empty());
    let Some(name) = tokens.next().map(str::to_string) else {
        return;
    };
    if tokens.next().is_some() {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::CLAN_NAME_IS_INVALID);
        return;
    }
    create_clan(world, player_oid, &name);
}

/// `//pledge create` skips the recreate cooldown by zeroing the target's expiry
/// before calling this, and restoring it on failure.
pub(crate) fn create_clan(world: &mut World, leader_oid: i32, name: &str) -> Option<i32> {
    let leader_client = client_for_player(world, leader_oid)?;
    let name = name.to_string();

    let p = world.objects.get_component::<Player>(&leader_oid)?;
    if p.level < 10 {
        helpers::send_sm_bare_to_client(
            world,
            leader_client,
            sm_ids::YOU_DO_NOT_MEET_THE_CRITERIA_IN_ORDER_TO_CREATE_A_CLAN,
        );
        return None;
    }
    if p.clan_id != 0 {
        helpers::send_sm_bare_to_client(
            world,
            leader_client,
            sm_ids::YOU_HAVE_FAILED_TO_CREATE_A_CLAN,
        );
        return None;
    }
    if now_millis() < p.clan_create_expiry_time {
        helpers::send_sm_bare_to_client(
            world,
            leader_client,
            sm_ids::YOU_MUST_WAIT_10_DAYS_BEFORE_CREATING_A_NEW_CLAN,
        );
        return None;
    }
    // Letters and digits of any script are allowed; lengths are counted in
    // UTF-16 units.
    let name_length = name.encode_utf16().count();
    if !commons::util::is_alpha_numeric(&name) || name_length < 2 {
        helpers::send_sm_bare_to_client(world, leader_client, sm_ids::CLAN_NAME_IS_INVALID);
        return None;
    }
    if name_length > 16 {
        helpers::send_sm_bare_to_client(
            world,
            leader_client,
            sm_ids::CLAN_NAME_S_LENGTH_IS_INCORRECT,
        );
        return None;
    }
    if name_taken(world, &name) {
        send_to_client(
            world,
            leader_client,
            server_packets::system_message_with(
                sm_ids::S1_ALREADY_EXISTS,
                &[SmParam::Text(name.clone())],
            ),
        );
        return None;
    }

    let Some(clan_id) = world.alloc_object_id() else {
        warn!("create_clan: object-id pool exhausted.");
        return None;
    };
    let leader = {
        let p = world
            .objects
            .get_component::<Player>(&leader_oid)
            .expect("checked above");
        ClanMember {
            char_id: leader_oid,
            name: p.name.clone(),
            level: p.level,
            class_id: p.class_id,
            sex: i32::from(p.is_female),
            race: p.race,
            power_grade: 1,
            title: p.title.clone(),
            pledge_type: 0,
            apprentice: 0,
            sponsor: 0,
            contribution: MemberContribution::default(),
        }
    };
    let clan = Clan {
        id: clan_id,
        name: name.clone(),
        leader_id: leader_oid,
        level: 0,
        reputation_score: 0,
        castle_id: 0,
        members: vec![leader],
        skills: HashMap::default(),
        sub_pledge_skills: BTreeMap::default(),
        warehouse: Warehouse::default(),
        char_penalty_expiry_time: 0,
        dissolving_expiry_time: 0,
        rank_privs: HashMap::default(),
        new_leader_id: 0,
        sub_pledges: HashMap::default(),
        ally_id: 0,
        ally_name: String::new(),
        ally_penalty_expiry_time: 0,
        ally_penalty_type: 0,
        crest_id: 0,
        crest_large_id: 0,
        ally_crest_id: 0,
        variables: ClanVariables::default(),
        mastery_skill_tasks: Vec::new(),
        blood_alliance_count: 0,
        blood_oath_count: 0,
    };
    let _ = world.db.send(DbCommand::InsertClan {
        clan_id,
        name: name.clone(),
        leader_id: leader_oid,
    });
    let _ = world.db.send(DbCommand::UpdateCharClan {
        char_id: leader_oid,
        clan_id,
        clan_privs: ALL_CLAN_PRIVILEGES,
    });
    {
        let p = world
            .objects
            .get_component_mut::<Player>(&leader_oid)
            .expect("checked above");
        p.clan_id = clan_id;
        p.clan_privs = ALL_CLAN_PRIVILEGES;
        p.clan_leader = true;
        p.power_grade = 1;
        p.pledge_class = data::model::clan::pledge_class_floor(
            clan.pledge_class_of(leader_oid),
            p.is_noble,
            p.is_hero,
        );
    }

    send_to_client(
        world,
        leader_client,
        server_packets::pledge_show_info_update(
            world.server_id(),
            &clan,
            pledge_standing(world, clan_id),
        ),
    );
    send_to_client(
        world,
        leader_client,
        crate::game_loop::clans::roster::pledge_show_member_list_all(
            world.server_id(),
            &clan,
            pledge_standing(world, clan_id),
            &world.clients,
        ),
    );
    if let Some(m) = clan.member(leader_oid) {
        send_to_client(
            world,
            leader_client,
            server_packets::pledge_show_member_list_update(m, true),
        );
    }
    helpers::send_sm_bare_to_client(world, leader_client, sm_ids::YOUR_CLAN_HAS_BEEN_CREATED);
    world.clans.insert(clan_id, clan);
    super::character::player_info::broadcast_user_info_of(
        world,
        leader_oid,
        &[
            data::enums::UserInfoType::Relation,
            data::enums::UserInfoType::Clan,
        ],
    );
    mission::on_clan_join(world, leader_oid);
    Some(clan_id)
}

pub(crate) fn clear_expired_penalties(world: &mut World, now: i64) {
    let join_ms = i64::from(world.cfg.character.alt_clan_join_days) * 86_400_000;
    for clan in world.clans.values_mut() {
        if clan.ally_penalty_expiry_time < now {
            clan.ally_penalty_expiry_time = 0;
            clan.ally_penalty_type = 0;
        }
        if clan.char_penalty_expiry_time + join_ms < now {
            clan.char_penalty_expiry_time = 0;
        }
    }
}

/// Nothing is sent per member: a crown that the new level changes shows at the
/// member's next login.
pub(crate) fn set_clan_level(world: &mut World, clan_id: i32, level: i32) {
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    clan.level = level;
    let leader_id = clan.leader_id;
    let _ = world.db.send(DbCommand::UpdateClanLevel { clan_id, level });
    let rank = clan_rank(world, clan_id);
    world.clan_ranks.insert(clan_id, rank);
    if leader_id != 0
        && let Some(cid) = client_for_player(world, leader_id)
    {
        if level > 4 {
            apply_siege_skills_to_leader(world, clan_id, leader_id);
            helpers::send_sm_bare_to_client(
                world,
                cid,
                sm_ids::NOW_THAT_YOUR_CLAN_LEVEL_IS_ABOVE_LEVEL_5_IT_CAN_ACCUMULATE_CLAN_REPUTATION,
            );
        } else {
            clan_skills::remove_siege_skills(world, leader_id);
        }
    }
    broadcast_to_clan(
        world,
        clan_id,
        &network::enter_world::system_message(sm_ids::YOUR_CLAN_LEVEL_HAS_RISEN),
    );
    let info = server_packets::pledge_show_info_update(
        world.server_id(),
        world.clans.get(&clan_id).expect("checked above"),
        pledge_standing(world, clan_id),
    );
    broadcast_to_clan(world, clan_id, &info);
}

/// Below 0 reputation the clan skills are only greyed out in `SkillList`: they
/// are all passive, so they keep working.
pub(crate) fn add_clan_reputation(world: &mut World, clan_id: i32, points: i32) -> Option<i32> {
    let old_score = world.clans.get(&clan_id)?.reputation_score;
    let new_score = world.clans.get_mut(&clan_id)?.add_reputation_score(points);
    let crossing = if old_score >= 0 && new_score < 0 {
        Some(sm_ids::SINCE_THE_CLAN_REPUTATION_HAS_DROPPED_BELOW_0_YOUR_CLAN_SKILL_S_WILL_BE_DE_ACTIVATED)
    } else if old_score < 0 && new_score >= 0 {
        Some(sm_ids::CLAN_SKILLS_WILL_NOW_BE_ACTIVATED_SINCE_THE_CLAN_REPUTATION_IS_1_OR_HIGHER)
    } else {
        None
    };
    if let Some(id) = crossing {
        broadcast_to_clan(world, clan_id, &network::enter_world::system_message(id));
    }
    let _ = world.db.send(DbCommand::UpdateClanReputation {
        clan_id,
        reputation: new_score,
    });
    let info = server_packets::pledge_show_info_update(
        world.server_id(),
        world.clans.get(&clan_id).expect("checked above"),
        pledge_standing(world, clan_id),
    );
    broadcast_to_clan(world, clan_id, &info);
    Some(new_score)
}

pub(crate) fn destroy_clan(world: &mut World, clan_id: i32) {
    let (leader_id, member_ids) = {
        let Some(clan) = world.clans.get(&clan_id) else {
            return;
        };
        (
            clan.leader_id,
            clan.members.iter().map(|m| m.char_id).collect::<Vec<_>>(),
        )
    };
    crate::game_loop::fort::remove_clan_everywhere(world, clan_id);
    broadcast_to_clan(
        world,
        clan_id,
        &network::enter_world::system_message(sm_ids::CLAN_HAS_DISPERSED),
    );
    recruit::remove_entry(world, recruit::Listed::Clan(clan_id));
    let owns_castle = world.clans.get(&clan_id).is_some_and(|c| c.castle_id != 0);
    if !owns_castle {
        let mut castles: Vec<i32> = world
            .sieges
            .iter()
            .filter(|(_, s)| s.is_registered(clan_id))
            .map(|(&id, _)| id)
            .collect();
        castles.sort_unstable();
        for castle_id in castles {
            crate::game_loop::siege::remove_registration(world, castle_id, clan_id);
        }
    }
    // The hall is freed while the roster still stands, so that the members'
    // clan window is told.
    let hall_id = hideout_of(world, clan_id);
    if hall_id != 0 {
        hall_auction::revoke_hall(world, hall_id);
    }

    let leader_expiry = now_millis() + clan_create_cooldown_ms(world);
    let delete_all = server_packets::pledge_show_member_list_delete_all();
    for oid in &member_ids {
        let online = {
            if let Some(p) = world.objects.get_component_mut::<Player>(oid) {
                clear_clan_fields(p);
                if *oid == leader_id {
                    p.clan_create_expiry_time = leader_expiry;
                }
                true
            } else {
                false
            }
        };
        if online {
            remove_clan_advent(world, *oid);
            remove_clan_skills_from_member(world, *oid);
            send_to_player(world, *oid, delete_all.clone());
        }
    }
    world.clans.remove(&clan_id);
    world.siege_kill_counts.remove(&clan_id);
    let _ = world.db.send(DbCommand::DestroyClan {
        clan_id,
        leader_id,
        leader_expiry,
    });
    for oid in member_ids {
        super::character::player_info::broadcast_user_info(world, oid);
    }
}

fn clear_clan_fields(p: &mut Player) {
    if !p.is_noble {
        p.title.clear();
    }
    p.clan_id = 0;
    p.clan_privs = 0;
    p.clan_leader = false;
    p.pledge_class = data::model::clan::pledge_class_floor(0, p.is_noble, p.is_hero);
    p.ally_id = 0;
}

pub(crate) fn handle_request_pledge_info(world: &World, client_id: u32, body: &[u8]) {
    let Some((_, clan_id)) = helpers::player_and_fields::<i32>(world, client_id, body) else {
        return;
    };
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    send_to_client(
        world,
        client_id,
        server_packets::pledge_info(world.server_id(), clan),
    );
}

pub(crate) fn handle_request_pledge_recruit_info(world: &World, client_id: u32, ex_body: &[u8]) {
    if let Some(clan_id) = PacketReader::new(ex_body).read_i32() {
        send_about_clan(world, client_id, clan_id, |_, clan| {
            server_packets::ex_pledge_recruit_info(clan)
        });
    }
}

pub(crate) fn send_about_clan(
    world: &World,
    client_id: u32,
    clan_id: i32,
    packet: impl FnOnce(&World, &Clan) -> Vec<u8>,
) {
    if let Some(clan) = world.clans.get(&clan_id) {
        send_to_client(world, client_id, packet(world, clan));
    }
}

/// Status: 0 = default, 1 = leader of a clan registered on the board, 4 =
/// clanless with a pending application.
pub(crate) fn handle_request_pledge_recruit_apply_info(world: &World, client_id: u32) {
    let Some(p) = helpers::client_player(world, client_id) else {
        return;
    };
    let status = if p.clan_id != 0 && p.clan_leader && world.recruit_clans.contains_key(&p.clan_id)
    {
        1
    } else if p.clan_id == 0 && world.recruit_waiting.contains_key(&p.object_id) {
        4
    } else {
        0
    };
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_recruit_apply_info(status),
    );
}

pub(crate) fn on_enter_world(world: &mut World, client_id: u32, object_id: i32) {
    let Some(p) = world.objects.get_component::<Player>(&object_id) else {
        return;
    };
    let clan_id = p.clan_id;
    if clan_id == 0 {
        return;
    }
    let level = p.level;
    let (is_leader, pledge_class) = world.clans.get(&clan_id).map_or((false, 0), |c| {
        (
            c.leader_id == object_id,
            pledge_class_in(world, clan_id, object_id),
        )
    });
    // The leader gets all privileges and grade 1; anyone else gets their rank's
    // mask (grade 5 by default). The stored `clan_privs` never wins over the
    // live rank table.
    let rank_privs = {
        let grade = p.power_grade;
        world.clans.get(&clan_id).map(|c| {
            let grade = if grade == 0 { 5 } else { grade };
            (grade, c.rank_privs_of(grade))
        })
    };
    sync_clan_insignia(world, clan_id, object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.clan_leader = is_leader;
        p.pledge_class = pledge_class;
        if is_leader {
            p.clan_privs = ALL_CLAN_PRIVILEGES;
            p.power_grade = 1;
        } else if let Some((grade, privs)) = rank_privs {
            p.power_grade = grade;
            p.clan_privs = privs;
        }
    }
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        warn!("Player {object_id} carries unknown clan id {clan_id}.");
        return;
    };
    if let Some(m) = clan.members.iter_mut().find(|m| m.char_id == object_id) {
        m.level = level;
    }
    let clan = world.clans.get(&clan_id).expect("checked above");
    for pkt in crate::game_loop::clans::roster::pledge_show_member_list_send_all(
        world.server_id(),
        clan,
        pledge_standing(world, clan_id),
        &world.clients,
    ) {
        send_to_client(world, client_id, pkt);
    }
    notify_members(world, clan_id, object_id, true);
    let online = online_members(world, clan_id);
    let count = server_packets::ex_pledge_count(online.len().to_i32());
    for &oid in &online {
        send_to_player(world, oid, count.clone());
    }
    if let Some(name) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.name.clone())
    {
        let sm = server_packets::system_message_with(
            server_packets::sm_ids::CLAN_MEMBER_S1_HAS_LOGGED_INTO_GAME,
            &[server_packets::SmParam::Text(name)],
        );
        for &oid in online.iter().filter(|&&oid| oid != object_id) {
            send_to_player(world, oid, sm.clone());
        }
    }
    apply_clan_advent_on_login(world, clan_id, object_id);
    apply_clan_skills_to_member(world, clan_id, object_id);
    apply_siege_skills_to_leader(world, clan_id, object_id);
    hall_auction::send_overdue_reminder(world, clan_id, object_id);
}

pub(crate) fn on_leave_world(world: &mut World, object_id: i32, clan_id: i32) {
    if clan_id == 0 {
        return;
    }
    contribution::on_leave_world(world, object_id, clan_id);
    notify_members(world, clan_id, object_id, false);
    let online: Vec<i32> = online_members(world, clan_id)
        .into_iter()
        .filter(|&oid| oid != object_id)
        .collect();
    let count = server_packets::ex_pledge_count(online.len().to_i32());
    for &oid in &online {
        send_to_player(world, oid, count.clone());
    }
    let is_leader = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.leader_id == object_id);
    if is_leader {
        for oid in online_members(world, clan_id) {
            if oid != object_id {
                remove_clan_advent(world, oid);
            }
        }
    }
}

pub(crate) fn on_member_level_changed(world: &mut World, object_id: i32) {
    let Some((clan_id, level)) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| (p.clan_id, p.level))
    else {
        return;
    };
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    let Some(m) = clan.members.iter_mut().find(|m| m.char_id == object_id) else {
        return;
    };
    m.level = level;
    let pkt = server_packets::pledge_show_member_list_update(m, true);
    let ids: Vec<i32> = clan.members.iter().map(|m| m.char_id).collect();
    for id in ids {
        send_to_player(world, id, pkt.clone());
    }
}

fn notify_members(world: &World, clan_id: i32, subject: i32, online: bool) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let Some(subject_member) = clan.member(subject) else {
        return;
    };
    let pkt = server_packets::pledge_show_member_list_update(subject_member, online);
    for m in &clan.members {
        if m.char_id == subject {
            continue;
        }
        send_to_player(world, m.char_id, pkt.clone());
    }
}

pub(crate) fn broadcast_to_clan(world: &World, clan_id: i32, pkt: &[u8]) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    for m in &clan.members {
        send_to_player(world, m.char_id, pkt.to_vec());
    }
}

pub(crate) const MS_PER_TICK: i64 = 100;

pub(crate) fn send_to_member(world: &World, oid: i32, pkt: Vec<u8>) {
    send_to_player(world, oid, pkt);
}

pub(crate) fn clan_membership(world: &World, player_oid: i32) -> Option<(i32, i32, bool)> {
    world
        .objects
        .get_component::<Player>(&player_oid)
        .filter(|p| p.clan_id != 0)
        .map(|p| (p.clan_id, p.clan_privs, p.clan_leader))
}

pub(crate) fn clan_leader_of(world: &World, player_oid: i32) -> Option<i32> {
    clan_membership(world, player_oid)
        .and_then(|(clan_id, _, is_leader)| is_leader.then_some(clan_id))
}

/// `UserInfo` and `CharInfo` read the alliance and crest ids off the player,
/// never the clan, so they are copied onto the member.
pub(crate) fn sync_clan_insignia(world: &mut World, clan_id: i32, player_oid: i32) {
    let (ally_id, ally_crest_id, clan_crest_id, clan_crest_large_id) =
        world.clans.get(&clan_id).map_or((0, 0, 0, 0), |c| {
            (c.ally_id, c.ally_crest_id, c.crest_id, c.crest_large_id)
        });
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.ally_id = ally_id;
        p.ally_crest_id = ally_crest_id;
        p.clan_crest_id = clan_crest_id;
        p.clan_crest_large_id = clan_crest_large_id;
    }
}

pub(crate) fn has_clan_privilege(world: &World, oid: i32, privilege: i32) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return false;
    };
    world
        .clans
        .get(&p.clan_id)
        .is_some_and(|c| c.has_privilege(oid, p.clan_privs, privilege))
}

/// The rejoin expiry is zero: a graduate may join a new clan at once.
pub(crate) fn remove_clan_member_for_academy(world: &mut World, clan_id: i32, member_oid: i32) {
    remove_clan_member(world, clan_id, member_oid, 0);
}

/// Any residence's siege zone, whether or not a siege is running.
pub(crate) fn in_siege_zone(world: &World, oid: i32) -> bool {
    crate::game_loop::space::position::maybe_position(world, oid).is_some_and(|p| {
        world
            .data
            .zone_data
            .siege_residences_at(p.x, p.y, p.z)
            .next()
            .is_some()
    })
}

pub(crate) fn refuse_if_busy(world: &World, player: i32, target_oid: i32) -> bool {
    use crate::game_loop::party::partner_request;
    if partner_request(world, target_oid).is_some() {
        helpers::send_sm_to_player(
            world,
            player,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(player_name_or_empty(world, target_oid))],
        );
        return true;
    }
    if partner_request(world, player).is_some() {
        helpers::send_sm_bare_to_player(world, player, sm_ids::WAITING_FOR_ANOTHER_REPLY);
        return true;
    }
    false
}

pub(crate) fn refuse_if_clanless(world: &World, player_oid: i32, clan_id: i32) -> bool {
    if clan_id != 0 {
        return false;
    }
    helpers::send_sm_bare_to_player(
        world,
        player_oid,
        sm_ids::YOU_ARE_NOT_A_CLAN_MEMBER_AND_CANNOT_PERFORM_THIS_ACTION,
    );
    true
}

fn player_in_clan(world: &World, client_id: u32) -> Option<&Player> {
    let player = helpers::client_player(world, client_id)?;
    (!refuse_if_clanless(world, player.object_id, player.clan_id)).then_some(player)
}

fn refuse_if_unauthorized(world: &World, player: i32, privilege: i32) -> bool {
    if has_clan_privilege(world, player, privilege) {
        return false;
    }
    helpers::send_sm_bare_to_player(world, player, sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT);
    true
}

fn invited_player(world: &World, requestor: i32, target: Option<i32>) -> Option<&Player> {
    let Some(player) = target.and_then(|oid| world.comp_opt::<Player>(oid)) else {
        helpers::send_sm_bare_to_player(
            world,
            requestor,
            sm_ids::YOU_HAVE_INVITED_THE_WRONG_TARGET,
        );
        return None;
    };
    if player.object_id == requestor {
        helpers::send_sm_bare_to_player(
            world,
            requestor,
            sm_ids::YOU_CANNOT_ASK_YOURSELF_TO_APPLY_TO_A_CLAN,
        );
        return None;
    }
    Some(player)
}

fn answer_to_invite(
    world: &World,
    client_id: u32,
    body: &[u8],
) -> Option<(i32, i32, data::model::components::social::PendingRequest)> {
    let player = world.player_oid(client_id)?;
    let answer = PacketReader::new(body).read_i32().unwrap_or(0);
    let invite = crate::game_loop::party::partner_request(world, player).filter(|r| r.answerer)?;
    Some((player, answer, invite))
}

pub(crate) fn clan_name(world: &World, clan_id: i32) -> Option<String> {
    world.clans.get(&clan_id).map(|c| c.name.clone())
}

pub(crate) fn clan_name_or_empty(world: &World, clan_id: i32) -> String {
    clan_name(world, clan_id).unwrap_or_default()
}

pub(crate) fn clan_of(world: &World, player_object_id: i32) -> Option<i32> {
    world
        .comp_opt::<Player>(player_object_id)
        .map(|p| p.clan_id)
        .filter(|&clan_id| clan_id != 0)
}

pub(crate) fn clan_and_privs(world: &World, player_object_id: i32) -> Option<(i32, i32)> {
    world
        .comp_opt::<Player>(player_object_id)
        .map(|p| (p.clan_id, p.clan_privs))
}

pub(crate) fn is_clan_leader(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player_oid)
        .and_then(|p| world.clans.get(&p.clan_id))
        .is_some_and(|c| c.leader_id == player_oid)
}

/// 0 means clanless, so two clanless players compare equal; prefer [`clan_of`].
pub(crate) fn clan_of_or_zero(world: &World, player_object_id: i32) -> i32 {
    clan_of(world, player_object_id).unwrap_or(0)
}

pub(crate) fn ally_of_or_zero(world: &World, player_object_id: i32) -> i32 {
    clan_of(world, player_object_id)
        .and_then(|clan_id| world.clans.get(&clan_id))
        .map_or(0, |clan| clan.ally_id)
}

pub(crate) fn hideout_of(world: &World, clan_id: i32) -> i32 {
    world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map_or(0, |h| h.id)
}

pub(crate) fn dismount_leader_wyvern(world: &mut World, clan_id: i32) {
    let Some(leader) = world.clans.get(&clan_id).map(|c| c.leader_id) else {
        return;
    };
    let flies = world
        .objects
        .get_component::<data::model::Player>(&leader)
        .is_some_and(|p| p.is_mounted() && p.is_flying());
    if flies {
        crate::game_loop::admin::mounts::dismount(world, leader);
    }
}

pub(crate) fn broadcast_pledge_info(world: &World, clan_id: i32) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let packet = server_packets::pledge_show_info_update(
        world.server_id(),
        clan,
        pledge_standing(world, clan_id),
    );
    broadcast_to_clan(world, clan_id, &packet);
}

pub(crate) fn pledge_standing(world: &World, clan_id: i32) -> server_packets::PledgeStanding {
    server_packets::PledgeStanding {
        castle_id: world.clans.get(&clan_id).map_or(0, |c| c.castle_id),
        hideout_id: hideout_of(world, clan_id),
        fort_id: crate::game_loop::fort::fort_of(world, clan_id),
        rank: world.clan_ranks.get(&clan_id).copied().unwrap_or(0),
        at_war: wars::clan_is_at_war(world, clan_id),
    }
}

pub(crate) fn pledge_class_in(world: &World, clan_id: i32, object_id: i32) -> u8 {
    let base = world
        .clans
        .get(&clan_id)
        .filter(|c| c.member(object_id).is_some())
        .map_or(0, |c| c.pledge_class_of(object_id));
    let (noble, hero) = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or((false, false), |p| (p.is_noble, p.is_hero));
    data::model::clan::pledge_class_floor(base, noble, hero)
}

pub(crate) const CLAN_RANK_PERIOD_TICKS: u64 = 20 * 60 * 10;

pub(crate) fn update_clan_ranks(world: &mut World) {
    let ranks: rustc_hash::FxHashMap<i32, i32> = world
        .clans
        .keys()
        .map(|&id| (id, clan_rank(world, id)))
        .collect();
    world.clan_ranks = ranks;
}

pub(crate) fn clan_rank(world: &World, clan_id: i32) -> i32 {
    let Some(clan) = world.clans.get(&clan_id) else {
        return 0;
    };
    if clan.level < 3 {
        return 0;
    }
    1 + world
        .clans
        .values()
        .filter(|c| {
            c.id != clan.id
                && (clan.level < c.level
                    || (clan.level == c.level && clan.reputation_score <= c.reputation_score))
        })
        .count()
        .to_i32()
}

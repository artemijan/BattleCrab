use super::academy;
use super::add_clan_reputation;
use super::broadcast_to_clan;
use super::clan_leader_of;
use super::clan_membership;
use super::has_clan_privilege;
use super::online_members;
use super::send_to_member;
use super::set_clan_level;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use crate::game_loop::{clans, helpers};
use commons::util::now_millis;
use data::model::Player;
use data::model::clan::{Clan, ClanMember};
use db::DbCommand;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

const ACQUIRE_TYPE_PLEDGE: i16 = 2;

pub(crate) fn handle_increase_clan_level(world: &mut World, client_id: u32, player_oid: i32) {
    if !level_up_clan(world, client_id, player_oid) {
        return;
    }
    if let Some(pos) = maybe_position(world, player_oid) {
        let use_pkt = server_packets::magic_skill_use_raw(
            (player_oid, pos.x, pos.y, pos.z),
            (player_oid, pos.x, pos.y, pos.z),
            5103,
            1,
            0,
            0,
            crate::game_loop::skills::cast::skill_world_position(world, player_oid),
        );
        broadcast::broadcast_including_self(world, player_oid, &use_pkt);
        let launched = server_packets::magic_skill_launched(player_oid, 5103, 1, &[player_oid]);
        broadcast::broadcast_including_self(world, player_oid, &launched);
    }
}

pub(crate) fn handle_ex_pledge_level_up(world: &mut World, client_id: u32) {
    let Some(player_oid) = world.player_oid(client_id) else {
        return;
    };
    let in_clan = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.clan_id != 0 && world.clans.contains_key(&p.clan_id));
    if in_clan {
        level_up_clan(world, client_id, player_oid);
    }
}

fn level_up_clan(world: &mut World, client_id: u32, player_oid: i32) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return false;
    };
    let clan_id = p.clan_id;
    if clan_id == 0 || !p.clan_leader {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
        );
        return false;
    }
    let Some(clan) = world.clans.get(&clan_id) else {
        return false;
    };
    if now_millis() < clan.dissolving_expiry_time {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AS_YOU_ARE_CURRENTLY_SCHEDULE_FOR_CLAN_DISSOLUTION_YOUR_CLAN_LEVEL_CANNOT_BE_INCREASED,
        );
        return false;
    }
    let level = clan.level;
    let required = world.data.clan_levels.level_exp(level);
    if level >= 15 || required > clan.reputation_score {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_CONDITIONS_NECESSARY_TO_INCREASE_THE_CLAN_S_LEVEL_HAVE_NOT_BEEN_MET,
        );
        return false;
    }
    add_clan_reputation(world, clan_id, -required);
    helpers::send_sm_to_player(
        world,
        player_oid,
        sm_ids::S1_POINT_S_HAVE_BEEN_DEDUCTED_FROM_THE_CLAN_S_REPUTATION,
        &[SmParam::Int(required)],
    );
    set_clan_level(world, clan_id, level + 1);
    if let Some(clan) = world.clans.get(&clan_id) {
        let pkt = server_packets::ex_pledge_show_info_update(clan, &world.data.clan_levels);
        send_to_client(world, client_id, pkt);
    }
    true
}

pub(crate) fn handle_request_pledge_skill_info(
    world: &World,
    client_id: u32,
    skill_id: i32,
    skill_level: i32,
) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if clan_leader_of(world, player).is_none() {
        return;
    }
    let Some(learn) = world
        .data
        .pledge_skill_trees
        .pledge_skill(skill_id, skill_level)
    else {
        return;
    };
    send_to_client(
        world,
        client_id,
        server_packets::acquire_skill_info(
            learn.skill_id,
            learn.skill_level,
            learn.level_up_sp,
            i32::from(ACQUIRE_TYPE_PLEDGE),
            &[],
        ),
    );
}

use data::model::clan::{CL_MANAGE_RANKS, RANK9_PRIVS_MASK};

pub(crate) fn broadcast_clan_status(world: &World, clan_id: i32) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let delete_all = server_packets::pledge_show_member_list_delete_all();
    let roster = crate::game_loop::clans::roster::pledge_show_member_list_send_all(
        world.server_id(),
        clan,
        super::pledge_standing(world, clan_id),
        &world.clients,
    );
    for oid in online_members(world, clan_id) {
        send_to_member(world, oid, delete_all.clone());
        for pkt in &roster {
            send_to_member(world, oid, pkt.clone());
        }
    }
}

pub(crate) fn handle_request_pledge_power(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, (rank, action), mut r)) =
        helpers::player_fields_and_rest::<(i32, i32)>(world, client_id, body)
    else {
        return;
    };
    let privs = if action == 2 {
        r.read_i32().unwrap_or(0)
    } else {
        0
    };

    let Some((clan_id, _, is_leader)) = clan_membership(world, player) else {
        return;
    };
    if action == 2 && is_leader && (1..=9).contains(&rank) {
        let privs = if rank == 9 {
            privs & RANK9_PRIVS_MASK
        } else {
            privs
        };
        set_rank_privs(world, clan_id, rank, privs);
    }
    let current = world
        .clans
        .get(&clan_id)
        .map_or(0, |c| c.rank_privs_of(rank));
    send_to_client(
        world,
        client_id,
        server_packets::manage_pledge_power(rank, action, current),
    );
}

fn set_rank_privs(world: &mut World, clan_id: i32, rank: i32, privs: i32) {
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    clan.rank_privs.insert(rank, privs);
    let leader_id = clan.leader_id;
    let member_ids: Vec<i32> = clan.members.iter().map(|m| m.char_id).collect();
    let _ = world.db.send(DbCommand::SaveClanRankPrivs {
        clan_id,
        rank,
        privs,
    });
    for oid in member_ids {
        if oid == leader_id {
            continue;
        }
        let holds_rank = world
            .objects
            .get_component::<Player>(&oid)
            .is_some_and(|p| p.power_grade == rank);
        if holds_rank {
            if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
                p.clan_privs = privs;
            }
            crate::game_loop::character::player_info::broadcast_user_info(world, oid);
        }
    }
    broadcast_clan_status(world, clan_id);
}

pub(crate) fn handle_request_pledge_power_grade_list(world: &World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if clan_membership(world, player).is_none() {
        return;
    }
    let ranks: Vec<i32> = (1..=9).collect();
    send_to_client(
        world,
        client_id,
        server_packets::pledge_power_grade_list(&ranks),
    );
}

fn clan_member_by_name(world: &World, player: i32, name: &str) -> Option<(i32, ClanMember)> {
    let clan_id = clans::clan_of(world, player)?;
    let clan = world.clans.get(&clan_id)?;
    clan.member_by_name(name).map(|m| (clan_id, m.clone()))
}

pub(crate) fn handle_request_pledge_member_power_info(
    world: &World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((player, (_unk, name))) =
        helpers::player_and_fields::<(i32, String)>(world, client_id, ex_body)
    else {
        return;
    };
    let Some((clan_id, member)) = clan_member_by_name(world, player, &name) else {
        return;
    };
    let grade = world
        .objects
        .get_component::<Player>(&member.char_id)
        .map_or(member.power_grade, |p| p.power_grade);
    let privs = world
        .clans
        .get(&clan_id)
        .map_or(0, |c| c.rank_privs_of(grade));
    send_to_client(
        world,
        client_id,
        server_packets::pledge_receive_power_info(grade, &member.name, privs),
    );
}

pub(crate) fn handle_request_pledge_member_list(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(clan_id) = clans::clan_of(world, player) else {
        return;
    };
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    for pkt in crate::game_loop::clans::roster::pledge_show_member_list_send_all(
        world.server_id(),
        clan,
        super::pledge_standing(world, clan_id),
        &world.clients,
    ) {
        send_to_client(world, client_id, pkt);
    }
}

pub(crate) fn handle_request_pledge_member_info(world: &World, client_id: u32, ex_body: &[u8]) {
    let Some((player, (_unk, name))) =
        helpers::player_and_fields::<(i32, String)>(world, client_id, ex_body)
    else {
        return;
    };
    let Some((clan_id, mut member)) = clan_member_by_name(world, player, &name) else {
        return;
    };
    if let Some(p) = world.objects.get_component::<Player>(&member.char_id) {
        member.title = p.title.clone();
        member.power_grade = p.power_grade;
    }
    let clan_name = world.clans.get(&clan_id).map_or_default(|c| c.name.clone());
    let partner_name = academy::partner_name(world, clan_id, member.char_id);
    send_to_client(
        world,
        client_id,
        server_packets::pledge_receive_member_info(&member, &clan_name, &partner_name),
    );
}

const RANKS: std::ops::RangeInclusive<i32> = 1..=9;

/// The leader may do anything. Anyone else cannot re-rank themselves, nor touch
/// a rank above their own or carrying a privilege they lack.
fn may_set_rank(clan: &Clan, player: i32, privs: i32, member: &ClanMember, grade: i32) -> bool {
    if clan.leader_id == player {
        return true;
    }
    let own_grade = clan.member(player).map_or(9, |m| m.power_grade);
    let within_own =
        |rank: i32| !(1..own_grade).contains(&rank) && clan.rank_privs_of(rank) & !privs == 0;
    member.char_id != player && within_own(member.power_grade) && within_own(grade)
}

pub(crate) fn handle_request_pledge_set_member_power_grade(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((player, (name, grade))) =
        helpers::player_and_fields::<(String, i32)>(world, client_id, ex_body)
    else {
        return;
    };

    let Some((clan_id, privs, _)) = clan_membership(world, player) else {
        return;
    };
    let has_priv = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.has_privilege(player, privs, CL_MANAGE_RANKS));
    if !has_priv {
        return;
    }
    let Some((_, member)) = clan_member_by_name(world, player, &name) else {
        return;
    };
    let leader_id = world.clans.get(&clan_id).map_or(0, |c| c.leader_id);
    if member.char_id == leader_id {
        return;
    }
    if academy::member_is_academy(world, clan_id, member.char_id) {
        helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER,
        );
        return;
    }
    if !RANKS.contains(&grade) {
        return;
    }
    if !world
        .clans
        .get(&clan_id)
        .is_some_and(|c| may_set_rank(c, player, privs, &member, grade))
    {
        helpers::send_sm_bare_to_player(world, player, sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT);
        return;
    }

    if let Some(c) = world.clans.get_mut(&clan_id)
        && let Some(m) = c.members.iter_mut().find(|m| m.char_id == member.char_id)
    {
        m.power_grade = grade;
    }
    let rank_privs = world
        .clans
        .get(&clan_id)
        .map_or(0, |c| c.rank_privs_of(grade));
    let was_online = if let Some(p) = world.objects.get_component_mut::<Player>(&member.char_id) {
        p.power_grade = grade;
        p.clan_privs = rank_privs;
        true
    } else {
        false
    };
    if was_online {
        crate::game_loop::character::player_info::broadcast_user_info(world, member.char_id);
    }
    let _ = world.db.send(DbCommand::UpdateCharPowerGrade {
        char_id: member.char_id,
        power_grade: grade,
    });

    let online = helpers::client_for_player(world, member.char_id).is_some();
    let update = {
        let c = world.clans.get(&clan_id).expect("checked above");
        c.member(member.char_id)
            .map(|m| server_packets::pledge_show_member_list_update(m, online))
    };
    if let Some(pkt) = update {
        broadcast_to_clan(world, clan_id, &pkt);
    }
    let sm = server_packets::system_message_with(
        sm_ids::CLAN_MEMBER_C1_S_PRIVILEGE_LEVEL_HAS_BEEN_CHANGED_TO_S2,
        &[SmParam::Text(member.name.clone()), SmParam::Int(grade)],
    );
    broadcast_to_clan(world, clan_id, &sm);
    broadcast_clan_status(world, clan_id);
}

pub(crate) fn found_sub_pledge(world: &mut World, clan_id: i32, pledge_type: i32) {
    let Some(c) = world.clans.get_mut(&clan_id) else {
        return;
    };
    if pledge_type == 0 || c.sub_pledges.contains_key(&pledge_type) {
        return;
    }
    let leader_id = c.leader_id;
    c.sub_pledges.insert(
        pledge_type,
        data::model::clan::SubPledge {
            id: pledge_type,
            name: "ELITE".to_string(),
            leader_id,
        },
    );
    let _ = world.db.send(DbCommand::InsertSubPledge {
        clan_id,
        pledge_type,
        name: "ELITE".to_string(),
        leader_id,
    });
}

/// The packet's selected flag and second member name are ignored: only one
/// member moves.
pub(crate) fn handle_request_pledge_reorganize_member(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((player, fields)) =
        helpers::player_and_fields::<(i32, String, i32, String)>(world, client_id, ex_body)
    else {
        return;
    };
    let (_is_member_selected, member_name, new_pledge_type, _selected_member) = fields;
    let Some((clan_id, privs)) = clans::clan_and_privs(world, player) else {
        return;
    };
    if clan_id == 0 {
        return;
    }
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if !clan.has_privilege(player, privs, CL_MANAGE_RANKS) {
        return;
    }
    let Some(m1) = clan.member_by_name(&member_name) else {
        return;
    };
    if m1.char_id == clan.leader_id {
        return;
    }
    let member_oid = m1.char_id;
    if m1.pledge_type == new_pledge_type {
        return;
    }
    if clan.sub_pledge_members_count(new_pledge_type)
        >= world
            .data
            .clan_levels
            .member_limit(clan.level, new_pledge_type)
    {
        let unit = if new_pledge_type == 0 {
            "Common Members"
        } else {
            "Elite Members"
        };
        helpers::send_sm_to_player(
            world,
            player,
            sm_ids::S1_IS_FULL_AND_CANNOT_ACCEPT_ADDITIONAL_CLAN_MEMBERS_AT_THIS_TIME,
            &[SmParam::Text(unit.to_string())],
        );
        return;
    }
    let online = world.objects.get_component::<Player>(&member_oid).is_some();

    if online {
        found_sub_pledge(world, clan_id, new_pledge_type);
    }
    if let Some(c) = world.clans.get_mut(&clan_id)
        && let Some(m) = c.members.iter_mut().find(|m| m.char_id == member_oid)
    {
        m.pledge_type = new_pledge_type;
    }
    if let Some(mp) = world.objects.get_component_mut::<Player>(&member_oid) {
        mp.pledge_type = new_pledge_type;
    }
    let _ = world.db.send(DbCommand::UpdateCharPledgeType {
        char_id: member_oid,
        pledge_type: new_pledge_type,
    });
    broadcast_clan_status(world, clan_id);
}

/// Unless `AltClanLeaderInstantActivation` is on, the nomination is only
/// stamped and the crown moves at the Wednesday reset.
pub(crate) fn handle_change_clan_leader(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    npc_oid: i32,
    args: &str,
) {
    let name = args.trim();
    if name.is_empty() {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::PLEASE_CREATE_YOUR_CLAN_NAME);
        return;
    }
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return;
    };
    let clan_id = p.clan_id;
    let player_name = p.name.clone();
    if clan_id == 0 || !p.clan_leader {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
        );
        return;
    }
    if player_name.eq_ignore_ascii_case(name) {
        return;
    }
    let Some((_, member)) = clan_member_by_name(world, player_oid, name) else {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::S1_DOES_NOT_EXIST,
                &[SmParam::Text(name.to_string())],
            ),
        );
        return;
    };
    if helpers::client_for_player(world, member.char_id).is_none() {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE,
        );
        return;
    }
    if academy::member_is_academy(world, clan_id, member.char_id) {
        helpers::send_sm_bare_to_player(
            world,
            player_oid,
            sm_ids::THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER,
        );
        return;
    }
    if world.cfg.character.alt_clan_leader_instant_activation {
        super::force_new_leader(world, clan_id, member.char_id);
        return;
    }
    let already_pending = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.new_leader_id != 0);
    let file = if already_pending {
        "9000-07-in-progress.htm"
    } else {
        if let Some(c) = world.clans.get_mut(&clan_id) {
            c.new_leader_id = member.char_id;
        }
        let _ = world.db.send(DbCommand::UpdateClanNewLeader {
            clan_id,
            new_leader_id: member.char_id,
        });
        "9000-07-success.htm"
    };
    send_clan_master_html(world, client_id, npc_oid, file);
}

pub(crate) fn handle_cancel_clan_leader_change(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    npc_oid: i32,
) {
    let Some(clan_id) = clan_leader_of(world, player_oid) else {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
        );
        return;
    };
    let pending = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.new_leader_id != 0);
    if pending {
        if let Some(c) = world.clans.get_mut(&clan_id) {
            c.new_leader_id = 0;
        }
        let _ = world.db.send(DbCommand::UpdateClanNewLeader {
            clan_id,
            new_leader_id: 0,
        });
        send_clan_master_html(world, client_id, npc_oid, "9000-07-canceled.htm");
    } else {
        send_to_client(
            world,
            client_id,
            server_packets::npc_html_message(
                npc_oid,
                "<html><body>You don't have clan leader delegation applications submitted yet!</body></html>",
            ),
        );
    }
}

fn send_clan_master_html(world: &World, client_id: u32, npc_oid: i32, file: &str) {
    let html = crate::game_loop::helpers::read_npc_page(
        world,
        client_id,
        npc_oid,
        format!(
            "{}data/scripts/village_master/ClanMaster/{file}",
            world.data.root
        ),
    );
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_oid, &html),
    );
}

/// A noble naming themselves gets the title with no clan or privilege test.
/// Both success paths message the recipient only.
pub(crate) fn handle_request_give_nick_name(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, (target, title))) =
        helpers::player_and_fields::<(String, String)>(world, client_id, body)
    else {
        return;
    };

    let (is_noble, own_name, clan_id) = match world.objects.get_component::<Player>(&player) {
        Some(p) => (p.is_noble, p.name.clone(), p.clan_id),
        None => return,
    };

    if is_noble && target.eq_ignore_ascii_case(&own_name) {
        set_title_and_broadcast(world, player, &title);
        return;
    }

    if !has_clan_privilege(world, player, data::model::clan::CL_GIVE_TITLE) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
        );
        return;
    }
    let level = world.clans.get(&clan_id).map_or(0, |c| c.level);
    if level < 3 {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_CLAN_MUST_BE_LEVEL_3_OR_ABOVE_TO_GRANT_A_TITLE,
        );
        return;
    }

    let member_id = world
        .clans
        .get(&clan_id)
        .and_then(|c| c.member_by_name(&target))
        .map(|m| m.char_id);
    let Some(member_id) = member_id else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER);
        return;
    };
    if !world.objects.has_component::<Player>(&member_id) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_PLAYER_IS_NOT_ONLINE);
        return;
    }
    set_title_and_broadcast(world, member_id, &title);
}

fn set_title_and_broadcast(world: &mut World, oid: i32, title: &str) {
    // A title over 21 characters keeps the first 20.
    let title = data::model::player_title(title);
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.title.clone_from(&title);
    }
    helpers::send_sm_bare_to_player(world, oid, sm_ids::YOUR_TITLE_HAS_BEEN_CHANGED);
    crate::game_loop::character::player_info::broadcast_user_info_of(
        world,
        oid,
        &[data::enums::UserInfoType::Clan],
    );
    broadcast::broadcast_including_self(world, oid, &server_packets::nickname_changed(oid, &title));
}

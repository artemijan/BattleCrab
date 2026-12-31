use super::MS_PER_TICK;
use super::academy;
use super::answer_to_invite;
use super::apply_clan_skills_to_member;
use super::broadcast_to_clan;
use super::clan_create_cooldown_ms;
use super::clan_dissolve_delay_ms;
use super::clan_is_at_war;
use super::clan_join_penalty_ms;
use super::clan_leader_of;
use super::clan_name_or_empty;
use super::clear_clan_fields;
use super::destroy_clan;
use super::in_siege_zone;
use super::invited_player;
use super::online_members;
use super::player_in_clan;
use super::refuse_if_busy;
use super::refuse_if_clanless;
use super::refuse_if_unauthorized;
use super::remove_clan_advent;
use super::remove_clan_skills_from_member;
use super::send_to_member;
use super::sync_clan_insignia;
use crate::game_loop::clans;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::player_and_fields;
use crate::game_loop::helpers::player_and_ints;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_sm_bare_to_client as send_sm;
use crate::game_loop::helpers::send_sm_to_player as send_sm_with;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use commons::util::now_millis;
use data::model::Player;
use data::model::clan::CL_DISMISS;
use data::model::clan::CL_JOIN_CLAN;
use data::model::clan::Clan;
use data::model::clan::ClanMember;
use data::model::clan::MemberContribution;
use data::model::clan::SUBUNIT_ACADEMY;
use data::model::class_names::class_level;
use db::DbCommand;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
use tracing::warn;

/// Run at invite time and again when the answer arrives, since conditions can
/// change while the dialog is up.
fn check_clan_join_condition(
    world: &World,
    requestor_oid: i32,
    target_oid: Option<i32>,
    pledge_type: i32,
) -> bool {
    let Some(req) = world.objects.get_component::<Player>(&requestor_oid) else {
        return false;
    };
    let Some(clan) = world.clans.get(&req.clan_id) else {
        return false;
    };
    if refuse_if_unauthorized(world, requestor_oid, CL_JOIN_CLAN) {
        return false;
    }
    let Some(target) = invited_player(world, requestor_oid, target_oid) else {
        return false;
    };
    if refuse_after_dismissal(world, requestor_oid, clan) {
        return false;
    }
    if target.clan_id != 0 {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::S1_IS_ALREADY_A_MEMBER_OF_ANOTHER_CLAN,
            &[SmParam::Text(target.name.clone())],
        );
        return false;
    }
    if target.clan_join_expiry_time > now_millis() {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::C1_CANNOT_JOIN_THE_CLAN_BECAUSE_ONE_DAY_HAS_NOT_YET_PASSED_SINCE_THEY_LEFT_ANOTHER_CLAN,
            &[SmParam::Text(target.name.clone())],
        );
        return false;
    }
    if (target.level > 75 || class_level(target.class_id) >= 3) && pledge_type == -1 {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::S1_DOES_NOT_MEET_THE_REQUIREMENTS_TO_JOIN_A_CLAN_ACADEMY,
            &[SmParam::Text(target.name.clone())],
        );
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::IN_ORDER_TO_JOIN_THE_CLAN_ACADEMY_YOU_MUST_BE_UNAFFILIATED_WITH_A_CLAN_AND_BE_AN_UNAWAKENED_CHARACTER_LV_84_OR_BELOW_FPR_BOTH_MAIN_AND_SUBCLASS,
            &[],
        );
        return false;
    }
    !refuse_if_full(world, requestor_oid, clan, pledge_type)
}

pub(super) fn refuse_after_dismissal(world: &World, asker: i32, clan: &Clan) -> bool {
    let waiting = clan.char_penalty_expiry_time > now_millis();
    if waiting {
        send_sm_with(
            world,
            asker,
            sm_ids::AFTER_A_CLAN_MEMBER_IS_DISMISSED_FROM_A_CLAN_THE_CLAN_MUST_WAIT_AT_LEAST_A_DAY_BEFORE_ACCEPTING_A_NEW_MEMBER,
            &[],
        );
    }
    waiting
}

pub(super) fn refuse_if_full(world: &World, asker: i32, clan: &Clan, pledge_type: i32) -> bool {
    let full = clan.sub_pledge_members_count(pledge_type)
        >= world.data.clan_levels.member_limit(clan.level, pledge_type);
    if full {
        send_sm_with(
            world,
            asker,
            sm_ids::S1_IS_FULL_AND_CANNOT_ACCEPT_ADDITIONAL_CLAN_MEMBERS_AT_THIS_TIME,
            &[SmParam::Text(clan.name.clone())],
        );
    }
    full
}

pub(crate) fn handle_request_join_pledge(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, [target_oid, pledge_type])) = player_and_ints(world, client_id, body) else {
        return;
    };

    let clan_id = clan_of_or_zero(world, player);
    if clan_id == 0 {
        return;
    }
    if let Some(target) = crate::game_loop::combat::target::current(world, player)
        && let Some(name) = crate::game_loop::npc::fake_player::object_name(world, target)
        && crate::game_loop::npc::fake_player::talkable_name(world, &name).is_some()
    {
        use crate::game_loop::npc::fake_player;
        if fake_player::info(world, target).is_some_and(|f| f.clan_id > 0) {
            send_sm_with(
                world,
                player,
                sm_ids::THAT_PLAYER_ALREADY_BELONGS_TO_ANOTHER_CLAN,
                &[],
            );
        } else if crate::game_loop::character::requests::is_processing_request(world, player) {
            send_sm_with(
                world,
                player,
                sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
                &[SmParam::Text(name)],
            );
        } else {
            fake_player::schedule_deny(world, player, fake_player::DenyKind::Pledge, &name);
        }
        return;
    }
    if client_for_player(world, target_oid).is_none() {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_HAVE_INVITED_THE_WRONG_TARGET,
            &[],
        );
        return;
    }
    if !check_clan_join_condition(world, player, Some(target_oid), pledge_type) {
        return;
    }
    ask_join(world, player, target_oid, clan_id, pledge_type);
}

pub(crate) fn handle_request_clan_ask_join_by_name(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, (name, pledge_type))) =
        player_and_fields::<(String, i32)>(world, client_id, body)
    else {
        return;
    };
    let clan_id = clan_of_or_zero(world, player);
    if clan_id == 0 {
        return;
    }
    let target = crate::game_loop::party::find_player_by_name(world, &name).map(|(_, oid)| oid);
    if !check_clan_join_condition(world, player, target, pledge_type) {
        return;
    }
    if let Some(target) = target {
        ask_join(world, player, target, clan_id, pledge_type);
    }
}

fn ask_join(world: &mut World, player: i32, target_oid: i32, clan_id: i32, pledge_type: i32) {
    if !data::model::clan::is_known_pledge_type(pledge_type) {
        // The pledge type comes from the client and accepting founds a unit of
        // that type, so unknown types are refused.
        warn!("Clan invite with pledge type {pledge_type} refused — no such sub-unit type.");
        return;
    }
    if refuse_if_busy(world, player, target_oid) {
        return;
    }
    crate::game_loop::party::install_request(
        world,
        player,
        target_oid,
        data::model::components::social::RequestKind::ClanInvite {
            clan_id,
            pledge_type,
        },
        crate::game_loop::party::REQUEST_TIMEOUT_TICKS,
    );
    let clan_name = clan_name_or_empty(world, clan_id);
    send_to_member(
        world,
        target_oid,
        server_packets::ask_join_pledge(
            player,
            &player_name_or_empty(world, player),
            pledge_type,
            &clan_name,
        ),
    );
}

pub(crate) fn handle_request_answer_join_pledge(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, answer, req)) = answer_to_invite(world, client_id, body) else {
        return;
    };
    let data::model::components::social::RequestKind::ClanInvite {
        clan_id,
        pledge_type,
    } = req.kind
    else {
        return;
    };
    crate::game_loop::party::clear_linked_partner_request(world, player);
    let requestor = req.other;

    if answer == 0 {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_DIDN_T_RESPOND_TO_S1_S_INVITATION_JOINING_HAS_BEEN_CANCELLED,
            &[SmParam::Text(player_name_or_empty(world, requestor))],
        );
        send_sm_with(
            world,
            requestor,
            sm_ids::S1_DID_NOT_RESPOND_INVITATION_TO_THE_CLAN_HAS_BEEN_CANCELLED,
            &[SmParam::Text(player_name_or_empty(world, player))],
        );
        return;
    }
    if world
        .objects
        .get_component::<Player>(&requestor)
        .map(|p| p.clan_id)
        != Some(clan_id)
    {
        return;
    }
    if !check_clan_join_condition(world, requestor, Some(player), pledge_type) {
        return;
    }
    if clan_of_or_zero(world, player) != 0 {
        return;
    }
    add_clan_member(world, clan_id, player, pledge_type);
}

pub(crate) fn add_clan_member(world: &mut World, clan_id: i32, player_oid: i32, pledge_type: i32) {
    send_to_member(world, player_oid, server_packets::join_pledge(clan_id));
    super::ranks::found_sub_pledge(world, clan_id, pledge_type);

    let grade = if pledge_type == data::model::clan::SUBUNIT_ACADEMY {
        9
    } else {
        5
    };
    let member = {
        let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
            return;
        };
        ClanMember {
            char_id: player_oid,
            name: p.name.clone(),
            level: p.level,
            class_id: p.class_id,
            sex: i32::from(p.is_female),
            race: p.race,
            power_grade: grade,
            title: p.title.clone(),
            pledge_type,
            apprentice: 0,
            sponsor: 0,
            contribution: MemberContribution::default(),
        }
    };
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    clan.members.push(member.clone());
    let privs = clan.rank_privs_of(grade);
    super::recruit::withdraw_applications(world, player_oid);
    let pledge_class = super::pledge_class_in(world, clan_id, player_oid);
    sync_clan_insignia(world, clan_id, player_oid);
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.clan_id = clan_id;
        p.clan_privs = privs;
        p.clan_leader = false;
        p.power_grade = grade;
        p.pledge_type = pledge_type;
        p.pledge_class = pledge_class;
        p.clan_join_expiry_time = 0;
    }
    crate::game_loop::items::check_item_restriction(world, player_oid);
    let _ = world.db.send(DbCommand::UpdateCharClan {
        char_id: player_oid,
        clan_id,
        clan_privs: privs,
    });
    let _ = world.db.send(DbCommand::UpdateCharPowerGrade {
        char_id: player_oid,
        power_grade: grade,
    });
    let _ = world.db.send(DbCommand::UpdateCharPledgeType {
        char_id: player_oid,
        pledge_type,
    });
    let _ = world.db.send(DbCommand::UpdateCharClanJoinExpiry {
        char_id: player_oid,
        expiry: 0,
    });
    academy::on_join(world, player_oid, pledge_type);

    send_sm_with(world, player_oid, sm_ids::ENTERED_THE_CLAN, &[]);
    let joined = server_packets::system_message_with(
        sm_ids::S1_HAS_JOINED_THE_CLAN,
        &[SmParam::Text(player_name_or_empty(world, player_oid))],
    );
    broadcast_to_clan(world, clan_id, &joined);

    apply_clan_skills_to_member(world, clan_id, player_oid);
    super::mission::send_to_new_member(world, player_oid);
    super::clan_skills::apply_clan_advent_with_leader(world, clan_id, player_oid);
    super::mission::on_clan_join(world, player_oid);

    let add = server_packets::pledge_show_member_list_add(&member);
    let info = server_packets::pledge_show_info_update(
        world.server_id(),
        world.clans.get(&clan_id).expect("inserted above"),
        super::pledge_standing(world, clan_id),
    );
    let count = server_packets::ex_pledge_count(online_members(world, clan_id).len().to_i32());
    for oid in online_members(world, clan_id) {
        if oid != player_oid {
            send_to_member(world, oid, add.clone());
        }
        send_to_member(world, oid, info.clone());
        send_to_member(world, oid, count.clone());
    }
    // This activates the clan tab on the new member's client.
    for pkt in crate::game_loop::clans::roster::pledge_show_member_list_send_all(
        world.server_id(),
        world.clans.get(&clan_id).expect("inserted above"),
        super::pledge_standing(world, clan_id),
        &world.clients,
    ) {
        send_to_member(world, player_oid, pkt);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// The caller sends the leave or oust messages and the roster-delete broadcast.
pub(crate) fn remove_clan_member(
    world: &mut World,
    clan_id: i32,
    member_oid: i32,
    clan_join_expiry: i64,
) {
    // Must run first, while the member is still on the roster: the mentorship
    // lookup reads it.
    academy::on_leave_clan(world, member_oid);
    // Before the roster edit below, while the clan still reports its castle.
    if world.cfg.character.remove_castle_circlets {
        let castle_id = world.clans.get(&clan_id).map_or(0, |c| c.castle_id);
        crate::game_loop::siege::treasury::remove_circlet(world, member_oid, castle_id);
    }
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    let Some(idx) = clan.members.iter().position(|m| m.char_id == member_oid) else {
        warn!("Member {member_oid} not found in clan {clan_id} while trying to remove.");
        return;
    };
    let clan_join_expiry = if clan.members[idx].pledge_type == SUBUNIT_ACADEMY {
        0
    } else {
        clan_join_expiry
    };
    clan.members.remove(idx);
    let vacated: Vec<(i32, String)> = clan
        .sub_pledges
        .values_mut()
        .filter(|sp| sp.leader_id == member_oid)
        .map(|sp| {
            sp.leader_id = 0;
            (sp.id, sp.name.clone())
        })
        .collect();
    for (pledge_type, name) in vacated {
        let _ = world.db.send(DbCommand::UpdateSubPledge {
            clan_id,
            pledge_type,
            name,
            leader_id: 0,
        });
    }
    let create_cooldown_ms = clan_create_cooldown_ms(world);
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    let was_leader = clan.leader_id == member_oid;
    let leader_expiry = if was_leader {
        now_millis() + create_cooldown_ms
    } else {
        0
    };

    super::contribution::on_member_removed(world, member_oid);
    let online = world.objects.get_component::<Player>(&member_oid).is_some();
    if online {
        remove_clan_advent(world, member_oid);
        remove_clan_skills_from_member(world, member_oid);
        if let Some(p) = world.objects.get_component_mut::<Player>(&member_oid) {
            clear_clan_fields(p);
            p.clan_join_expiry_time = clan_join_expiry;
            if was_leader {
                p.clan_create_expiry_time = leader_expiry;
            }
        }
        crate::game_loop::items::check_item_restriction(world, member_oid);
        send_to_member(
            world,
            member_oid,
            server_packets::pledge_show_member_list_delete_all(),
        );
        crate::game_loop::character::player_info::broadcast_user_info(world, member_oid);
    }
    let _ = world.db.send(DbCommand::RemoveClanMember {
        char_id: member_oid,
        clan_join_expiry,
        clan_create_expiry: leader_expiry,
    });
}

pub(crate) fn handle_request_withdrawal_pledge(world: &mut World, client_id: u32) {
    let Some(p) = player_in_clan(world, client_id) else {
        return;
    };
    let (player, clan_id) = (p.object_id, p.clan_id);
    if p.clan_leader {
        send_sm_with(
            world,
            player,
            sm_ids::A_CLAN_LEADER_CANNOT_WITHDRAW_FROM_THEIR_OWN_CLAN,
            &[],
        );
        return;
    }
    if crate::game_loop::combat::has_attack_stance(world, player) {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_CANNOT_LEAVE_A_CLAN_WHILE_ENGAGED_IN_COMBAT,
            &[],
        );
        return;
    }

    let name = player_name_or_empty(world, player);
    let penalty = now_millis() + clan_join_penalty_ms(world);
    remove_clan_member(world, clan_id, player, penalty);

    let withdrew = server_packets::system_message_with(
        sm_ids::S1_HAS_WITHDRAWN_FROM_THE_CLAN,
        &[SmParam::Text(name.clone())],
    );
    broadcast_to_clan(world, clan_id, &withdrew);
    broadcast_to_clan(
        world,
        clan_id,
        &server_packets::pledge_show_member_list_delete(&name),
    );
    let count = server_packets::ex_pledge_count(online_members(world, clan_id).len().to_i32());
    broadcast_to_clan(world, clan_id, &count);
    send_sm_with(world, player, sm_ids::YOU_HAVE_LEFT_THE_CLAN, &[]);
    send_sm_with(
        world,
        player,
        sm_ids::AFTER_LEAVING_OR_HAVING_BEEN_DISMISSED_FROM_A_CLAN_YOU_MUST_WAIT_AT_LEAST_A_DAY_BEFORE_JOINING_ANOTHER_CLAN,
        &[],
    );
}

pub(crate) fn handle_request_oust_pledge_member(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, target_name)) = player_and_fields::<String>(world, client_id, body) else {
        return;
    };
    let Some((clan_id, _)) = clans::clan_and_privs(world, player) else {
        return;
    };
    if refuse_if_clanless(world, player, clan_id) {
        return;
    }
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if refuse_if_unauthorized(world, player, CL_DISMISS) {
        return;
    }
    if player_name_or_empty(world, player).eq_ignore_ascii_case(&target_name) {
        send_sm_with(world, player, sm_ids::YOU_CANNOT_DISMISS_YOURSELF, &[]);
        return;
    }
    let Some(member) = clan.member_by_name(&target_name).cloned() else {
        warn!("Oust target ({target_name}) is not a member of clan {clan_id}.");
        return;
    };
    let member_online = client_for_player(world, member.char_id).is_some();
    if member_online && crate::game_loop::combat::has_attack_stance(world, member.char_id) {
        send_sm_with(
            world,
            player,
            sm_ids::A_CLAN_MEMBER_MAY_NOT_BE_DISMISSED_DURING_COMBAT,
            &[],
        );
        return;
    }

    let penalty_until = now_millis() + clan_join_penalty_ms(world);
    remove_clan_member(world, clan_id, member.char_id, penalty_until);
    let dissolving = world
        .clans
        .get(&clan_id)
        .map_or(0, |c| c.dissolving_expiry_time);
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.char_penalty_expiry_time = penalty_until;
    }
    let _ = world.db.send(DbCommand::UpdateClanPenalties {
        clan_id,
        char_penalty_expiry_time: penalty_until,
        dissolving_expiry_time: dissolving,
    });

    let expelled = server_packets::system_message_with(
        sm_ids::S1_HAS_BEEN_DISMISSED,
        &[SmParam::Text(member.name.clone())],
    );
    broadcast_to_clan(world, clan_id, &expelled);
    send_sm_with(
        world,
        player,
        sm_ids::YOU_HAVE_SUCCEEDED_IN_EXPELLING_THE_CLAN_MEMBER,
        &[],
    );
    send_sm_with(
        world,
        player,
        sm_ids::AFTER_A_CLAN_MEMBER_IS_DISMISSED_FROM_A_CLAN_THE_CLAN_MUST_WAIT_AT_LEAST_A_DAY_BEFORE_ACCEPTING_A_NEW_MEMBER,
        &[],
    );
    broadcast_to_clan(
        world,
        clan_id,
        &server_packets::pledge_show_member_list_delete(&member.name),
    );
    let count = server_packets::ex_pledge_count(online_members(world, clan_id).len().to_i32());
    broadcast_to_clan(world, clan_id, &count);
    if member_online {
        send_sm_with(
            world,
            member.char_id,
            sm_ids::YOU_HAVE_RECENTLY_BEEN_DISMISSED_FROM_A_CLAN_YOU_ARE_NOT_ALLOWED_TO_JOIN_ANOTHER_CLAN_FOR_24_HR,
            &[],
        );
    }
}

pub(crate) fn handle_dissolve_clan(world: &mut World, client_id: u32, player_oid: i32) {
    let Some(clan_id) = clan_leader_of(world, player_oid) else {
        send_sm(world, client_id, sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT);
        return;
    };
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if clan.ally_id != 0 {
        send_sm(
            world,
            client_id,
            sm_ids::THE_OPPOSING_CLAN_HAS_REQUESTED_TO_DISSOLVE,
        );
        return;
    }
    if clan_is_at_war(world, clan_id) {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_CANNOT_DISSOLVE_A_CLAN_WHILE_ENGAGED_IN_A_WAR,
        );
        return;
    }
    if clan.castle_id != 0 || crate::game_loop::fort::fort_of(world, clan_id) != 0 {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_CANNOT_DISSOLVE_A_CLAN_WHILE_OWNING_A_CLAN_HALL_OR_CASTLE,
        );
        return;
    }
    if world.sieges.values().any(|s| s.is_registered(clan_id)) {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_CANNOT_DISSOLVE_A_CLAN_DURING_A_SIEGE_OR_WHILE_PROTECTING_A_CASTLE,
        );
        return;
    }
    if in_siege_zone(world, player_oid) {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_CANNOT_DISSOLVE_A_CLAN_DURING_A_SIEGE_OR_WHILE_PROTECTING_A_CASTLE,
        );
        return;
    }
    if clan.dissolving_expiry_time > now_millis() {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_HAVE_ALREADY_REQUESTED_THE_DISSOLUTION_OF_YOUR_CLAN,
        );
        return;
    }

    let due = now_millis() + clan_dissolve_delay_ms(world);
    let char_penalty = clan.char_penalty_expiry_time;
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.dissolving_expiry_time = due;
    }
    let _ = world.db.send(DbCommand::UpdateClanPenalties {
        clan_id,
        char_penalty_expiry_time: char_penalty,
        dissolving_expiry_time: due,
    });
    crate::game_loop::death::apply_death_exp_penalty(world, player_oid);
    schedule_clan_dissolve(world, clan_id, due);
}

pub(crate) fn handle_recover_clan(world: &mut World, client_id: u32, player_oid: i32) {
    let Some(clan_id) = clan_leader_of(world, player_oid) else {
        send_sm(world, client_id, sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT);
        return;
    };
    let char_penalty = {
        let Some(c) = world.clans.get_mut(&clan_id) else {
            return;
        };
        c.dissolving_expiry_time = 0;
        c.char_penalty_expiry_time
    };
    let _ = world.db.send(DbCommand::UpdateClanPenalties {
        clan_id,
        char_penalty_expiry_time: char_penalty,
        dissolving_expiry_time: 0,
    });
}

pub(crate) fn schedule_clan_dissolve(world: &mut World, clan_id: i32, due: i64) {
    let delay_ticks = ((due - now_millis()) / MS_PER_TICK).to_u64();
    world.scheduler.schedule(
        world.tick + delay_ticks,
        crate::game_loop::scheduler::ScheduledTask::ClanDissolve { clan_id },
    );
}

pub(crate) fn handle_clan_dissolve_task(world: &mut World, clan_id: i32) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if clan.dissolving_expiry_time == 0 || clan.dissolving_expiry_time > now_millis() {
        return;
    }
    destroy_clan(world, clan_id);
}

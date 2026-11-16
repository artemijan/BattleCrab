//! Clans — Java `ClanTable` / `Clan` and the pledge packet surface.
//!
//! This module keeps the clan core: `create_clan` (behind the village-master
//! `create_clan` bypass) and `destroy_clan`, level and reputation, the
//! enter/leave-world roster notifications, the pledge-info packets, and the
//! small shared helpers the rest of the module leans on (`send_sm_with`,
//! `broadcast_to_clan`, `has_clan_privilege`, `online_members`).
//!
//! Everything else lives in a submodule; all of it is re-exported here, so
//! callers keep saying `clans::handle_request_join_pledge` and never name a
//! submodule:
//!
//! - `skills` — pledge + residential skills, the Clan Advent leader aura,
//!   `//give_clan_skills`, and re-applying them to each member on login.
//! - `membership` — invite / answer / leave / oust, and the village-master
//!   `dissolve_clan`/`recover_clan` verbs with the delayed
//!   `ScheduledTask::ClanDissolve` removal.
//! - `ranks` — clan level-up, the pledge skill-learning window, rank
//!   privileges and member power grades, and the leader change flow.
//! - `wars` — declare / stop / surrender, the war-state timeout, and the
//!   on-kill reputation accounting.
//! - `alliance` — create / dissolve / join / leave / dismiss.
//! - `sub_pledge` — academy, royal guard and knight units.
//! - `crests` — pledge, large pledge and ally crests.
//! - `recruit` — the clan-entry board: recruit list, waiting list, draft
//!   list and applications.

use crate::game_loop::helpers::{player_name_or_empty, send_to_client, send_to_player};
use commons::network::PacketReader;
use tracing::warn;

use crate::db::DbCommand;
use crate::model::Player;
use crate::model::clan::{ALL_CLAN_PRIVILEGES, Clan, ClanMember};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

use super::helpers::client_for_player;

pub(crate) mod academy;
pub(crate) mod alliance;
pub mod clan_skills;
mod crests;
pub(crate) mod hall_auction;
pub(crate) mod hall_function;
mod membership;
pub(crate) mod pledge_donation;
pub(crate) mod pledge_v3;
mod ranks;
mod recruit;
pub(crate) mod reward;
mod sub_pledge;
pub(crate) mod wars;

pub(crate) use alliance::{
    ally_clan_ids, handle_ally_dismiss, handle_ally_leave, handle_create_ally,
    handle_dissolve_ally, handle_request_ally_info, handle_request_answer_join_ally,
    handle_request_dismiss_ally, handle_request_join_ally,
};
#[cfg(test)]
pub(crate) use crests::refresh_clan_crest_on_members_for_test;

pub(crate) use clan_skills::{
    add_clan_skill, add_sub_pledge_skill, apply_clan_advent, apply_clan_advent_on_login,
    apply_clan_skills_to_member, apply_siege_skills_to_leader, give_clan_skills,
    grant_residential_skills_to_clan, online_members, pledge_skill_list_packet, remove_clan_advent,
    remove_clan_skills_from_member, set_new_leader, skills_status,
    strip_residential_skills_from_clan,
};
#[cfg(test)]
pub(crate) use clan_skills::{give_residential_skills, remove_residential_skills};
pub(crate) use crests::{
    handle_get_pledge_crest_preset, handle_request_ally_crest,
    handle_request_ex_pledge_crest_large, handle_request_ex_set_pledge_crest_large,
    handle_request_pledge_crest, handle_request_set_ally_crest, handle_request_set_pledge_crest,
    handle_set_pledge_crest_preset,
};
pub(crate) use membership::{
    add_clan_member, handle_clan_ask_join_by_name, handle_clan_dissolve_task, handle_dissolve_clan,
    handle_recover_clan, handle_request_answer_join_pledge, handle_request_join_pledge,
    handle_request_oust_pledge_member, handle_request_withdrawal_pledge, remove_clan_member,
    schedule_clan_dissolve,
};
pub(crate) use ranks::{
    broadcast_clan_status, handle_cancel_clan_leader_change, handle_change_clan_leader,
    handle_increase_clan_level, handle_learn_pledge_skill, handle_learn_sub_pledge_skill,
    handle_request_give_nick_name, handle_request_pledge_member_info,
    handle_request_pledge_member_list, handle_request_pledge_member_power_info,
    handle_request_pledge_power, handle_request_pledge_power_grade_list,
    handle_request_pledge_reorganize_member, handle_request_pledge_set_member_power_grade,
    handle_request_pledge_skill_info, handle_request_sub_pledge_skill_info, show_pledge_skill_list,
};
pub(crate) use recruit::{
    handle_request_pledge_draft_list_apply, handle_request_pledge_draft_list_search,
    handle_request_pledge_recruit_board_access, handle_request_pledge_recruit_board_detail,
    handle_request_pledge_recruit_board_search,
    handle_request_pledge_sign_in_for_open_joining_method, handle_request_pledge_waiting_applied,
    handle_request_pledge_waiting_apply, handle_request_pledge_waiting_list,
    handle_request_pledge_waiting_user, handle_request_pledge_waiting_user_accept,
};
pub(crate) use sub_pledge::{
    handle_assign_subpledge_leader, handle_create_academy, handle_create_knight,
    handle_create_royal, handle_rename_pledge,
};
#[cfg(test)]
pub(crate) use wars::war_between;
pub(crate) use wars::{
    at_war_between, clan_is_at_war, clan_war_on_kill, delete_clan_wars, handle_clan_war_timeout,
    handle_reply_start_pledge_war, handle_reply_stop_pledge_war, handle_reply_surrender_pledge_war,
    handle_request_pledge_war_list, handle_request_start_pledge_war,
    handle_request_stop_pledge_war, handle_request_surrender_pledge_war, mutual_war_between,
    rearm_clan_wars_at_boot, war_relation_bits,
};

use crate::game_loop::helpers;
// Every `clans` submodule reaches this through `use super::*`, so it is
// re-exported here rather than imported once per file.
pub(crate) use commons::util::now_millis;

/// Java `ClanTable.getClanByName` — the clan holding `name`, matched
/// **case-insensitively**.
///
/// The case-folding is the whole point of naming this. Clan names are stored as
/// the founder typed them and looked up as another player spells them, so a war
/// declared on `dragonslayers` has to find the clan called `DragonSlayers`. A
/// plain `==` here fails only for the players who get the case wrong — most of
/// them — and it fails as "no such clan", which nobody reports as a bug.
///
/// Linear in the number of clans, as Java's own `ClanTable` scan is; every
/// caller is a chat command typing a name by hand.
pub(crate) fn by_name<'w>(world: &'w World, name: &str) -> Option<&'w Clan> {
    world
        .clans
        .values()
        .find(|c| c.name.eq_ignore_ascii_case(name))
}

/// Whether a clan already holds `name` — the uniqueness gate on creation.
///
/// Deliberately [`by_name`] rather than its own scan: a name that cannot be
/// created must be exactly a name that can be found. Letting the two drift
/// apart is how you end up able to found `dragonslayers` alongside
/// `DragonSlayers` and then have every war and alliance command reach only
/// whichever one the hash map happens to yield first.
pub(crate) fn name_taken(world: &World, name: &str) -> bool {
    by_name(world, name).is_some()
}

/// `DaysBeforeCreateAClan` → the recreate cooldown in millis.
pub(crate) fn clan_create_cooldown_ms(world: &World) -> i64 {
    i64::from(world.cfg.character.alt_clan_create_days) * super::time::MILLIS_PER_DAY
}

/// `MinutesBeforeJoinAClan` → the member's rejoin penalty in millis.
pub(crate) fn clan_join_penalty_ms(world: &World) -> i64 {
    i64::from(world.cfg.character.alt_clan_join_mins) * 60_000
}

/// `MinutesBeforeJoinAClan` → the ousting clan's invite penalty in millis.
/// Java `RequestOustPledgeMember` scales the same key by a day, not a minute.
pub(crate) fn clan_oust_penalty_ms(world: &World) -> i64 {
    i64::from(world.cfg.character.alt_clan_join_mins) * super::time::MILLIS_PER_DAY
}

/// `DaysToPassToDissolveAClan` → the dissolution delay in millis.
pub(crate) fn clan_dissolve_delay_ms(world: &World) -> i64 {
    i64::from(world.cfg.character.alt_clan_dissolve_days) * super::time::MILLIS_PER_DAY
}

/// `CommonSkill.CLAN_ADVENT` (skill 19009 lv.1): the clan-leader-online aura —
/// PAtk/PDef/MDef +5%, MAtk +6%, HP/MP regen +5 on every clan member while the
/// leader is logged in. `abnormalTime=-1` (permanent) + `irreplaceableBuff`, so
/// it lasts until explicitly removed on the leader's logout / clan dispersal.
pub(crate) const CLAN_ADVENT_SKILL_ID: i32 = 19009;
pub(crate) const CLAN_ADVENT_SKILL_LEVEL: i32 = 1;

/// `RequestCreatePledge` (0xD0:0x14F): `name`; an empty one is ignored, one
/// not matching `ClanNameTemplate` (whole-string) refused with 752.
pub(crate) fn handle_create_pledge(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(name) = commons::network::PacketReader::new(body).read_string() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if name.is_empty() {
        return;
    }
    let valid = regex::Regex::new(&format!("^(?:{})$", world.cfg.server.clan_name_template))
        .is_ok_and(|re| re.is_match(&name));
    if !valid {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_NAME_CANNOT_BE_USED);
        return;
    }
    create_clan(world, player, &name);
}

/// Core `ClanTable.createClan(leader, name)`: the guards in Java's order, then
/// the insert + the pledge windows sent to the leader's own client. Returns the
/// new clan id, or `None` on any guarded failure (the matching sysmsg has
/// already gone to the leader). Admin `//pledge create` bypasses the recreate
/// cooldown the same way Java does — by zeroing the target's expiry field
/// *before* calling this (and restoring it on failure), not via a flag here.
/// Java `StringUtil.isAlphaNumeric`: non-empty, every char a letter or digit.
pub(crate) fn is_alphanumeric_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(char::is_alphanumeric)
}

pub(crate) fn create_clan(world: &mut World, leader_oid: i32, name: &str) -> Option<i32> {
    let leader_client = client_for_player(world, leader_oid)?;
    let name = name.to_string();

    // --- ClanTable.createClan guards, in order ---
    let p = world.objects.get_component::<Player>(&leader_oid)?;
    // Java's `player.getLevel() < 10` gate is commented out in `createClan`.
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
    // `StringUtil.isAlphaNumeric` is `Character.isLetterOrDigit` per char.
    if !is_alphanumeric_name(&name) || name.chars().count() < 2 {
        helpers::send_sm_bare_to_client(world, leader_client, sm_ids::CLAN_NAME_IS_INVALID);
        return None;
    }
    if name.chars().count() > 16 {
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

    // --- create ---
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
            online_time_ms: 0,
            char_id: leader_oid,
            name: p.name.clone(),
            level: p.level,
            class_id: p.class_id,
            sex: p.is_female as i32,
            race: p.race,
            power_grade: 1, // Java restore: the leader holds grade 1
            title: p.title.clone(),
            pledge_type: 0,
            apprentice: 0,
            sponsor: 0,
        }
    };
    let clan = Clan {
        sub_pledge_skills: Default::default(),
        mercenaries: Default::default(),
        exp: 0,
        rank: 0,
        vars: Default::default(),
        id: clan_id,
        name: name.clone(),
        leader_id: leader_oid,
        level: 0,
        reputation_score: 0,
        castle_id: 0,
        members: vec![leader],
        skills: Default::default(),
        warehouse: Default::default(),
        char_penalty_expiry_time: 0,
        dissolving_expiry_time: 0,
        rank_privs: Default::default(),
        new_leader_id: 0,
        sub_pledges: Default::default(),
        ally_id: 0,
        ally_name: String::new(),
        ally_penalty_expiry_time: 0,
        ally_penalty_type: 0,
        crest_id: 0,
        crest_large_id: 0,
        ally_crest_id: 0,
        blood_alliance_count: 0,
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
        p.pledge_class = clan.pledge_class_of(leader_oid); // 0 at level 0
    }

    send_to_client(
        world,
        leader_client,
        server_packets::pledge_show_info_update(&clan, pledge_standing(world, clan_id)),
    );
    for pkt in member_list_packets(world, &clan) {
        send_to_client(world, leader_client, pkt);
    }
    if let Some(m) = clan.member(leader_oid) {
        send_to_client(
            world,
            leader_client,
            server_packets::pledge_show_member_list_update(m, online_status(world, m, true)),
        );
    }
    helpers::send_sm_bare_to_client(world, leader_client, sm_ids::YOUR_CLAN_HAS_BEEN_CREATED);
    world.clans.insert(clan_id, clan);
    // `broadcastUserInfo(RELATION, CLAN)` — the full re-send stands in
    // (same G10 substitution for RelationChanged).
    super::character::player_info::broadcast_user_info(world, leader_oid);
    // `ON_PLAYER_CLAN_CREATE`.
    super::character::daily_missions::on_clan_join(world, leader_oid);
    Some(clan_id)
}

/// `Clan.changeLevel` (admin `//pledge setlevel`, the village master, clan
/// exp): set the level and the rank, persist the level, and refresh every
/// online member — Java broadcasts `ExPledgeLevelUp`, `YOUR_CLAN_S_LEVEL_HAS_
/// INCREASED` and `PledgeShowInfoUpdate`, and AdminPledge re-broadcasts
/// UserInfo (`RELATION, CLAN`).
pub(crate) fn set_clan_level(world: &mut World, clan_id: i32, level: i32) {
    let member_ids: Vec<i32> = {
        let Some(clan) = world.clans.get_mut(&clan_id) else {
            return;
        };
        clan.level = level;
        clan.members.iter().map(|m| m.char_id).collect()
    };
    let rank = pledge_v3::clan_rank(world, clan_id);
    if let Some(clan) = world.clans.get_mut(&clan_id) {
        clan.rank = rank;
    }
    let _ = world.db.send(DbCommand::UpdateClanLevel { clan_id, level });
    broadcast_to_clan(world, clan_id, &server_packets::ex_pledge_level_up(level));
    broadcast_to_clan(
        world,
        clan_id,
        &crate::network::enter_world::system_message(sm_ids::YOUR_CLAN_S_LEVEL_HAS_INCREASED),
    );
    let info = server_packets::pledge_show_info_update(
        world.clans.get(&clan_id).expect("checked above"),
        pledge_standing(world, clan_id),
    );
    broadcast_to_clan(world, clan_id, &info);
    for oid in member_ids {
        // The level change may cross a pledge-class boundary (the on-head crown);
        // recompute per member before the UserInfo/CharInfo re-broadcast.
        let pledge_class = world
            .clans
            .get(&clan_id)
            .map_or(0, |c| c.pledge_class_of(oid));
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.pledge_class = pledge_class;
        }
        // `setPledgeClass` → `checkItemRestriction()`.
        crate::game_loop::items::check_item_restriction(world, oid);
        super::character::player_info::broadcast_user_info(world, oid);
    }
    // Java `Clan.changeLevel`: on reaching the siege min level the online leader
    // gains the siege/leader skills (`SiegeManager.addSiegeSkills(leader)`).
    let leader_id = world.clans.get(&clan_id).map(|c| c.leader_id).unwrap_or(0);
    if leader_id != 0 && client_for_player(world, leader_id).is_some() {
        apply_siege_skills_to_leader(world, clan_id, leader_id);
        // Java `changeLevel`: crossing level 5 tells the leader the clan can now
        // accumulate reputation.
        if level > 4
            && let Some(cid) = client_for_player(world, leader_id)
        {
            helpers::send_sm_bare_to_client(
                world,
                cid,
                sm_ids::NOW_THAT_YOUR_CLAN_LEVEL_IS_ABOVE_LEVEL_5_IT_CAN_ACCUMULATE_CLAN_REPUTATION,
            );
        }
    }
}

/// `Clan.addReputationScore` (admin `//pledge rep`): add signed points, clamp,
/// persist, and refresh every online member's pledge window. Returns the new
/// score. `setReputationScore`'s zero crossing first tells the online members
/// (SM 1789 going negative, 1862 coming back) and locks or unlocks their clan
/// skills (`skillsStatus`).
pub(crate) fn add_clan_reputation(world: &mut World, clan_id: i32, points: i32) -> Option<i32> {
    let old = world.clans.get(&clan_id)?.reputation_score;
    let value = old.saturating_add(points);
    let crossing = if old >= 0 && value < 0 {
        Some((
            sm_ids::SINCE_THE_CLAN_REPUTATION_HAS_DROPPED_BELOW_0_YOUR_CLAN_SKILL_S_WILL_BE_DE_ACTIVATED,
            true,
        ))
    } else if old < 0 && value >= 0 {
        Some((
            sm_ids::CLAN_SKILLS_WILL_NOW_BE_ACTIVATED_SINCE_THE_CLAN_REPUTATION_IS_1_OR_HIGHER,
            false,
        ))
    } else {
        None
    };
    if let Some((sm, disable)) = crossing {
        broadcast_to_clan(
            world,
            clan_id,
            &server_packets::system_message_with(sm, &[]),
        );
        for member in online_members(world, clan_id) {
            skills_status(world, clan_id, member, disable);
        }
    }
    let new_score = world.clans.get_mut(&clan_id)?.add_reputation_score(points);
    let _ = world.db.send(DbCommand::UpdateClanReputation {
        clan_id,
        reputation: new_score,
    });
    let info = server_packets::pledge_show_info_update(
        world.clans.get(&clan_id).expect("checked above"),
        pledge_standing(world, clan_id),
    );
    broadcast_to_clan(world, clan_id, &info);
    Some(new_score)
}

/// `PlayableStat.addExp` after a level gain: the levels past
/// `LAST_PLEDGE_REPUTATION_LEVEL` pay the clan their `LevelUp*ReputationScore`
/// once (`addReputationToClanBasedOnLevel`), from clan level 3. The mark moves
/// to the new level whether or not anything was paid, clanless included.
pub(crate) fn level_up_reputation(world: &mut World, player_oid: i32, new_level: i32) {
    use crate::model::components::player::{LAST_PLEDGE_REPUTATION_LEVEL, PlayerVariables};
    let Some(last) = world
        .objects
        .get_component::<PlayerVariables>(&player_oid)
        .map(|v| v.get_int(LAST_PLEDGE_REPUTATION_LEVEL, 0))
    else {
        return;
    };
    if last >= new_level {
        return;
    }
    let clan_id = clan_membership(world, player_oid).map(|(id, ..)| id);
    if let Some(clan_id) = clan_id
        && world.clans.get(&clan_id).is_some_and(|c| c.level >= 3)
    {
        let feature = &world.cfg.feature;
        let sum: i32 = (0..new_level - last)
            .map(|i| feature.level_up_reputation(new_level - i))
            .sum();
        if sum != 0 {
            let reputation =
                (f64::from(sum) * feature.level_obtained_reputation_score_multiplier).ceil() as i32;
            add_clan_reputation(world, clan_id, reputation);
            let sm = server_packets::system_message_with(
                sm_ids::CLAN_REPUTATION_POINTS_S1,
                &[server_packets::SmParam::Int(reputation)],
            );
            broadcast_to_clan(world, clan_id, &sm);
        }
    }
    if let Some(vars) = world
        .objects
        .get_component_mut::<PlayerVariables>(&player_oid)
    {
        vars.set(LAST_PLEDGE_REPUTATION_LEVEL, new_level);
    }
}

/// `ClanTable.destroyClan` (admin `//pledge dismiss`), narrowed to what the port
/// models: broadcast `CLAN_HAS_DISPERSED`, reset every member's clan state (in
/// memory for the online ones + a blanket DB reset for all), close their clan
/// windows, and drop the clan. Siege/fort/clan-hall/ally/war teardown, apprentice
/// links, and clan-skill removal are deferred (those systems are unported).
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
    // Java broadcasts the dispersal message before tearing the roster down.
    broadcast_to_clan(
        world,
        clan_id,
        &crate::network::enter_world::system_message(sm_ids::CLAN_HAS_DISPERSED),
    );

    // Java stamps the recreate cooldown on the (online) leader in removeClanMember.
    let leader_expiry = now_millis() + clan_create_cooldown_ms(world);
    let delete_all = server_packets::pledge_show_member_list_delete_all();
    for oid in &member_ids {
        let online = {
            if let Some(p) = world.objects.get_component_mut::<Player>(oid) {
                p.clan_id = 0;
                p.clan_privs = 0;
                p.clan_leader = false;
                p.pledge_class = 0;
                p.ally_id = 0;
                if *oid == leader_id {
                    p.clan_create_expiry_time = leader_expiry;
                }
                // Java `Clan.removeClanMember`: `if (!player.isNoble())
                // player.setTitle("")`. A noble's title is their own standing,
                // not the clan's, so it survives the clan dissolving.
                if !p.is_noble {
                    p.title.clear();
                }
                true
            } else {
                false
            }
        };
        if online {
            // Java `removeClanMember` stops Clan Advent + all clan skills on each
            // member as the clan disperses; the ex-members stay online, so both
            // the aura and the pledge skills must drop.
            remove_clan_advent(world, *oid);
            remove_clan_skills_from_member(world, *oid);
            send_to_player(world, *oid, delete_all.clone());
        }
    }
    world.clans.remove(&clan_id);
    let _ = world.db.send(DbCommand::DestroyClan {
        clan_id,
        leader_id,
        leader_expiry,
    });
    // broadcastUserInfo for the now clan-less online members.
    for oid in member_ids {
        super::character::player_info::broadcast_user_info(world, oid);
    }
}

/// `RequestPledgeInfo.runImpl`: answer with the clan's name/ally names for a
/// clan id (Java resolves through `ClanTable.getClan`; unknown ids are
/// silently dropped, matching the "should not happen" early return).
pub(crate) fn handle_request_pledge_info(world: &World, client_id: u32, body: &[u8]) {
    // Java guards on a logged-in player before touching the clan table.
    if !matches!(
        world.clients.get(&client_id),
        Some(crate::session::ClientSession::InGame(_))
    ) {
        return;
    }
    let Some(clan_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    send_to_client(world, client_id, server_packets::pledge_info(clan));
}

/// `RequestPledgeRecruitInfo` (ex 0xD3): a clan's recruitment summary,
/// answered with `ExPledgeRecruitInfo`. Java resolves the clan through
/// `ClanTable` and stays silent for an unknown id.
pub(crate) fn handle_request_pledge_recruit_info(world: &World, client_id: u32, ex_body: &[u8]) {
    let Some(clan_id) = PacketReader::new(ex_body).read_i32() else {
        return;
    };
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_recruit_info(clan),
    );
}

/// `RequestPledgeRecruitApplyInfo` (ex 0xDE): the clan window polls the
/// player's clan-entry status on open. Java's `ClanEntryStatus`: DEFAULT=0,
/// ORDERED=1 (the leader of a clan registered on the board),
/// CLAN_REGISTRATION=2, UNKNOWN=3, WAITING=4 (a clanless player with a
/// pending application to any clan).
pub(crate) fn handle_request_pledge_recruit_apply_info(world: &World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    let status = if p.clan_id != 0 && p.clan_leader && world.recruit_clans.contains_key(&p.clan_id)
    {
        1 // ORDERED
    } else if p.clan_id == 0 && world.recruit_waiting.contains_key(&player) {
        4 // WAITING
    } else {
        0 // DEFAULT
    };
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_recruit_apply_info(status),
    );
}

/// `EnterWorld.runImpl`'s clan section (narrowed): fix the leader flag from
/// the live table, refresh the member's level in the roster, send the
/// pledge window to the enterer and the online-status update to the rest.
pub(crate) fn on_enter_world(world: &mut World, client_id: u32, object_id: i32) {
    let Some(p) = world.objects.get_component::<Player>(&object_id) else {
        return;
    };
    let clan_id = p.clan_id;
    if clan_id == 0 {
        return;
    }
    let level = p.level;
    let (is_leader, pledge_class) = world
        .clans
        .get(&clan_id)
        .map(|c| (c.leader_id == object_id, c.pledge_class_of(object_id)))
        .unwrap_or((false, 0));
    // Java `Player.restore`: the leader gets all privileges + grade 1; anyone
    // else gets their rank's mask (grade defaulting to 5) — the stored
    // `clan_privs` column never wins over the live rank table.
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
    for pkt in member_list_packets(world, clan) {
        send_to_client(world, client_id, pkt);
    }
    notify_members(world, clan_id, object_id, true);
    // `EnterWorld.notifyClanMembers`: every member's contributions.
    send_to_client(
        world,
        client_id,
        pledge_donation::contribution_list(world, clan_id, false),
    );
    // Clan Advent (skill 19009) — Java `ClanMaster.onPlayerLogin`.
    apply_clan_advent_on_login(world, clan_id, object_id);
    // Clan skills — Java `EnterWorld` → `clan.addSkillEffects(player)`.
    apply_clan_skills_to_member(world, clan_id, object_id);
    // Siege/leader skills — Java `EnterWorld`: `if (clan.getLevel() >=
    // siegeClanMinLevel && isClanLeader()) addSiegeSkills(player)`.
    apply_siege_skills_to_leader(world, clan_id, object_id);
}

/// `Player.deleteMe`'s clan half: the offline ping to online members, plus the
/// Clan Advent teardown (Java `ClanMaster.onPlayerLogout`). When the leader logs
/// out the aura drops from every *other* online member; the leaver themselves is
/// despawned right after this returns, so stripping it from self would be moot.
pub(crate) fn on_leave_world(world: &mut World, object_id: i32, clan_id: i32) {
    if clan_id == 0 {
        return;
    }
    notify_members(world, clan_id, object_id, false);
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

/// `PledgeShowMemberListUpdate` about `subject` to every *other* online
/// clan member.
fn notify_members(world: &World, clan_id: i32, subject: i32, online: bool) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let Some(subject_member) = clan.member(subject) else {
        return;
    };
    let pkt = server_packets::pledge_show_member_list_update(
        subject_member,
        online_status(world, subject_member, online),
    );
    for m in &clan.members {
        if m.char_id == subject {
            continue;
        }
        send_to_player(world, m.char_id, pkt.clone());
    }
}

/// `ClanMember.getOnlineStatus` under the configured bonus time.
pub(crate) fn online_status(world: &World, m: &crate::model::clan::ClanMember, online: bool) -> u8 {
    m.online_status(
        online,
        world.cfg.character.alt_clan_members_time_for_bonus_ms,
    )
}

/// Clan chat (`ChatType::Clan` in `Say2`): `CreatureSay` to every online
/// member including the speaker (Java `Clan.broadcastToOnlineMembers`).
pub(crate) fn broadcast_to_clan(world: &World, clan_id: i32, pkt: &[u8]) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    for m in &clan.members {
        send_to_player(world, m.char_id, pkt.to_vec());
    }
}

// --- G18 slice 1: membership lifecycle -------------------------------------

/// The game loop runs at 10 ticks/s — wall-clock millis to scheduler ticks.
pub(crate) const MS_PER_TICK: i64 = 100;

pub(crate) fn send_to_member(world: &World, oid: i32, pkt: Vec<u8>) {
    send_to_player(world, oid, pkt);
}

/// `oid`'s standing in their clan: the clan id, their privilege mask, and
/// whether they lead it. `None` covers both "no `Player` there" and "in no
/// clan" — the distinction every clan handler opens by erasing, since a
/// clanless player and a vanished one get the same answer to "may I?".
pub(crate) fn clan_membership(world: &World, player_oid: i32) -> Option<(i32, i32, bool)> {
    world
        .objects
        .get_component::<Player>(&player_oid)
        .filter(|p| p.clan_id != 0)
        .map(|p| (p.clan_id, p.clan_privs, p.clan_leader))
}

/// The clan `player_oid` *leads*, or `None` — which the clanless and the
/// rank-and-file member share, because that is the only distinction the
/// leader-only village-master bypasses draw.
pub(crate) fn clan_leader_of(world: &World, player_oid: i32) -> Option<i32> {
    clan_membership(world, player_oid)
        .and_then(|(clan_id, _, is_leader)| is_leader.then_some(clan_id))
}

/// Copy the clan's alliance id and the three crest ids onto one member — the
/// denormalized half of Java `Player.setClan`, since `UserInfo`/`CharInfo`
/// read the insignia off the player and never off the clan. Zeros when the
/// clan is gone, which is what a clanless player carries anyway.
pub(crate) fn sync_clan_insignia(world: &mut World, clan_id: i32, player_oid: i32) {
    let (ally_id, ally_crest_id, clan_crest_id, clan_crest_large_id) = world
        .clans
        .get(&clan_id)
        .map(|c| (c.ally_id, c.ally_crest_id, c.crest_id, c.crest_large_id))
        .unwrap_or((0, 0, 0, 0));
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.ally_id = ally_id;
        p.ally_crest_id = ally_crest_id;
        p.clan_crest_id = clan_crest_id;
        p.clan_crest_large_id = clan_crest_large_id;
    }
}

/// Whether `oid` holds `privilege` in their clan (leader always does — the
/// clan's `has_privilege` folds that in).
pub(crate) fn has_clan_privilege(world: &World, oid: i32, privilege: i32) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return false;
    };
    world
        .clans
        .get(&p.clan_id)
        .is_some_and(|c| c.has_privilege(oid, p.clan_privs, privilege))
}

/// `Clan.removeClanMember(objectId, 0)` for a graduating academy member: the
/// **zero** rejoin expiry is the point — a graduate may join a new clan at
/// once, which is half of what the academy is worth to them.
pub(crate) fn remove_clan_member_for_academy(world: &mut World, clan_id: i32, member_oid: i32) {
    remove_clan_member(world, clan_id, member_oid, 0);
}

/// Whether `player_oid` is standing inside *some* castle's siege zone.
///
/// The gate Java puts in front of dissolving a clan or an alliance. Note it
/// asks about the zone, not about a running siege — unlike
/// [`crate::game_loop::combat::pvp::active_siege_castle`], which additionally requires
/// `in_progress`. Preserved as the ported code had it.
pub(crate) fn in_siege_zone(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::space::Position>(&player_oid)
        .and_then(|pos| world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z))
        .is_some()
}

/// Java `Player.isProcessingRequest()` on both sides of an invite: refuse when
/// either already has a request window open, and tell the inviter who is busy.
///
/// `true` means the caller should stop.
pub(crate) fn refuse_if_busy(world: &World, player: i32, target_oid: i32) -> bool {
    use crate::model::components::social::PendingRequest;
    // `Request.setRequest`: the partner is checked first ("C1 is on another
    // task"), then the requester ("Waiting for another reply").
    if world.objects.has_component::<PendingRequest>(&target_oid) {
        helpers::send_sm_to_player(
            world,
            player,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(player_name_or_empty(world, target_oid))],
        );
        return true;
    }
    if world.objects.has_component::<PendingRequest>(&player) {
        helpers::send_sm_bare_to_player(world, player, sm_ids::WAITING_FOR_ANOTHER_REPLY);
        return true;
    }
    false
}

/// Java's `if (clan == null) { sendPacket(NOT_A_CLAN_MEMBER); return; }` — the
/// prologue every clan and alliance packet opens with, taking the `clan_id` the
/// caller already read off the `Player` component alongside the leader flag or
/// privilege mask it also needs.
///
/// `true` means the caller should stop.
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

/// A clan's name, or `None` when no clan carries that id — a disbanded clan,
/// or the sentinel `0` a clanless player reports.
pub(crate) fn clan_name(world: &World, clan_id: i32) -> Option<String> {
    world.clans.get(&clan_id).map(|c| c.name.clone())
}

/// A clan's name, empty when no clan carries that id.
///
/// The shape the message formatters want, mirroring
/// [`player_name_or_empty`].
pub(crate) fn clan_name_or_empty(world: &World, clan_id: i32) -> String {
    clan_name(world, clan_id).unwrap_or_default()
}

/// The player's clan id, or `None` when they are clanless — Java
/// `player.getClan() == null`, which the port spells as the sentinel `0`.
pub(crate) fn clan_of(world: &World, player_object_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Player>(&player_object_id)
        .map(|p| p.clan_id)
        .filter(|&clan_id| clan_id != 0)
}

/// A player's `(clan_id, clan_privs)` pair — the opening of every clan packet
/// handler that gates on a privilege, since the privilege mask is only
/// meaningful alongside the clan it belongs to. `None` once the player has left
/// the world; `clan_id == 0` still means clanless, which each handler refuses
/// with its own system message.
pub(crate) fn clan_and_privs(world: &World, player_object_id: i32) -> Option<(i32, i32)> {
    world
        .objects
        .get_component::<Player>(&player_object_id)
        .map(|p| (p.clan_id, p.clan_privs))
}

/// The player's clan id with Java's `0` sentinel for clanless, for the call
/// sites that compare against clan ids read straight off the wire or out of a
/// row and so need the sentinel anyway.
///
/// Prefer [`clan_of`]: the `Option` makes "clanless" unrepresentable as a clan
/// id, which is what stops two clanless players comparing equal. Reach for this
/// only where the sentinel is genuinely the shape needed.
pub(crate) fn clan_of_or_zero(world: &World, player_object_id: i32) -> i32 {
    clan_of(world, player_object_id).unwrap_or(0)
}

/// Java `Clan.getHideoutId`: the clan hall the clan owns, 0 for none.
pub(crate) fn hideout_of(world: &World, clan_id: i32) -> i32 {
    world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map(|h| h.id)
        .unwrap_or(0)
}

/// The residence and war fields every pledge window carries.
/// Java `PledgeShowMemberListAll.sendAllTo`: every unit's roster for `clan`,
/// with the alliance leader's names when it is in an alliance.
pub(crate) fn member_list_packets(world: &World, clan: &Clan) -> Vec<Vec<u8>> {
    let mut ctx = server_packets::PledgeRosterContext {
        server_id: world.login.server_id.unwrap_or_default(),
        members_time_for_bonus_ms: world.cfg.character.alt_clan_members_time_for_bonus_ms,
        ..Default::default()
    };
    // The ally id is the leader clan's id.
    if let Some(leader_clan) = world.clans.get(&clan.ally_id)
        && leader_clan.member(leader_clan.leader_id).is_some()
    {
        ctx.ally_master = leader_clan.name.clone();
        ctx.ally_master_leader = leader_clan.leader_name().to_string();
        let mut allies: Vec<&Clan> = alliance::ally_clan_ids(world, clan.ally_id)
            .iter()
            .filter_map(|id| world.clans.get(id))
            .collect();
        allies.sort_by_key(|c| c.id);
        ctx.ally_clans = allies
            .iter()
            .map(|c| c.name.as_str())
            .filter(|n| !n.eq_ignore_ascii_case(&ctx.ally_master))
            .collect::<Vec<_>>()
            .join(", ");
    }
    server_packets::pledge_show_member_list_send_all(
        clan,
        pledge_standing(world, clan.id),
        &ctx,
        &world.objects,
    )
}

pub(crate) fn pledge_standing(world: &World, clan_id: i32) -> server_packets::PledgeStanding {
    server_packets::PledgeStanding {
        castle_id: world.clans.get(&clan_id).map_or(0, |c| c.castle_id),
        hideout_id: hideout_of(world, clan_id),
        fort_id: crate::game_loop::siege::orc_fortress::fort_id_of_clan(world, clan_id),
        at_war: wars::clan_is_at_war(world, clan_id),
    }
}

use super::add_clan_member;
use super::clan_membership;
use super::membership::{refuse_after_dismissal, refuse_if_full};
use super::refuse_if_unauthorized;
use super::send_to_member;
use crate::game_loop::clans;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_sm_to_player as send_sm_with;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{player_and_fields, player_fields_and_rest};
use crate::game_loop::world::World;
use commons::network::PacketReader;
use commons::util::now_millis;
use data::model::Player;
use data::model::clan::{CL_JOIN_CLAN, CL_MANAGE_RANKS};
use db::DbCommand;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
use rustc_hash::FxHashMap;

use data::model::clan_entry::{
    APPLICATION_TYPE_OPEN, LOCK_TIME_TICKS, PledgeApplicantInfo, PledgeRecruitInfo,
    PledgeWaitingInfo,
};

/// Whether a re-registration lock (a player's or a clan's) still runs.
fn is_locked(world: &World, locks: &FxHashMap<i32, u64>, id: i32) -> bool {
    locks.get(&id).is_some_and(|&until| until > world.tick)
}

/// Java `getPlayerLockTime`/`getClanLockTime` — minutes remaining, for the
/// "try again in N minutes" message.
fn lock_minutes(world: &World, locks: &FxHashMap<i32, u64>, id: i32) -> i64 {
    let left = |&until: &u64| (until.saturating_sub(world.tick) / 600) as i64;
    locks.get(&id).map_or(0, left)
}

/// Tells `player` how many minutes the lock on `id` still runs.
fn send_lock_minutes(world: &World, player: i32, locks: &FxHashMap<i32, u64>, id: i32) {
    send_sm_with(
        world,
        player,
        sm_ids::YOU_MAY_APPLY_FOR_ENTRY_AFTER_S1_MIN_DUE_TO_CANCELLING_YOUR_APPLICATION,
        &[SmParam::Long(lock_minutes(world, locks, id))],
    );
}

/// Java `PledgeWaitingInfo`/`PledgeApplicantInfo.getPlayerName`/
/// `getPlayerLvl`/`getClassId`: while the player is in the world the name,
/// level and class are read from them, else the stored copy. `class_id` is
/// the stored class (0 for an application, which Java never fills in at
/// load or apply time).
///
/// J, fixed: Java refreshes the class only when the base class differs from
/// the cached one, so a Human Fighter-based player (base class 0) applying
/// with the cache at 0 always showed class 0. The port shows the current
/// class of any player in the world.
fn live_identity(
    world: &World,
    player_id: i32,
    name: &str,
    level: i32,
    class_id: i32,
) -> (String, i32, i32) {
    match world.objects.get_component::<Player>(&player_id) {
        Some(p) => (p.name.clone(), p.level, p.class_id),
        None => (name.to_string(), level, class_id),
    }
}

/// The logout write-back of Java's getter caches: `PledgeWaitingInfo` and
/// `PledgeApplicantInfo` refresh their stored name, level and class from the
/// online player, so once he logs out the rows keep the last-seen values
/// instead of the copy from registration. Memory only, as in Java.
pub(crate) fn on_logout(world: &mut World, player_id: i32) {
    let Some((name, level, class_id)) = world
        .objects
        .get_component::<Player>(&player_id)
        .map(|p| (p.name.clone(), p.level, p.class_id))
    else {
        return;
    };
    if let Some(w) = world.recruit_waiting.get_mut(&player_id) {
        w.name.clone_from(&name);
        w.level = level;
        w.class_id = class_id;
    }
    for applicants in world.recruit_applicants.values_mut() {
        if let Some(a) = applicants.get_mut(&player_id) {
            a.name.clone_from(&name);
            a.level = level;
            a.class_id = class_id;
        }
    }
}

/// `ClanEntryManager.addPlayerApplicationToClan`.
fn add_player_application(world: &mut World, clan_id: i32, info: PledgeApplicantInfo) -> bool {
    if is_locked(world, &world.recruit_player_lock, info.player_id) {
        return false;
    }
    let _ = world.db.send(DbCommand::UpsertPledgeApplicant {
        player_id: info.player_id,
        clan_id,
        karma: info.karma,
        message: info.message.clone(),
    });
    world
        .recruit_applicants
        .entry(clan_id)
        .or_default()
        .insert(info.player_id, info);
    true
}

/// `ClanEntryManager.removePlayerApplication` (no lock — cancelling an
/// application is always allowed, matching Java).
fn remove_player_application(world: &mut World, clan_id: i32, player_id: i32) -> bool {
    let _ = world
        .db
        .send(DbCommand::DeletePledgeApplicant { player_id, clan_id });
    world
        .recruit_applicants
        .get_mut(&clan_id)
        .is_some_and(|m| m.remove(&player_id).is_some())
}

/// Withdraw every application `player_id` still has open. J, fixed: Java
/// leaves the others standing when the player joins a clan, so a clan could
/// take them on an old application after they had left again.
pub(super) fn withdraw_applications(world: &mut World, player_id: i32) {
    let open: Vec<i32> = world
        .recruit_applicants
        .iter()
        .filter(|(_, applicants)| applicants.contains_key(&player_id))
        .map(|(&clan_id, _)| clan_id)
        .collect();
    for clan_id in open {
        remove_player_application(world, clan_id, player_id);
    }
}

/// `ClanEntryManager.getClanIdForPlayerApplication`.
fn clan_id_for_player_application(world: &World, player_id: i32) -> i32 {
    crate::game_loop::helpers::key_where(&world.recruit_applicants, |m| m.contains_key(&player_id))
        .unwrap_or(0)
}

/// `ClanEntryManager.addToWaitingList`.
fn add_to_waiting_list(world: &mut World, info: PledgeWaitingInfo) -> bool {
    if is_locked(world, &world.recruit_player_lock, info.player_id) {
        return false;
    }
    let _ = world.db.send(DbCommand::InsertPledgeWaiting {
        player_id: info.player_id,
        karma: info.karma,
    });
    world.recruit_waiting.insert(info.player_id, info);
    true
}

/// Who an entry of the recruiting board belongs to.
pub(crate) enum Listed {
    /// `_waitingList`.
    Player(i32),
    /// `_clanList`.
    Clan(i32),
}

/// `ClanEntryManager.removeFromWaitingList` and `removeFromClanList` — both
/// also arm the re-registration lock, unlike removing an application.
pub(crate) fn remove_entry(world: &mut World, who: Listed) -> bool {
    let (listed, locks, id, row) = match who {
        Listed::Player(player_id) => (
            world.recruit_waiting.remove(&player_id).is_some(),
            &mut world.recruit_player_lock,
            player_id,
            DbCommand::DeletePledgeWaiting { player_id },
        ),
        Listed::Clan(clan_id) => (
            world.recruit_clans.remove(&clan_id).is_some(),
            &mut world.recruit_clan_lock,
            clan_id,
            DbCommand::DeletePledgeRecruit { clan_id },
        ),
    };
    if listed {
        let _ = world.db.send(row);
        locks.insert(id, world.tick + LOCK_TIME_TICKS);
    }
    listed
}

/// `ClanEntryManager.addToClanList`, or `updateClanList` for a clan that is
/// `listed` already.
fn put_on_clan_list(
    world: &mut World,
    clan_id: i32,
    info: PledgeRecruitInfo,
    listed: bool,
) -> bool {
    if world.recruit_clans.contains_key(&clan_id) != listed
        || is_locked(world, &world.recruit_clan_lock, clan_id)
    {
        return false;
    }
    let row = info.clone();
    let _ = world.db.send(if listed {
        DbCommand::UpdatePledgeRecruit {
            clan_id,
            karma: row.karma,
            information: row.information,
            detailed_information: row.detailed_information,
            application_type: row.application_type,
            recruit_type: row.recruit_type,
        }
    } else {
        DbCommand::InsertPledgeRecruit {
            clan_id,
            karma: row.karma,
            information: row.information,
            detailed_information: row.detailed_information,
            application_type: row.application_type,
            recruit_type: row.recruit_type,
        }
    });
    world.recruit_clans.insert(clan_id, info);
    true
}

/// `ClanEntryManager.load`'s `pledge_recruit` half: an entry whose clan no
/// longer exists goes through `removeFromClanList`, so its row is deleted too
/// (the lock it also arms is moot for a clan that is gone).
pub(crate) fn load_recruit_clans(world: &mut World, rows: Vec<PledgeRecruitInfo>) {
    world.recruit_clans.clear();
    for r in rows {
        if world.clans.contains_key(&r.clan_id) {
            world.recruit_clans.insert(r.clan_id, r);
        } else {
            let _ = world
                .db
                .send(DbCommand::DeletePledgeRecruit { clan_id: r.clan_id });
        }
    }
}

/// `RequestPledgeRecruitBoardAccess` (ex 0xD5): the leader (or a
/// CL_MANAGE_RANKS holder) registers/updates/removes the clan's recruiting
/// listing. `apply_type`: 0 remove, 1 add, 2 update.
pub(crate) fn handle_request_pledge_recruit_board_access(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((player, fields, mut r)) =
        player_fields_and_rest::<(i32, i32, String, String, i32)>(world, client_id, ex_body)
    else {
        return;
    };
    let (apply_type, karma, information, detailed_information, application_type) = fields;
    let Some(recruit_type) = r.read_i32() else {
        return;
    };

    let Some((clan_id, privs)) = clans::clan_and_privs(world, player) else {
        return;
    };
    if clan_id == 0 {
        send_sm_with(
            world,
            player,
            sm_ids::ONLY_THE_CLAN_LEADER_OR_SOMEONE_WITH_RANK_MANAGEMENT_AUTHORITY_MAY_REGISTER_THE_CLAN,
            &[],
        );
        return;
    }
    if !world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.has_privilege(player, privs, CL_MANAGE_RANKS))
    {
        send_sm_with(
            world,
            player,
            sm_ids::ONLY_THE_CLAN_LEADER_OR_SOMEONE_WITH_RANK_MANAGEMENT_AUTHORITY_MAY_REGISTER_THE_CLAN,
            &[],
        );
        return;
    }
    let info = PledgeRecruitInfo {
        clan_id,
        karma,
        information,
        detailed_information,
        application_type,
        recruit_type,
    };
    match apply_type {
        0 => {
            remove_entry(world, Listed::Clan(clan_id));
        }
        1 | 2 => {
            if put_on_clan_list(world, clan_id, info, apply_type == 2) {
                send_sm_with(
                    world,
                    player,
                    sm_ids::ENTRY_APPLICATION_COMPLETE_USE_MY_APPLICATION_TO_CHECK_OR_CANCEL_YOUR_APPLICATION_APPLICATION_IS_AUTOMATICALLY_CANCELLED_AFTER_30_DAYS_IF_YOU_CANCEL_APPLICATION_YOU_CANNOT_APPLY_AGAIN_FOR_5_MIN,
                    &[],
                );
            } else {
                send_lock_minutes(world, player, &world.recruit_clan_lock, clan_id);
            }
        }
        _ => {}
    }
}

/// `RequestPledgeRecruitBoardDetail` (ex 0xD6): the full detail pane for one
/// recruiting clan.
pub(crate) fn handle_request_pledge_recruit_board_detail(
    world: &World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some(clan_id) = PacketReader::new(ex_body).read_i32() else {
        return;
    };
    let Some(info) = world.recruit_clans.get(&clan_id) else {
        return;
    };
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_recruit_board_detail(info),
    );
}

/// `RequestPledgeRecruitBoardSearch` (ex 0xD4): the recruit-board search,
/// with Java's real unsorted/sorted/by-name branches and 12-per-page paging.
pub(crate) fn handle_request_pledge_recruit_board_search(
    world: &World,
    client_id: u32,
    ex_body: &[u8],
) {
    let mut r = PacketReader::new(ex_body);
    let Some((clan_level, karma, search_type, query)) = r.read::<(i32, i32, i32, String)>() else {
        return;
    };
    // The application type is read, unused (Java: "Helios").
    let Some((sort, descending_raw, page, _application_type)) = r.read::<(i32, i32, i32, i32)>()
    else {
        return;
    };
    let descending = descending_raw == 2;

    let mut matches: Vec<&PledgeRecruitInfo> = if query.is_empty() {
        if karma < 0 && clan_level < 0 {
            world.recruit_clans.values().collect()
        } else {
            world
                .recruit_clans
                .values()
                .filter(|info| {
                    let level = world.clans.get(&info.clan_id).map(|c| c.level).unwrap_or(0);
                    let level_ok = clan_level < 0 || clan_level == level;
                    let karma_ok = karma < 0 || karma == info.karma;
                    level_ok && karma_ok
                })
                .collect()
        }
    } else {
        let q = query.to_lowercase();
        world
            .recruit_clans
            .values()
            .filter(|info| {
                let Some(c) = world.clans.get(&info.clan_id) else {
                    return false;
                };
                if search_type == 1 {
                    c.name.to_lowercase().contains(&q)
                } else {
                    c.leader_name().to_lowercase().contains(&q)
                }
            })
            .collect()
    };
    if query.is_empty() && !(karma < 0 && clan_level < 0) {
        let sort_by = sort.clamp(1, 4);
        matches.sort_by(|a, b| {
            let ord = match sort_by {
                1 => world
                    .clans
                    .get(&a.clan_id)
                    .map(|c| c.name.clone())
                    .cmp(&world.clans.get(&b.clan_id).map(|c| c.name.clone())),
                2 => world
                    .clans
                    .get(&a.clan_id)
                    .map(|c| c.leader_name().to_string())
                    .cmp(
                        &world
                            .clans
                            .get(&b.clan_id)
                            .map(|c| c.leader_name().to_string()),
                    ),
                3 => world
                    .clans
                    .get(&a.clan_id)
                    .map(|c| c.level)
                    .cmp(&world.clans.get(&b.clan_id).map(|c| c.level)),
                _ => a.karma.cmp(&b.karma),
            };
            if descending { ord.reverse() } else { ord }
        });
    }

    const PER_PAGE: usize = 12;
    let total = matches.len();
    let start = ((page.max(1) as usize) - 1) * PER_PAGE;
    let page_entries: Vec<_> = matches
        .into_iter()
        .skip(start)
        .take(PER_PAGE)
        .filter_map(|info| {
            let c = world.clans.get(&info.clan_id)?;
            Some((
                c.id,
                c.ally_id,
                c.crest_id,
                c.ally_crest_id,
                c.name.clone(),
                c.leader_name().to_string(),
                c.level,
                c.members.len() as i32,
                info.karma,
                info.information.clone(),
                info.application_type,
                info.recruit_type,
            ))
        })
        .collect();
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_recruit_board_search(page, total, &page_entries),
    );
}

/// `RequestPledgeWaitingApply` (ex 0xD7): a clanless player applies to a
/// specific clan.
pub(crate) fn handle_request_pledge_waiting_apply(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((player, (karma, clan_id, message))) =
        player_and_fields::<(i32, i32, String)>(world, client_id, ex_body)
    else {
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    if p.clan_id != 0 || !world.clans.contains_key(&clan_id) {
        return;
    }
    let info = PledgeApplicantInfo {
        player_id: player,
        name: p.name.clone(),
        level: p.level,
        class_id: 0,
        karma,
        clan_id,
        message,
    };
    if add_player_application(world, clan_id, info) {
        send_to_client(
            world,
            client_id,
            server_packets::ex_pledge_recruit_apply_info(4),
        ); // ClanEntryStatus::WAITING
        let leader_id = world.clans.get(&clan_id).map(|c| c.leader_id).unwrap_or(0);
        send_to_member(
            world,
            leader_id,
            server_packets::ex_pledge_waiting_list_alarm(),
        );
    } else {
        send_lock_minutes(world, player, &world.recruit_player_lock, player);
    }
}

/// `RequestPledgeWaitingApplied` (ex 0xD8): a clanless player checks their
/// own pending application.
pub(crate) fn handle_request_pledge_waiting_applied(world: &World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if clan_of_or_zero(world, player) != 0 {
        return;
    }
    let clan_id = clan_id_for_player_application(world, player);
    if clan_id == 0 {
        return;
    }
    let Some(app) = world
        .recruit_applicants
        .get(&clan_id)
        .and_then(|m| m.get(&player))
    else {
        return;
    };
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let recruit = world.recruit_clans.get(&clan_id);
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_waiting_list_applied(clan, recruit, &app.message),
    );
}

/// `RequestPledgeWaitingList` (ex 0xD9): the clan's applicant queue.
pub(crate) fn handle_request_pledge_waiting_list(world: &World, client_id: u32, ex_body: &[u8]) {
    let Some((player, clan_id)) = player_and_fields::<i32>(world, client_id, ex_body) else {
        return;
    };
    if clan_of_or_zero(world, player) != clan_id {
        return;
    }
    send_waiting_list(world, client_id, clan_id);
}

fn send_waiting_list(world: &World, client_id: u32, clan_id: i32) {
    let rows: Vec<_> = world
        .recruit_applicants
        .get(&clan_id)
        .map(|m| {
            m.values()
                .map(|a| {
                    let (name, level, class_id) =
                        live_identity(world, a.player_id, &a.name, a.level, a.class_id);
                    (a.player_id, name, class_id, level)
                })
                .collect()
        })
        .unwrap_or_default();
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_waiting_list(&rows),
    );
}

/// `RequestPledgeWaitingUser` (ex 0xDA): one applicant's detail, or the whole
/// queue when that player has no application (Java's own fallback).
pub(crate) fn handle_request_pledge_waiting_user(world: &World, client_id: u32, ex_body: &[u8]) {
    let Some((player, (clan_id, player_id))) =
        player_and_fields::<(i32, i32)>(world, client_id, ex_body)
    else {
        return;
    };
    if clan_of_or_zero(world, player) != clan_id {
        return;
    }
    match world
        .recruit_applicants
        .get(&clan_id)
        .and_then(|m| m.get(&player_id))
    {
        Some(app) => {
            send_to_client(
                world,
                client_id,
                server_packets::ex_pledge_waiting_user(app.player_id, &app.message),
            );
        }
        None => send_waiting_list(world, client_id, clan_id),
    }
}

/// `RequestPledgeWaitingUserAccept` (ex 0xDB): accept (join the applicant
/// through the shared `add_clan_member` path) or reject an application.
pub(crate) fn handle_request_pledge_waiting_user_accept(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((player, (accept, player_id, _clan_id_echo))) =
        player_and_fields::<(i32, i32, i32)>(world, client_id, ex_body)
    else {
        return;
    };
    let Some((clan_id, ..)) = clan_membership(world, player) else {
        return;
    };
    // J, fixed: Java lets any member accept or reject an application. The
    // port asks for the invite privilege, as `RequestJoinPledge` does.
    if refuse_if_unauthorized(world, player, CL_JOIN_CLAN) {
        return;
    }
    if accept != 1 {
        remove_player_application(world, clan_id, player_id);
        return;
    }
    // J, fixed: Java joins whichever player the packet names. The player's own
    // consent is the application they sent to this very clan, still pending.
    let applied = world
        .recruit_applicants
        .get(&clan_id)
        .is_some_and(|applicants| applicants.contains_key(&player_id));
    if !applied {
        return;
    }
    if client_for_player(world, player_id).is_none() {
        return;
    }
    let target_ok = world
        .objects
        .get_component::<Player>(&player_id)
        .is_some_and(|t| t.clan_id == 0 && t.clan_join_expiry_time < now_millis());
    if !target_ok {
        let expiry = world
            .objects
            .get_component::<Player>(&player_id)
            .map(|t| t.clan_join_expiry_time)
            .unwrap_or(0);
        if expiry > now_millis() {
            send_sm_with(
                world,
                player,
                sm_ids::C1_CANNOT_JOIN_THE_CLAN_BECAUSE_ONE_DAY_HAS_NOT_YET_PASSED_SINCE_THEY_LEFT_ANOTHER_CLAN,
                &[SmParam::Text(player_name_or_empty(world, player_id))],
            );
        }
        return;
    }
    // J, fixed: Java's accept skips the two clan-side join checks its own
    // `RequestPledgeSignInForOpenJoiningMethod` makes, so a clan could take
    // a member the day it dismissed one, or past its member cap. The
    // acceptor gets the same messages.
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if refuse_after_dismissal(world, player, clan) || refuse_if_full(world, player, clan, 0) {
        return;
    }
    add_clan_member(world, clan_id, player_id, 0);
}

/// `RequestPledgeDraftListSearch` (ex 0xDC): the leader's search of clanless
/// waiting players.
pub(crate) fn handle_request_pledge_draft_list_search(
    world: &World,
    client_id: u32,
    ex_body: &[u8],
) {
    let mut r = PacketReader::new(ex_body);
    // The class is read but unused: the role filter is unhandled in Java too.
    let Some((level_min, level_max, _class_id, query)) = r.read::<(i32, i32, i32, String)>() else {
        return;
    };
    let Some((sort, descending_raw)) = r.read::<(i32, i32)>() else {
        return;
    };
    // Java clamps both bounds to 0..=107 as it reads them.
    let (level_min, level_max) = (level_min.clamp(0, 107), level_max.clamp(0, 107));
    let descending = descending_raw == 2;

    // `(player_id, name, karma, class_id, level)`, the name, level and class
    // read live for a player in the world (the filter and the sort use them
    // too, as Java's getters do).
    let all = world.recruit_waiting.values().map(|p| {
        let (name, level, class_id) =
            live_identity(world, p.player_id, &p.name, p.level, p.class_id);
        (p.player_id, name, p.karma, class_id, level)
    });
    let mut out: Vec<(i32, String, i32, i32, i32)> = if query.is_empty() {
        all.filter(|r| r.4 >= level_min && r.4 <= level_max)
            .collect()
    } else {
        let q = query.to_lowercase();
        all.filter(|r| r.1.to_lowercase().contains(&q)).collect()
    };
    if query.is_empty() {
        let sort_by = sort.clamp(1, 4);
        out.sort_by(|a, b| {
            let ord = match sort_by {
                1 => a.1.cmp(&b.1),
                2 => a.2.cmp(&b.2),
                3 => a.4.cmp(&b.4),
                _ => a.3.cmp(&b.3),
            };
            if descending { ord.reverse() } else { ord }
        });
    }
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_draft_list_search(&out),
    );
}

/// `RequestPledgeDraftListApply` (ex 0xDD): a clanless player adds/removes
/// themselves from the global waiting list. `apply_type`: 0 remove, 1 add.
pub(crate) fn handle_request_pledge_draft_list_apply(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((player, (apply_type, karma))) =
        player_and_fields::<(i32, i32)>(world, client_id, ex_body)
    else {
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    // J, fixed: Java refuses anyone but a clan leader, so no clanless player
    // could ever join the waiting list it exists for. The port takes the
    // clanless and refuses clan members with Java's message.
    if p.clan_id != 0 {
        send_sm_with(
            world,
            player,
            sm_ids::ONLY_THE_CLAN_LEADER_OR_SOMEONE_WITH_RANK_MANAGEMENT_AUTHORITY_MAY_REGISTER_THE_CLAN,
            &[],
        );
        return;
    }
    match apply_type {
        0 => {
            if remove_entry(world, Listed::Player(player)) {
                send_sm_with(
                    world,
                    player,
                    sm_ids::ENTRY_APPLICATION_CANCELLED_YOU_MAY_APPLY_TO_A_NEW_CLAN_AFTER_5_MIN,
                    &[],
                );
            }
        }
        1 => {
            let info = PledgeWaitingInfo {
                player_id: player,
                level: p.level,
                karma,
                class_id: p.class_id,
                name: p.name.clone(),
            };
            if add_to_waiting_list(world, info) {
                send_sm_with(
                    world,
                    player,
                    sm_ids::ENTERED_INTO_WAITING_LIST_NAME_IS_AUTOMATICALLY_DELETED_AFTER_30_DAYS_IF_DELETE_FROM_WAITING_LIST_IS_USED_YOU_CANNOT_ENTER_NAMES_INTO_THE_WAITING_LIST_FOR_5_MIN,
                    &[],
                );
            } else {
                send_lock_minutes(world, player, &world.recruit_player_lock, player);
            }
        }
        _ => {}
    }
}

/// `RequestPledgeSignInForOpenJoiningMethod` (ex 0x111): instant self-join
/// into a clan whose recruitment listing is `application_type` open (no
/// leader approval needed).
pub(crate) fn handle_request_pledge_sign_in_for_open_joining_method(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((player, clan_id)) = player_and_fields::<i32>(world, client_id, ex_body) else {
        return;
    };
    let Some(recruit) = world.recruit_clans.get(&clan_id) else {
        return;
    };
    // J, fixed: Java joins the player whatever the listing's joining method,
    // so this packet skipped the leader's approval on an "apply" listing.
    // Only an open listing (`application_type` 1) takes a self-join.
    if recruit.application_type != APPLICATION_TYPE_OPEN {
        return;
    }
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    if p.clan_id != 0 {
        return;
    }
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if refuse_after_dismissal(world, player, clan) {
        return;
    }
    if p.clan_join_expiry_time > now_millis() {
        send_sm_with(
            world,
            player,
            sm_ids::C1_CANNOT_JOIN_THE_CLAN_BECAUSE_ONE_DAY_HAS_NOT_YET_PASSED_SINCE_THEY_LEFT_ANOTHER_CLAN,
            &[SmParam::Text(p.name.clone())],
        );
        return;
    }
    if refuse_if_full(world, player, clan, 0) {
        return;
    }
    add_clan_member(world, clan_id, player, 0);
}

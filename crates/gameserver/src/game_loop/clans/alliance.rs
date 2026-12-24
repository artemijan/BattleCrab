use super::at_war_between;
use super::broadcast_to_clan;
use super::by_name;
use super::clan_leader_of;
use super::in_siege_zone;
use super::online_members;
use super::refuse_if_busy;
use super::refuse_if_clanless;
use crate::db::DbCommand;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers;

use crate::game_loop::helpers::send_sm_bare_to_client as send_sm;
use crate::game_loop::helpers::send_sm_to_player as send_sm_with;

use crate::model::Player;
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;
use commons::network::PacketReader;
use commons::util::now_millis;

use crate::model::clan::{
    ALLY_PENALTY_TYPE_CLAN_DISMISSED, ALLY_PENALTY_TYPE_CLAN_LEAVED,
    ALLY_PENALTY_TYPE_DISMISS_CLAN, ALLY_PENALTY_TYPE_DISSOLVE_ALLY,
};

/// The alliance penalty window for one `ally_penalty_type`, in millis.
///
/// Java sets these at four separate sites, each with its own key, and the
/// penalty *type* it stamps alongside identifies which:
///
/// | type | key |
/// |---|---|
/// | `CLAN_LEAVED` | `DaysBeforeJoinAllyWhenLeaved` (`AllyLeave`) |
/// | `CLAN_DISMISSED` | `DaysBeforeJoinAllyWhenDismissed` (`AllyDismiss`) |
/// | `DISMISS_CLAN` | `DaysBeforeAcceptNewClanWhenDismissed` (`AllyDismiss`, the leader clan) |
/// | `DISSOLVE_ALLY` | `DaysBeforeCreateNewAllyWhenDissolved` (`Clan.dissolveAlly`) |
///
/// All four ship as **1** here, which is exactly why a single shared constant
/// went unnoticed.
pub(crate) fn ally_penalty_ms(world: &World, penalty_type: i32) -> i64 {
    let c = &world.cfg.character;
    let days = match penalty_type {
        ALLY_PENALTY_TYPE_CLAN_LEAVED => c.alt_ally_join_days_when_leaved,
        ALLY_PENALTY_TYPE_CLAN_DISMISSED => c.alt_ally_join_days_when_dismissed,
        ALLY_PENALTY_TYPE_DISMISS_CLAN => c.alt_accept_clan_days_when_dismissed,
        ALLY_PENALTY_TYPE_DISSOLVE_ALLY => c.alt_create_ally_days_when_dissolved,
        _ => 0,
    };
    i64::from(days) * crate::game_loop::time::MILLIS_PER_DAY
}

/// Persist a clan's ally membership + penalty stamps (the ally half of
/// `Clan.updateClanInDB`).
fn store_clan_ally(world: &World, clan_id: i32) {
    let Some(c) = world.clans.get(&clan_id) else {
        return;
    };
    let _ = world.db.send(DbCommand::UpdateClanAlly {
        clan_id,
        ally_id: c.ally_id,
        ally_name: c.ally_name.clone(),
        penalty_expiry: c.ally_penalty_expiry_time,
        penalty_type: c.ally_penalty_type,
    });
}

/// Sync every online member's denormalized `Player.ally_id` with the clan and
/// re-broadcast their UserInfo/CharInfo (the ally id rides both).
fn refresh_ally_on_members(world: &mut World, clan_id: i32) {
    let (ally_id, ally_crest_id) = world
        .clans
        .get(&clan_id)
        .map(|c| (c.ally_id, c.ally_crest_id))
        .unwrap_or((0, 0));
    for oid in online_members(world, clan_id) {
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.ally_id = ally_id;
            p.ally_crest_id = ally_crest_id;
        }
        crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    }
}

/// The clans of one alliance (Java `ClanTable.getClanAllies`).
pub(crate) fn ally_clan_ids(world: &World, ally_id: i32) -> Vec<i32> {
    if ally_id == 0 {
        return Vec::new();
    }
    world
        .clans
        .values()
        .filter(|c| c.ally_id == ally_id)
        .map(|c| c.id)
        .collect()
}

/// `Clan.broadcastToOnlineAllyMembers`.
fn broadcast_to_ally(world: &World, ally_id: i32, pkt: &[u8]) {
    for clan_id in ally_clan_ids(world, ally_id) {
        broadcast_to_clan(world, clan_id, pkt);
    }
}

/// `VillageMaster.onBypassFeedback`'s `create_ally` branch → `Clan.createAlly`:
/// the guard chain, then the clan becomes its own alliance's leader.
pub(crate) fn handle_create_ally(world: &mut World, client_id: u32, player_oid: i32, args: &str) {
    let name = args.trim();
    let Some(clan_id) = clan_leader_of(world, player_oid) else {
        send_sm(
            world,
            client_id,
            sm_ids::ONLY_CLAN_LEADERS_MAY_CREATE_ALLIANCES,
        );
        return;
    };
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if clan.ally_id != 0 {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_ALREADY_BELONG_TO_ANOTHER_ALLIANCE,
        );
        return;
    }
    if clan.level < 5 {
        send_sm(
            world,
            client_id,
            sm_ids::TO_CREATE_AN_ALLIANCE_YOUR_CLAN_MUST_BE_LEVEL_5_OR_HIGHER,
        );
        return;
    }
    if clan.ally_penalty_expiry_time > now_millis()
        && clan.ally_penalty_type == ALLY_PENALTY_TYPE_DISSOLVE_ALLY
    {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_CANNOT_CREATE_A_NEW_ALLIANCE_WITHIN_1_DAY_OF_DISSOLUTION,
        );
        return;
    }
    if clan.dissolving_expiry_time > now_millis() {
        send_sm(
            world,
            client_id,
            sm_ids::AS_YOU_ARE_CURRENTLY_SCHEDULE_FOR_CLAN_DISSOLUTION_NO_ALLIANCE_CAN_BE_CREATED,
        );
        return;
    }
    // `StringUtil.isAlphaNumeric`: letters and digits of any script
    // (`Character.isLetterOrDigit`), not only ASCII; the lengths below are
    // Java's `String.length()`, in UTF-16 units.
    let name_length = name.encode_utf16().count();
    if name.is_empty() || !name.chars().all(char::is_alphanumeric) {
        send_sm(
            world,
            client_id,
            sm_ids::INCORRECT_ALLIANCE_NAME_PLEASE_TRY_AGAIN,
        );
        return;
    }
    if !(2..=16).contains(&name_length) {
        send_sm(
            world,
            client_id,
            sm_ids::INCORRECT_LENGTH_FOR_AN_ALLIANCE_NAME,
        );
        return;
    }
    if world
        .clans
        .values()
        .any(|c| c.ally_name.eq_ignore_ascii_case(name))
    {
        send_sm(world, client_id, sm_ids::THAT_ALLIANCE_NAME_ALREADY_EXISTS);
        return;
    }

    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.ally_id = clan_id;
        c.ally_name = name.to_string();
        c.ally_penalty_expiry_time = 0;
        c.ally_penalty_type = 0;
    }
    store_clan_ally(world, clan_id);
    refresh_ally_on_members(world, clan_id);
    // Java notes it does not know the right message id here and sends a plain
    // text line instead; ported as written.
    send_sm_with(
        world,
        player_oid,
        sm_ids::S1_2,
        &[SmParam::Text(format!("Alliance {name} has been created."))],
    );
}

/// `Clan.dissolveAlly` (the `dissolve_ally` bypass and `RequestDismissAlly`).
pub(crate) fn handle_dissolve_ally(world: &mut World, client_id: u32, player_oid: i32) {
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return;
    };
    let clan_id = p.clan_id;
    let is_leader = p.clan_leader;
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let ally_id = clan.ally_id;
    if ally_id == 0 {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_ARE_NOT_CURRENTLY_ALLIED_WITH_ANY_CLANS,
        );
        return;
    }
    if !is_leader || clan_id != ally_id {
        send_sm(
            world,
            client_id,
            sm_ids::THIS_FEATURE_IS_ONLY_AVAILABLE_TO_ALLIANCE_LEADERS,
        );
        return;
    }
    if in_siege_zone(world, player_oid) {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_CANNOT_DISSOLVE_AN_ALLIANCE_WHILE_AN_AFFILIATED_CLAN_IS_PARTICIPATING_IN_A_SIEGE_BATTLE,
        );
        return;
    }

    let dissolved =
        crate::network::enter_world::system_message(sm_ids::THE_ALLIANCE_HAS_BEEN_DISSOLVED);
    broadcast_to_ally(world, ally_id, &dissolved);

    // `changeAllyCrest(0, false)`: the crest goes from the table and from
    // every clan of the alliance. Java runs it after `setAllyId(0)`, so its
    // `WHERE ally_id = ?` and `getClanAllies` see ally 0 and the former
    // members keep the dead crest id in memory; the port clears it on all of
    // them (J, fixed).
    let old_crest = clan.ally_crest_id;
    if old_crest != 0 {
        super::crests::remove_crest(world, old_crest);
    }
    let _ = world.db.send(DbCommand::UpdateAllyCrestForAlliance {
        ally_id,
        ally_crest_id: 0,
    });
    for cid in ally_clan_ids(world, ally_id) {
        if cid == clan_id {
            continue;
        }
        if let Some(c) = world.clans.get_mut(&cid) {
            c.ally_id = 0;
            c.ally_name.clear();
            c.ally_crest_id = 0;
            c.ally_penalty_expiry_time = 0;
            c.ally_penalty_type = 0;
        }
        store_clan_ally(world, cid);
        refresh_ally_on_members(world, cid);
    }
    leave_alliance(
        world,
        clan_id,
        now_millis(),
        ALLY_PENALTY_TYPE_DISSOLVE_ALLY,
    );
}

/// Drop a clan out of its alliance under a re-join penalty — Java
/// `setAllyId(0)` + `setAllyName(null)` + `changeAllyCrest(0, …)` +
/// `setAllyPenaltyExpiryTime`, followed by the persist and the member refresh
/// that every one of these paths does.
///
/// `at` is passed in rather than read here because the expel path stamps the
/// *expelling* and the *expelled* clan with one timestamp; re-reading the clock
/// would drift them apart.
///
/// The crest half is `changeAllyCrest(0, true)` (leave/expel: this clan's
/// row only, the shared crest stays in the table); the dissolve path drops
/// the crest itself before calling this.
///
/// Not used by the loop in `handle_dissolve_ally` that frees the *other*
/// member clans: those carry no penalty.
fn leave_alliance(world: &mut World, clan_id: i32, at: i64, penalty_type: i32) {
    let penalty_ms = ally_penalty_ms(world, penalty_type);
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.ally_id = 0;
        c.ally_name.clear();
        c.ally_crest_id = 0;
        c.ally_penalty_expiry_time = at + penalty_ms;
        c.ally_penalty_type = penalty_type;
    }
    store_clan_ally(world, clan_id);
    let _ = world.db.send(DbCommand::UpdateClanAllyCrestSelf {
        clan_id,
        ally_crest_id: 0,
    });
    refresh_ally_on_members(world, clan_id);
}

/// Java `Clan.checkAllyJoinCondition` — the invite guard chain (each reject's
/// message goes to the inviting alliance leader).
fn check_ally_join_condition(world: &World, requestor_oid: i32, target_oid: i32) -> bool {
    let Some(rp) = world.objects.get_component::<Player>(&requestor_oid) else {
        return false;
    };
    let leader_clan_id = rp.clan_id;
    let Some(leader_clan) = world.clans.get(&leader_clan_id) else {
        return false;
    };
    if leader_clan.ally_id == 0 || !rp.clan_leader || leader_clan_id != leader_clan.ally_id {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::THIS_FEATURE_IS_ONLY_AVAILABLE_TO_ALLIANCE_LEADERS,
            &[],
        );
        return false;
    }
    let now = now_millis();
    if leader_clan.ally_penalty_expiry_time > now
        && leader_clan.ally_penalty_type == ALLY_PENALTY_TYPE_DISMISS_CLAN
    {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::YOU_MAY_NOT_ACCEPT_ANY_CLAN_WITHIN_A_DAY_AFTER_EXPELLING_ANOTHER_CLAN,
            &[],
        );
        return false;
    }
    let Some(tp) = world.objects.get_component::<Player>(&target_oid) else {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::YOU_HAVE_INVITED_THE_WRONG_TARGET,
            &[],
        );
        return false;
    };
    if requestor_oid == target_oid {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::YOU_CANNOT_ASK_YOURSELF_TO_APPLY_TO_A_CLAN,
            &[],
        );
        return false;
    }
    if tp.clan_id == 0 {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER,
            &[],
        );
        return false;
    }
    if !tp.clan_leader {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::S1_IS_NOT_A_CLAN_LEADER,
            &[SmParam::Text(tp.name.clone())],
        );
        return false;
    }
    let Some(target_clan) = world.clans.get(&tp.clan_id) else {
        return false;
    };
    if target_clan.ally_id != 0 {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::S1_CLAN_IS_ALREADY_A_MEMBER_OF_S2_ALLIANCE,
            &[
                SmParam::Text(target_clan.name.clone()),
                SmParam::Text(target_clan.ally_name.clone()),
            ],
        );
        return false;
    }
    if target_clan.ally_penalty_expiry_time > now {
        if target_clan.ally_penalty_type == ALLY_PENALTY_TYPE_CLAN_LEAVED {
            send_sm_with(
                world,
                requestor_oid,
                sm_ids::S1_CLAN_CANNOT_JOIN_THE_ALLIANCE_BECAUSE_ONE_DAY_HAS_NOT_YET_PASSED_SINCE_THEY_LEFT_ANOTHER_ALLIANCE,
                &[
                    SmParam::Text(target_clan.name.clone()),
                    SmParam::Text(target_clan.ally_name.clone()),
                ],
            );
            return false;
        }
        if target_clan.ally_penalty_type == ALLY_PENALTY_TYPE_CLAN_DISMISSED {
            send_sm_with(
                world,
                requestor_oid,
                sm_ids::A_CLAN_THAT_HAS_WITHDRAWN_OR_BEEN_EXPELLED_CANNOT_ENTER_INTO_AN_ALLIANCE_WITHIN_ONE_DAY_OF_WITHDRAWAL_OR_EXPULSION,
                &[],
            );
            return false;
        }
    }
    // Both standing in a siege zone.
    let both_in_siege = [requestor_oid, target_oid].iter().all(|&oid| {
        world
            .objects
            .get_component::<crate::model::components::space::Position>(&oid)
            .is_some_and(|pos| {
                world
                    .data
                    .zone_data
                    .siege_residences_at(pos.x, pos.y, pos.z)
                    .next()
                    .is_some()
            })
    });
    if both_in_siege {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::THE_OPPOSING_CLAN_IS_PARTICIPATING_IN_A_SIEGE_BATTLE,
            &[],
        );
        return false;
    }
    if at_war_between(world, leader_clan_id, tp.clan_id) {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::YOU_MAY_NOT_ALLY_WITH_A_CLAN_YOU_ARE_CURRENTLY_AT_WAR_WITH_THAT_WOULD_BE_DIABOLICAL_AND_TREACHEROUS,
            &[],
        );
        return false;
    }
    if ally_clan_ids(world, leader_clan.ally_id).len()
        >= world.cfg.character.max_num_of_clans_in_ally
    {
        send_sm_with(
            world,
            requestor_oid,
            sm_ids::YOU_HAVE_EXCEEDED_THE_LIMIT,
            &[],
        );
        return false;
    }
    true
}

/// `RequestJoinAlly` (0x8C): the alliance leader invites another clan's leader.
pub(crate) fn handle_request_join_ally(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(target_oid) = PacketReader::new(body).read_i32() else {
        return;
    };
    // `World.getPlayer(_objectId)`: any in-world player, an offline shop
    // included — it gets an invite no one can answer, as in Java.
    if !world
        .objects
        .has_component::<crate::model::Player>(&target_oid)
    {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_HAVE_INVITED_THE_WRONG_TARGET,
            &[],
        );
        return;
    }
    let clan_id = clan_of_or_zero(world, player);
    if refuse_if_clanless(world, player, clan_id) {
        return;
    }
    if !check_ally_join_condition(world, player, target_oid) {
        return;
    }
    if refuse_if_busy(world, player, target_oid) {
        return;
    }
    let ally_id = world.clans.get(&clan_id).map(|c| c.ally_id).unwrap_or(0);
    let ally_name = world
        .clans
        .get(&clan_id)
        .map(|c| c.ally_name.clone())
        .unwrap_or_default();
    crate::game_loop::party::install_request(
        world,
        player,
        target_oid,
        crate::model::components::social::RequestKind::AllyInvite { ally_id },
        crate::game_loop::party::REQUEST_TIMEOUT_TICKS,
    );
    send_sm_with(
        world,
        target_oid,
        sm_ids::S1_LEADER_S2_HAS_REQUESTED_AN_ALLIANCE,
        &[
            SmParam::Text(ally_name.clone()),
            SmParam::Text(helpers::player_name_or_empty(world, player)),
        ],
    );
    let ally_name = world
        .clans
        .get(&clan_id)
        .map(|c| c.ally_name.clone())
        .unwrap_or_default();
    helpers::send_to_player(
        world,
        target_oid,
        server_packets::ask_join_ally(
            player,
            &helpers::player_name_or_empty(world, player),
            &ally_name,
        ),
    );
}

/// `RequestAnswerJoinAlly` (0x8D): the invited clan leader answered.
pub(crate) fn handle_request_answer_join_ally(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let answer = PacketReader::new(body).read_i32().unwrap_or(0);
    let Some(req) = world
        .objects
        .get_component::<crate::model::components::social::PendingRequest>(&player)
        .copied()
    else {
        return;
    };
    let crate::model::components::social::RequestKind::AllyInvite { ally_id } = req.kind else {
        return;
    };
    if !req.answerer {
        return;
    }
    crate::game_loop::party::clear_linked_request(world, player);
    let requestor = req.other;

    if answer == 0 {
        send_sm_with(
            world,
            player,
            sm_ids::NO_RESPONSE_YOUR_ENTRANCE_TO_THE_ALLIANCE_HAS_BEEN_CANCELLED,
            &[],
        );
        send_sm_with(
            world,
            requestor,
            sm_ids::NO_RESPONSE_INVITATION_TO_JOIN_AN_ALLIANCE_HAS_BEEN_CANCELLED,
            &[],
        );
        return;
    }
    // Re-check (the requestor must still lead the same alliance).
    if world
        .objects
        .get_component::<Player>(&requestor)
        .map(|p| p.clan_id)
        != Some(ally_id)
    {
        return;
    }
    if !check_ally_join_condition(world, requestor, player) {
        return;
    }
    let ally_name = world
        .clans
        .get(&ally_id)
        .map(|c| c.ally_name.clone())
        .unwrap_or_default();
    let target_clan_id = clan_of_or_zero(world, player);
    let leader_crest = world
        .clans
        .get(&ally_id)
        .map(|c| c.ally_crest_id)
        .unwrap_or(0);
    if let Some(c) = world.clans.get_mut(&target_clan_id) {
        c.ally_id = ally_id;
        c.ally_name = ally_name;
        c.ally_penalty_expiry_time = 0;
        c.ally_penalty_type = 0;
        c.ally_crest_id = leader_crest; // `changeAllyCrest(leaderCrest, true)`
    }
    store_clan_ally(world, target_clan_id);
    let _ = world.db.send(DbCommand::UpdateClanAllyCrestSelf {
        clan_id: target_clan_id,
        ally_crest_id: leader_crest,
    });
    refresh_ally_on_members(world, target_clan_id);
    // Java sends "That person has been successfully added to your Friend
    // List" here ("TODO: Need correct message id"); the alliance's own line
    // is SM 510 (J, fixed).
    send_sm_with(
        world,
        requestor,
        sm_ids::YOU_HAVE_INVITED_SOMEONE_TO_YOUR_ALLIANCE,
        &[],
    );
    send_sm_with(world, player, sm_ids::YOU_HAVE_ACCEPTED_THE_ALLIANCE, &[]);
}

/// `AllyLeave` (0x8E): a member clan's leader withdraws their clan.
pub(crate) fn handle_ally_leave(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    let clan_id = p.clan_id;
    if refuse_if_clanless(world, player, clan_id) {
        return;
    }
    if !p.clan_leader {
        send_sm_with(
            world,
            player,
            sm_ids::ONLY_THE_CLAN_LEADER_MAY_APPLY_FOR_WITHDRAWAL_FROM_THE_ALLIANCE,
            &[],
        );
        return;
    }
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if clan.ally_id == 0 {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_ARE_NOT_CURRENTLY_ALLIED_WITH_ANY_CLANS,
            &[],
        );
        return;
    }
    if clan.id == clan.ally_id {
        send_sm_with(world, player, sm_ids::ALLIANCE_LEADERS_CANNOT_WITHDRAW, &[]);
        return;
    }
    leave_alliance(world, clan_id, now_millis(), ALLY_PENALTY_TYPE_CLAN_LEAVED);
    send_sm_with(
        world,
        player,
        sm_ids::YOU_HAVE_WITHDRAWN_FROM_THE_ALLIANCE,
        &[],
    );
}

/// `AllyDismiss` (0x8F): the alliance leader expels a member clan by name.
pub(crate) fn handle_ally_dismiss(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(name) = PacketReader::new(body).read_string() else {
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    let clan_id = p.clan_id;
    let is_leader = p.clan_leader;
    if refuse_if_clanless(world, player, clan_id) {
        return;
    }
    let Some(leader_clan) = world.clans.get(&clan_id) else {
        return;
    };
    let ally_id = leader_clan.ally_id;
    if ally_id == 0 {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_ARE_NOT_CURRENTLY_ALLIED_WITH_ANY_CLANS,
            &[],
        );
        return;
    }
    if !is_leader || clan_id != ally_id {
        send_sm_with(
            world,
            player,
            sm_ids::THIS_FEATURE_IS_ONLY_AVAILABLE_TO_ALLIANCE_LEADERS,
            &[],
        );
        return;
    }
    let Some(target) = by_name(world, &name) else {
        send_sm_with(world, player, sm_ids::THAT_CLAN_DOES_NOT_EXIST, &[]);
        return;
    };
    let target_id = target.id;
    if target_id == clan_id {
        send_sm_with(world, player, sm_ids::ALLIANCE_LEADERS_CANNOT_WITHDRAW, &[]);
        return;
    }
    if target.ally_id != ally_id {
        send_sm_with(world, player, sm_ids::DIFFERENT_ALLIANCE, &[]);
        return;
    }

    let now = now_millis();
    let dismisser_penalty = ally_penalty_ms(world, ALLY_PENALTY_TYPE_DISMISS_CLAN);
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.ally_penalty_expiry_time = now + dismisser_penalty;
        c.ally_penalty_type = ALLY_PENALTY_TYPE_DISMISS_CLAN;
    }
    store_clan_ally(world, clan_id);
    leave_alliance(world, target_id, now, ALLY_PENALTY_TYPE_CLAN_DISMISSED);
    send_sm_with(
        world,
        player,
        sm_ids::YOU_HAVE_SUCCEEDED_IN_EXPELLING_THE_CLAN,
        &[],
    );
}

/// `RequestDismissAlly` (0x90): the alliance leader dissolves the whole ally.
pub(crate) fn handle_request_dismiss_ally(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let is_leader = world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.clan_leader);
    if !is_leader {
        send_sm_with(
            world,
            player,
            sm_ids::THIS_FEATURE_IS_ONLY_AVAILABLE_TO_ALLIANCE_LEADERS,
            &[],
        );
        return;
    }
    handle_dissolve_ally(world, client_id, player);
}

/// `RequestAllyInfo` (0x2E): the ally window (`AllianceInfo`) + the SM cascade.
pub(crate) fn handle_request_ally_info(world: &World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    let ally_id = world.clans.get(&p.clan_id).map(|c| c.ally_id).unwrap_or(0);
    if ally_id == 0 {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_ARE_NOT_CURRENTLY_ALLIED_WITH_ANY_CLANS,
            &[],
        );
        return;
    }
    let clans = ally_clan_ids(world, ally_id);
    let rows: Vec<(String, i32, String, i32, i32)> = clans
        .iter()
        .filter_map(|&cid| {
            let c = world.clans.get(&cid)?;
            let online = online_members(world, cid).len() as i32;
            Some((
                c.name.clone(),
                c.level,
                c.leader_name().to_string(),
                c.members.len() as i32,
                online,
            ))
        })
        .collect();
    let total: i32 = rows.iter().map(|r| r.3).sum();
    let online: i32 = rows.iter().map(|r| r.4).sum();
    let (ally_name, leader_clan_name, leader_player_name) = world
        .clans
        .get(&ally_id)
        .map(|c| {
            (
                c.ally_name.clone(),
                c.name.clone(),
                c.leader_name().to_string(),
            )
        })
        .unwrap_or_default();
    helpers::send_to_client(
        world,
        client_id,
        server_packets::alliance_info(
            &ally_name,
            total,
            online,
            &leader_clan_name,
            &leader_player_name,
            &rows,
        ),
    );
    send_sm(world, client_id, sm_ids::ALLIANCE_INFORMATION);
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::ALLIANCE_NAME_S1,
        &[SmParam::Text(ally_name)],
    );
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::ALLIANCE_LEADER_S2_OF_S1,
        &[
            SmParam::Text(leader_clan_name),
            SmParam::Text(leader_player_name),
        ],
    );
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::CONNECTION_S1_TOTAL_S2,
        &[SmParam::Int(online), SmParam::Int(total)],
    );
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::AFFILIATED_CLANS_TOTAL_S1_CLAN_S,
        &[SmParam::Int(rows.len() as i32)],
    );
    // Java sends "Clan Information" once, then a `EMPTY_4` rule between
    // clans (its loop sends the message built at the end of the previous
    // pass), and closes with `EMPTY_5`.
    for (i, (name, level, leader, c_total, c_online)) in rows.iter().enumerate() {
        send_sm(
            world,
            client_id,
            if i == 0 {
                sm_ids::CLAN_INFORMATION
            } else {
                sm_ids::EMPTY_4
            },
        );
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::CLAN_NAME_S1,
            &[SmParam::Text(name.clone())],
        );
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::CLAN_LEADER_S1,
            &[SmParam::Text(leader.clone())],
        );
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::CLAN_LEVEL_S1,
            &[SmParam::Int(*level)],
        );
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::CONNECTION_S1_TOTAL_S2,
            &[SmParam::Int(*c_online), SmParam::Int(*c_total)],
        );
    }
    send_sm(world, client_id, sm_ids::EMPTY_5);
}

// --- G18 slice 6: sub-pledges & academy ------------------------------------

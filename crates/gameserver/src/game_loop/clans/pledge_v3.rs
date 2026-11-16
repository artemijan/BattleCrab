//! Essence's clan exp and Pledge V3 window (Java `Clan._exp`/`addExp`/
//! `setExp`, `ClanTable.getClanRank`/`updateClanRanks`, and the `pledgeV3`
//! packets).
//!
//! A clan levels by exp (`ClanLevelData`), each point credited to the member
//! who brought it. Every 20 minutes the clans are ranked by level, then
//! reputation. The window shows the exp, the rank and the clan announcement,
//! and keeps an enemy list: the wars the clan declared, and the mutual ones.

use super::wars::{self, war_between};
use super::{
    add_clan_reputation, broadcast_to_clan, by_name, clan_membership, online_members,
    set_clan_level,
};
use crate::game_loop::helpers::send_sm_to_player as send_sm_with;
use crate::game_loop::helpers::{send_to_client, send_to_player};
use crate::model::clan::{CL_PLEDGE_WAR, ClanWarState};
use crate::network::server_packets::{self, PledgeEnemyRow, SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;
use commons::network::PacketReader;
use commons::util::now_millis;

/// `ClanTable.updateClanRanks`'s period, and its first run after boot.
const RANK_UPDATE_PERIOD_MS: u64 = 1_200_000;
const RANK_UPDATE_DELAY_MS: u64 = 1_000;

/// `Clan.MAX_NOTICE_LENGTH`.
const MAX_NOTICE_LENGTH: usize = 8192;

/// `ClanVariables.CONTRIBUTION`/`CONTRIBUTION_WEEKLY`, suffixed with the
/// member's object id.
pub(crate) const CONTRIBUTION: &str = "CONTRIBUTION_";
pub(crate) const CONTRIBUTION_WEEKLY: &str = "CONTRIBUTION_WEEKLY_";

/// `ClanTable.getClanRank`: 0 below level 3, else one plus every other clan
/// of a higher level, or of the same level and no less reputation.
pub(crate) fn clan_rank(world: &World, clan_id: i32) -> i32 {
    let Some(clan) = world.clans.get(&clan_id) else {
        return 0;
    };
    if clan.level < 3 {
        return 0;
    }
    let above = world
        .clans
        .values()
        .filter(|c| {
            c.id != clan_id
                && (clan.level < c.level
                    || (clan.level == c.level && clan.reputation_score <= c.reputation_score))
        })
        .count();
    1 + above as i32
}

/// Arm `ClanTable`'s rank task: a second after boot, then every 20 minutes.
pub(crate) fn schedule_rank_update(world: &mut World) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(RANK_UPDATE_DELAY_MS),
        ScheduledTask::UpdateClanRanks,
    );
}

/// `ClanTable.updateClanRanks`, and the next run.
pub(crate) fn update_clan_ranks(world: &mut World) {
    let ids: Vec<i32> = world.clans.keys().copied().collect();
    for clan_id in ids {
        let rank = clan_rank(world, clan_id);
        if let Some(clan) = world.clans.get_mut(&clan_id) {
            clan.rank = rank;
        }
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(RANK_UPDATE_PERIOD_MS),
        ScheduledTask::UpdateClanRanks,
    );
}

/// `Clan.getNotice`: the stored text with its tags stripped, or nothing at
/// all when it carries a bypass action.
pub(crate) fn clan_notice(world: &World, clan_id: i32) -> String {
    let text = world
        .clan_notices
        .get(&clan_id)
        .map_or("", |(_, text)| text.as_str());
    let lower = text.to_lowercase();
    if lower.contains("action") && lower.contains("bypass") {
        return String::new();
    }
    strip_tags(text)
}

/// Java's `replaceAll("<.*?>", "")`: the shortest `<…>` run that stays on
/// one line.
fn strip_tags(text: &str) -> String {
    const LINE_ENDS: [char; 6] = ['>', '\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find(LINE_ENDS) {
            Some(end) if after[end..].starts_with('>') => rest = &after[end + 1..],
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn notice_enabled(world: &World, clan_id: i32) -> bool {
    world.clan_notices.get(&clan_id).is_some_and(|(e, _)| *e)
}

/// `Clan.storeNotice`: past `MAX_NOTICE_LENGTH` the text keeps one char
/// fewer than the limit.
fn store_notice(world: &mut World, clan_id: i32, notice: &str, enabled: bool) {
    let notice: String = if notice.chars().count() > MAX_NOTICE_LENGTH {
        notice.chars().take(MAX_NOTICE_LENGTH - 1).collect()
    } else {
        notice.to_string()
    };
    let _ = world.db.send(crate::db::DbCommand::SaveClanNotice {
        clan_id,
        enabled,
        notice: notice.clone(),
    });
    world.clan_notices.insert(clan_id, (enabled, notice));
}

/// `new ExPledgeV3Info(clan.getExp(), clan.getRank(), clan.getNotice(),
/// clan.isNoticeEnabled())`.
fn v3_info(world: &World, clan_id: i32) -> Option<Vec<u8>> {
    let clan = world.clans.get(&clan_id)?;
    Some(server_packets::ex_pledge_v3_info(
        clan.exp,
        clan.rank,
        &clan_notice(world, clan_id),
        notice_enabled(world, clan_id),
    ))
}

fn broadcast_v3_info(world: &World, clan_id: i32) {
    if let Some(pkt) = v3_info(world, clan_id) {
        broadcast_to_clan(world, clan_id, &pkt);
    }
}

/// `setClanContribution(objId, contribution + value)` and
/// `setClanContributionWeekly(objId, contribution + value)`: the weekly
/// figure is written from the all-time one, as Java writes it.
fn credit_contribution(world: &mut World, clan_id: i32, char_id: i32, value: i32) {
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    let contribution = clan.vars.get_int(&format!("{CONTRIBUTION}{char_id}"));
    clan.vars
        .set(&format!("{CONTRIBUTION}{char_id}"), contribution + value);
    clan.vars.set(
        &format!("{CONTRIBUTION_WEEKLY}{char_id}"),
        contribution + value,
    );
}

/// `Clan.addExp(objId, value)`: the exp grows while it stays within the top
/// level's; one level is taken when the next one's exp is reached; the
/// member is credited either way.
pub(crate) fn add_exp(world: &mut World, clan_id: i32, char_id: i32, value: i32) {
    let max_exp = world.data.clan_levels.max_exp();
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    if clan.exp + value <= max_exp {
        clan.exp += value;
        let exp = clan.exp;
        let _ = world
            .db
            .send(crate::db::DbCommand::UpdateClanExp { clan_id, exp });
        broadcast_v3_info(world, clan_id);
    }
    let (level, exp) = world
        .clans
        .get(&clan_id)
        .map_or((0, 0), |c| (c.level, c.exp));
    let next_level = level + 1;
    let levels = &world.data.clan_levels;
    if next_level <= levels.max_level() && levels.level_exp(next_level) <= exp {
        set_clan_level(world, clan_id, next_level);
    }
    credit_contribution(world, clan_id, char_id, value);
}

/// `Clan.setExp(objId, value)` (`//pledge setlevel`): the exp set outright,
/// and still credited to `char_id` as a contribution.
pub(crate) fn set_exp(world: &mut World, clan_id: i32, char_id: i32, value: i32) {
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    clan.exp = value;
    let _ = world.db.send(crate::db::DbCommand::UpdateClanExp {
        clan_id,
        exp: value,
    });
    broadcast_v3_info(world, clan_id);
    credit_contribution(world, clan_id, char_id, value);
}

/// `PlayerInventory.addItem`'s `CLAN_EXP` branch: the whole stack becomes
/// the clan's exp (none without a clan), and is destroyed 100 ms later. Java
/// returns before its `InventoryUpdate`; here the caller's still goes out, so
/// the client shows the item until the destroy.
pub(crate) fn clan_exp_item_added(world: &mut World, player_oid: i32) {
    let count = crate::game_loop::character::inventory::count_of(
        world,
        player_oid,
        crate::data::item_data::CLAN_EXP_ID,
    );
    if let Some(clan_id) = super::clan_of(world, player_oid) {
        add_exp(world, clan_id, player_oid, count as i32);
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(100),
        ScheduledTask::DestroyClanExpItem {
            object_id: player_oid,
            count,
        },
    );
}

/// The destroy itself: `destroyItemByItemId(FEE, CLAN_EXP, count, actor,
/// false)`.
pub(crate) fn destroy_clan_exp_item(world: &mut World, player_oid: i32, count: i64) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player_oid) else {
        return;
    };
    crate::game_loop::character::inventory::destroy_item_by_item_id(
        world,
        client_id,
        player_oid,
        crate::data::item_data::CLAN_EXP_ID,
        count,
        false,
    );
}

/// `ExPledgeClassicRaidInfo(player)`: the clan's Monster Arena stage.
fn classic_raid_info(world: &World, clan_id: Option<i32>) -> Vec<u8> {
    let stage = clan_id.map(|id| {
        crate::game_loop::upkeep::global_vars::get_i64(
            world,
            &format!(
                "{}{id}",
                crate::game_loop::upkeep::global_vars::MONSTER_ARENA_VARIABLE
            ),
            0,
        ) as i32
    });
    server_packets::ex_pledge_classic_raid_info(stage)
}

/// `RequestExPledgeV3Info`: the window, the war list page, the arena stage.
pub(crate) fn handle_v3_info(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(page) = PacketReader::new(ex_body).read_u8() else {
        return;
    };
    let Some((clan_id, ..)) = clan_membership(world, player) else {
        return;
    };
    if let Some(pkt) = v3_info(world, clan_id) {
        send_to_client(world, client_id, pkt);
    }
    wars::send_war_list(world, client_id, clan_id, i32::from(page));
    send_to_client(world, client_id, classic_raid_info(world, Some(clan_id)));
}

/// `RequestExPledgeV3SetAnnounce`: any member may set the announcement and
/// whether it shows at login.
pub(crate) fn handle_set_announce(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = PacketReader::new(ex_body);
    let announce = r.read_sized_string().unwrap_or_default();
    let Some(show) = r.read_u8() else {
        return;
    };
    let Some((clan_id, ..)) = clan_membership(world, player) else {
        return;
    };
    store_notice(world, clan_id, &announce, show == 1);
    broadcast_v3_info(world, clan_id);
}

/// `ExPledgeEnemyInfoList(clan)`'s rows: the mutual wars and the ones this
/// clan declared, by enemy clan id (Java's war map order).
fn enemy_rows(world: &World, clan_id: i32) -> Vec<PledgeEnemyRow> {
    let mut wars: Vec<_> = world
        .clan_wars
        .iter()
        .filter(|w| {
            w.involves(clan_id)
                && (w.state_for(clan_id) == ClanWarState::Mutual || w.attacker_id == clan_id)
        })
        .collect();
    wars.sort_by_key(|w| w.opposing(clan_id));
    wars.into_iter()
        .filter_map(|w| {
            let enemy = world.clans.get(&w.opposing(clan_id))?;
            Some(PledgeEnemyRow {
                rank: enemy.rank,
                clan_id: enemy.id,
                name: enemy.name.clone(),
                leader_name: enemy.leader_name().to_string(),
                start_secs: (w.start_time / 1000) as i32,
            })
        })
        .collect()
}

fn enemy_info_list(world: &World, clan_id: i32) -> Vec<u8> {
    server_packets::ex_pledge_enemy_info_list(&enemy_rows(world, clan_id))
}

/// `RequestExPledgeEnemyInfoList`: a clan's enemy list, for its members.
pub(crate) fn handle_enemy_info_list(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(clan_id) = PacketReader::new(ex_body).read_i32() else {
        return;
    };
    let is_member = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.member(player).is_some());
    if is_member {
        send_to_client(world, client_id, enemy_info_list(world, clan_id));
    }
}

/// The enemy handlers' `broadcastClanInfo`: each online member of both clans
/// gets their own clan's enemy list and a `broadcastUserInfo`.
fn broadcast_enemy_info(world: &mut World, clan_a: i32, clan_b: i32) {
    for clan_id in [clan_a, clan_b] {
        let list = enemy_info_list(world, clan_id);
        for oid in online_members(world, clan_id) {
            send_to_player(world, oid, list.clone());
            crate::game_loop::character::player_info::broadcast_user_info(world, oid);
            crate::game_loop::combat::pvp::broadcast_siege_relation(world, oid);
        }
    }
}

/// `RequestExPledgeEnemyRegister`: declare war by name from the enemy list.
/// Unlike `RequestStartPledgeWar` it asks neither side for a level or a
/// member count, and an answered declaration is not stored.
pub(crate) fn handle_enemy_register(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let name = PacketReader::new(ex_body)
        .read_sized_string()
        .unwrap_or_default();
    let Some((clan_id, privs, _)) = clan_membership(world, player) else {
        return;
    };
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if !clan.has_privilege(player, privs, CL_PLEDGE_WAR) {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
            &[],
        );
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    if world
        .clan_wars
        .iter()
        .filter(|w| w.involves(clan_id))
        .count()
        >= 30
    {
        send_sm_with(
            world,
            player,
            sm_ids::CANNOT_DECLARE_WAR_ON_MORE_THAN_30_CLANS,
            &[],
        );
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    let ally_id = clan.ally_id;
    let Some(enemy) = by_name(world, &name) else {
        send_sm_with(world, player, sm_ids::CLAN_WAR_TARGET_DOES_NOT_EXIST, &[]);
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    };
    let enemy_id = enemy.id;
    let enemy_name = enemy.name.clone();
    if enemy_id == clan_id {
        send_sm_with(
            world,
            player,
            sm_ids::FOOL_YOU_CANNOT_DECLARE_WAR_AGAINST_YOUR_OWN_CLAN,
            &[],
        );
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    if ally_id != 0 && ally_id == enemy.ally_id {
        send_sm_with(
            world,
            player,
            sm_ids::CANNOT_DECLARE_WAR_ON_ALLIED_CLAN,
            &[],
        );
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    if enemy.dissolving_expiry_time > now_millis() {
        send_sm_with(
            world,
            player,
            sm_ids::CANNOT_DECLARE_WAR_ON_DISSOLVING_CLAN,
            &[],
        );
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    if let Some(war) = war_between(world, clan_id, enemy_id) {
        let state = war.state_for(clan_id);
        if state == ClanWarState::Win {
            send_sm_with(
                world,
                player,
                sm_ids::CANNOT_DECLARE_WAR_21_DAYS_AFTER_DEFEAT_WITH_S1,
                &[SmParam::Text(enemy_name)],
            );
            crate::game_loop::helpers::send_action_failed(world, client_id);
            return;
        }
        if state != ClanWarState::BloodDeclaration || war.attacker_id == clan_id {
            send_sm_with(
                world,
                player,
                sm_ids::YOU_HAVE_ALREADY_BEEN_AT_WAR_WITH_THE_S1_CLAN_5_DAYS_MUST_PASS_BEFORE_YOU_CAN_DECLARE_WAR_AGAIN,
                &[SmParam::Text(enemy_name)],
            );
            crate::game_loop::helpers::send_action_failed(world, client_id);
            return;
        }
        wars::mutual_clan_war_accepted(world, enemy_id, clan_id);
        broadcast_enemy_info(world, clan_id, enemy_id);
        return;
    }
    wars::declare_war(world, clan_id, enemy_id);
    broadcast_enemy_info(world, clan_id, enemy_id);
}

/// `RequestExPledgeEnemyDelete`: end a war from the enemy list, for 500
/// reputation, unless a member is still fighting.
pub(crate) fn handle_enemy_delete(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(enemy_id) = PacketReader::new(ex_body).read_i32() else {
        return;
    };
    let Some((clan_id, privs, _)) = clan_membership(world, player) else {
        return;
    };
    if !world.clans.contains_key(&enemy_id) {
        send_sm_with(world, player, sm_ids::THE_CLAN_IS_NOT_FOUND_2, &[]);
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    if war_between(world, clan_id, enemy_id).is_none() {
        send_sm_with(
            world,
            player,
            sm_ids::ENTER_THE_NAME_OF_THE_CLAN_YOU_WISH_TO_END_THE_WAR_WITH,
            &[],
        );
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    let has_priv = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.has_privilege(player, privs, CL_PLEDGE_WAR));
    if !has_priv {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
            &[],
        );
        return;
    }
    let member_in_combat = online_members(world, clan_id)
        .iter()
        .any(|&oid| crate::game_loop::combat::has_attack_stance(world, oid));
    if member_in_combat {
        send_sm_with(
            world,
            player,
            sm_ids::CEASE_FIRE_CANNOT_BE_CALLED_WHILE_MEMBERS_IN_BATTLE,
            &[],
        );
        return;
    }
    add_clan_reputation(world, clan_id, -500);
    wars::delete_clan_wars(world, clan_id, enemy_id);
    broadcast_enemy_info(world, clan_id, enemy_id);
}

#[cfg(test)]
mod tests {
    use super::strip_tags;

    #[test]
    fn tags_strip_only_within_a_line() {
        assert_eq!(strip_tags("a<b>c</b>d"), "acd");
        assert_eq!(strip_tags("1 < 2\n> 0"), "1 < 2\n> 0");
        assert_eq!(strip_tags("<<x>y"), "y");
    }
}

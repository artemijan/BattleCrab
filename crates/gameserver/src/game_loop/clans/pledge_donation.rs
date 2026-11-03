//! Essence's clan donations (the `pledgedonation` packets): three a day, of
//! adena or L-Coins, each turning into clan exp credited to the donor, with
//! honor coins for the L-Coin ones and, now and then, a mail to the whole
//! clan.

use super::clan_membership;
use super::pledge_v3::{self, CONTRIBUTION, CONTRIBUTION_WEEKLY};
use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{
    player_name_or_empty, player_var_int, send_to_client, send_to_player, set_player_var,
    set_player_var_int,
};
use crate::model::components::player::{
    CLAN_DONATION_POINTS, CLAN_JOIN_TIME, HONOR_COINS, PlayerVariables,
};
use crate::model::mail::MailType;
use crate::network::server_packets::{self, PledgeContributionRow};
use crate::world::World;
use commons::network::PacketReader;
use commons::util::{now_millis, rnd};

/// The Honor Coin Pouch a critical donation mails every member.
const HONOR_COIN_POUCH: i32 = 95672;

/// `Player.getClanDonationPoints()`: the donations left today (3 when unset).
fn donation_points(world: &World, player_oid: i32) -> i32 {
    player_var_int(world, player_oid, CLAN_DONATION_POINTS, 3)
}

/// `Player.getClanJoinTime()`.
fn clan_join_time(world: &World, player_oid: i32) -> i64 {
    world
        .objects
        .get_component::<PlayerVariables>(&player_oid)
        .map_or(0, |v| v.get_long(CLAN_JOIN_TIME, 0))
}

/// `Player.setClanJoinTime(time)`.
pub(crate) fn set_clan_join_time(world: &mut World, player_oid: i32, time: i64) {
    set_player_var(world, player_oid, CLAN_JOIN_TIME, time.to_string());
}

/// `Player.getHonorCoins()`.
pub(crate) fn honor_coins(world: &World, player_oid: i32) -> i64 {
    world
        .objects
        .get_component::<PlayerVariables>(&player_oid)
        .map_or(0, |v| v.get_long(HONOR_COINS, 0))
}

/// `Player.setHonorCoins(value)`, with its `ExPledgeCoinInfo`.
pub(crate) fn set_honor_coins(world: &mut World, player_oid: i32, value: i64) {
    set_player_var(world, player_oid, HONOR_COINS, value.to_string());
    send_to_player(
        world,
        player_oid,
        crate::network::enter_world::ex_pledge_coin_info(value),
    );
}

/// `ExPledgeContributionList(members)`: each member's name, then their
/// weekly and all-time contributions.
pub(crate) fn contribution_list(world: &World, clan_id: i32, contributors_only: bool) -> Vec<u8> {
    let Some(clan) = world.clans.get(&clan_id) else {
        return server_packets::ex_pledge_contribution_list(&[]);
    };
    let rows: Vec<_> = clan
        .members
        .iter()
        .map(|m| PledgeContributionRow {
            name: m.name.clone(),
            weekly: clan
                .vars
                .get_int(&format!("{CONTRIBUTION_WEEKLY}{}", m.char_id)),
            total: clan.vars.get_int(&format!("{CONTRIBUTION}{}", m.char_id)),
        })
        .filter(|row| !contributors_only || row.total != 0)
        .collect();
    server_packets::ex_pledge_contribution_list(&rows)
}

/// `RequestExPledgeContributionList`: the members who ever contributed.
pub(crate) fn handle_contribution_list(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some((clan_id, ..)) = clan_membership(world, player) else {
        return;
    };
    send_to_client(world, client_id, contribution_list(world, clan_id, true));
}

/// `RequestExPledgeDonationInfo`: the donations left, and whether a day has
/// passed since the member joined.
pub(crate) fn handle_donation_info(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if clan_membership(world, player).is_none() {
        return;
    }
    let accepted = clan_join_time(world, player) + 86_400_000 < now_millis();
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_donation_info(donation_points(world, player), accepted),
    );
}

/// `RequestExPledgeDonationRequest`: type 0 is 100 000 adena for 50 clan
/// exp; types 1 and 2 are 100 and 500 L-Coins for as much exp and as many
/// honor coins. A failed payment answers the failure, and then, as in Java,
/// everything after the switch runs anyway: a point is spent, the critical
/// roll is made, and success is reported. No check that a point is left.
pub(crate) fn handle_donation_request(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(kind) = PacketReader::new(ex_body).read_u8() else {
        return;
    };
    let kind = i32::from(kind);
    let Some((clan_id, ..)) = clan_membership(world, player) else {
        return;
    };
    let fail = |world: &World| {
        send_to_client(
            world,
            client_id,
            server_packets::ex_pledge_donation_request(false, kind, 2),
        );
    };
    match kind {
        0 => {
            if inventory::destroy_item_by_item_id(world, client_id, player, ADENA_ID, 100_000, true)
            {
                pledge_v3::add_exp(world, clan_id, player, 50);
            } else {
                fail(world);
            }
        }
        1 | 2 => {
            let coins: i32 = if kind == 1 { 100 } else { 500 };
            if inventory::count_of(world, player, LCOIN_ID) >= i64::from(coins) {
                inventory::destroy_item_by_item_id(
                    world,
                    client_id,
                    player,
                    LCOIN_ID,
                    i64::from(coins),
                    true,
                );
                pledge_v3::add_exp(world, clan_id, player, coins);
                let honor = honor_coins(world, player);
                set_honor_coins(world, player, honor + i64::from(coins));
            } else {
                fail(world);
            }
        }
        _ => {}
    }
    let points = (donation_points(world, player) - 1).max(0);
    set_player_var_int(world, player, CLAN_DONATION_POINTS, points);
    critical_success(world, player, clan_id, kind, rnd::get(100));
    inventory::send_inventory_item_list(world, player);
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_donation_request(true, kind, points),
    );
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_donation_info(points, true),
    );
}

/// `criticalSuccess`: an L-Coin donation's 5 in 100 (`roll < 5`) adds 200 or
/// 1000 honor coins to the donor and mails every member, offline ones too,
/// one or five Honor Coin Pouches.
pub(crate) fn critical_success(world: &mut World, player: i32, clan_id: i32, kind: i32, roll: i32) {
    let (bonus, pouches) = match kind {
        1 => (200, 1),
        2 => (1000, 5),
        _ => return,
    };
    if roll >= 5 {
        return;
    }
    let honor = honor_coins(world, player);
    set_honor_coins(world, player, honor + bonus);
    let donor = player_name_or_empty(world, player);
    let members: Vec<i32> = world
        .clans
        .get(&clan_id)
        .map(|c| c.members.iter().map(|m| m.char_id).collect())
        .unwrap_or_default();
    for member in members {
        crate::game_loop::mail::send_system_mail_with_item(
            world,
            member,
            format!("Clan Rewards for {donor} Donation"),
            format!("The entire clan receives rewards for {donor} donation."),
            MailType::PledgeDonationCriticalSuccess,
            (HONOR_COIN_POUCH, pouches),
        );
    }
}

/// `DailyResetManager.resetClanContributionList`: every clan's weekly
/// contributions go (daily, despite the name).
pub(crate) fn reset_weekly_contributions(world: &mut World) {
    for clan in world.clans.values_mut() {
        let weekly: Vec<String> = clan
            .vars
            .values
            .keys()
            .filter(|k| k.starts_with(CONTRIBUTION_WEEKLY))
            .cloned()
            .collect();
        for key in weekly {
            clan.vars.remove(&key);
        }
    }
}

/// `DailyResetManager.resetClanDonationPoints`: the stored variable through
/// one DELETE, the online characters' in memory.
pub(crate) fn reset_donation_points(world: &mut World) {
    let _ = world.db.send(crate::db::DbCommand::DeleteCharVarForAll {
        var: CLAN_DONATION_POINTS.to_string(),
    });
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        crate::game_loop::helpers::unset_player_var(world, oid, CLAN_DONATION_POINTS);
    }
}

//! Salvation clan contribution. These are the pledge V2 packets
//! `RequestExPledgeContributionRank`/`Info`/`Reward` (ex 0x13E–0x140) and the
//! `Player`/`ClanMember`/`DailyResetManager` code behind them.
//!
//! Every member keeps a weekly score in `CLAN_CONTRIBUTION`, capped at
//! `ClanContributionRequired`, and a running `CLAN_CONTRIBUTION_TOTAL`.
//! Raid kills and clan-war deaths add to both. Once the total reaches the
//! requirement, a member can claim `ClanContributionFameReward` fame up to
//! five times. The Wednesday reset moves the weekly score into
//! `CLAN_CONTRIBUTION_PREVIOUS`.
//!
//! Java quirks kept:
//! - A clan-war death credits the **victim** (`increaseClanContribution`
//!   runs on the dying player).
//! - Removing any clan member deletes `CLAN_CONTRIBUTION` and
//!   `CLAN_CONTRIBUTION_TOTAL` for **every** character in the DB (Java's two
//!   `DELETE FROM character_variables WHERE var=?` have no `charId`). Online
//!   players keep theirs in memory and write it back on their next save.
//! - The offline half of the weekly reset renames `CLAN_CONTRIBUTION` to
//!   `CLAN_CONTRIBUTION_PREVIOUS` and leaves `…_TOTAL_PREVIOUS` alone. The
//!   table has no key, so an older `_PREVIOUS` row stays next to the renamed
//!   one.
//! - The rank pads names to 24 characters, and writes no scores for a cycle
//!   other than 0 or 1.
//! - The reward claim counter never resets.

use crate::db::DbCommand;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::clan::MemberContribution;
use crate::model::components::player::PlayerVariables;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;
use commons::network::PacketReader;

/// Java `PlayerVariables` keys.
pub const CLAN_CONTRIBUTION: &str = "CLAN_CONTRIBUTION";
pub const CLAN_CONTRIBUTION_TOTAL: &str = "CLAN_CONTRIBUTION_TOTAL";
pub const CLAN_CONTRIBUTION_REWARDED_COUNT: &str = "CLAN_CONTRIBUTION_REWARDED_COUNT";
pub const CLAN_CONTRIBUTION_PREVIOUS: &str = "CLAN_CONTRIBUTION_PREVIOUS";
pub const CLAN_CONTRIBUTION_TOTAL_PREVIOUS: &str = "CLAN_CONTRIBUTION_TOTAL_PREVIOUS";

/// Java `Player.increaseClanContribution` keeps the total under this.
const TOTAL_CAP: i32 = 100_000_000;

fn var(world: &World, oid: i32, key: &str) -> i32 {
    world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .map_or(0, |v| v.get_int(key, 0))
}

/// An online player's four values, as `Player.getClanContribution…` reads them.
pub(crate) fn of_player(world: &World, oid: i32) -> MemberContribution {
    MemberContribution {
        current: var(world, oid, CLAN_CONTRIBUTION),
        total: var(world, oid, CLAN_CONTRIBUTION_TOTAL),
        previous: var(world, oid, CLAN_CONTRIBUTION_PREVIOUS),
        total_previous: var(world, oid, CLAN_CONTRIBUTION_TOTAL_PREVIOUS),
    }
}

/// Java `Player.increaseClanContribution(amount)`: nothing once the weekly
/// cap is reached. Otherwise both scores rise (the weekly one to the cap,
/// the total to 100 000 000) and SM 1267 reports the full `amount`.
pub(crate) fn increase(world: &mut World, oid: i32, amount: i32) {
    let required = world.cfg.feature.clan_contribution_required;
    let now = of_player(world, oid);
    if amount <= 0 || now.current >= required {
        return;
    }
    helpers::set_player_var_int(
        world,
        oid,
        CLAN_CONTRIBUTION,
        (now.current + amount).min(required),
    );
    helpers::set_player_var_int(
        world,
        oid,
        CLAN_CONTRIBUTION_TOTAL,
        now.total.saturating_add(amount).min(TOTAL_CAP),
    );
    helpers::send_sm_to_player(
        world,
        oid,
        sm_ids::YOUR_CONTRIBUTION_SCORE_HAS_INCREASED_BY_S1,
        &[SmParam::Int(amount)],
    );
}

/// Java `Player.deleteMe`'s clan step: the member's offline record takes the
/// current pair. The two previous-cycle values are refreshed too, because the
/// save that follows puts them in the DB, where Java would read them.
pub(crate) fn on_leave_world(world: &mut World, oid: i32, clan_id: i32) {
    let values = of_player(world, oid);
    if let Some(m) = world
        .clans
        .get_mut(&clan_id)
        .and_then(|c| c.members.iter_mut().find(|m| m.char_id == oid))
    {
        m.contribution = values;
    }
}

/// `Clan.removeClanMember`'s contribution lines: an online leaver loses the
/// current pair in memory. Then `removeMemberInDatabase` wipes both keys for
/// every character (see the module doc), so each offline record drops them.
pub(crate) fn on_member_removed(world: &mut World, oid: i32) {
    helpers::unset_player_var(world, oid, CLAN_CONTRIBUTION);
    helpers::unset_player_var(world, oid, CLAN_CONTRIBUTION_TOTAL);
    for var in [CLAN_CONTRIBUTION, CLAN_CONTRIBUTION_TOTAL] {
        let _ = world.db.send(DbCommand::DeleteCharVarForAll {
            var: var.to_string(),
        });
    }
    for clan in world.clans.values_mut() {
        for m in &mut clan.members {
            m.contribution.current = 0;
            m.contribution.total = 0;
        }
    }
}

/// Java `DailyResetManager.resetClanContribution` (Wednesday). Online players
/// copy both scores to the previous-cycle keys and drop the weekly one. The
/// offline rows get the rename, and each offline record follows it.
pub(crate) fn weekly_reset(world: &mut World) {
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for &oid in &online {
        let now = of_player(world, oid);
        helpers::set_player_var_int(world, oid, CLAN_CONTRIBUTION_PREVIOUS, now.current);
        helpers::set_player_var_int(world, oid, CLAN_CONTRIBUTION_TOTAL_PREVIOUS, now.total);
        helpers::unset_player_var(world, oid, CLAN_CONTRIBUTION);
    }
    let _ = world.db.send(DbCommand::ResetClanContribution);
    for clan in world.clans.values_mut() {
        for m in &mut clan.members {
            if !online.contains(&m.char_id) {
                m.contribution.previous = m.contribution.current;
                m.contribution.current = 0;
            }
        }
    }
    tracing::info!("Clan contributions have been reset.");
}

fn sender_in_clan(world: &World, client_id: u32) -> Option<(i32, i32)> {
    let oid = world.player_oid(client_id)?;
    let clan_id = world.objects.get_component::<Player>(&oid)?.clan_id;
    world.clans.contains_key(&clan_id).then_some((oid, clan_id))
}

fn send_info(world: &World, client_id: u32, oid: i32, cycle: bool) {
    let c = of_player(world, oid);
    let claims = var(world, oid, CLAN_CONTRIBUTION_REWARDED_COUNT);
    let pkt = server_packets::ex_pledge_contribution_info(
        if cycle { c.current } else { c.previous },
        c.total,
        claims,
    );
    helpers::send_to_client(world, client_id, pkt);
}

/// `RequestExPledgeContributionInfo` (ex 0x13F): the sender's own scores,
/// this cycle's (`cycle` set) or the last one's.
pub(crate) fn handle_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(cycle) = PacketReader::new(body).read_u8() else {
        return;
    };
    if let Some((oid, _)) = sender_in_clan(world, client_id) {
        send_info(world, client_id, oid, cycle != 0);
    }
}

/// `RequestExPledgeContributionRank` (ex 0x13E): every member's scores.
/// Online members are read from their own variables, offline ones from
/// their records.
pub(crate) fn handle_rank(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(cycle) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some((_, clan_id)) = sender_in_clan(world, client_id) else {
        return;
    };
    let rows: Vec<(String, i32, MemberContribution)> = world.clans[&clan_id]
        .members
        .iter()
        .map(|m| {
            if let Some(p) = world.objects.get_component::<Player>(&m.char_id) {
                (p.name.clone(), p.pledge_type, of_player(world, m.char_id))
            } else {
                (m.name.clone(), m.pledge_type, m.contribution)
            }
        })
        .collect();
    let pkt = server_packets::ex_pledge_contribution_rank(cycle, &rows);
    helpers::send_to_client(world, client_id, pkt);
}

/// `RequestExPledgeContributionReward` (ex 0x140, Transaction flood slot):
/// with the total at the requirement and fewer than five claims, add one
/// claim and the fame reward, then resend the info for this cycle. A total
/// short of the requirement ends silently.
pub(crate) fn handle_reward(world: &mut World, client_id: u32) {
    let Some((oid, _)) = sender_in_clan(world, client_id) else {
        return;
    };
    let required = world.cfg.feature.clan_contribution_required;
    if var(world, oid, CLAN_CONTRIBUTION_TOTAL) < required {
        return;
    }
    let claims = var(world, oid, CLAN_CONTRIBUTION_REWARDED_COUNT);
    if claims >= 5 {
        helpers::send_message(
            world,
            client_id,
            "You have already been rewarded for this cycle.",
        );
        return;
    }
    helpers::set_player_var_int(world, oid, CLAN_CONTRIBUTION_REWARDED_COUNT, claims + 1);
    let reward = world.cfg.feature.clan_contribution_fame_reward;
    crate::game_loop::siege::set_fame_clamped(world, oid, |f| f + reward);
    helpers::send_message(
        world,
        client_id,
        &format!("You have been rewarded with {reward} fame points."),
    );
    send_info(world, client_id, oid, true);
}

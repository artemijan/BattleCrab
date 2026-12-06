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
//! Java bugs fixed (plan F7–F11):
//! - A clan-war kill credits the killer. Java credited the dying player.
//! - Leaving a clan deletes the leaver's two keys only. Java's two
//!   `DELETE FROM character_variables WHERE var=?` had no `charId` and wiped
//!   every character's.
//! - The weekly reset writes both previous-cycle keys for offline members
//!   too, and clears their weekly score. Java renamed only the weekly rows:
//!   `…_TOTAL_PREVIOUS` was never set offline, and older `…_PREVIOUS` rows
//!   piled up beside the renamed one.
//! - The reward claim counter resets with the week, as the "for this
//!   cycle" refusal says. Java never reset it.
//! - The rank writes the previous cycle for any cycle but 1. Java wrote no
//!   scores at all, which broke the rows.
//!
//! The rank still pads names to 24 characters, as Java's `%-24s` does.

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

/// `Clan.removeClanMember`'s contribution lines: the leaver loses the
/// current pair, in memory and in the DB. Only the leaver (F8).
pub(crate) fn on_member_removed(world: &mut World, oid: i32) {
    for var in [CLAN_CONTRIBUTION, CLAN_CONTRIBUTION_TOTAL] {
        helpers::unset_player_var(world, oid, var);
        let _ = world.db.send(DbCommand::DeleteCharVar {
            char_id: oid,
            var: var.to_string(),
        });
    }
}

/// Java `DailyResetManager.resetClanContribution` (Wednesday). Every member
/// copies both scores to the previous-cycle keys and drops the weekly one:
/// online players in their variables, offline ones in their record and
/// their rows (F9). The claim counter clears for everyone (F10).
pub(crate) fn weekly_reset(world: &mut World) {
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for &oid in &online {
        let now = of_player(world, oid);
        helpers::set_player_var_int(world, oid, CLAN_CONTRIBUTION_PREVIOUS, now.current);
        helpers::set_player_var_int(world, oid, CLAN_CONTRIBUTION_TOTAL_PREVIOUS, now.total);
        helpers::unset_player_var(world, oid, CLAN_CONTRIBUTION);
        helpers::unset_player_var(world, oid, CLAN_CONTRIBUTION_REWARDED_COUNT);
    }
    let mut writes = Vec::new();
    for clan in world.clans.values_mut() {
        for m in &mut clan.members {
            if online.contains(&m.char_id) {
                continue;
            }
            let c = &mut m.contribution;
            c.previous = c.current;
            c.total_previous = c.total;
            c.current = 0;
            writes.push((m.char_id, c.previous, c.total_previous));
        }
    }
    for (char_id, previous, total_previous) in writes {
        for (var, value) in [
            (CLAN_CONTRIBUTION_PREVIOUS, previous),
            (CLAN_CONTRIBUTION_TOTAL_PREVIOUS, total_previous),
        ] {
            let _ = world.db.send(DbCommand::StoreCharVar {
                char_id,
                var: var.to_string(),
                value: value.to_string(),
            });
        }
        let _ = world.db.send(DbCommand::DeleteCharVar {
            char_id,
            var: CLAN_CONTRIBUTION.to_string(),
        });
    }
    let _ = world.db.send(DbCommand::DeleteCharVarForAll {
        var: CLAN_CONTRIBUTION_REWARDED_COUNT.to_string(),
    });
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

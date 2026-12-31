//! The rank packet pads names to 24 characters.

use crate::game_loop::helpers;
use crate::game_loop::world::World;
use commons::network::PacketReader;
use data::model::Player;
use data::model::clan::{
    CLAN_CONTRIBUTION, CLAN_CONTRIBUTION_PREVIOUS, CLAN_CONTRIBUTION_REWARDED_COUNT,
    CLAN_CONTRIBUTION_TOTAL, CLAN_CONTRIBUTION_TOTAL_PREVIOUS, MemberContribution,
};
use data::model::components::player::PlayerVariables;
use db::DbCommand;
use network::server_packets::{self, SmParam, sm_ids};

const TOTAL_CAP: i32 = 100_000_000;

fn var(world: &World, oid: i32, key: &str) -> i32 {
    world.comp_or(oid, 0, |v: &PlayerVariables| v.get_int(key, 0))
}

pub(crate) fn of_player(world: &World, oid: i32) -> MemberContribution {
    MemberContribution {
        current: var(world, oid, CLAN_CONTRIBUTION),
        total: var(world, oid, CLAN_CONTRIBUTION_TOTAL),
        previous: var(world, oid, CLAN_CONTRIBUTION_PREVIOUS),
        total_previous: var(world, oid, CLAN_CONTRIBUTION_TOTAL_PREVIOUS),
    }
}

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

/// The previous-cycle values are copied too, because the save that follows
/// writes them to the DB.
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

pub(crate) fn on_member_removed(world: &mut World, oid: i32) {
    for var in [CLAN_CONTRIBUTION, CLAN_CONTRIBUTION_TOTAL] {
        helpers::unset_player_var(world, oid, var);
        let _ = world.db.send(DbCommand::DeleteCharVar {
            char_id: oid,
            var: var.to_string(),
        });
    }
}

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

pub(crate) fn handle_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(cycle) = PacketReader::new(body).read_u8() else {
        return;
    };
    if let Some((oid, _)) = super::mastery::sender_clan(world, client_id) {
        send_info(world, client_id, oid, cycle != 0);
    }
}

pub(crate) fn handle_rank(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(cycle) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some((_, clan_id)) = super::mastery::sender_clan(world, client_id) else {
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

pub(crate) fn handle_reward(world: &mut World, client_id: u32) {
    let Some((oid, _)) = super::mastery::sender_clan(world, client_id) else {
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

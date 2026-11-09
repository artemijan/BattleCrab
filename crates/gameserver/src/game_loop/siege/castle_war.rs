//! Castle war mercenaries (`clientpackets/castlewar`, `Player.setMercenary`,
//! `Clan`'s mercenary map): a clan recruits mercenaries for a castle siege,
//! a player joins one under an alias, and the clan pays them from the
//! castle's temporary treasury when it wins.
//!
//! While hired, the mercenary's clan is the hiring clan (Java swaps
//! `_clan`), their name is the alias in UserInfo and ExCharInfo, they show
//! no title to others, and they cannot chat. Their own clan comes back when
//! they leave.
//!
//! Java quirks kept:
//! - Leaving (`ExPledgeMercenaryMemberJoin` type 0) sets the clan back to the
//!   one held before the hire, so a player who never was a mercenary loses
//!   their clan for the session (`setClan(null)`).
//! - The alias counter is shared by every clan and restored to the highest
//!   alias number loaded, so the next mercenary reuses it.
//! - `removeMercenaryByClanId` drops online mercenaries one by one, but for
//!   an offline one it deletes every character's `isMercenary` variable and
//!   leaves the clan's in-memory entry behind.
//! - `saveSiegeClan` drops an offline member from the registering clan's
//!   map by player id, deleting their `clan_mercenary` row whichever clan
//!   hired them.
//! - The member list marks every row as the viewer's own (Java compares the
//!   key with the holder's id), and is in hash order.
//! - The siege's reward is the temporary treasury's share, written back to
//!   the column but not to memory, split evenly and mailed, even when the
//!   share is 0.
//! - The castle and list windows answer nothing for an unknown castle (Java
//!   throws), and the siege HUD window answers zeros.
//!
//! Differences:
//! - Java's login `updateMercenary` throws for a mercenary whose clan or
//!   alias is gone, ending `EnterWorld`; here the swap is skipped.
//! - The member list's hash order is `HashMap`'s; Java's map is a
//!   `ConcurrentHashMap`, which grows its table one entry sooner.

use commons::network::PacketReader;

use super::effective_siege_millis;
use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::helpers::{
    player_var, player_var_int, send_sm_bare_to_player, send_to_player, set_player_var,
    unset_player_var,
};
use crate::game_loop::siege::treasury::{self, TaxType};
use crate::model::Player;
use crate::model::clan::MercenaryPledge;
use crate::model::components::player::PlayerVariables;
use crate::model::siege::SiegeClanType;
use crate::network::server_packets::{self, CastleWarClanRow, MercenaryMemberRow, sm_ids};
use crate::world::World;

/// `getVariables().getBoolean("isMercenary")`.
const IS_MERCENARY_VAR: &str = "isMercenary";
/// The hiring clan's id.
const MERCENARY_CLAN_VAR: &str = "MercenaryClan";
/// Clan variables.
const RECRUIT_VAR: &str = "recruitMercenary";
const REWARD_VAR: &str = "rewardMercenary";
/// `ExPledgeMercenaryMemberJoin`'s level floor.
const MIN_LEVEL: i32 = 40;
const ALIAS_PREFIX: &str = "***-";

/// `restoreMercenary`'s alias counter: the highest number loaded, from 1.
pub(crate) fn restore_next_id(world: &mut World) {
    let mut id = 1;
    for clan in world.clans.values() {
        for m in &clan.mercenaries {
            let cur = m.name.replace(ALIAS_PREFIX, "").parse().unwrap_or(0);
            if cur > id {
                id = cur;
            }
        }
    }
    world.mercenary_next_id = id;
}

/// `Player.isMercenary()`.
pub(crate) fn is_mercenary(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .is_some_and(|v| v.get_bool(IS_MERCENARY_VAR, false))
}

/// `getClanIdMercenary()`: the hiring clan while hired, else 0.
pub(crate) fn clan_id_mercenary(world: &World, oid: i32) -> i32 {
    if is_mercenary(world, oid) {
        player_var_int(world, oid, MERCENARY_CLAN_VAR, 0)
    } else {
        0
    }
}

/// The alias for a mercenary with `vars`, else `None`.
fn alias_from(world: &World, oid: i32, vars: &PlayerVariables) -> Option<String> {
    if !vars.get_bool(IS_MERCENARY_VAR, false) {
        return None;
    }
    let clan_id = vars.get_int(MERCENARY_CLAN_VAR, -1);
    Some(
        world
            .clans
            .get(&clan_id)
            .and_then(|c| c.mercenaries.iter().find(|m| m.player_id == oid))
            .map(|m| m.name.clone())
            .unwrap_or_else(|| {
                world
                    .objects
                    .get_component::<Player>(&oid)
                    .map(|p| p.name.clone())
                    .unwrap_or_default()
            }),
    )
}

/// `isMercenary() ? getMercenaryName() : null`.
pub(crate) fn shown_mercenary_name(world: &World, oid: i32) -> Option<String> {
    let vars = world.objects.get_component::<PlayerVariables>(&oid)?;
    alias_from(world, oid, vars)
}

/// [`shown_mercenary_name`] for a character still being loaded, whose
/// variables are not on the entity yet.
pub(crate) fn shown_mercenary_name_with(
    world: &World,
    oid: i32,
    name: &str,
    vars: &PlayerVariables,
) -> Option<String> {
    alias_from(world, oid, vars).map(|alias| {
        if alias.is_empty() {
            name.to_string()
        } else {
            alias
        }
    })
}

fn is_recruiting(world: &World, clan_id: i32) -> bool {
    world
        .clans
        .get(&clan_id)
        .and_then(|c| c.vars.values.get(RECRUIT_VAR))
        .is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

/// `clan.isRecruitMercenary() && !clan.getMapMercenary().isEmpty()`.
pub(crate) fn recruiting_with_mercenaries(world: &World, clan_id: i32) -> bool {
    is_recruiting(world, clan_id)
        && world
            .clans
            .get(&clan_id)
            .is_some_and(|c| !c.mercenaries.is_empty())
}

/// The clan's mercenaries in Java's hash order.
fn mercenaries_in_hash_order(world: &World, clan_id: i32) -> Vec<MercenaryPledge> {
    let Some(clan) = world.clans.get(&clan_id) else {
        return Vec::new();
    };
    let order = crate::data::pet_data::java_hash_insertion_order(
        clan.mercenaries.iter().map(|m| m.player_id).collect(),
    );
    order
        .into_iter()
        .filter_map(|id| clan.mercenaries.iter().find(|m| m.player_id == id).cloned())
        .collect()
}

/// `Clan.createMercenary`: the next alias, held and stored.
fn create_mercenary(world: &mut World, clan_id: i32, player_id: i32, class_id: i32) -> String {
    let name = format!("{ALIAS_PREFIX}{:03}", world.mercenary_next_id);
    if let Some(clan) = world.clans.get_mut(&clan_id) {
        let holder = MercenaryPledge {
            player_id,
            name: name.clone(),
            class_id,
            clan_id,
        };
        match clan
            .mercenaries
            .iter_mut()
            .find(|m| m.player_id == player_id)
        {
            Some(m) => *m = holder,
            None => clan.mercenaries.push(holder),
        }
    }
    let _ = world.db.send(crate::db::DbCommand::InsertClanMercenary {
        player_id,
        clan_id,
        name: name.clone(),
        class_id,
    });
    world.mercenary_next_id += 1;
    name
}

/// `Clan.removeMercenaryByPlayerId`.
fn remove_mercenary_by_player(world: &mut World, clan_id: i32, player_id: i32) {
    if let Some(clan) = world.clans.get_mut(&clan_id) {
        clan.mercenaries.retain(|m| m.player_id != player_id);
    }
    let _ = world
        .db
        .send(crate::db::DbCommand::DeleteClanMercenaryByPlayer { player_id });
}

/// `Clan.removeMercenaryByClanId`.
fn remove_mercenaries_by_clan(world: &mut World, clan_id: i32) {
    let ids: Vec<i32> = world
        .clans
        .get(&clan_id)
        .map(|c| c.mercenaries.iter().map(|m| m.player_id).collect())
        .unwrap_or_default();
    for id in ids {
        if world.objects.get_component::<Player>(&id).is_some() {
            set_mercenary(world, id, false, clan_id);
        } else {
            let _ = world.db.send(crate::db::DbCommand::DeleteCharVarForAll {
                var: IS_MERCENARY_VAR.to_string(),
            });
        }
    }
    let _ = world
        .db
        .send(crate::db::DbCommand::DeleteClanMercenaryByClan { clan_id });
}

/// `setClanMercenary(clan)`: keep the current clan, then take the hiring
/// one.
fn set_clan_mercenary(world: &mut World, oid: i32, clan_id: i32) {
    let Some((ally_id, leader_id)) = world.clans.get(&clan_id).map(|c| (c.ally_id, c.leader_id))
    else {
        return;
    };
    let current = world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.clan_id);
    let has_current = world.clans.contains_key(&current);
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        if has_current {
            p.clan_og = Some(current);
        }
        p.clan_id = clan_id;
        p.ally_id = ally_id;
        p.clan_leader = leader_id == oid;
    }
}

/// `Player.setClan(clan)`: a clan the player is not a member of, or none,
/// clears the clan fields.
fn set_clan(world: &mut World, oid: i32, clan_id: Option<i32>) {
    let clan = clan_id
        .and_then(|id| world.clans.get(&id))
        .filter(|c| c.member(oid).is_some())
        .map(|c| (c.id, c.ally_id, c.leader_id));
    let Some(p) = world.objects.get_component_mut::<Player>(&oid) else {
        return;
    };
    match clan {
        Some((id, ally_id, leader_id)) => {
            p.clan_id = id;
            p.ally_id = ally_id;
            p.clan_leader = leader_id == oid;
        }
        None => {
            p.title.clear();
            p.clan_id = 0;
            p.clan_privs = 0;
            p.pledge_type = 0;
            p.power_grade = 0;
            p.lvl_joined_academy = 0;
            p.apprentice = 0;
            p.sponsor = 0;
            p.ally_id = 0;
            p.clan_leader = false;
        }
    }
}

/// `Player.setMercenary(update, clanId)`. Nothing happens for an unknown
/// clan (Java throws).
pub(crate) fn set_mercenary(world: &mut World, oid: i32, update: bool, clan_id: i32) {
    if !world.clans.contains_key(&clan_id) {
        return;
    }
    if update {
        let base_class = world
            .objects
            .get_component::<Player>(&oid)
            .map_or(0, |p| p.base_class_id);
        create_mercenary(world, clan_id, oid, base_class);
        set_player_var(world, oid, IS_MERCENARY_VAR, "true");
        set_player_var(world, oid, MERCENARY_CLAN_VAR, clan_id.to_string());
        set_clan_mercenary(world, oid, clan_id);
    } else {
        remove_mercenary_by_player(world, clan_id, oid);
        set_player_var(world, oid, IS_MERCENARY_VAR, "false");
        unset_player_var(world, oid, MERCENARY_CLAN_VAR);
        let og = world
            .objects
            .get_component::<Player>(&oid)
            .and_then(|p| p.clan_og);
        set_clan(world, oid, og);
    }
    broadcast_user_info(world, oid);
}

/// `EnterWorld`'s `updateMercenary`: a mercenary takes the hiring clan
/// again.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    if !is_mercenary(world, oid) {
        return;
    }
    let Some(clan_id) = player_var(world, oid, MERCENARY_CLAN_VAR).and_then(|v| v.parse().ok())
    else {
        return;
    };
    if !world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.mercenaries.iter().any(|m| m.player_id == oid))
    {
        return;
    }
    set_clan_mercenary(world, oid, clan_id);
}

/// `Player.isAutoAttackable`'s mercenary arm: a mercenary does not attack
/// the clan that hired them or its other mercenaries, and the clan does not
/// attack its mercenaries.
pub(crate) fn refuses_attack(world: &World, attacker: i32, target: i32) -> bool {
    let clan_of = |oid: i32| {
        world
            .objects
            .get_component::<Player>(&oid)
            .map_or(0, |p| p.clan_id)
    };
    if is_mercenary(world, attacker) {
        let hired_by = clan_id_mercenary(world, attacker);
        let target_clan = clan_of(target);
        (target_clan != 0 && hired_by == target_clan)
            || (is_mercenary(world, target) && hired_by == clan_id_mercenary(world, target))
    } else {
        let attacker_clan = clan_of(attacker);
        attacker_clan != 0 && attacker_clan == clan_id_mercenary(world, target)
    }
}

/// `Siege.saveSiegeClan`'s opening: a registering clan's members stop being
/// mercenaries.
pub(crate) fn release_members(world: &mut World, clan_id: i32) {
    let members: Vec<i32> = world
        .clans
        .get(&clan_id)
        .map(|c| c.members.iter().map(|m| m.char_id).collect())
        .unwrap_or_default();
    for member in members {
        if world.objects.get_component::<Player>(&member).is_some() {
            if is_mercenary(world, member) {
                let hired_by = clan_id_mercenary(world, member);
                set_mercenary(world, member, false, hired_by);
            }
        } else {
            remove_mercenary_by_player(world, clan_id, member);
        }
    }
}

/// `Siege.endSiege`'s mercenary pay for the winning clan: its reward share
/// of the castle's temporary treasury, mailed in equal parts.
pub(crate) fn pay_mercenaries(world: &mut World, castle_id: i32, clan_id: i32) {
    let temp = world.castle(castle_id).map_or(0, |c| c.temp_treasury);
    let percent = world
        .clans
        .get(&clan_id)
        .map_or(0, |c| c.vars.get_int(REWARD_VAR));
    let reward = temp * i64::from(percent) / 100;
    let _ = world
        .db
        .send(crate::db::DbCommand::UpdateCastleDynamicTreasury {
            castle_id,
            amount: temp - reward,
        });
    let winners = mercenaries_in_hash_order(world, clan_id);
    if winners.is_empty() {
        return;
    }
    let share = reward / winners.len() as i64;
    for m in winners {
        crate::game_loop::mail::send_system_mail_with_item(
            world,
            m.player_id,
            "Reward from Siege!".to_string(),
            "Your reward mercenary.".to_string(),
            crate::model::mail::MailType::Regular,
            (crate::data::item_data::ADENA_ID, share),
        );
    }
}

/// `Siege.endSiege`'s side loops: every attacker and defender clan stops
/// recruiting and lets its mercenaries go.
pub(crate) fn release_sides(world: &mut World, castle_id: i32) {
    let Some(siege) = world.sieges.get(&castle_id) else {
        return;
    };
    let attackers: Vec<i32> = siege
        .clans
        .iter()
        .filter(|c| c.kind == SiegeClanType::Attacker)
        .map(|c| c.clan_id)
        .collect();
    let defenders: Vec<i32> = siege
        .clans
        .iter()
        .filter(|c| matches!(c.kind, SiegeClanType::Owner | SiegeClanType::Defender))
        .map(|c| c.clan_id)
        .collect();
    for clan_id in attackers.into_iter().chain(defenders) {
        let Some(clan) = world.clans.get_mut(&clan_id) else {
            continue;
        };
        clan.vars.set(RECRUIT_VAR, false);
        remove_mercenaries_by_clan(world, clan_id);
    }
}

fn clan_row(world: &World, clan_id: i32, kind: Option<i32>) -> Option<CastleWarClanRow> {
    let c = world.clans.get(&clan_id)?;
    Some(CastleWarClanRow {
        clan_id,
        name: c.name.clone(),
        leader_name: c.leader_name().to_string(),
        crest_id: c.crest_id,
        kind,
        recruit: is_recruiting(world, clan_id),
        reward: c.vars.get_int(REWARD_VAR),
        mercenaries: c.mercenaries.len() as i32,
        ally_id: c.ally_id,
        ally_name: c.ally_name.clone(),
        ally_crest_id: c.ally_crest_id,
    })
}

fn siege_clans(world: &World, castle_id: i32, kinds: &[SiegeClanType]) -> Vec<i32> {
    world.sieges.get(&castle_id).map_or_else(Vec::new, |s| {
        s.clans
            .iter()
            .filter(|c| kinds.contains(&c.kind))
            .map(|c| c.clan_id)
            .collect()
    })
}

fn castle_exists(world: &World, castle_id: i32) -> bool {
    world.castle(castle_id).is_some()
}

/// `MercenaryCastleWarCastleSiegeAttackerList`.
pub(crate) fn send_attacker_list(world: &World, oid: i32, castle_id: i32) {
    if !castle_exists(world, castle_id) {
        return;
    }
    let rows: Vec<CastleWarClanRow> = siege_clans(world, castle_id, &[SiegeClanType::Attacker])
        .into_iter()
        .filter_map(|id| clan_row(world, id, None))
        .collect();
    send_to_player(
        world,
        oid,
        server_packets::mercenary_castle_war_castle_siege_attacker_list(castle_id, &rows),
    );
}

/// `SiegeClanType` ordinals.
const OWNER: i32 = 0;
const DEFENDER_PENDING: i32 = 1;
const DEFENDER: i32 = 2;

/// `MercenaryCastleWarCastleSiegeDefenderList`: the owner, the defenders
/// that are not the owner, then the waiting defenders.
pub(crate) fn send_defender_list(world: &World, oid: i32, castle_id: i32) {
    if !castle_exists(world, castle_id) {
        return;
    }
    let owner = super::owner_clan_id_opt(world, castle_id);
    let mut rows: Vec<CastleWarClanRow> = owner
        .and_then(|id| clan_row(world, id, Some(OWNER)))
        .into_iter()
        .collect();
    rows.extend(
        siege_clans(
            world,
            castle_id,
            &[SiegeClanType::Owner, SiegeClanType::Defender],
        )
        .into_iter()
        .filter(|&id| Some(id) != owner)
        .filter_map(|id| clan_row(world, id, Some(DEFENDER))),
    );
    rows.extend(
        siege_clans(world, castle_id, &[SiegeClanType::DefenderPending])
            .into_iter()
            .filter_map(|id| clan_row(world, id, Some(DEFENDER_PENDING))),
    );
    send_to_player(
        world,
        oid,
        server_packets::mercenary_castle_war_castle_siege_defender_list(castle_id, &rows),
    );
}

fn read_i32(body: &[u8]) -> Option<i32> {
    PacketReader::new(body).read_i32()
}

/// `ExPledgeMercenaryRecruitInfoSet`: the clan's recruiting flag and reward
/// share, kept while it has mercenaries.
pub(crate) fn handle_recruit_info_set(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(_castle_id), Some(_type), Some(recruit), Some(reward)) =
        (r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let clan_id = world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.clan_id);
    if !world.clans.contains_key(&clan_id) || recruiting_with_mercenaries(world, clan_id) {
        return;
    }
    if let Some(clan) = world.clans.get_mut(&clan_id) {
        clan.vars.set(RECRUIT_VAR, recruit == 1);
        clan.vars.set(REWARD_VAR, reward);
    }
}

/// `ExMercenaryCastleWarCastleSiegeInfo`: `MercenaryCastleWarCastleInfo`.
pub(crate) fn handle_castle_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(castle_id) = read_i32(body) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(castle) = world.castle(castle_id) else {
        return;
    };
    let (temp_treasury, treasury) = (castle.temp_treasury, castle.treasury);
    let owner = super::owner_clan_id_opt(world, castle_id).and_then(|id| world.clans.get(&id));
    let rate = treasury::tax_rate(world, castle_id, TaxType::Buy);
    let now = world.now_millis();
    let info = server_packets::CastleWarCastleInfo {
        castle_id,
        crest_id: owner.map_or(0, |c| c.crest_id),
        crest_large_id: owner.map_or(0, |c| c.crest_large_id),
        clan_name: owner.map_or_else(|| "-".to_string(), |c| c.name.clone()),
        leader_name: owner.map_or_else(|| "-".to_string(), |c| c.leader_name().to_string()),
        tax_percent: treasury::tax_percent(world, castle_id, TaxType::Buy),
        temp_treasury,
        total_income: (treasury as f64 + treasury as f64 * rate) as i64,
        next_siege_secs: (effective_siege_millis(world, castle_id, now) / 1000) as i32,
    };
    send_to_player(
        world,
        oid,
        server_packets::mercenary_castle_war_castle_info(&info),
    );
}

/// `MercenaryCastleWarCastleSiegeHudInfo(castleId)`: while the siege runs,
/// the seconds to its start date plus `SiegeLength`; otherwise to its date.
/// `None` for an unknown castle (Java writes nothing).
pub(crate) fn siege_hud_info(world: &World, castle_id: i32, now: i64) -> Option<Vec<u8>> {
    if !castle_exists(world, castle_id) {
        return None;
    }
    let running = world
        .sieges
        .get(&castle_id)
        .filter(|s| s.in_progress)
        .map(|s| s.siege_date_at_start);
    let seconds = match running {
        Some(date) => (date + i64::from(world.cfg.siege.siege_length) * 60_000 - now) / 1000,
        None => (effective_siege_millis(world, castle_id, now) - now) / 1000,
    };
    Some(server_packets::mercenary_castle_war_castle_siege_hud_info(
        castle_id,
        running.is_some(),
        seconds as i32,
    ))
}

/// `SiegeManager.sendSiegeInfo(player)`: the HUD of every castle whose
/// siege starts within a day (`(int)` of the millis, as Java casts) or runs.
pub(crate) fn siege_hud_infos(world: &World, now: i64) -> Vec<Vec<u8>> {
    world
        .castles
        .iter()
        .filter(|c| {
            let diff = (effective_siege_millis(world, c.id, now) - now) as i32;
            (diff > 0 && diff < 86_400_000)
                || world.sieges.get(&c.id).is_some_and(|s| s.in_progress)
        })
        .filter_map(|c| siege_hud_info(world, c.id, now))
        .collect()
}

/// `ExMercenaryCastleWarCastleSiegeHudInfo`: `MercenaryCastleWarCastleSiegeInfo`.
pub(crate) fn handle_siege_hud_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(castle_id) = read_i32(body) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let packet = if castle_exists(world, castle_id) {
        let owner = super::owner_clan_id_opt(world, castle_id).and_then(|id| world.clans.get(&id));
        let attackers = siege_clans(world, castle_id, &[SiegeClanType::Attacker]).len() as i32;
        let defenders = siege_clans(
            world,
            castle_id,
            &[
                SiegeClanType::Owner,
                SiegeClanType::Defender,
                SiegeClanType::DefenderPending,
            ],
        )
        .len() as i32;
        server_packets::mercenary_castle_war_castle_siege_info(
            castle_id,
            Some((
                owner.map_or("-", |c| c.name.as_str()),
                owner.map_or("-", |c| c.leader_name()),
                attackers,
                defenders,
            )),
        )
    } else {
        server_packets::mercenary_castle_war_castle_siege_info(castle_id, None)
    };
    send_to_player(world, oid, packet);
}

/// `ExMercenaryCastleWarCastleSiegeAttackerList`.
pub(crate) fn handle_attacker_list(world: &mut World, client_id: u32, body: &[u8]) {
    let (Some(castle_id), Some(oid)) = (read_i32(body), world.player_oid(client_id)) else {
        return;
    };
    send_attacker_list(world, oid, castle_id);
}

/// `ExMercenaryCastleWarCastleSiegeDefenderList`.
pub(crate) fn handle_defender_list(world: &mut World, client_id: u32, body: &[u8]) {
    let (Some(castle_id), Some(oid)) = (read_i32(body), world.player_oid(client_id)) else {
        return;
    };
    send_defender_list(world, oid, castle_id);
}

/// `ExPledgeMercenaryMemberList`: `MercenaryPledgeMemberList`, nothing for
/// an unknown clan.
pub(crate) fn handle_member_list(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(castle_id), Some(clan_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if !world.clans.contains_key(&clan_id) {
        return;
    }
    let rows: Vec<MercenaryMemberRow> = mercenaries_in_hash_order(world, clan_id)
        .into_iter()
        .map(|m| MercenaryMemberRow {
            // Java's `entry.getKey() == mercenary.getPlayerId()`.
            is_self: true,
            online: world
                .objects
                .get_component::<Player>(&m.player_id)
                .is_some(),
            name: m.name,
            class_id: m.class_id,
        })
        .collect();
    send_to_player(
        world,
        oid,
        server_packets::mercenary_pledge_member_list(castle_id, clan_id, &rows),
    );
}

/// `ExPledgeMercenaryMemberJoin`: type 1 joins `pledgeId` as a mercenary,
/// type 0 leaves it; either answers with both side lists. Nothing while the
/// castle's siege runs.
pub(crate) fn handle_member_join(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(_object_id), Some(kind), Some(castle_id), Some(pledge_id)) =
        (r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    if world.sieges.get(&castle_id).is_some_and(|s| s.in_progress) {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let join = kind == 1;
    if join {
        let Some((level, clan_id)) = world
            .objects
            .get_component::<Player>(&oid)
            .map(|p| (p.level, p.clan_id))
        else {
            return;
        };
        let refusal = if crate::game_loop::party::command_channel::party_id_of(world, oid).is_some()
        {
            Some(sm_ids::A_CHARACTER_WHICH_IS_A_MEMBER_OF_A_PARTY_CANNOT_FILE_A_MERCENARY_REQUEST)
        } else if is_mercenary(world, oid) {
            Some(sm_ids::THE_CHARACTER_IS_PARTICIPATING_AS_A_MERCENARY)
        } else if level < MIN_LEVEL {
            Some(sm_ids::YOUR_CHARACTER_DOES_NOT_MEET_THE_LEVEL_REQUIREMENTS_TO_BE_A_MERCENARY)
        } else if world.clans.contains_key(&clan_id) {
            if clan_id == pledge_id {
                Some(sm_ids::YOU_CANNOT_BE_A_MERCENARY_AT_THE_CLAN_YOU_ARE_A_MEMBER_OF)
            } else if world
                .sieges
                .get(&castle_id)
                .is_some_and(|s| s.is_attacker(clan_id) || s.is_defender(clan_id))
            {
                Some(sm_ids::ATTACKERS_AND_DEFENDERS_CANNOT_BE_RECRUITED_AS_MERCENARIES)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(sm) = refusal {
            send_sm_bare_to_player(world, oid, sm);
            return;
        }
    }
    set_mercenary(world, oid, join, pledge_id);
    send_attacker_list(world, oid, castle_id);
    send_defender_list(world, oid, castle_id);
}

/// `ExCastleWarObserverStart`: watch a running siege from the place of a
/// player on its field.
///
/// Java takes `findAny()` of the siege zone's players, the first of its
/// `ConcurrentHashMap` in hash order; here the first in Java's `HashMap`
/// order of the players found.
pub(crate) fn handle_observer_start(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(castle_id) = read_i32(body) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if crate::game_loop::servitor::servitor_of(world, oid).is_some()
        || crate::game_loop::servitor::pet_of(world, oid).is_some()
    {
        send_sm_bare_to_player(
            world,
            oid,
            sm_ids::YOU_MAY_NOT_OBSERVE_A_SIEGE_WITH_A_SERVITOR_SUMMONED,
        );
        return;
    }
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.on_event)
    {
        crate::game_loop::helpers::send_message(world, client_id, "Cannot use while on an event.");
        return;
    }
    if !castle_exists(world, castle_id)
        || !world.sieges.get(&castle_id).is_some_and(|s| s.in_progress)
    {
        return;
    }
    let Some(zone) =
        world.data.zone_data.zones.iter().find(|z| {
            z.kind == crate::data::zone_data::ZoneKind::Siege && z.castle_id == castle_id
        })
    else {
        return;
    };
    let inside: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&p| crate::game_loop::helpers::in_zone(world, p, zone))
        .collect();
    let Some(&random) = crate::data::pet_data::java_hash_insertion_order(inside).first() else {
        return;
    };
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, random) else {
        return;
    };
    crate::game_loop::space::observation::enter_observer_mode(
        world, client_id, oid, pos.x, pos.y, pos.z,
    );
}

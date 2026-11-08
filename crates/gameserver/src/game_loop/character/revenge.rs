//! Port of the revenge history (`managers/RevengeHistoryManager`,
//! `RevengeHistoryHolder` and the `revenge` client packets).
//!
//! A player killed by another player gets a revenge entry on that killer:
//! five paid looks at where the killer is, five paid teleports to them (Hide,
//! skill 922, cast on the way), for six hours. For 100,000 adena the victim
//! can instead ask their clan, or the top 50 of the character ranking, for
//! help: each gets a shared entry with one teleport to the killer, and the
//! victim's own entry becomes the request.
//!
//! The entries are kept on `World` by character and written whole to
//! `character_revenge_history` every 30 minutes and at shutdown.
//!
//! Java quirks kept:
//! - Entries are matched by name, case-sensitively, while the killer is found
//!   by name ignoring case.
//! - The first look at the killer is free; the next ones cost 50,000, then
//!   100,000 twice, then 200,000. Teleports cost 10, 50, 100, 100 and 200
//!   L-Coins.
//! - A victim who asked for help can no longer use their own teleports.
//! - A clan request also reaches the victim, who is a clan member: they get
//!   a second, shared entry on the same killer, besides their request.
//! - The help request is paid and shared before anyone is reached; with no
//!   clan, or an empty ranking, the adena is spent for nothing.
//! - Six hours after the kill, or after the sharing, an entry expires, but
//!   only when the next kill of that victim or the next save sweeps it.
//! - The list's killer is "online" when any player of that name is in the
//!   world, an unattended shop too.
//!
//! Not kept: Java stops reading the table at a `type` past the enum; here it
//! is clamped.

use std::collections::HashMap;

use commons::network::PacketReader;

use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::data::zone_data::ZoneKind;
use crate::db::{DbCommand, RevengePlayer, RevengeRow};
use crate::game_loop::World;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::space::zones::has_zone_flag;
use crate::model::Player;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};

/// `RevengeType`.
pub(crate) const OWN_HELP_REQUEST: i32 = 0;
pub(crate) const REVENGE: i32 = 1;
pub(crate) const HELP_REQUEST: i32 = 2;

/// `REVENGE_DURATION`: six hours.
const REVENGE_DURATION_MS: i64 = 21_600_000;
/// `HIDE_SKILL`.
const HIDE_SKILL_ID: i32 = 922;
/// `LOCATION_PRICE`, adena.
const LOCATION_PRICE: [i64; 5] = [0, 50_000, 100_000, 100_000, 200_000];
/// `TELEPORT_PRICE`, L-Coins.
const TELEPORT_PRICE: [i64; 5] = [10, 50, 100, 100, 200];
/// `requestHelp`'s fee, adena.
const HELP_PRICE: i64 = 100_000;
/// `teleportToSharedKiller`'s fee, L-Coins.
const SHARED_TELEPORT_PRICE: i64 = 100;

/// The boot load: each character's entries in the table's order.
pub(crate) fn on_loaded(world: &mut World, rows: Vec<(i32, RevengeRow)>) {
    let mut history: HashMap<i32, Vec<RevengeRow>> = HashMap::new();
    for (char_id, row) in rows {
        history.entry(char_id).or_default().push(row);
    }
    world.revenge_history = history;
}

/// Six hours past the kill or the sharing.
fn expired(r: &RevengeRow, now: i64) -> bool {
    (r.kill_time != 0 && r.kill_time + REVENGE_DURATION_MS < now)
        || (r.share_time != 0 && r.share_time + REVENGE_DURATION_MS < now)
}

/// `storeMe`: the expired entries dropped, then the table rewritten.
pub(crate) fn store_me(world: &mut World) {
    store_me_at(world, commons::util::now_millis());
}

pub(crate) fn store_me_at(world: &mut World, now: i64) {
    for history in world.revenge_history.values_mut() {
        history.retain(|r| !expired(r, now));
    }
    let rows: Vec<(i32, RevengeRow)> = world
        .revenge_history
        .iter()
        .flat_map(|(&char_id, history)| history.iter().map(move |r| (char_id, r.clone())))
        .collect();
    let _ = world.db.send(DbCommand::StoreRevengeHistory { rows });
}

/// A player as an entry keeps them.
fn snapshot(world: &World, oid: i32) -> RevengePlayer {
    world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| RevengePlayer {
            name: p.name.clone(),
            clan: crate::game_loop::clans::clan_name_or_empty(world, p.clan_id),
            level: p.level,
            race: p.race,
            class_id: p.class_id,
        })
        .unwrap_or_default()
}

fn name_of(world: &World, oid: i32) -> String {
    world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.name.clone())
        .unwrap_or_default()
}

/// `World.getPlayer(name)` with `isOnline()`: an in-game player or an
/// unattended shop, by name ignoring case.
fn online_player_by_name(world: &World, name: &str) -> Option<i32> {
    crate::game_loop::party::find_player_by_name(world, name)
        .map(|(_, oid)| oid)
        .or_else(|| {
            world.offline_traders.keys().copied().find(|oid| {
                world
                    .objects
                    .get_component::<Player>(oid)
                    .is_some_and(|p| p.name.eq_ignore_ascii_case(name))
            })
        })
}

/// `ExPvpBookShareRevengeList` for one player.
fn send_list(world: &World, oid: i32) {
    let entries: Vec<(&RevengeRow, bool)> = world
        .revenge_history
        .get(&oid)
        .map(|h| {
            h.iter()
                .map(|r| (r, online_player_by_name(world, &r.killer.name).is_some()))
                .collect()
        })
        .unwrap_or_default();
    helpers::send_to_player(world, oid, sp::ex_pvpbook_share_revenge_list(&entries));
}

/// `addNewKill`, from `Player.doDie` for a player's kill (a summon's counts
/// for its owner), not a self-kill.
pub(crate) fn add_new_kill(world: &mut World, victim: i32, killer: i32) {
    add_new_kill_at(world, victim, killer, commons::util::now_millis());
}

pub(crate) fn add_new_kill_at(world: &mut World, victim: i32, killer: i32, now: i64) {
    let killer_snap = snapshot(world, killer);
    let victim_snap = snapshot(world, victim);
    let history = world.revenge_history.entry(victim).or_default();
    history.retain(|r| !expired(r, now));
    if history.iter().any(|r| r.killer.name == killer_snap.name) {
        return;
    }
    let (victim_name, killer_name) = (victim_snap.name.clone(), killer_snap.name.clone());
    history.push(RevengeRow {
        kind: REVENGE,
        killer: killer_snap,
        victim: victim_snap,
        shared: false,
        show_location_remaining: 5,
        teleport_remaining: 5,
        shared_teleport_remaining: 1,
        kill_time: now,
        share_time: 0,
    });
    helpers::send_to_player(
        world,
        victim,
        sp::ex_pvpbook_share_revenge_new_revenge_info(REVENGE, &victim_name, &killer_name),
    );
    send_list(world, victim);
}

/// The index of `oid`'s entry on `killer_name`.
fn entry_on(world: &World, oid: i32, killer_name: &str) -> Option<usize> {
    world
        .revenge_history
        .get(&oid)?
        .iter()
        .position(|r| r.killer.name == killer_name)
}

fn entry_mut(world: &mut World, oid: i32, index: usize) -> Option<&mut RevengeRow> {
    world.revenge_history.get_mut(&oid)?.get_mut(index)
}

fn in_timed_hunting_zone(world: &World, oid: i32) -> bool {
    crate::game_loop::space::timed_hunting::in_timed_hunting_zone(world, oid)
}

fn in_instance(world: &World, oid: i32) -> bool {
    helpers::instance_of(world, oid) != 0
}

/// `RequestExPvpBookShareRevengeList`: the player's own list.
pub(crate) fn handle_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(object_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if object_id == oid {
        send_list(world, oid);
    }
}

/// `RequestExPvpBookShareRevengeKillerLocation` and `locateKiller`.
pub(crate) fn handle_killer_location(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(_victim), Some(killer_name)) = (r.read_sized_string(), r.read_sized_string()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(index) = entry_on(world, oid, &killer_name) else {
        return;
    };
    let Some(killer) = online_player_by_name(world, &killer_name) else {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_ENEMY_IS_OFFLINE_AND_CANNOT_BE_FOUND_RIGHT_NOW,
        );
        return;
    };
    if has_zone_flag(world, killer, ZoneKind::Peace)
        || in_instance(world, killer)
        || in_timed_hunting_zone(world, killer)
        || has_zone_flag(world, killer, ZoneKind::Siege)
        || helpers::is_dead(world, oid)
        || in_instance(world, oid)
        || in_timed_hunting_zone(world, oid)
        || has_zone_flag(world, oid, ZoneKind::Siege)
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_CHARACTER_IS_IN_A_LOCATION_WHERE_IT_IS_IMPOSSIBLE_TO_USE_THIS_FUNCTION,
        );
        return;
    }
    let remaining = world.revenge_history[&oid][index].show_location_remaining;
    if remaining <= 0 {
        return;
    }
    let price = LOCATION_PRICE[(5 - remaining as usize).min(4)];
    if !inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, price, true) {
        return;
    }
    if let Some(r) = entry_mut(world, oid, index) {
        r.show_location_remaining -= 1;
    }
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, killer) else {
        return;
    };
    let name = name_of(world, killer);
    helpers::send_to_player(
        world,
        oid,
        sp::ex_pvpbook_share_revenge_killer_location(&name, pos.x, pos.y, pos.z),
    );
    send_list(world, oid);
}

/// `checkTeleportConditions`.
fn can_teleport(world: &World, client_id: u32, oid: i32, killer: Option<i32>) -> Option<i32> {
    let refuse = |id| {
        helpers::send_sm_bare_to_client(world, client_id, id);
        None
    };
    let Some(killer) = killer else {
        return refuse(sm_ids::THE_ENEMY_IS_OFFLINE_AND_CANNOT_BE_FOUND_RIGHT_NOW);
    };
    let nowhere =
        sm_ids::THE_CHARACTER_IS_IN_A_LOCATION_WHERE_IT_IS_IMPOSSIBLE_TO_USE_THIS_FUNCTION;
    let killer_teleporting = world
        .objects
        .get_component::<Player>(&killer)
        .is_some_and(|p| p.teleporting);
    let no_bookmark = crate::game_loop::space::position::maybe_position(world, killer)
        .is_some_and(|p| world.data.zone_data.no_bookmark_at(p.x, p.y, p.z));
    if killer_teleporting
        || has_zone_flag(world, killer, ZoneKind::Peace)
        || in_instance(world, killer)
        || in_timed_hunting_zone(world, killer)
        || has_zone_flag(world, killer, ZoneKind::Siege)
        || no_bookmark
    {
        return refuse(nowhere);
    }
    if helpers::is_dead(world, killer) {
        return refuse(nowhere);
    }
    if in_instance(world, oid)
        || in_timed_hunting_zone(world, oid)
        || has_zone_flag(world, oid, ZoneKind::Siege)
    {
        return refuse(nowhere);
    }
    if helpers::is_dead(world, oid) {
        return refuse(sm_ids::YOU_CANNOT_USE_TELEPORT_WHILE_YOU_ARE_DEAD);
    }
    if crate::game_loop::combat::has_attack_stance(world, oid)
        || crate::game_loop::skills::abnormal::is_disabled(world, oid)
    {
        return refuse(sm_ids::YOU_CANNOT_TELEPORT_WHILE_IN_COMBAT);
    }
    Some(killer)
}

/// Hide on the player and each of their summons, then the teleport to the
/// killer.
fn hide_and_teleport(world: &mut World, oid: i32, killer: i32) {
    if let Some(skill) = crate::game_loop::skills::skill_by_id(world, HIDE_SKILL_ID, 1) {
        crate::game_loop::skills::effects::apply_skill_effects(world, oid, oid, &skill);
        let summons: Vec<i32> = crate::game_loop::servitor::pet::pet_of(world, oid)
            .into_iter()
            .chain(crate::game_loop::servitor::all_servitors(world, oid))
            .collect();
        for summon in summons {
            crate::game_loop::skills::effects::apply_skill_effects(world, summon, summon, &skill);
        }
    }
    if let Some(pos) = crate::game_loop::space::position::maybe_position(world, killer) {
        crate::game_loop::death::teleport_player(world, oid, pos.x, pos.y, pos.z);
    }
}

/// `RequestExPvpBookShareRevengeTeleportToKiller` and `teleportToKiller`.
pub(crate) fn handle_teleport_to_killer(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(victim_name), Some(killer_name)) = (r.read_sized_string(), r.read_sized_string())
    else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if victim_name != name_of(world, oid) {
        return;
    }
    let Some(index) = entry_on(world, oid, &killer_name) else {
        return;
    };
    if world.revenge_history[&oid][index].shared {
        return;
    }
    let killer = online_player_by_name(world, &killer_name);
    let Some(killer) = can_teleport(world, client_id, oid, killer) else {
        return;
    };
    let remaining = world.revenge_history[&oid][index].teleport_remaining;
    if remaining <= 0 {
        return;
    }
    let price = TELEPORT_PRICE[(5 - remaining as usize).min(4)];
    if !inventory::destroy_item_by_item_id(world, client_id, oid, LCOIN_ID, price, true) {
        return;
    }
    if let Some(r) = entry_mut(world, oid, index) {
        r.teleport_remaining -= 1;
    }
    hide_and_teleport(world, oid, killer);
}

/// `RequestExPvpBookShareRevengeSharedTeleportToKiller` and
/// `teleportToSharedKiller`.
pub(crate) fn handle_shared_teleport_to_killer(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(victim_name), Some(killer_name)) = (r.read_sized_string(), r.read_sized_string())
    else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if name_of(world, oid) == killer_name {
        return;
    }
    let Some(index) = world.revenge_history.get(&oid).and_then(|h| {
        h.iter()
            .position(|r| r.victim.name == victim_name && r.killer.name == killer_name)
    }) else {
        return;
    };
    if !world.revenge_history[&oid][index].shared {
        return;
    }
    let killer = online_player_by_name(world, &killer_name);
    let Some(killer) = can_teleport(world, client_id, oid, killer) else {
        return;
    };
    if world.revenge_history[&oid][index].shared_teleport_remaining <= 0 {
        return;
    }
    if !inventory::destroy_item_by_item_id(
        world,
        client_id,
        oid,
        LCOIN_ID,
        SHARED_TELEPORT_PRICE,
        true,
    ) {
        return;
    }
    if let Some(r) = entry_mut(world, oid, index) {
        r.shared_teleport_remaining -= 1;
    }
    hide_and_teleport(world, oid, killer);
}

/// `RequestExPvpBookShareRevengeReqShareRevengeInfo`.
pub(crate) fn handle_req_share(world: &mut World, client_id: u32, body: &[u8]) {
    handle_req_share_at(world, client_id, body, commons::util::now_millis());
}

pub(crate) fn handle_req_share_at(world: &mut World, client_id: u32, body: &[u8], now: i64) {
    let mut r = PacketReader::new(body);
    let (Some(victim_name), Some(killer_name), Some(kind)) =
        (r.read_sized_string(), r.read_sized_string(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if victim_name != name_of(world, oid) {
        return;
    }
    let Some(killer) = online_player_by_name(world, &killer_name) else {
        helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::S1_CURRENTLY_OFFLINE,
            &[SmParam::Text(killer_name)],
        );
        return;
    };
    request_help(world, client_id, oid, killer, kind, now);
}

/// `requestHelp`: the clan (1) or the ranking's top 50 (2) asked for help.
fn request_help(world: &mut World, client_id: u32, oid: i32, killer: i32, kind: i32, now: i64) {
    let killer_name = name_of(world, killer);
    let Some(index) = entry_on(world, oid, &killer_name) else {
        return;
    };
    if world.revenge_history[&oid][index].shared {
        return;
    }
    if inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, HELP_PRICE, true) {
        let kill_time = {
            let Some(r) = entry_mut(world, oid, index) else {
                return;
            };
            r.shared = true;
            r.kind = OWN_HELP_REQUEST;
            r.share_time = now;
            r.kill_time
        };
        let mut targets = Vec::new();
        if kind == 1 {
            let clan_id = world
                .objects
                .get_component::<Player>(&oid)
                .map_or(0, |p| p.clan_id);
            let members: Vec<i32> = world
                .clans
                .get(&clan_id)
                .map(|c| c.members.iter().map(|m| m.char_id).collect())
                .unwrap_or_default();
            for member in members {
                if world.in_game_player_oids().any(|o| o == member) {
                    targets.push(member);
                } else {
                    save_to_history(world, oid, killer, (oid, index), kill_time, now, member);
                }
            }
        } else if kind == 2 {
            let top: Vec<i32> = world
                .char_ranking
                .list
                .iter()
                .take(50)
                .map(|c| c.char_id)
                .collect();
            for char_id in top {
                if world.objects.has_component::<Player>(&char_id) {
                    targets.push(char_id);
                } else {
                    save_to_history(world, oid, killer, (oid, index), kill_time, now, char_id);
                }
            }
        }
        let victim_name = name_of(world, oid);
        for target in targets {
            if target == killer {
                continue;
            }
            save_to_history(world, oid, killer, (oid, index), kill_time, now, target);
            helpers::send_to_player(
                world,
                target,
                sp::ex_pvpbook_share_revenge_new_revenge_info(
                    HELP_REQUEST,
                    &victim_name,
                    &killer_name,
                ),
            );
            send_list(world, target);
        }
    }
    send_list(world, oid);
}

/// `saveToRevengeHistory`: `target`'s shared entry on the killer, replacing
/// one already there for the same victim (but not the request itself).
fn save_to_history(
    world: &mut World,
    victim: i32,
    killer: i32,
    request: (i32, usize),
    kill_time: i64,
    now: i64,
    target: i32,
) {
    let killer_snap = snapshot(world, killer);
    let victim_snap = snapshot(world, victim);
    let history = world.revenge_history.entry(target).or_default();
    if let Some(i) = history.iter().enumerate().position(|(i, r)| {
        r.victim.name == victim_snap.name
            && r.killer.name == killer_snap.name
            && (target, i) != request
    }) {
        history.remove(i);
    }
    history.push(RevengeRow {
        kind: HELP_REQUEST,
        killer: killer_snap,
        victim: victim_snap,
        shared: true,
        show_location_remaining: 0,
        teleport_remaining: 0,
        shared_teleport_remaining: 1,
        kill_time,
        share_time: now,
    });
}

/// `ExPvpBookList`: Java answers its placeholder `PvpBookList`, one made-up
/// killer killed now, whatever the player's history.
pub(crate) fn handle_pvp_book_list(world: &mut World, client_id: u32) {
    let now_secs = (world.now_millis() / 1000) as i32;
    helpers::send_to_client(world, client_id, sp::pvp_book_list(now_secs));
}

//! Port of `handlers/bypass/npc/FindPvP` — the `FindPvP` bypass
//! (`Custom/FindPvP.ini`'s `EnableFindPvP`), which sends the player to the
//! busiest PvP spot.
//!
//! The spot is the flagged player — not a GM, in no instance, outside peace,
//! active-siege and no-summon-friend zones — with the most flagged players
//! outside peace zones in view (the 3×3×3 regions, any distance). A clicker in a
//! clan is refused when their clan or alliance is already the biggest group
//! there; the player is then teleported within ±150 of the spot, armed with
//! spawn protection and, unless a GM, flagged for `PvPVsPvPTime`.
//!
//! Quirks kept:
//! * the "biggest group" must exceed 2, counting the clicker once plus their
//!   group's members in view of the spot (the spot's own player not included);
//! * a group key is the alliance id, or the clan id when there is none, so a
//!   clanless onlooker counts for nobody;
//! * `World.getPlayers` has no order and ties go to the first one seen, so this
//!   walks the players by object id; likewise a tie between two groups above 2
//!   goes to the lower key, the order Java's `HashMap` of small ints walks;
//! * `startPvPFlag` sets the flag to 1 even when it was blinking.

use crate::data::zone_data::ZoneKind;
use crate::enums::ChatType;
use crate::game_loop::helpers;
use crate::game_loop::space::position::{maybe_position, region_cell_of};
use crate::game_loop::space::zones::has_zone_flag;
use crate::model::Player;
use crate::network::server_packets;
use crate::world::World;
use rand::RngExt;
use std::collections::BTreeMap;

/// The `FindPvP` bypass, from `npc` (Java returns false whatever happens, and
/// `RequestBypassToServer` ignores it).
pub(crate) fn handle_bypass(world: &mut World, client_id: u32, oid: i32, npc: i32) {
    if !world.cfg.custom_misc.find_pvp {
        return;
    }
    let Some(spot) = busiest_flagged_player(world) else {
        whisper(
            world,
            client_id,
            npc,
            "Sorry, I can't find anyone in flag status right now.",
        );
        return;
    };
    if outnumbering(world, oid, spot) {
        whisper(
            world,
            client_id,
            npc,
            "Sorry, your clan/ally is outnumbering the place already so you can't move there.",
        );
        return;
    }
    let Some(pos) = maybe_position(world, spot) else {
        return;
    };
    let (dx, dy) = {
        let mut rng = world.rng.borrow_mut();
        (rng.random_range(0..300), rng.random_range(0..300))
    };
    crate::game_loop::death::teleport_player(world, oid, pos.x + dx - 150, pos.y + dy - 150, pos.z);
    super::spawn_protection::arm(world, oid);
    if !helpers::is_gm(world, oid) {
        let ticks = world.cfg.pvp.pvp_ticks();
        super::pvp::start_pvp_flag(world, oid, ticks);
    }
}

fn whisper(world: &World, client_id: u32, npc: i32, text: &str) {
    let name = crate::game_loop::npc::npc_name_or_empty(world, npc);
    helpers::send_to_client(
        world,
        client_id,
        server_packets::creature_say(0, ChatType::Whisper, &name, text, None, None),
    );
}

/// The players `World.getVisibleObjects(player, Player.class)` returns: the
/// 3×3×3 regions, same instance, at any distance.
fn visible_players(world: &World, oid: i32) -> Vec<i32> {
    let Some(region) = region_cell_of(world, oid) else {
        return Vec::new();
    };
    let instance = helpers::instance_of(world, oid);
    world
        .players_visible_from(region)
        .filter(|&p| p != oid && helpers::instance_of(world, p) == instance)
        .collect()
}

fn busiest_flagged_player(world: &World) -> Option<i32> {
    // `World.getPlayers`: the online players and the offline shops.
    let mut players: Vec<i32> = world
        .clients
        .values()
        .filter_map(|cs| match cs {
            crate::session::ClientSession::InGame(s) => Some(s.player_object_id()),
            _ => None,
        })
        .chain(world.offline_traders.keys().copied())
        .collect();
    players.sort_unstable();
    players.dedup();
    let mut best = None;
    let mut max = -1;
    for plr in players {
        if super::pvp::flag_of(world, plr) == 0
            || helpers::instance_of(world, plr) != 0
            || helpers::is_gm(world, plr)
            || has_zone_flag(world, plr, ZoneKind::Peace)
            || has_zone_flag(world, plr, ZoneKind::Siege)
            || in_no_summon_friend_zone(world, plr)
        {
            continue;
        }
        let count = visible_players(world, plr)
            .into_iter()
            .filter(|&pl| {
                super::pvp::flag_of(world, pl) > 0 && !has_zone_flag(world, pl, ZoneKind::Peace)
            })
            .count() as i32;
        if count > max {
            max = count;
            best = Some(plr);
        }
    }
    best
}

fn in_no_summon_friend_zone(world: &World, oid: i32) -> bool {
    maybe_position(world, oid)
        .is_some_and(|p| world.data.zone_data.in_no_summon_friend_zone(p.x, p.y, p.z))
}

/// The alliance id, or the clan id without one.
fn group_of(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| if p.ally_id == 0 { p.clan_id } else { p.ally_id })
}

/// "Check if the player's clan is already outnumbering the PvP."
fn outnumbering(world: &World, oid: i32, spot: i32) -> bool {
    let in_clan = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.clan_id != 0);
    if !in_clan {
        return false;
    }
    let mine = group_of(world, oid);
    let mut numbers: BTreeMap<i32, i32> = BTreeMap::from([(mine, 1)]);
    for known in visible_players(world, spot) {
        let group = group_of(world, known);
        if group != 0 {
            *numbers.entry(group).or_insert(0) += 1;
        }
    }
    let mut biggest = 0;
    let mut amount = 2;
    for (&group, &count) in &numbers {
        if count > amount {
            biggest = group;
            amount = count;
        }
    }
    biggest == mine
}

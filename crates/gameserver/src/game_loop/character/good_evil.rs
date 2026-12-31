//! The Good-vs-Evil custom (`Custom/FactionSystem.ini`, Java
//! `FactionSystemConfig`): a player picks a side at the faction manager
//! (`scripts::custom::faction_system`), the sides fight each other freely, keep to
//! their own chat, respawn at their base and are balanced at login. Everything
//! here is behind `EnableFactionSystem`, **False on this dist**. (The guild
//! amity points are another thing: [`super::faction`].)
//!
//! Java keeps the online sides in two maps (`World._allGoodPlayers` /
//! `_allEvilPlayers`), filled at `addObject` and by the manager. The port
//! counts the live players instead ([`online_counts`]). **J, fixed**: Java's
//! maps go stale when a player changes sides at the manager (they are added to
//! the new side's map and never taken off the old one, and `removeObject`
//! clears only the side they leave on), so a side switcher counts on both
//! sides until restart. Counting the live state is what the maps mean.

use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;

/// `FactionSystemConfig.FACTION_SYSTEM_ENABLED`.
pub(crate) fn enabled(world: &World) -> bool {
    world.cfg.custom_misc.faction_system_enabled
}

/// A player's side: `Some(true)` good, `Some(false)` evil, `None` for no
/// side or no player. (`setGood`/`setEvil` clear the other flag, so the two
/// are never both set.)
fn side(world: &World, oid: i32) -> Option<bool> {
    let p = world.objects.get_component::<Player>(&oid)?;
    if p.is_good {
        Some(true)
    } else {
        p.is_evil.then_some(false)
    }
}

/// `(a.isGood() && b.isEvil()) || (a.isEvil() && b.isGood())`: the two are on
/// opposite sides. Does not test [`enabled`]; each caller does, as in Java.
pub(crate) fn opposed(world: &World, a: i32, b: i32) -> bool {
    matches!((side(world, a), side(world, b)), (Some(x), Some(y)) if x != y)
}

/// `(a.isGood() && b.isGood()) || (a.isEvil() && b.isEvil())`: the two are
/// on the same side. A player on no side is on no one's side, not even their
/// own (the shout, trade, hero and party-room filters drop the speaker's own
/// line then, as Java does).
pub(crate) fn same_side(world: &World, a: i32, b: i32) -> bool {
    side(world, a).is_some_and(|x| side(world, b) == Some(x))
}

/// The players in the world: the in-game sessions and the offline shops
/// (Java's `World` keeps a detached shop's `Player`, and its faction map with
/// it).
fn world_players(world: &World) -> impl Iterator<Item = i32> + '_ {
    world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
}

/// `getAllGoodPlayers().size()` / `getAllEvilPlayers().size()`.
pub(crate) fn online_counts(world: &World) -> (usize, usize) {
    let mut counts = (0, 0);
    for oid in world_players(world) {
        match side(world, oid) {
            Some(true) => counts.0 += 1,
            Some(false) => counts.1 += 1,
            None => {}
        }
    }
    counts
}

/// The players of one side (`getAllGoodPlayers` / `getAllEvilPlayers`).
pub(crate) fn players_of(world: &World, good: bool) -> Vec<i32> {
    world_players(world)
        .filter(|&oid| side(world, oid) == Some(good))
        .collect()
}

/// `BalanceOnlinePlayers`: joining `good` (or evil) is refused when that side
/// already has `BalancePlayerExceedLimit` more online than the other
/// (`more >= less + limit`). `Some((more, less))`, the two team names for the
/// refusal page, when refused. Tests the balance key, not [`enabled`].
pub(crate) fn balance_refuses(world: &World, good: bool) -> Option<(String, String)> {
    let cfg = &world.cfg.custom_misc;
    if !cfg.faction_balance_online_players {
        return None;
    }
    let (goods, evils) = online_counts(world);
    let (mine, theirs) = if good { (goods, evils) } else { (evils, goods) };
    let limit = cfg.faction_balance_player_exceed_limit;
    (mine.to_i64() >= theirs.to_i64() + i64::from(limit)).then(|| {
        if good {
            (
                cfg.faction_good_team_name.clone(),
                cfg.faction_evil_team_name.clone(),
            )
        } else {
            (
                cfg.faction_evil_team_name.clone(),
                cfg.faction_good_team_name.clone(),
            )
        }
    })
}

/// `MapRegionData.getTeleToLocation`'s faction leg: with the system and
/// `RespawnAtFactionBase` on, a player of a side goes to its base, after the
/// karma, siege and instance legs and ahead of the nearest town.
pub(crate) fn base_location(world: &World, oid: i32) -> Option<(i32, i32, i32)> {
    let cfg = &world.cfg.custom_misc;
    if !cfg.faction_system_enabled || !cfg.faction_respawn_at_base {
        return None;
    }
    side(world, oid).map(|good| {
        if good {
            cfg.faction_good_base_location
        } else {
            cfg.faction_evil_base_location
        }
    })
}

/// `ChatRandomizer.randomize`: the line an opposing listener of general chat
/// sees. Lower-case letters become `Rnd.get(96, 123)`, upper-case
/// `Rnd.get(64, 91)`, space, comma and full stop stay, anything else becomes
/// `Rnd.get(47, 64)` (inclusive bounds, so the odd neighbour character slips
/// in, as in Java). Per UTF-16 unit, as Java's `toCharArray`.
pub(crate) fn randomize(world: &World, text: &str) -> String {
    let draw = |min, max| world.draw_range(min, max).to_u16();
    let units: Vec<u16> = text
        .encode_utf16()
        .map(|c| match c {
            97..=122 => draw(96, 123),
            65..=90 => draw(64, 91),
            32 | 44 | 46 => c,
            _ => draw(47, 64),
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// `EnterWorld`'s faction block, the colour half: a player of a side wears its
/// name and title colour. Applied to the restored player ahead of the first
/// `UserInfo`, so the burst and the spawn broadcast carry it.
pub(crate) fn enter_world_colors(world: &World, player: &mut Player) {
    let cfg = &world.cfg.custom_misc;
    if !cfg.faction_system_enabled {
        return;
    }
    let color = if player.is_good {
        cfg.faction_good_name_color
    } else if player.is_evil {
        cfg.faction_evil_name_color
    } else {
        return;
    };
    player.name_color = color;
    player.title_color = color;
}

/// `EnterWorld`'s faction block, the greeting half: "Welcome …, you are
/// fighting for the … faction." as a system line and a 10 s screen banner.
/// `None` for a player on no side or with the system off.
pub(crate) fn enter_world_greeting(world: &World, player: &Player) -> Option<String> {
    let cfg = &world.cfg.custom_misc;
    if !cfg.faction_system_enabled {
        return None;
    }
    let team = if player.is_good {
        &cfg.faction_good_team_name
    } else if player.is_evil {
        &cfg.faction_evil_team_name
    } else {
        return None;
    };
    Some(format!(
        "Welcome {}, you are fighting for the {team} faction.",
        player.name
    ))
}

/// The faction manager's `selectGoodFaction` / `selectEvilFaction` once the
/// balance has let the player in: `FactionAutoNobless`, `setGood()` /
/// `setEvil()`, the side's colours and its name as the title, the notice, the
/// teleport to the base, and the arrival line to the side's players. The
/// side is written back with the character (`characters.faction`).
///
/// Java tells the arrival to the side's map, which the chooser joins only
/// after the line: a first-time chooser does not hear it, one who picks their
/// own side again does. Kept.
pub(crate) fn choose(world: &mut World, oid: i32, good: bool) {
    let cfg = world.cfg.custom_misc.clone();
    let Some((name, was_on_side)) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| (p.name.clone(), if good { p.is_good } else { p.is_evil }))
    else {
        return;
    };
    if cfg.faction_auto_nobless {
        crate::game_loop::admin::hero::set_noble(world, oid, true);
    }
    let (team, color, base) = if good {
        (
            &cfg.faction_good_team_name,
            cfg.faction_good_name_color,
            cfg.faction_good_base_location,
        )
    } else {
        (
            &cfg.faction_evil_team_name,
            cfg.faction_evil_name_color,
            cfg.faction_evil_base_location,
        )
    };
    let audience: Vec<i32> = players_of(world, good)
        .into_iter()
        .filter(|&p| p != oid || was_on_side)
        .collect();
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.is_good = good;
        p.is_evil = !good;
        p.name_color = color;
        p.title_color = color;
        p.title = data::model::player_title(team);
    }
    crate::game_loop::helpers::send_text(
        world,
        oid,
        &format!("You are now fighting for the {team} faction."),
    );
    let (x, y, z) = base;
    crate::game_loop::combat::death::teleport_player(world, oid, x, y, z);
    let line = format!("{team} faction grows stronger with the arrival of {name}.");
    for p in audience {
        crate::game_loop::helpers::send_text(world, p, &line);
    }
}

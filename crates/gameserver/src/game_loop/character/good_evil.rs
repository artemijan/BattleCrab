use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;

pub(crate) fn enabled(world: &World) -> bool {
    world.cfg.custom_misc.faction_system_enabled
}

fn side(world: &World, oid: i32) -> Option<bool> {
    let p = world.objects.get_component::<Player>(&oid)?;
    if p.is_good {
        Some(true)
    } else {
        p.is_evil.then_some(false)
    }
}

pub(crate) fn opposed(world: &World, a: i32, b: i32) -> bool {
    matches!((side(world, a), side(world, b)), (Some(x), Some(y)) if x != y)
}

/// A player on no side is on no one's side, not even their own, so the shout,
/// trade, hero and party-room filters drop the speaker's own line.
pub(crate) fn same_side(world: &World, a: i32, b: i32) -> bool {
    side(world, a).is_some_and(|x| side(world, b) == Some(x))
}

fn world_players(world: &World) -> impl Iterator<Item = i32> + '_ {
    world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
}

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

pub(crate) fn players_of(world: &World, good: bool) -> Vec<i32> {
    world_players(world)
        .filter(|&oid| side(world, oid) == Some(good))
        .collect()
}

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

/// The replacement ranges are inclusive, so a neighbouring non-letter can slip
/// in. Works per UTF-16 unit.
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

/// The arrival line goes out before the chooser joins the side, so a first-time
/// chooser does not hear it.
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

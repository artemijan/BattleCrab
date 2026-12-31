use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::combat::target;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::castle::CastleSide;
use network::server_packets::sm_ids;
use std::fmt::Write as _;

fn resolve(world: &World, param: &str) -> Option<usize> {
    if param.chars().all(|c| c.is_ascii_digit()) {
        let id: i32 = param.parse().ok()?;
        world.castles.iter().position(|c| c.id == id)
    } else {
        world
            .castles
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(param))
    }
}

fn clanned_target(world: &World, gm_object_id: i32) -> Option<i32> {
    let target = target::current(world, gm_object_id)?;
    world
        .objects
        .get_component::<Player>(&target)
        .filter(|p| p.clan_id != 0)
        .map(|_| target)
}

pub(super) fn admin_castlemanage(
    world: &mut World,
    client_id: u32,
    gm_object_id: i32,
    args: &[&str],
) {
    let Some(param) = args.first() else {
        super::menu::show_admin_html(world, client_id, "castlemanage.htm");
        return;
    };
    let Some(idx) = resolve(world, param) else {
        helpers::send_message(
            world,
            client_id,
            "Invalid parameters! Usage: //castlemanage <castleId[1-9] / castleName>",
        );
        return;
    };
    match args.get(1) {
        None => show_castle_menu(world, client_id, idx),
        Some(&action) => castle_action(world, client_id, gm_object_id, idx, action, &args[2..]),
    }
}

fn show_castle_menu(world: &mut World, client_id: u32, idx: usize) {
    let (castle_id, name, side) = {
        let c = &world.castles[idx];
        (c.id, c.name.clone(), c.side)
    };
    let (owner_name, owner_clan) =
        match crate::game_loop::siege::owner_clan_id_opt(world, castle_id)
            .and_then(|cid| world.clans.get(&cid))
        {
            Some(clan) => (clan.leader_name().to_string(), clan.name.clone()),
            None => ("NPC".to_string(), "NPC".to_string()),
        };
    let r: Vec<(&str, String)> = vec![
        ("castleId", castle_id.to_string()),
        ("castleName", name),
        ("ownerName", owner_name),
        ("ownerClan", owner_clan),
        ("castleSide", side.display().to_string()),
    ];
    super::menu::show_admin_html_replace(world, client_id, "castlemanage_selected.htm", &r);
}

fn castle_action(
    world: &mut World,
    client_id: u32,
    gm_object_id: i32,
    idx: usize,
    action: &str,
    rest: &[&str],
) {
    match action {
        "switchSide" => switch_side(world, client_id, idx),
        "setOwner" => set_owner(world, client_id, gm_object_id, idx, rest),
        "takeCastle" => take_castle(world, client_id, idx),
        "showRegWindow" => {
            let castle_id = world.castles[idx].id;
            crate::game_loop::siege::list_register_clan(world, client_id, gm_object_id, castle_id);
        }
        "addAttacker" => siege_register(world, client_id, gm_object_id, idx, true),
        "addDeffender" => siege_register(world, client_id, gm_object_id, idx, false),
        "removeAttacker" | "removeDeffender" => siege_remove(world, client_id, gm_object_id, idx),
        "startSiege" => start_siege(world, client_id, idx),
        "stopSiege" => stop_siege(world, client_id, idx),
        _ => {}
    }
}

fn switch_side(world: &mut World, client_id: u32, idx: usize) {
    let next = match world.castles[idx].side {
        CastleSide::Dark => Some(CastleSide::Light),
        CastleSide::Light => Some(CastleSide::Dark),
        CastleSide::Neutral => None,
    };
    match next {
        Some(side) => {
            let castle_id = world.castles[idx].id;
            crate::game_loop::siege::side::set_side(world, castle_id, side);
        }
        None => helpers::send_message(
            world,
            client_id,
            "You can't switch sides when is castle neutral!",
        ),
    }
    show_castle_menu(world, client_id, idx);
}

fn set_owner(world: &mut World, client_id: u32, gm_object_id: i32, idx: usize, rest: &[&str]) {
    let castle_id = world.castles[idx].id;
    let Some(target) = clanned_target(world, gm_object_id) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        show_castle_menu(world, client_id, idx);
        return;
    };
    let target_clan_id = clan_of_or_zero(world, target);
    if world
        .clans
        .get(&target_clan_id)
        .is_some_and(|c| c.castle_id > 0)
    {
        helpers::send_message(world, client_id, "This clan already have castle!");
    } else if crate::game_loop::siege::owner_clan_id_opt(world, castle_id).is_some() {
        helpers::send_message(
            world,
            client_id,
            "This castle is already taken by another clan!",
        );
    } else if let Some(side) = rest.first().and_then(|s| s.parse().ok()) {
        crate::game_loop::siege::side::set_side(world, castle_id, side);
        crate::game_loop::siege::capture::set_castle_owner(world, castle_id, target_clan_id);
    } else {
        helpers::send_message(world, client_id, "Invalid parameters!!");
    }
    show_castle_menu(world, client_id, idx);
}

fn take_castle(world: &mut World, client_id: u32, idx: usize) {
    let castle_id = world.castles[idx].id;
    match crate::game_loop::siege::owner_clan_id_opt(world, castle_id) {
        Some(clan_id) => {
            crate::game_loop::siege::capture::remove_castle_owner(world, castle_id, clan_id);
        }
        None => helpers::send_message(world, client_id, "Error during removing castle!"),
    }
    show_castle_menu(world, client_id, idx);
}

fn siege_target(
    world: &World,
    client_id: u32,
    gm_object_id: i32,
    idx: usize,
) -> Option<(i32, i32, i32)> {
    let Some(target) = clanned_target(world, gm_object_id) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return None;
    };
    let castle_id = world.castles[idx].id;
    Some((target, castle_id, clan_of_or_zero(world, target)))
}

/// The refusals go to the target, not the GM. Force skips the registration
/// checks except "already registered" (any castle owner counts) and the silent
/// side caps.
fn siege_register(
    world: &mut World,
    client_id: u32,
    gm_object_id: i32,
    idx: usize,
    attacker: bool,
) {
    let Some((target, castle_id, clan_id)) = siege_target(world, client_id, gm_object_id, idx)
    else {
        return;
    };

    if !attacker && crate::game_loop::siege::owner_clan_id_opt(world, castle_id).is_none() {
        let name = world.castles[idx].name.clone();
        helpers::send_text(
            world,
            target,
            &format!("You cannot register as a defender because {name} is owned by NPC."),
        );
        return;
    }
    let owns_castle = world.clans.get(&clan_id).is_some_and(|c| c.castle_id > 0);
    if owns_castle
        || world
            .sieges
            .get(&castle_id)
            .is_some_and(|s| s.is_registered(clan_id))
    {
        helpers::send_sm_bare_to_player(
            world,
            target,
            sm_ids::YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE,
        );
        return;
    }
    // A full side takes no one, silently.
    let (attackers, defenders) =
        crate::game_loop::siege::registration::side_counts(world, castle_id);
    let settings = &world.data.siege_settings;
    let full = if attacker {
        attackers >= settings.attacker_max_clans
    } else {
        defenders >= settings.defender_max_clans
    };
    if full {
        return;
    }
    crate::game_loop::siege::registration::add_clan(world, castle_id, clan_id, attacker);
}

/// Both removals act on the target's clan, and skip the castle's owner and a
/// clan with no registration here.
fn siege_remove(world: &mut World, client_id: u32, gm_object_id: i32, idx: usize) {
    let Some((_, castle_id, clan_id)) = siege_target(world, client_id, gm_object_id, idx) else {
        return;
    };
    if world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.castle_id == castle_id)
    {
        return;
    }
    crate::game_loop::siege::remove_registration(world, castle_id, clan_id);
}

fn start_siege(world: &mut World, client_id: u32, idx: usize) {
    let castle_id = world.castles[idx].id;
    if world
        .sieges
        .get(&castle_id)
        .is_some_and(data::model::siege::Siege::has_attackers)
    {
        crate::game_loop::siege::start_siege(world, castle_id, commons::util::now_millis());
    } else {
        helpers::send_message(
            world,
            client_id,
            "There is currently not registered any clan for castle siege!",
        );
    }
}

fn stop_siege(world: &mut World, client_id: u32, idx: usize) {
    let castle_id = world.castles[idx].id;
    if world.sieges.get(&castle_id).is_some_and(|s| s.in_progress) {
        crate::game_loop::siege::end_siege(world, castle_id);
    } else {
        helpers::send_message(
            world,
            client_id,
            "Castle siege is not currently in progress!",
        );
    }
    show_castle_menu(world, client_id, idx);
}

pub(super) fn admin_manor(world: &mut World, client_id: u32) {
    use data::model::manor::ManorMode;

    let now = commons::util::now_millis();
    let status = match world.manor.mode() {
        ManorMode::Disabled => "DISABLED",
        ManorMode::Modifiable => "MODIFIABLE",
        ManorMode::Maintenance => "MAINTENANCE",
        ManorMode::Approved => "APPROVED",
    };
    let change = if world.manor.mode() == ManorMode::Disabled {
        "Disabled".to_string()
    } else {
        commons::util::format_day_month_time(super::super::manor::next_mode_change_at(world, now))
    };

    let mut castles: Vec<(i32, String)> = world
        .castles
        .iter()
        .map(|c| (c.id, c.name.clone()))
        .collect();
    castles.sort_by_key(|(id, _)| *id);

    let mut info = String::with_capacity(3400);
    for (castle_id, name) in castles {
        let current = super::super::manor::manor_cost(world, castle_id, false);
        let next = super::super::manor::manor_cost(world, castle_id, true);
        let _ = write!(
            info,
            "<tr><td>Name:</td><td><font color=008000>{name}</font></td></tr>"
        );
        let _ = write!(
            info,
            "<tr><td>Current period cost:</td><td><font color=FF9900>{} Adena</font></td></tr>",
            helpers::format_amount(current)
        );
        let _ = write!(
            info,
            "<tr><td>Next period cost:</td><td><font color=FF9900>{} Adena</font></td></tr>",
            helpers::format_amount(next)
        );
        info.push_str(
            "<tr><td><font color=808080>--------------------------</font></td>\
             <td><font color=808080>--------------------------</font></td></tr>",
        );
    }

    super::menu::show_admin_html_replace(
        world,
        client_id,
        "manor.htm",
        &[
            ("status", status.to_string()),
            ("change", change),
            ("castleInfo", info),
        ],
    );
}

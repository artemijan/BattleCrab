//! `AdminClanHall` — `//clanhall [page=N] [id=N [action=A [actionVal=V]]]`:
//! the paged hall list (`clanhall_list.htm`), one hall's page
//! (`clanhall_detail.htm`) and its buttons (give / take, open / close the
//! doors, teleport inside / outside, remove a function).

use crate::game_loop::clans;
use crate::game_loop::combat::target;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::Position;
use network::server_packets::sm_ids;
use std::fmt::Write as _;

/// `PageBuilder.newBuilder(list, 4, …)`.
const HALLS_PER_PAGE: usize = 4;

/// Java's `parseString`: the first `name=([^\s]+)` anywhere in the command.
fn param<'a>(full: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=");
    let mut from = 0;
    while let Some(at) = full[from..].find(&key) {
        let start = from + at + key.len();
        let value = full[start..]
            .split(char::is_whitespace)
            .next()
            .unwrap_or("");
        if !value.is_empty() {
            return Some(value);
        }
        from = start;
    }
    None
}

/// Java's `parseInt`: [`param`] as a number, `default` when absent or bad.
fn param_int(full: &str, name: &str, default: i32) -> i32 {
    param(full, name)
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// `processBypass`: an id and an action run the action, an id alone opens the
/// hall's page, anything else the list.
pub(super) fn admin_clanhall(world: &mut World, client_id: u32, gm_object_id: i32, full: &str) {
    let page = param_int(full, "page", 0);
    let hall_id = param_int(full, "id", 0);
    match (hall_id > 0, param(full, "action")) {
        (true, Some(action)) => {
            let action_val = param(full, "actionVal");
            do_action(world, client_id, gm_object_id, hall_id, action, action_val);
        }
        (true, None) => send_details(world, client_id, hall_id),
        _ => send_list(world, client_id, page),
    }
}

/// The hall's owning clan's name, if it has one.
fn owner_name(world: &World, hall_id: i32) -> Option<String> {
    let owner_id = world.clan_halls.get(&hall_id)?.owner_id;
    world.clans.get(&owner_id).map(|c| c.name.clone())
}

/// `doAction`, ending on the hall's page (Java re-runs `admin_clanhall id=N`).
/// For a hall that does not exist Java says "does not exist!" here and again
/// on the page it re-opens (J, fixed: once, from the page).
fn do_action(
    world: &mut World,
    client_id: u32,
    gm_object_id: i32,
    hall_id: i32,
    action: &str,
    action_val: Option<&str>,
) {
    if let Some((owner_restart, banish)) = world
        .clan_halls
        .get(&hall_id)
        .map(|h| (h.owner_restart, h.banish))
    {
        match action {
            "openCloseDoors" => {
                if let Some(v) = action_val {
                    // `Boolean.parseBoolean`.
                    let open = v.eq_ignore_ascii_case("true");
                    clans::hall_auction::open_close_hall_doors(world, hall_id, open);
                }
            }
            "teleport" => {
                if let Some(v) = action_val {
                    let loc = match v {
                        "inside" => Some(owner_restart),
                        "outside" => Some(banish),
                        // `player.getLocation()`: a teleport on the spot.
                        _ => world
                            .objects
                            .get_component::<Position>(&gm_object_id)
                            .map(|p| (p.x, p.y, p.z)),
                    };
                    if let Some((x, y, z)) = loc {
                        crate::game_loop::death::teleport_player(world, gm_object_id, x, y, z);
                    }
                }
            }
            "give" => give(world, client_id, gm_object_id, hall_id),
            "take" => {
                if owner_name(world, hall_id).is_some() {
                    clans::hall_auction::revoke_hall(world, hall_id);
                } else {
                    helpers::send_message(
                        world,
                        client_id,
                        "You cannot take Clan Hall which don't have any owner.",
                    );
                }
            }
            // Java's `Integer.parseInt(actionVal)` throws on a missing or bad
            // id and nothing follows; and on success it sends the page twice
            // (J, fixed: no such function, and the page once).
            "cancelFunc" => {
                if let Some(func_id) = action_val.and_then(|v| v.parse::<i32>().ok()) {
                    clans::hall_function::remove_function(world, hall_id, func_id);
                }
            }
            _ => {}
        }
    }
    send_details(world, client_id, hall_id);
}

/// `give`: the targeted player's clan, which must hold no hall. Java sends
/// `THAT_IS_AN_INCORRECT_TARGET` for a clanless target or one whose clan
/// already has a hall and then calls `setOwner` anyway, so the first took the
/// hall away and the second held two (J, fixed: the refusal stops there).
fn give(world: &mut World, client_id: u32, gm_object_id: i32, hall_id: i32) {
    let clan_id = target::current_player(world, gm_object_id)
        .map(|oid| clans::clan_of_or_zero(world, oid))
        .filter(|&clan_id| clan_id != 0 && clans::hideout_of(world, clan_id) == 0);
    match clan_id {
        Some(clan_id) => clans::hall_auction::set_hall_owner(world, hall_id, clan_id),
        None => {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        }
    }
}

/// `sendClanHallList`: the halls by id, four to a page, with the
/// `NextPrevPageHandler` strip past one page (the `%pages%` table itself is
/// there whenever there is a page).
fn send_list(world: &World, client_id: u32, page: i32) {
    let mut halls: Vec<(i32, bool)> = world
        .clan_halls
        .values()
        .map(|h| (h.id, world.clans.contains_key(&h.owner_id)))
        .collect();
    halls.sort_by_key(|&(id, _)| id);
    let pages = halls.len().div_ceil(HALLS_PER_PAGE).to_i32();
    let page_links = if pages > 1 {
        super::spawn::next_prev_pager("bypass -h admin_clanhall", page, pages, " page=")
    } else {
        String::new()
    };
    let current = if page > pages { pages - 1 } else { page };
    let start = (HALLS_PER_PAGE.to_i32() * current).to_usize();
    let mut data = String::new();
    for &(id, owned) in halls.iter().skip(start).take(HALLS_PER_PAGE) {
        let status = if owned {
            "<font color=\"FF9900\">Owned</font>"
        } else {
            "<font color=\"00FF00\">Free</font>"
        };
        let _ = write!(
            data,
            "<table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\">\
             <tr><td align=center fixwidth=\"250\"><font color=\"LEVEL\">&%{id}; ({id})</font></td></tr>\
             </table>\
             <table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\">\
             <tr><td align=center fixwidth=\"83\">Status:</td><td align=center fixwidth=\"83\"></td>\
             <td align=center fixwidth=\"83\">{status}</td></tr>\
             <tr><td align=center fixwidth=\"83\">Location:</td><td align=center fixwidth=\"83\"></td>\
             <td align=center fixwidth=\"83\">&^{id};</td></tr>\
             <tr><td align=center fixwidth=\"83\">Detailed Info:</td><td align=center fixwidth=\"83\"></td>\
             <td align=center fixwidth=\"83\"><button value=\"Show me!\" action=\"bypass -h admin_clanhall id={id}\" \
             width=\"85\" height=\"20\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>\
             </table><br>"
        );
    }
    let pages_html = if pages > 0 {
        format!(
            "<center><table width=\"100%\" cellspacing=0><tr>{page_links}</tr></table></center>"
        )
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "clanhall_list.htm",
        &[("pages", pages_html), ("data", data)],
    );
}

/// `sendClanHallDetails`: owner, grade, size and the rented functions (each
/// with a Remove button); an unknown id says so and opens the list.
fn send_details(world: &World, client_id: u32, hall_id: i32) {
    let Some(grade) = world.clan_halls.get(&hall_id).map(|h| h.grade) else {
        helpers::send_message(
            world,
            client_id,
            &format!("Clan Hall with id {hall_id} does not exist!"),
        );
        send_list(world, client_id, 0);
        return;
    };
    let owner = match owner_name(world, hall_id) {
        Some(name) => format!("<font color=\"FF9900\">{name}</font>"),
        None => "<font color=\"00FF00\">Free</font>".to_string(),
    };
    let mut functions: Vec<(i32, data::model::clan_hall::ActiveFunction)> = world
        .clan_hall_functions
        .get(&hall_id)
        .map_or_default(|f| f.iter().map(|(&id, &func)| (id, func)).collect());
    functions.sort_by_key(|&(id, _)| id);
    let list = if functions.is_empty() {
        "This Clan Hall doesn't have any Function yet.".to_string()
    } else {
        let mut sb = String::from(
            "<table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\"><tr>\
             <td align=center fixwidth=\"40\"><font color=\"LEVEL\">ID</font></td>\
             <td align=center fixwidth=\"200\"><font color=\"LEVEL\">Type</font></td>\
             <td align=center fixwidth=\"40\"><font color=\"LEVEL\">Lvl</font></td>\
             <td align=center fixwidth=\"200\"><font color=\"LEVEL\">End date</font></td>\
             <td align=center fixwidth=\"100\"><font color=\"LEVEL\">Action</font></td>\
             </tr></table><table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\">",
        );
        for (id, func) in functions {
            // `ResidenceFunction.getType()`: NONE without a template.
            let kind = world.data.residence_functions.type_of(id).unwrap_or("NONE");
            // `SimpleDateFormat("dd/MM HH:mm")`, UTC like the port's other
            // formatters.
            let (_, month, day, hour, minute, _) =
                commons::util::civil_from_millis(func.expiration);
            let _ = write!(
                sb,
                "<tr><td align=center fixwidth=\"40\">{id}</td>\
                 <td align=center fixwidth=\"200\">{kind}</td>\
                 <td align=center fixwidth=\"40\">{}</td>\
                 <td align=center fixwidth=\"200\">{day:02}/{month:02} {hour:02}:{minute:02}</td>\
                 <td align=center fixwidth=\"100\"><button value=\"Remove\" \
                 action=\"bypass -h admin_clanhall id={hall_id} action=cancelFunc actionVal={id}\" \
                 width=50 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td></tr>",
                func.level
            );
        }
        sb.push_str("</table>");
        sb
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "clanhall_detail.htm",
        &[
            ("clanHallId", hall_id.to_string()),
            ("clanHallOwner", owner),
            ("clanHallGrade", format!("{} Grade", grade.letter())),
            ("clanHallSize", grade.value().to_string()),
            ("functionList", list),
        ],
    );
}

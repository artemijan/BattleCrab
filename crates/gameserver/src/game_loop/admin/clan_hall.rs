//! `AdminClanHall`, ported against Java: `//clanhall` reads `page=`, `id=`,
//! `action=` and `actionVal=` anywhere in the command ([`admin_clanhall`]).
//!
//! Java's quirks, kept as written:
//!
//! - **Every action ends on the hall's page**: `doAction` re-runs
//!   `//clanhall id=<id>`, so `cancelFunc` that removes a function shows the
//!   page twice, and an unknown hall says "does not exist!" twice before the
//!   list.
//! - **`give` hands the hall over even when it refuses**: a target whose clan
//!   is missing or already has a hall gets `THAT_IS_AN_INCORRECT_TARGET`, and
//!   then `setOwner(targetClan)` runs anyway, freeing the hall for a clanless
//!   target. With no player selected it is the message alone.
//! - **`teleport` with any other value is a teleport to where the GM
//!   stands**; with no value it does nothing.
//! - **`cancelFunc` parses its value outside any `try`**: a missing or bad
//!   one is the handler's `NumberFormatException` line, and no page.
//! - **A bad number for `page=` or `id=` is the default** (0: the list).
//! - Function end dates are `dd/MM HH:mm`, in UTC like the port's other
//!   formatters.

use crate::game_loop::clans::hall_auction;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::space::position::maybe_position;
use crate::model::Player;
use crate::model::clan_hall::ClanHallGrade;
use crate::network::server_packets::sm_ids;
use crate::world::World;

use super::spawn::{scan_int, scan_param};

/// `AdminClanHall.onCommand` → `processBypass`.
pub(super) fn admin_clanhall(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let page = scan_int(full, "page", 0);
    let hall_id = scan_int(full, "id", 0);
    let action = scan_param(full, "action");
    let action_val = scan_param(full, "actionVal");
    if hall_id > 0
        && let Some(action) = action
    {
        do_action(world, client_id, gm, full, hall_id, action, action_val);
    } else if hall_id > 0 {
        send_details(world, client_id, gm, hall_id);
    } else {
        send_list(world, client_id, page);
    }
}

fn do_action(
    world: &mut World,
    client_id: u32,
    gm: i32,
    full: &str,
    hall_id: i32,
    action: &str,
    action_val: Option<&str>,
) {
    if world.clan_halls.contains_key(&hall_id) {
        match action {
            "openCloseDoors" => {
                if let Some(v) = action_val {
                    // `Boolean.parseBoolean`: only "true", any case.
                    hall_auction::open_close_hall_doors(
                        world,
                        hall_id,
                        v.eq_ignore_ascii_case("true"),
                    );
                }
            }
            "teleport" => {
                if let Some(v) = action_val {
                    let loc = {
                        let hall = &world.clan_halls[&hall_id];
                        match v {
                            "inside" => Some(hall.owner_restart),
                            "outside" => Some(hall.banish),
                            _ => maybe_position(world, gm).map(|p| (p.x, p.y, p.z)),
                        }
                    };
                    if let Some((x, y, z)) = loc {
                        crate::game_loop::combat::death::teleport_player(world, gm, x, y, z);
                    }
                }
            }
            "give" => {
                match target::current(world, gm)
                    .filter(|o| world.objects.has_component::<Player>(o))
                {
                    Some(player) => {
                        let clan = crate::game_loop::clans::clan_of(world, player);
                        if clan.is_none_or(|c| crate::game_loop::clans::hideout_of(world, c) != 0) {
                            send_sm_bare_to_client(
                                world,
                                client_id,
                                sm_ids::THAT_IS_AN_INCORRECT_TARGET,
                            );
                        }
                        match clan {
                            Some(c) => hall_auction::set_hall_owner(world, hall_id, c),
                            None => hall_auction::revoke_hall(world, hall_id),
                        }
                    }
                    None => send_sm_bare_to_client(
                        world,
                        client_id,
                        sm_ids::THAT_IS_AN_INCORRECT_TARGET,
                    ),
                }
            }
            "take" => {
                if world.clan_halls[&hall_id].owner_id != 0 {
                    hall_auction::revoke_hall(world, hall_id);
                } else {
                    send_message(
                        world,
                        client_id,
                        "You cannot take Clan Hall which don't have any owner.",
                    );
                }
            }
            "cancelFunc" => {
                let parsed = match action_val {
                    None => Err("Cannot parse null string: null".to_string()),
                    Some(v) => v
                        .parse::<i32>()
                        .map_err(|_| format!("For input string: \"{v}\"")),
                };
                let func_id = match parsed {
                    Ok(id) => id,
                    Err(e) => {
                        super::handler_exception(
                            world,
                            client_id,
                            full,
                            &format!("java.lang.NumberFormatException: {e}"),
                        );
                        return;
                    }
                };
                if crate::game_loop::clans::hall_function::remove_function(world, hall_id, func_id)
                {
                    send_details(world, client_id, gm, hall_id);
                }
            }
            _ => {}
        }
    } else {
        send_message(
            world,
            client_id,
            &format!("Clan Hall with id {hall_id} does not exist!"),
        );
    }
    admin_clanhall(
        world,
        client_id,
        gm,
        &format!("admin_clanhall id={hall_id}"),
    );
}

/// `sendClanHallList`: four halls a page, by residence id.
fn send_list(world: &mut World, client_id: u32, page: i32) {
    const PER_PAGE: usize = 4;
    let mut halls: Vec<(i32, bool)> = world
        .clan_halls
        .values()
        .map(|h| (h.id, h.owner_id != 0))
        .collect();
    halls.sort_by_key(|&(id, _)| id);
    let pages = halls.len().div_ceil(PER_PAGE) as i32;
    // `PageBuilder`: the page floored at 0, clamped past the end only after
    // the strip is drawn.
    let page = page.max(0);
    let current = if page > pages { pages - 1 } else { page };
    let start = (PER_PAGE as i32 * current).max(0) as usize;
    let mut body = String::new();
    for &(id, owned) in halls.iter().skip(start).take(PER_PAGE) {
        let status = if owned {
            "<font color=\"FF9900\">Owned</font>"
        } else {
            "<font color=\"00FF00\">Free</font>"
        };
        body.push_str(&format!(
            "<table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\">\
             <tr><td align=center fixwidth=\"250\"><font color=\"LEVEL\">&%{id}; ({id})</font></td></tr>\
             </table>\
             <table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\">\
             <tr><td align=center fixwidth=\"83\">Status:</td><td align=center fixwidth=\"83\"></td><td align=center fixwidth=\"83\">{status}</td></tr>\
             <tr><td align=center fixwidth=\"83\">Location:</td><td align=center fixwidth=\"83\"></td><td align=center fixwidth=\"83\">&^{id};</td></tr>\
             <tr><td align=center fixwidth=\"83\">Detailed Info:</td><td align=center fixwidth=\"83\"></td><td align=center fixwidth=\"83\"><button value=\"Show me!\" action=\"bypass -h admin_clanhall id={id}\" width=\"85\" height=\"20\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>\
             </table><br>"
        ));
    }
    // The strip only past one page, its table whenever there is a page.
    let strip = if pages > 1 {
        super::spawn::next_prev_pager("bypass -h admin_clanhall", page, pages - 1)
    } else {
        String::new()
    };
    let pager = if pages > 0 {
        format!("<center><table width=\"100%\" cellspacing=0><tr>{strip}</tr></table></center>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "clanhall_list.htm",
        &[("pages", pager), ("data", body)],
    );
}

/// `ClanHallGrade.toString().replace("GRADE_", "")` and `getGradeValue()`.
fn grade(g: ClanHallGrade) -> (&'static str, i32) {
    match g {
        ClanHallGrade::S => ("S", 50),
        ClanHallGrade::A => ("A", 40),
        ClanHallGrade::B => ("B", 30),
        ClanHallGrade::C => ("C", 20),
        ClanHallGrade::D => ("D", 10),
        ClanHallGrade::None => ("NONE", 0),
    }
}

/// `sendClanHallDetails`.
fn send_details(world: &mut World, client_id: u32, gm: i32, hall_id: i32) {
    let Some(hall) = world.clan_halls.get(&hall_id) else {
        send_message(
            world,
            client_id,
            &format!("Clan Hall with id {hall_id} does not exist!"),
        );
        admin_clanhall(world, client_id, gm, "admin_clanhall");
        return;
    };
    let owner = world
        .clans
        .get(&hall.owner_id)
        .filter(|_| hall.owner_id != 0)
        .map_or_else(
            || "<font color=\"00FF00\">Free</font>".to_string(),
            |c| format!("<font color=\"FF9900\">{}</font>", c.name),
        );
    let (grade_name, grade_value) = grade(hall.grade);
    let mut functions: Vec<(i32, i32, i64)> = world
        .clan_hall_functions
        .get(&hall_id)
        .map(|f| {
            f.iter()
                .map(|(&id, a)| (id, a.level, a.expiration))
                .collect()
        })
        .unwrap_or_default();
    functions.sort_by_key(|&(id, ..)| id);
    let mut sb = String::new();
    if functions.is_empty() {
        sb.push_str("This Clan Hall doesn't have any Function yet.");
    } else {
        sb.push_str(
            "<table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\"><tr>\
             <td align=center fixwidth=\"40\"><font color=\"LEVEL\">ID</font></td>\
             <td align=center fixwidth=\"200\"><font color=\"LEVEL\">Type</font></td>\
             <td align=center fixwidth=\"40\"><font color=\"LEVEL\">Lvl</font></td>\
             <td align=center fixwidth=\"200\"><font color=\"LEVEL\">End date</font></td>\
             <td align=center fixwidth=\"100\"><font color=\"LEVEL\">Action</font></td>\
             </tr></table><table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\">",
        );
        for (id, level, expiration) in functions {
            let kind = world.data.residence_functions.type_of(id).unwrap_or("");
            let (_, month, day, h, mi, _) = commons::util::civil_from_millis(expiration);
            sb.push_str(&format!(
                "<tr><td align=center fixwidth=\"40\">{id}</td>\
                 <td align=center fixwidth=\"200\">{kind}</td>\
                 <td align=center fixwidth=\"40\">{level}</td>\
                 <td align=center fixwidth=\"200\">{day:02}/{month:02} {h:02}:{mi:02}</td>\
                 <td align=center fixwidth=\"100\"><button value=\"Remove\" action=\"bypass -h admin_clanhall id={hall_id} action=cancelFunc actionVal={id}\" width=50 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td></tr>"
            ));
        }
        sb.push_str("</table>");
    }
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "clanhall_detail.htm",
        &[
            ("clanHallId", hall_id.to_string()),
            ("clanHallOwner", owner),
            ("clanHallGrade", format!("{grade_name} Grade")),
            ("clanHallSize", grade_value.to_string()),
            ("functionList", sb),
        ],
    );
}

//! `AdminGraciaSeeds`: the Seed of Destruction's state, and its two levers.
//!
//! Round 21: `//set_sodstate` without a number threw in Java (no page); the
//! port showed the menu. The next change time is Java's `Date.toString()`.

use crate::game_loop::upkeep::global_vars;
use crate::scripts::energy_seeds;
use crate::world::World;

/// `//gracia_seeds`, `//kill_tiat` and `//set_sodstate <1-3>`.
pub(super) fn admin_gracia_seeds(world: &mut World, client_id: u32, command: &str, args: &[&str]) {
    match command {
        "admin_kill_tiat" => energy_seeds::tiat_killed(world),
        "admin_set_sodstate" => {
            // `Integer.parseInt(val)`, `val` "" when no number was given.
            let val = args.first().copied().unwrap_or("");
            let Ok(state) = val.parse::<i32>() else {
                super::grand_boss::exec_exception_nfe(world, client_id, command, args, val);
                return;
            };
            // J, fixed: Java stores any number, and a state outside 1-3 is an
            // "Unknown Seed of Destruction state" the seed never leaves.
            if (1..=3).contains(&state) {
                energy_seeds::set_sod_state(world, state);
            }
        }
        _ => {}
    }
    let next = energy_seeds::sod_ends(world).map_or_else(|| "-1".to_string(), java_date_string);
    let kills = global_vars::get_i64(world, energy_seeds::TIAT_KILLS_VAR, 0);
    let replacements = [
        ("sodstate", energy_seeds::sod_state(world).to_string()),
        ("sodtiatkill", kills.to_string()),
        ("sodtime", next),
    ];
    super::menu::show_admin_html_replace(world, client_id, "graciaseeds.htm", &replacements);
}

/// Java `Date.toString()` (`EEE MMM dd HH:mm:ss zzz yyyy`), in UTC like every
/// clock of the port.
fn java_date_string(ms: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (y, m, d, hh, mm, ss) = commons::util::civil_from_millis(ms);
    // 1970-01-01 was a Thursday.
    let weekday = DAYS[ms.div_euclid(86_400_000).rem_euclid(7) as usize];
    let month = MONTHS[(m - 1).clamp(0, 11) as usize];
    format!("{weekday} {month} {d:02} {hh:02}:{mm:02}:{ss:02} UTC {y}")
}

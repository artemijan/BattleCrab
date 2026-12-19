//! `AdminGraciaSeeds`: the Seed of Destruction's state, and its two levers.

use crate::game_loop::upkeep::global_vars;
use crate::scripts::energy_seeds;
use crate::world::World;

/// `//gracia_seeds`, `//kill_tiat` and `//set_sodstate <1-3>`.
pub(super) fn admin_gracia_seeds(world: &mut World, client_id: u32, command: &str, args: &[&str]) {
    match command {
        "admin_kill_tiat" => energy_seeds::tiat_killed(world),
        "admin_set_sodstate" => {
            let state = args.first().and_then(|a| a.parse().ok());
            if let Some(state @ 1..=3) = state {
                energy_seeds::set_sod_state(world, state);
            }
        }
        _ => {}
    }
    let next = energy_seeds::sod_ends(world)
        .map_or_else(|| "-1".to_string(), super::grand_boss::format_epoch_millis);
    let kills = global_vars::get_i64(world, energy_seeds::TIAT_KILLS_VAR, 0);
    let replacements = [
        ("sodstate", energy_seeds::sod_state(world).to_string()),
        ("sodtiatkill", kills.to_string()),
        ("sodtime", next),
    ];
    super::menu::show_admin_html_replace(world, client_id, "graciaseeds.htm", &replacements);
}

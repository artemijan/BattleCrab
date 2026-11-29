//! The SP pouch extract (`RequestExSpExtractInfo`, `RequestExSpExtractItem`):
//! 50M SP and 3M adena for one SP Pouch, five times a day.
//!
//! Java quirks kept: a refused extract answers nothing, the info packet's
//! second adena block asks for 1, and the daily count is a player variable
//! cleared by the daily reset.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::network::server_packets as sp;
use crate::world::World;

/// `Inventory.SP_POUCH`.
const SP_POUCH: i32 = 98232;
/// SP the pouch costs.
const SP_COST: i64 = 50_000_000;
/// Adena the pouch costs.
const ADENA_COST: i64 = 3_000_000;
/// The daily count when the variable is unset.
const DAILY_COUNT: i32 = 5;

/// `PlayerVariables.DAILY_EXTRACT_ITEM + Inventory.SP_POUCH`.
fn daily_key() -> String {
    format!("DAILY_EXTRACT_ITEM{SP_POUCH}")
}

fn remaining(world: &World, player: i32) -> i32 {
    helpers::player_var_int(world, player, &daily_key(), DAILY_COUNT)
}

/// `RequestExSpExtractInfo`.
pub(crate) fn handle_info(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let left = remaining(world, player);
    helpers::send_to_client(world, client_id, sp::ex_sp_extract_info(SP_POUCH, left));
}

/// `RequestExSpExtractItem`.
pub(crate) fn handle_extract(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let sp_held = world
        .objects
        .get_component::<Player>(&player)
        .map_or(0, |p| p.sp);
    if sp_held < SP_COST
        || inventory::adena(world, player) < ADENA_COST
        || remaining(world, player) <= 0
    {
        return;
    }
    crate::game_loop::combat::death::remove_exp_and_sp(world, player, 0, SP_COST);
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    inventory::destroy_item_by_item_id(
        world,
        client_id,
        player,
        crate::data::item_data::ADENA_ID,
        ADENA_COST,
        true,
    );
    inventory::give_reward(world, client_id, player, SP_POUCH, 1);
    let left = remaining(world, player);
    helpers::set_player_var_int(world, player, &daily_key(), left - 1);
    helpers::send_to_client(world, client_id, sp::ex_sp_extract_item(SP_POUCH));
}

/// `DailyResetManager.resetDailyPouchExtract`.
pub(crate) fn reset_daily(world: &mut World) {
    let _ = world
        .db
        .send(crate::db::DbCommand::DeleteCharVarForAll { var: daily_key() });
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        helpers::unset_player_var(world, oid, &daily_key());
    }
    tracing::info!("Daily Pouch Extract Count have been reset.");
}

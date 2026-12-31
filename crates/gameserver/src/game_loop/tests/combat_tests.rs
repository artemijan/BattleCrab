mod attack;
mod death;
mod npc_ai;
mod pvp;
mod siege;
mod siege_capture;
mod siege_defence;
mod siege_engrave;

use super::*;
use crate::game_loop;
use crate::game_loop::npc;

/// Dead player 3001 on client 1 picks this button of the Die window (0: to
/// village, 2: to castle, 4: to the headquarters); where that puts them.
fn restart_at(world: &mut World, choice: i32) -> (i32, i32, i32) {
    handle_request_restart_point(world, 1, &int_body(choice));
    at(world, 3001)
}

/// `npc_id`, on a default template, spawned at `(x, y)`.
fn spawn_plain(world: &mut World, npc_id: i32, (x, y): (i32, i32)) -> i32 {
    let template = data::npc_data::default_template(npc_id);
    world.data.npc_data.insert_for_test(template);
    npc::spawn::spawn_npc_at(world, npc_id, x, y, 0, 0).unwrap()
}

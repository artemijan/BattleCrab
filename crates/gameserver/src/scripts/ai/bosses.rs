//! Java's `scripts/ai/bosses/`: the raid and grand bosses, their lairs and
//! warzones.

use crate::game_loop::combat::death::teleport_to_town;
use crate::game_loop::helpers::{instance_of, is_gm};
use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::npc::death::delete_me;
use crate::game_loop::quests::QuestCtx;
use crate::game_loop::space::zones::open_world_players_in_zone;
use crate::game_loop::world::World;
use commons::unsigned::ToUnsigned;

pub(in crate::scripts) mod anais;
pub(crate) mod anakim_and_lilith;
pub mod antharas_heart;
pub mod baium;
pub mod balok;
pub mod baylor;
pub(crate) mod beleth;
pub(in crate::scripts) mod core_cube;
pub mod freya;
pub mod frintezza;
pub(crate) mod helios;
pub mod istina;
pub(crate) mod kelbim;
pub mod kimerian;
pub(crate) mod lindvior;
pub mod octavis;
pub(in crate::scripts) mod orfen;
pub(crate) mod queen_shyeed;
pub(crate) mod ramona;
pub mod sailren_altar;
pub mod spezion;
pub mod tauti;
pub mod teredor;
pub mod tiat;
pub(crate) mod trasken;
pub mod zaken;

/// A fight in the open world is over: `script`'s `tasks` end, and the monsters
/// it brought go, all `but` one.
fn clear_fight(
    world: &mut World,
    script: &'static str,
    tasks: &[&str],
    monsters: &[i32],
    but: i32,
) {
    for task in tasks {
        world.script_timers.cancel(script, task);
    }
    delete_monsters(world, monsters, but);
}

/// The raid of an open-world fight is over: its `monsters` go, and whoever is
/// in its `zone` is sent to town.
fn clear_raid(world: &mut World, monsters: &[i32], zone: i32) {
    delete_monsters(world, monsters, 0);
    for player in open_world_players_in_zone(world, zone) {
        let pick = world.roll(i32::MAX).to_usize();
        teleport_to_town(world, player, pick);
    }
}

/// Every one of `monsters` in the open world goes, all `but` one.
fn delete_monsters(world: &mut World, monsters: &[i32], but: i32) {
    for &npc_id in monsters {
        for oid in world.npcs_with_id(npc_id).to_vec() {
            if oid != but && instance_of(world, oid) == 0 {
                delete_me(world, oid);
            }
        }
    }
}

/// A GM goes in at `entrance` whatever the boss's `status`, and wakes one that
/// waits with `begin`. Whether the player is a GM.
fn gm_goes_in(
    ctx: &mut QuestCtx,
    status: i32,
    (x, y, z): (i32, i32, i32),
    begin: fn(&mut QuestCtx),
) -> bool {
    if !is_gm(ctx.world, ctx.player) {
        return false;
    }
    ctx.teleport_scattered(x, y, z);
    if status == grand_boss::ALIVE {
        begin(ctx);
    }
    true
}

/// Everyone the player leads, to go in to a boss that waits; `away` answers
/// when it does not, and `not_leading` a player who leads nobody.
fn led_to_boss(
    ctx: &QuestCtx,
    status: i32,
    away: &str,
    not_leading: &str,
) -> Result<Vec<i32>, String> {
    if status != grand_boss::ALIVE {
        return Err(away.to_string());
    }
    if !ctx.leads_group() {
        return Err(not_leading.to_string());
    }
    Ok(ctx.players_for_each(true, true))
}

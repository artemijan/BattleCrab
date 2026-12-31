//! Java's `scripts/ai/bosses/`: the raid and grand bosses, their lairs and
//! warzones.

use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::death::delete_me;
use crate::game_loop::world::World;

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
    for &npc_id in monsters {
        for oid in world.npcs_with_id(npc_id).to_vec() {
            if oid != but && instance_of(world, oid) == 0 {
                delete_me(world, oid);
            }
        }
    }
}

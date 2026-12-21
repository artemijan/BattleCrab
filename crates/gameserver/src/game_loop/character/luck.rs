//! `Player.tryLuck` — Lady Luck. A roll against the player's LUC bonus that,
//! when it comes up, fires Lucky Clover (18103) on them and turns the
//! outcome it was asked about into a success.
//!
//! Java calls it from crafting, enchanting, Plunder and the NPC drop roll;
//! only the craft requests call it here so far.

use crate::game_loop::helpers::send_sm_to_player;
use crate::model::components::stats::BaseStats;
use crate::model::stats::BaseStat;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// `CommonSkill.LUCKY_CLOVER`.
const LUCKY_CLOVER: (i32, i32) = (18103, 1);

/// Java `Player.tryLuck()`. The roll is always drawn; the clover's reuse is
/// checked only when it comes up, as Java's `&&` does. A lucky player casts
/// the clover on themselves and is told so.
///
/// The reuse check never refuses, in Java as here: it reads the reuse
/// *timestamp*, and the trigger cast only *disables* the clover for its 1.5 s
/// (`disableSkill`), which leaves no timestamp behind.
pub(crate) fn try_luck(world: &mut World, player_oid: i32) -> bool {
    let luc = world
        .objects
        .get_component::<BaseStats>(&player_oid)
        .map_or(0, |b| b.luc);
    let chance =
        world.data.stat_bonus.bonus(BaseStat::Luc, luc) * world.cfg.rates.lucky_chance_multiplier;
    if world.roll_f64() * 100.0 >= chance {
        return false;
    }
    let Some(clover) = world
        .data
        .skill_data
        .get(LUCKY_CLOVER.0, LUCKY_CLOVER.1)
        .cloned()
    else {
        return false;
    };
    if crate::game_loop::skills::cast::has_skill_reuse(world, player_oid, &clover) {
        return false;
    }
    crate::game_loop::skills::cast::trigger_cast(world, player_oid, player_oid, clover);
    send_sm_to_player(world, player_oid, sm_ids::LADY_LUCK_SMILES_UPON_YOU, &[]);
    true
}

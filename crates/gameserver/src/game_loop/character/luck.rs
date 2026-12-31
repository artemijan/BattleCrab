use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::world::World;
use data::model::components::stats::BaseStats;
use data::model::stats::BaseStat;
use network::server_packets::sm_ids;

const LUCKY_CLOVER: (i32, i32) = (18103, 1);

/// The clover reuse check never refuses: the trigger cast only disables the
/// skill, which leaves no reuse timestamp.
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

//! The scripts' side of [`ScriptHooks`]: which script answers each of the
//! engine's direct calls. [`super::install`] puts [`HOOKS`] in the world.

use super::{
    ai::areas::ancient_city_arcan::arcan_city, ai::areas::area_scenes,
    ai::areas::beast_farm::baby_pets, ai::areas::fantasy_isle, ai::areas::forge_of_the_gods,
    ai::areas::gainak_underground::gainak_siege,
    ai::areas::hellbound_island::beleths_magic_circle::enchanted_megaliths,
    ai::areas::imperial_tomb::four_sepulchers, ai::areas::primeval_isle,
    ai::areas::raiders_crossroads::nerva_prison, ai::areas::rune::rune_castle::venom,
    ai::areas::seed_of_annihilation, ai::areas::sel_mahum_training_grounds::sel_mahum,
    ai::areas::talking_island::harnak_ruins, ai::areas::talking_island::ye_segira_teleport_device,
    ai::bosses::anakim_and_lilith, ai::bosses::beleth, ai::bosses::helios, ai::bosses::kelbim,
    ai::bosses::queen_shyeed, ai::bosses::ramona, ai::bosses::trasken, ai::others::energy_seeds,
    ai::others::provisional_halls, ai::others::servitors::sin_eater, custom::faction_system,
    events::saving_santa, events::seasonal_events, instances::pailaka_injured_dragon,
};
use crate::game_loop::script_hooks::ScriptHooks;
use crate::game_loop::world::World;

pub(crate) static HOOKS: ScriptHooks = ScriptHooks {
    on_global_vars_loaded: &[
        provisional_halls::restore_resets,
        energy_seeds::start,
        ramona::start,
        beleth::restore_coffin,
        queen_shyeed::start,
        seed_of_annihilation::start,
        enchanted_megaliths::start,
        venom::start,
    ],
    spawn_at_boot: &[
        nerva_prison::spawn_at_boot,
        fantasy_isle::start,
        arcan_city::start,
        four_sepulchers::start,
        gainak_siege::start,
        area_scenes::await_lindvior,
        forge_of_the_gods::spawn_rooney,
        faction_system::spawn_at_boot,
    ],
    sin_eater_talk_beat: sin_eater::handle_talk_beat,
    sprigant_trap: primeval_isle::handle_sprigant_trap,
    trex_attack: primeval_isle::handle_trex_attack,
    four_sepulchers_victim_flee: four_sepulchers::handle_victim_flee,
    four_sepulchers_remove_petrify: four_sepulchers::handle_remove_petrify,
    baby_pet_heal_tick: baby_pets::handle_heal_tick,
    on_pet_summoned,
    is_sin_eater: sin_eater::is_sin_eater,
    on_pet_death: sin_eater::on_death,
    on_summon_talk: sin_eater::on_summon_talk,
    on_npc_attacked: sin_eater::on_attacked,
    on_player_killed: gainak_siege::on_player_death,
    apply_war: gainak_siege::apply_war,
    on_battlefield_at_war: gainak_siege::on_battlefield_at_war,
    weekly_boss_returns_in: anakim_and_lilith::returns_in,
    weekly_boss_reset: anakim_and_lilith::reset,
    helios_reset: helios::reset,
    kelbim_reset: kelbim::reset,
    beleth_reset: beleth::reset,
    trasken_admin_respawn: trasken::admin_respawn,
    trasken_admin_abort: trasken::admin_abort,
    on_siege_start: venom::on_siege_start,
    on_siege_finish: venom::on_siege_finish,
    zone_energy: seed_of_annihilation::energy_of_zone,
    sod_state: energy_seeds::sod_state,
    admin_gracia_seeds: energy_seeds::admin_gracia_seeds,
    who_spawns: harnak_ruins::who_spawns,
    may_stand: enchanted_megaliths::may_stand,
    player_create_listeners: &[ye_segira_teleport_device::on_player_create],
    long_time_event_started,
    on_faction_call,
};

fn on_pet_summoned(world: &mut World, pet_oid: i32) {
    // `ai/others/Servitors/SinEater.onSummonSpawn` — the one pet with a voice.
    sin_eater::on_spawn(world, pet_oid);
    // `ai/areas/BeastFarm/BabyPets.onSummonSpawn` — the three baby pets heal
    // their owner on a 5 s timer. A no-op for every other species.
    baby_pets::on_summon_spawn(world, pet_oid);
}

/// The long-time events whose script does more than spawn and announce.
fn long_time_event_started(world: &mut World, script: &str) {
    match script {
        "HappyHours" => seasonal_events::start_happy_hours(world),
        "SavingSanta" => saving_santa::start(world),
        _ => {}
    }
}

/// Sel Mahum's faction call, then the Pailaka warriors', who strike back and
/// take the call over.
fn on_faction_call(
    world: &mut World,
    recruit_template: i32,
    recruit_oid: i32,
    attacker_oid: i32,
) -> bool {
    sel_mahum::on_faction_call(world, recruit_template, recruit_oid);
    if pailaka_injured_dragon::WARRIORS.contains(&recruit_template) {
        pailaka_injured_dragon::strike_back(world, recruit_oid, attacker_oid);
        return true;
    }
    false
}

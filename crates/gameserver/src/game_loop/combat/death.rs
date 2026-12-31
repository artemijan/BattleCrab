mod player_death;
mod progression;
pub(crate) mod restart;
mod resurrect;
mod rewards;
pub(crate) mod shilens_breath;

#[cfg(test)]
pub(crate) use player_death::apply_death_exp_penalty_ex;

#[cfg(test)]
pub(crate) use player_death::stop_effects_on_death_for_test;
pub(crate) use player_death::{apply_death_exp_penalty, is_lucky, player_do_die};

#[cfg(test)]
pub(crate) use progression::check_player_skills;
pub(crate) use progression::reward_skills;
pub(crate) use progression::{
    add_exp_and_sp, add_level, cap_level, consume_kill_vitality, level_for_exp,
    maybe_skill_remove_on_delevel, new_skill_count, notify_new_skills, overhit_bonus,
    race_skill_grants, remove_exp_and_sp, reward_skill_grants, set_level, stop_replaced_toggles,
};
pub(crate) use restart::{
    TELEPORT_WATCHDOG_PERIOD, castle_restart, die_options, fort_restart, handle_appearing,
    handle_request_restart_point, teleport_player, teleport_player_headed,
    teleport_player_scattered, teleport_to_object, teleport_to_siege_flag, teleport_to_town,
    teleport_watchdog_tick,
};
pub(crate) use resurrect::{do_revive_power, do_revive_with, pet_do_revive};

pub(crate) use resurrect::{award_raid_points, do_revive, handle_revive_answer, revive_request};

pub(crate) use rewards::{drops::PremiumDropRate, drops::premium_drop_mult};

pub(crate) use rewards::{
    calculate_rewards, death_drop::on_die_drop_item, drops::roll_spoil_drops, give_item,
};
#[cfg(test)]
pub(crate) use rewards::{
    drops::auto_loots_for_test, drops::chest_drop_template, drops::roll_drops,
};

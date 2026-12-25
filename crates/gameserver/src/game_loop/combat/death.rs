//! Death, decay/respawn, rewards (XP/SP/level-ups, drops), and the
//! die → "to village" → teleport → revive loop (G9).
//!
//! Java counterparts: `Creature.doDie`/`Npc.doDie`/`Player.doDie`,
//! `DecayTaskManager`/`RespawnTaskManager`/`Spawn.decreaseCount`,
//! `Attackable.calculateRewards` + `NpcTemplate.calculateDrops`,
//! `PlayerStat.addExpAndSp`/`addLevel`, `Player.calculateDeathExpPenalty`,
//! `RequestRestartPoint`/`Appearing`/`Player.doRevive`.
//!
//! This file keeps the NPC side of dying — `npc_do_die`, decay, respawn,
//! relocate. The rest is split by phase and re-exported, so callers keep
//! saying `death::…`:
//!
//! - `rewards` — `calculate_rewards`: XP/SP shares, drops, spoil, and the
//!   corpse item drop.
//! - `progression` — exp/SP award and loss, level changes, and the skill
//!   grants/removals that follow a level change.
//! - `player_death` — `player_do_die` and the death XP penalty.
//! - `restart` — the "to village" choice: die options, clan-hall and siege
//!   restart points, the teleport itself and its watchdog.
//! - `resurrect` — revive requests/answers, the restore percentages, pet
//!   revive, and raid points.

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
    drops::auto_loots_for_test, drops::chest_drop_template_for_test,
    drops::roll_champion_drops_for_test, drops::roll_drops_for_test,
    drops::roll_spoil_drops_for_test,
};

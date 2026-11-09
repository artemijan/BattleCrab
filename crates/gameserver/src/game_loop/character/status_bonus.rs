//! Stat points: `ExSetStatusBonus` (0xD0:0x194), `ExResetStatusBonus`
//! (0xD0:0x195) and `Player.calculateStatIncreaseSkills`.
//!
//! From level 76 a player has one point per level past 75 plus one per
//! elixir drunk (`ELIXIRS_AVAILABLE`, raised by `ELIXIR_USAGE_LIMIT`). The
//! points spent on each base stat are the `STAT_STR` … `STAT_MEN` variables,
//! which `BaseStatFinalizer` adds to the base value
//! (`stat_finalize::compose_base_stats`).
//!
//! As Java writes it:
//! - nothing ever writes `STAT_POINTS`, so the spent total `ExSetStatusBonus`
//!   checks against is always 0: every request may spend up to the full
//!   allowance again, whatever is already spent;
//! - the reset sets `ELIXIRS_AVAILABLE` to its own value, which only writes
//!   an absent one as 0;
//! - `updateUserInfo` also sends `ExUserViewInfoParameter` and the two
//!   `ExUserInfoAdd*Defend` packets, which this port does not have; the
//!   `UserInfo` goes alone.
//!
//! The stat-increase skills (45191–45196) follow the final STR, INT, DEX, WIT,
//! CON and MEN, one second after a pass is asked for; a pass already pending
//! swallows the request. Java asks from `EnterWorld`, from the two requests,
//! and from `broadcastModifiedStats` when a base stat moved; here the last is
//! [`on_stats_recomputed`], at the end of every stat refold.

use commons::network::PacketReader;

use crate::data::item_data::LCOIN_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::components::player::{ELIXIRS_AVAILABLE, PlayerVariables, STAT_POINT_KEYS};
use crate::model::components::stats::{BaseStats, StatIncreaseSeen, StatIncreaseSkillPending};
use crate::network::server_packets::sm_ids;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// `PlayerVariables.STAT_POINTS`.
const STAT_POINTS: &str = "STAT_POINTS";

/// `calculateStatIncreaseSkills`' order: the skill and its three tiers' lower
/// bounds, for STR, INT, DEX, WIT, CON and MEN.
const INCREASE_SKILLS: [(i32, [i32; 3]); 6] = [
    (45191, [60, 70, 90]),
    (45192, [60, 70, 90]),
    (45193, [50, 60, 80]),
    (45194, [40, 50, 70]),
    (45195, [50, 65, 90]),
    (45196, [45, 60, 85]),
];

/// The final STR, INT, DEX, WIT, CON, MEN, in [`INCREASE_SKILLS`]' order.
fn final_stats(world: &World, oid: i32) -> Option<[i32; 6]> {
    world
        .objects
        .get_component::<BaseStats>(&oid)
        .map(|b| [b.str_, b.int_, b.dex, b.wit, b.con, b.men])
}

fn var(world: &World, oid: i32, key: &str) -> i32 {
    helpers::player_var_int(world, oid, key, 0)
}

/// `recalculateStats(true)` after the points moved: the base stats composed
/// again, then the stats and caps.
fn recompose(world: &mut World, oid: i32) {
    if let Some(base) = crate::model::stat_finalize::compose_base_stats(world, oid) {
        world.objects.add_components(&oid, base);
    }
    helpers::recalculate_player_stats_and_vitals(world, oid);
}

/// `ExSetStatusBonus`: two unknown shorts, then the points to add to STR,
/// DEX, CON, INT, WIT and MEN.
pub(crate) fn handle_set_status_bonus(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(add) = (|| {
        r.read_i16()?;
        r.read_i16()?;
        let mut v = [0i32; 6];
        for x in &mut v {
            *x = i32::from(r.read_i16()?);
        }
        Some(v)
    })() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if add.iter().any(|&p| p < 0) {
        return;
    }
    let used = var(world, oid, STAT_POINTS);
    let effect_bonus =
        helpers::stat_value(world, oid, crate::model::stats::Stat::ElixirUsageLimit, 0.0) as i32;
    let elixirs = var(world, oid, ELIXIRS_AVAILABLE) + effect_bonus;
    let level = helpers::level_of(world, oid).unwrap_or(0);
    let current: i32 = add.iter().sum();
    let possible = if level < 76 {
        0
    } else {
        (level - 75 + elixirs) - used
    };
    if possible <= 0 || current > possible {
        return;
    }
    if let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&oid) {
        for (key, points) in STAT_POINT_KEYS.into_iter().zip(add) {
            if points > 0 {
                let spent = vars.get_int(key, 0);
                vars.set_int(key, spent + points);
            }
        }
    }
    recompose(world, oid);
    calculate_stat_increase_skills(world, oid);
    crate::game_loop::character::player_info::update_user_info(world, oid);
}

/// `ExResetStatusBonus`'s fee by points spent: (L-Coin, adena).
fn reset_fee(points: i32) -> (i64, i64) {
    match points {
        ..6 => (200, 200_000),
        6..11 => (300, 500_000),
        11..16 => (400, 1_000_000),
        16..21 => (500, 2_000_000),
        21..26 => (600, 5_000_000),
        _ => (700, 10_000_000),
    }
}

/// `ExResetStatusBonus`: every spent point back, for a fee by how many.
pub(crate) fn handle_reset_status_bonus(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let points: i32 = STAT_POINT_KEYS.iter().map(|k| var(world, oid, k)).sum();
    let (lcoin_cost, adena_cost) = reset_fee(points);
    if inventory::adena(world, oid) < adena_cost
        || inventory::count_of(world, oid, LCOIN_ID) < lcoin_cost
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION,
        );
        return;
    }
    if !(inventory::destroy_item_by_item_id(
        world,
        client_id,
        oid,
        crate::data::item_data::ADENA_ID,
        adena_cost,
        true,
    ) && inventory::destroy_item_by_item_id(world, client_id, oid, LCOIN_ID, lcoin_cost, true))
    {
        return;
    }
    if let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&oid) {
        vars.remove(STAT_POINTS);
        for key in STAT_POINT_KEYS {
            vars.remove(key);
        }
        let elixirs = vars.get_int(ELIXIRS_AVAILABLE, 0);
        vars.set_int(ELIXIRS_AVAILABLE, elixirs);
    }
    recompose(world, oid);
    calculate_stat_increase_skills(world, oid);
    crate::game_loop::character::player_info::update_user_info(world, oid);
}

/// `Player.calculateStatIncreaseSkills`: a pass one second out, unless one
/// is already on its way.
pub(crate) fn calculate_stat_increase_skills(world: &mut World, oid: i32) {
    if world
        .objects
        .has_component::<StatIncreaseSkillPending>(&oid)
    {
        return;
    }
    world.objects.add_components(&oid, StatIncreaseSkillPending);
    crate::game_loop::time::schedule_in_ms(
        world,
        1000,
        ScheduledTask::StatIncreaseSkills { object_id: oid },
    );
}

/// `broadcastModifiedStats`' `STAT_*` case: a refold that moved a final base
/// stat asks for a pass. Players only.
pub(crate) fn on_stats_recomputed(world: &mut World, oid: i32) {
    if !world.objects.has_component::<crate::model::Player>(&oid) {
        return;
    }
    let Some(now) = final_stats(world, oid) else {
        return;
    };
    if world
        .objects
        .get_component::<StatIncreaseSeen>(&oid)
        .is_some_and(|seen| seen.0 == now)
    {
        return;
    }
    world.objects.add_components(&oid, StatIncreaseSeen(now));
    calculate_stat_increase_skills(world, oid);
}

/// The scheduled pass: each stat's skill at the tier its final value reaches,
/// or gone below the first; the skill list resent when one moved.
pub(crate) fn run_stat_increase_skills(world: &mut World, oid: i32) {
    world
        .objects
        .remove_component::<StatIncreaseSkillPending>(&oid);
    let Some(stats) = final_stats(world, oid) else {
        return;
    };
    let mut update = false;
    for ((skill_id, bounds), value) in INCREASE_SKILLS.into_iter().zip(stats) {
        let held =
            crate::game_loop::skills::cast::known_skill_level(world, oid, skill_id).unwrap_or(0);
        let tier = bounds.iter().take_while(|&&b| value >= b).count() as i32;
        if tier > 0 {
            if held != tier {
                crate::game_loop::skills::remove_unstored_or_known_skill(world, oid, skill_id);
                crate::game_loop::skills::add_unstored_skill(world, oid, skill_id, tier);
                update = true;
            }
        } else if held > 0 {
            crate::game_loop::skills::remove_unstored_or_known_skill(world, oid, skill_id);
            update = true;
        }
    }
    if update {
        // `addSkill`/`removeSkill` move a passive's stats at once.
        crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
        if let Some(pkt) = helpers::skill_list_packet(world, oid, 0) {
            helpers::send_to_player(world, oid, pkt);
        }
    }
}

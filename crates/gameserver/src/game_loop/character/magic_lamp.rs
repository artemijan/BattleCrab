//! Port of the magic lamp (`managers/MagicLampManager` and the
//! `MagicLampExpRate` / `ModifyMagicLampPoints` effects).
//!
//! With `MagicLampEnabled`, a kill that pays exp with the vitality rate
//! charges the lamp (player variable `MAGIC_LAMP_EXP`), and a party kill
//! charges each member who earned exp. Once the charge reaches
//! `MagicLampMaxLevelExp`, the lamp fires: one lamp from
//! `MagicLampData.xml` for the player's level, its exp and sp given, and
//! its visual skill cast. The charge keeps the remainder.
//!
//! Java quirks kept:
//! - The charge reads `MAGIC_LAMP_EXP_RATE` with `getMul`, but
//!   `MagicLampExpRate` only adds to it, so the effect never changes the
//!   charge; it only shows in `ExMagicLampInfo`'s bonus fields.
//! - A charge is at least the level's share of the full lamp, whatever the
//!   kill's exp, before the level difference and the bonuses.
//! - A charge past twice the full lamp still fires one lamp.
//! - The `ExMagicLampInfo` sent with a fired lamp still shows the old
//!   charge; the one after it shows the new.
//! - The lamps are tried in file order, each at its chance, until one
//!   wins, so RED's 20% is taken first and GREEN's 10% is the remainder's.
//! - `MagicLampExpRate`'s pump sends `ExMagicLampInfo`, lamp on or off; here
//!   it goes after each stat recompute of a player holding one.
//!
//! Not kept: Java loops for ever when no lamp covers the player's level
//! (every level up to 999 is covered on this dist); here no lamp fires.

use crate::game_loop::World;
use crate::game_loop::helpers;
use crate::model::components::player::PlayerVariables;
use crate::model::components::stats::StatModifiers;
use crate::model::stat_finalize::finalize;
use crate::model::stats::Stat;
use crate::network::server_packets as sp;

/// `PlayerVariables.MAGIC_LAMP_EXP`: the lamp's charge.
pub(crate) const MAGIC_LAMP_EXP: &str = "MAGIC_LAMP_EXP";

/// `CommonSkill.RED_LAMP` … `GREEN_LAMP`, level 1, by grade 1 to 4.
const LAMP_SKILLS: [i32; 4] = [52038, 52039, 52040, 52041];

/// `new ExMagicLampInfo(player)`, from the character's variables and
/// stats; the bundle's at enter-world.
pub(crate) fn info_packet(vars: &PlayerVariables, mods: &StatModifiers) -> Vec<u8> {
    sp::ex_magic_lamp_info(
        vars.get_int(MAGIC_LAMP_EXP, 0) / 10,
        finalize(mods, Stat::LampBonusBuffsCount, 0.0) as i32,
        finalize(mods, Stat::LampBonusExp, 0.0) as i32,
    )
}

fn send_info(world: &World, oid: i32) {
    let packet = {
        let (Some(vars), Some(mods)) = (
            world.objects.get_component::<PlayerVariables>(&oid),
            world.objects.get_component::<StatModifiers>(&oid),
        ) else {
            return;
        };
        info_packet(vars, mods)
    };
    helpers::send_to_player(world, oid, packet);
}

/// `MagicLampExpRate.pump`'s packet, after a stat recompute: a player
/// holding the effect hears the lamp's info.
pub(crate) fn on_stats_recomputed(world: &World, oid: i32) {
    let holds = world
        .objects
        .get_component::<StatModifiers>(&oid)
        .is_some_and(|m| m.add.contains_key(&Stat::LampBonusBuffsCount));
    if holds && world.objects.has_component::<crate::model::Player>(&oid) {
        send_info(world, oid);
    }
}

/// `ModifyMagicLampPoints.instant`: the amount at the player's own level,
/// without the charge rate.
pub(crate) fn modify_points(world: &mut World, oid: i32, amount: i32) {
    let Some(level) = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| p.level)
    else {
        return;
    };
    add_lamp_exp(world, oid, f64::from(amount), level, false);
}

/// `MagicLampManager.addLampExp`.
pub(crate) fn add_lamp_exp(
    world: &mut World,
    oid: i32,
    exp: f64,
    mob_level: i32,
    rate_modifiers: bool,
) {
    let cfg = world.cfg.magic_lamp.clone();
    if !cfg.enabled {
        return;
    }
    let Some(level) = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| p.level)
    else {
        return;
    };
    let share = match level {
        ..20 => 0.4,
        20..40 => 0.3,
        40..60 => 0.2,
        60..=70 => 0.15,
        71..=85 => 0.1,
        _ => 0.08,
    };
    let difference = mob_level - level;
    let multiplier = if difference > 0 {
        1.0 + f64::from(difference) * 0.1
    } else if difference < 0 {
        (1.0 - f64::from(difference.abs()) * 0.2).max(0.0)
    } else {
        1.0
    };
    let base = (f64::from(cfg.max_level_exp) * share) as i64;
    let rate = if rate_modifiers {
        let mul = world
            .objects
            .get_component::<StatModifiers>(&oid)
            .and_then(|m| m.mul.get(&Stat::MagicLampExpRate).copied())
            .unwrap_or(1.0);
        cfg.charge_rate * mul
    } else {
        1.0
    };
    let bonus = crate::game_loop::character::vitality::exp_bonus_multiplier(world, oid);
    let lamp_exp = (exp.max(base as f64) * multiplier * bonus * rate) as i64;
    let mut total = lamp_exp + i64::from(helpers::player_var_int(world, oid, MAGIC_LAMP_EXP, 0));
    let max = i64::from(cfg.max_level_exp);
    if total >= max {
        total %= max;
        use_magic_lamp(world, oid);
    }
    helpers::set_player_var_int(world, oid, MAGIC_LAMP_EXP, total as i32);
    send_info(world, oid);
}

/// `MagicLampManager.useMagicLamp`: one lamp for the player's level.
fn use_magic_lamp(world: &mut World, oid: i32) {
    let Some(level) = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| p.level)
    else {
        return;
    };
    let lamps: Vec<_> = world
        .data
        .magic_lamp
        .lamps()
        .iter()
        .filter(|l| l.from_level <= level && level <= l.to_level)
        .copied()
        .collect();
    if lamps.iter().all(|l| l.chance <= 0.0) {
        return;
    }
    let lamp = 'roll: loop {
        for lamp in &lamps {
            if world.roll_f64() * 100.0 < lamp.chance {
                break 'roll *lamp;
            }
        }
    };
    let (exp, sp) = (lamp.exp as i32, lamp.sp as i32);
    crate::game_loop::death::add_exp_and_sp(world, oid, f64::from(exp), f64::from(sp), false);
    helpers::send_to_player(world, oid, sp::ex_magic_lamp_result(exp, lamp.grade));
    send_info(world, oid);
    manage_skill(world, oid, lamp.grade);
}

/// `manageSkill`: break the swing and the cast, then cast the lamp's
/// visual skill.
fn manage_skill(world: &mut World, oid: i32, grade: i32) {
    let Some(&skill_id) = usize::try_from(grade - 1)
        .ok()
        .and_then(|i| LAMP_SKILLS.get(i))
    else {
        return;
    };
    let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, 1) else {
        return;
    };
    // `breakAttack`: a swing under way is aborted, with `ActionFailed` and
    // the failed-attack message.
    let attacking = world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&oid)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if attacking {
        crate::game_loop::combat::abort_attack(world, oid);
        helpers::send_to_player(world, oid, sp::action_failed());
        helpers::send_sm_bare_to_player(world, oid, sp::sm_ids::YOUR_ATTACK_HAS_FAILED);
    }
    crate::game_loop::skills::cast::break_cast(world, oid);
    // `doCast(skill)`: the conditions, then the cast; the skill targets its
    // caster.
    let Some(client_id) = helpers::client_for_player(world, oid) else {
        return;
    };
    if let Err(refusal) = crate::game_loop::skills::conditions::check_cast(world, oid, &skill, oid)
    {
        crate::game_loop::skills::conditions::send_refusal(
            world, client_id, oid, &skill, oid, &refusal,
        );
        return;
    }
    crate::game_loop::skills::cast::start_casting(world, client_id, oid, &skill, oid);
}

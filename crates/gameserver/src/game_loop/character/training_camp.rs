//! A training is the account variable `TRAINING_CAMP`
//! (`objectId;classIndex;level;start;end`, end -1 while training);
//! `TRAINING_CAMP_DURATION` holds the seconds spent today. While a character
//! trains, the save writes the spot it came from.

use crate::game_loop::World;
use crate::game_loop::helpers;
use commons::number::ToNumber;
use data::model::components::combat::{Immobilized, SkillsDisabled};
use data::model::components::player::InTrainingCamp;
use network::server_packets as sp;

pub(crate) const TRAINING_CAMP: &str = "TRAINING_CAMP";
pub(crate) const TRAINING_CAMP_DURATION: &str = "TRAINING_CAMP_DURATION";
pub(crate) const TRAINING_LOCATION: (i32, i32, i32) = (-56516, 135_938, -2672);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TrainingHolder {
    pub object_id: i32,
    pub class_index: i32,
    pub level: i32,
    pub start_time: i64,
    /// -1 while training.
    pub end_time: i64,
}

impl TrainingHolder {
    fn parse(s: &str) -> Option<Self> {
        let mut parts = s.split(';');
        let mut next = || parts.next();
        Some(Self {
            object_id: next()?.parse().ok()?,
            class_index: next()?.parse().ok()?,
            level: next()?.parse().ok()?,
            start_time: next()?.parse().ok()?,
            end_time: next()?.parse().ok()?,
        })
    }

    fn format(&self) -> String {
        format!(
            "{};{};{};{};{}",
            self.object_id, self.class_index, self.level, self.start_time, self.end_time
        )
    }

    pub fn is_training(&self) -> bool {
        self.end_time == -1
    }

    pub fn elapsed_secs(&self, now: i64) -> i64 {
        (now - self.start_time) / 1000
    }

    pub fn training_secs(&self, max_duration: i64) -> i64 {
        max_duration.min((self.end_time - self.start_time) / 1000)
    }

    pub fn training_minutes(&self, max_duration: i64) -> i64 {
        (max_duration / 60).min((self.end_time - self.start_time) / 60_000)
    }
}

pub(crate) fn holder_of(world: &World, oid: i32) -> Option<TrainingHolder> {
    helpers::account_var(world, oid, TRAINING_CAMP).and_then(|s| TrainingHolder::parse(&s))
}

pub(crate) fn set_holder(world: &mut World, oid: i32, holder: &TrainingHolder) {
    helpers::set_account_var(world, oid, TRAINING_CAMP, holder.format());
}

pub(crate) fn remove_holder(world: &mut World, oid: i32) {
    helpers::unset_account_var(world, oid, TRAINING_CAMP);
}

/// Seconds trained today.
pub(crate) fn duration(world: &World, oid: i32) -> i64 {
    helpers::account_var(world, oid, TRAINING_CAMP_DURATION)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

pub(crate) fn set_duration(world: &mut World, oid: i32, secs: i64) {
    helpers::set_account_var(world, oid, TRAINING_CAMP_DURATION, secs.to_string());
}

pub(crate) fn is_valid(world: &World, oid: i32, holder: &TrainingHolder) -> bool {
    world.cfg.training_camp.enabled
        && holder.object_id == oid
        && world
            .objects
            .get_component::<data::model::Player>(&oid)
            .is_some_and(|p| p.class_index == holder.class_index)
}

pub(crate) fn exp_gained(world: &World, level: i32, minutes: i64) -> i64 {
    let cfg = &world.cfg.training_camp;
    let exp = &world.data.experience;
    let per_level = exp.exp_for_level(level).to_f64() * exp.training_rate(level);
    let divider = cfg.max_duration / 60;
    (cfg.exp_multiplier * ((minutes.to_f64() * per_level) / divider.to_f64()) / 60.0).to_i64()
}

pub(crate) fn sp_gained(world: &World, exp: i64) -> i64 {
    (world.cfg.training_camp.sp_multiplier * (exp / 250).to_f64()).to_i64()
}

pub(crate) fn admission(
    world: &World,
    level: i32,
    elapsed_minutes: i64,
    remaining: i64,
) -> Vec<u8> {
    let cfg = &world.cfg.training_camp;
    let exp = &world.data.experience;
    let max_exp = cfg.exp_multiplier
        * ((exp.exp_for_level(level).to_f64() * exp.training_rate(level))
            / cfg.max_duration.to_f64());
    let max_sp = cfg.sp_multiplier * (max_exp / 250.0);
    sp::ex_training_zone_admission(elapsed_minutes, remaining, max_exp, max_sp)
}

pub(crate) fn hold(world: &mut World, oid: i32) {
    let Some(here) = crate::game_loop::space::position::maybe_position(world, oid) else {
        return;
    };
    world.objects.add_components(
        &oid,
        (
            InTrainingCamp {
                return_pos: (here.x, here.y, here.z),
            },
            SkillsDisabled,
        ),
    );
    helpers::update_admin_flags(world, oid, |f| f.invul = true);
    crate::game_loop::space::visibility::set_invisible(world, oid, true);
    let (x, y, z) = TRAINING_LOCATION;
    crate::game_loop::death::teleport_player(world, oid, x, y, z);
    world.objects.add_components(&oid, Immobilized);
}

pub(crate) fn start(world: &mut World, oid: i32, remaining: i64) {
    let Some((class_index, level)) = world
        .objects
        .get_component::<data::model::Player>(&oid)
        .map(|p| (p.class_index, p.level))
    else {
        return;
    };
    crate::game_loop::items::disable_auto_shots_all(world, oid);
    hold(world, oid);
    let holder = TrainingHolder {
        object_id: oid,
        class_index,
        level,
        start_time: commons::util::now_millis(),
        end_time: -1,
    };
    set_holder(world, oid, &holder);
    let pkt = admission(world, level, 0, remaining);
    helpers::send_to_player(world, oid, pkt);
}

pub(crate) fn pay(world: &mut World, oid: i32, exp: i64, sp: i64) {
    crate::game_loop::death::add_exp_and_sp(world, oid, exp.to_f64(), sp.to_f64(), false);
    helpers::send_sm_to_player(
        world,
        oid,
        sp::sm_ids::YOU_HAVE_COMPLETED_TRAINING_IN_THE_ROYAL_TRAINING_CAMP_AND_OBTAINED_S1_XP_AND_S2_SP,
        &[sp::SmParam::Long(exp), sp::SmParam::Long(sp)],
    );
}

pub(crate) fn release(world: &mut World, oid: i32, mut holder: TrainingHolder) {
    holder.end_time = commons::util::now_millis();
    set_holder(world, oid, &holder);
    world.objects.remove_component::<SkillsDisabled>(&oid);
    helpers::update_admin_flags(world, oid, |f| f.invul = false);
    crate::game_loop::space::visibility::set_invisible(world, oid, false);
    world.objects.remove_component::<Immobilized>(&oid);
    if let Some(back) = world.objects.get_component::<InTrainingCamp>(&oid).copied() {
        world.objects.remove_component::<InTrainingCamp>(&oid);
        let (x, y, z) = back.return_pos;
        crate::game_loop::death::teleport_player(world, oid, x, y, z);
    }
    helpers::send_to_player(world, oid, sp::ex_training_zone_leaving());
}

pub(crate) fn handle_room_end(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(holder) = holder_of(world, oid) else {
        return;
    };
    if holder.is_training() && holder.object_id == oid {
        release(world, oid, holder);
    }
}

pub(crate) fn saved_position(world: &World, oid: i32) -> Option<(i32, i32, i32)> {
    world.comp_opt::<InTrainingCamp>(oid).map(|t| t.return_pos)
}

pub(crate) fn on_daily_reset(world: &mut World) {
    if !world.cfg.training_camp.enabled {
        return;
    }
    let _ = world.db.send(db::DbCommand::DeleteAccountVarForAll {
        var: TRAINING_CAMP_DURATION.to_string(),
    });
    let players: Vec<i32> = world.in_game_player_oids().collect();
    for oid in players {
        helpers::unset_account_var(world, oid, TRAINING_CAMP_DURATION);
    }
    tracing::info!("Training Camp durations have been reset.");
}

#[cfg(test)]
mod tests {
    use super::TrainingHolder;

    #[test]
    fn the_holder_round_trips_and_measures_its_time() {
        let h = TrainingHolder {
            object_id: 7,
            class_index: 1,
            level: 40,
            start_time: 1_000,
            end_time: 1_000 + 90 * 60_000 + 59_000,
        };
        assert_eq!(TrainingHolder::parse(&h.format()), Some(h));
        assert_eq!(TrainingHolder::parse("7;1;40"), None);
        assert_eq!(h.training_minutes(18_000), 90);
        assert_eq!(h.training_secs(18_000), 90 * 60 + 59);
        assert_eq!(
            h.training_minutes(3_600),
            60,
            "capped at the day's allowance"
        );
        let training = TrainingHolder { end_time: -1, ..h };
        assert!(training.is_training());
        assert!(training.training_minutes(18_000) < 1);
    }
}

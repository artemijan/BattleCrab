//! What Kelbim's Fortress and the Pagan Temple managers share: their weekly
//! `SchedulingPattern`s, the Friday checks on `Calendar`, and `createTask` /
//! `stopTask` over tasks kept in the instance's parameters.
//!
//! A task is a script timer on no NPC and no player whose event is the
//! task's name and the instance id, so any script can stop it, as any can
//! reach Java's parameter.

use crate::game_loop::quests::QuestCtx;
use commons::cron::SchedulingPattern;

/// The patterns the managers schedule by.
pub(crate) enum Weekly {
    /// `0 0 * * 1`: the zone opens.
    Monday,
    /// `0 0 * * 6`: the zone closes.
    Saturday,
    /// `0 18 * * 5`: the elite hour.
    Friday18,
    /// `0 22 * * 5`: the boss.
    Friday22,
}

impl Weekly {
    fn pattern(&self) -> &'static str {
        match self {
            Self::Monday => "0 0 * * 1",
            Self::Saturday => "0 0 * * 6",
            Self::Friday18 => "0 18 * * 5",
            Self::Friday22 => "0 22 * * 5",
        }
    }

    /// `nextFromNow()`: milliseconds to the next match after `now`.
    pub(crate) fn delay_from(&self, now: i64) -> u64 {
        SchedulingPattern::parse(self.pattern())
            .and_then(|p| p.delay_from(now))
            .unwrap_or(0)
            .max(0) as u64
    }
}

pub(crate) fn now() -> i64 {
    commons::util::now_millis() as i64
}

/// `dayOfWeek == FRIDAY && hourOfDay >= hour` at `now`.
pub(crate) fn is_friday_from(now: i64, hour: i64) -> bool {
    let day_of_week = (now.div_euclid(86_400_000) + 4).rem_euclid(7);
    let (_, _, _, hour_of_day, _, _) = commons::util::civil_from_millis(now);
    day_of_week == 5 && hour_of_day >= hour
}

fn event(name: &str, instance_id: i32) -> String {
    format!("{name} {instance_id}")
}

/// A task timer's name and instance.
pub(crate) fn task_of(event: &str) -> Option<(&str, i32)> {
    let (name, id) = event.rsplit_once(' ')?;
    Some((name, id.parse().ok()?))
}

/// `createTask(world, name, ThreadPool.schedule(…, pattern.nextFromNow()))`:
/// the old task of that name stopped, the new one armed.
pub(crate) fn create_task(
    ctx: &mut QuestCtx,
    name: &str,
    instance_id: i32,
    when: Weekly,
    now: i64,
) {
    stop_task(ctx, name, instance_id);
    ctx.add_timer(&event(name, instance_id), when.delay_from(now), 0, 0);
}

/// `stopTask(world, name, true, …)`.
pub(crate) fn stop_task(ctx: &mut QuestCtx, name: &str, instance_id: i32) {
    crate::game_loop::quests::timers::cancel_shared(ctx.world, &event(name, instance_id));
}

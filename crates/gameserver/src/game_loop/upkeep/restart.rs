use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR, MILLIS_PER_MINUTE};
use commons::number::ToNumber;
use tracing::info;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::ticks::ms_to_ticks;

/// Delay in ms to the soonest permitted `HH:MM`, or `None` if there is none.
/// `days` numbers Sunday = 1 to Saturday = 7.
pub(crate) fn next_restart_delay_ms(
    now_millis: i64,
    schedule: &[String],
    days: &[i32],
) -> Option<i64> {
    let day_start = now_millis - now_millis.rem_euclid(MILLIS_PER_DAY);
    let mut best: Option<i64> = None;
    for entry in schedule {
        let mut parts = entry.trim().split(':');
        let (Some(h), Some(m)) = (parts.next(), parts.next()) else {
            continue;
        };
        let (Ok(h), Ok(m)) = (h.trim().parse::<i64>(), m.trim().parse::<i64>()) else {
            continue;
        };
        if !(0..24).contains(&h) || !(0..60).contains(&m) {
            continue;
        }
        let mut at = day_start + h * MILLIS_PER_HOUR + m * MILLIS_PER_MINUTE;
        if at < now_millis {
            at += MILLIS_PER_DAY;
        }
        if !days.is_empty() {
            let mut hops = 0;
            while !days.contains(&calendar_day_of_week(at)) && hops < 7 {
                at += MILLIS_PER_DAY;
                hops += 1;
            }
            if !days.contains(&calendar_day_of_week(at)) {
                continue;
            }
        }
        let delay = at - now_millis;
        if best.is_none_or(|b| delay < b) {
            best = Some(delay);
        }
    }
    best
}

pub(crate) fn next_restart_time_text(now_millis: i64, schedule: &[String], days: &[i32]) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let Some(delay) = next_restart_delay_ms(now_millis, schedule, days) else {
        return "unknown".to_string();
    };
    let (_, month, day, hour, minute, _) = commons::util::civil_from_millis(now_millis + delay);
    if days.is_empty() || days.len() == 7 {
        return format!("{hour:02}:{minute:02}");
    }
    let suffix = match day {
        1 | 21 | 31 => "st",
        2 | 22 => "nd",
        3 | 23 => "rd",
        _ => "th",
    };
    let month_name = MONTHS[month.to_usize().saturating_sub(1).min(11)];
    format!("{month_name} {day}{suffix} {hour:02}:{minute:02}")
}

pub(crate) fn send_login_notice(world: &World, client_id: u32) {
    let cfg = &world.cfg.server;
    if !cfg.server_restart_schedule_enabled || !cfg.server_restart_schedule_message {
        return;
    }
    let when = next_restart_time_text(
        commons::util::now_millis(),
        &cfg.server_restart_schedule,
        &cfg.server_restart_days,
    );
    let say = network::server_packets::creature_say(
        0,
        data::enums::ChatType::Battlefield,
        "[SERVER]",
        &format!("Next restart is scheduled at {when}."),
        None,
    );
    crate::game_loop::helpers::send_to_client(world, client_id, say.clone());
    if let Some(oid) = world.player_oid(client_id) {
        crate::game_loop::social::chat::snoop::mirror_say(world, oid, &say);
    }
}

fn calendar_day_of_week(millis: i64) -> i32 {
    let days = millis.div_euclid(MILLIS_PER_DAY);
    ((days + 4).rem_euclid(7) + 1).to_i32()
}

/// The countdown starts `countdown` seconds early so the server goes down at
/// the configured time; a countdown longer than the delay fires on the next
/// tick.
pub(crate) fn schedule_server_restart(world: &mut World) {
    let cfg = &world.cfg.server;
    if !cfg.server_restart_schedule_enabled {
        return;
    }
    let now = commons::util::now_millis();
    let Some(delay_ms) =
        next_restart_delay_ms(now, &cfg.server_restart_schedule, &cfg.server_restart_days)
    else {
        info!(
            "ServerRestartManager: the scheduled server restart config is not set properly, please correct it!"
        );
        return;
    };
    let countdown_ms = i64::from(cfg.server_restart_schedule_countdown) * 1000;
    let fire_in_ms = (delay_ms - countdown_ms).max(0);
    let at = world.tick + ms_to_ticks(fire_in_ms);
    world
        .scheduler
        .schedule(at, ScheduledTask::ServerRestartSchedule);
    info!(
        "ServerRestartManager: scheduled server restart in {} minutes.",
        delay_ms / MILLIS_PER_MINUTE
    );
}

/// Re-arms for the next slot, because the process lives on if the countdown is
/// aborted.
pub(crate) fn handle_server_restart_schedule(world: &mut World) {
    let countdown = world.cfg.server.server_restart_schedule_countdown;
    crate::game_loop::admin::begin_shutdown(world, countdown, true);
    schedule_server_restart(world);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_of_week_matches_javas_calendar_numbering() {
        assert_eq!(calendar_day_of_week(0), 5);
        assert_eq!(calendar_day_of_week(3 * MILLIS_PER_DAY), 1);
        assert_eq!(calendar_day_of_week(4 * MILLIS_PER_DAY), 2);
        assert_eq!(calendar_day_of_week(9 * MILLIS_PER_DAY), 7);
    }

    #[test]
    fn the_next_restart_is_the_soonest_permitted_slot() {
        const MONDAY: i32 = 2;
        const H: i64 = MILLIS_PER_HOUR;
        let cases: [(i64, &[&str], &[i32], Option<i64>); 7] = [
            (6, &["23:00", "08:00", "12:00"], &[], Some(2 * H)),
            (20, &["08:00"], &[], Some(12 * H)),
            (6, &["08:00"], &[MONDAY], Some(4 * MILLIS_PER_DAY + 2 * H)),
            (0, &[], &[], None),
            (0, &["nonsense"], &[], None),
            (0, &["25:00"], &[], None),
            (0, &["08:00"], &[99], None),
        ];
        for (hour, times, days, want) in cases {
            let schedule: Vec<String> =
                times.iter().map(std::string::ToString::to_string).collect();
            assert_eq!(
                next_restart_delay_ms(hour * H, &schedule, days),
                want,
                "at {hour}:00, {times:?} on {days:?}"
            );
        }
    }
}

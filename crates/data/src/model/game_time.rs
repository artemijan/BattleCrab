use commons::number::ToNumber;

const MILLIS_PER_GAME_MINUTE: i64 = 10_000;
const GAME_MINUTES_PER_DAY: i64 = 1440;
const NIGHT_UNTIL_HOUR: i32 = 6;

/// Game minutes since in-game midnight (0..1439).
#[must_use]
pub fn game_time_minutes_at(now_millis: i64) -> i32 {
    (now_millis / MILLIS_PER_GAME_MINUTE)
        .rem_euclid(GAME_MINUTES_PER_DAY)
        .to_i32()
}

#[must_use]
pub fn game_time_minutes() -> i32 {
    game_time_minutes_at(commons::util::now_millis())
}

#[must_use]
pub fn is_night_at(now_millis: i64) -> bool {
    game_time_minutes_at(now_millis) / 60 < NIGHT_UNTIL_HOUR
}

#[must_use]
pub fn ms_until(now_millis: i64, game_minute: i64) -> u64 {
    let day = GAME_MINUTES_PER_DAY * MILLIS_PER_GAME_MINUTE;
    (game_minute * MILLIS_PER_GAME_MINUTE - now_millis).rem_euclid(day) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    const IG_DAY_MS: i64 = 14_400_000;

    #[test]
    fn midnight_is_zero_and_the_day_wraps() {
        assert_eq!(game_time_minutes_at(0), 0);
        assert_eq!(game_time_minutes_at(IG_DAY_MS), 0);
        assert_eq!(game_time_minutes_at(6 * IG_DAY_MS), 0);
        assert_eq!(game_time_minutes_at(10_000), 1);
        assert_eq!(game_time_minutes_at(600_000), 60);
        assert_eq!(
            game_time_minutes_at(IG_DAY_MS - MILLIS_PER_GAME_MINUTE),
            1439
        );
    }

    #[test]
    fn night_is_before_the_sixth_in_game_hour() {
        assert!(is_night_at(0));
        assert!(is_night_at(359 * MILLIS_PER_GAME_MINUTE));
        assert!(!is_night_at(360 * MILLIS_PER_GAME_MINUTE));
        assert!(!is_night_at(720 * MILLIS_PER_GAME_MINUTE));
    }
}

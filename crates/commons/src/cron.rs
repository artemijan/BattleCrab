//! Cron-style scheduling patterns — the port of `commons/time/SchedulingPattern`.
//!
//! A pattern is one or more expressions joined by `|` (any of them firing
//! fires the pattern). Each expression is five space-separated fields, in the
//! order the event configs document them: `minute (0-59) hour (0-23)
//! day-of-month (1-31) month (1-12 or jan-dec) day-of-week (0-6 or sun-sat)`,
//! and an optional sixth `+N`: the whole expression shifted by N weeks. Each
//! field accepts `*`, a value, an `a-b` range (one that runs past the end,
//! such as `22-2` or `fri-mon`, wraps round), an `a,b,c` list and a `/n` step.
//! The day of month also takes `L`, its last day. The minute, hour and day
//! fields may carry a modifier before a colon: `~N:` adds a random 0..=N
//! minutes (minute field) or hours (hour field) to each firing, `+N:` shifts
//! the expression by N hours (hour field) or days (day field). Java parses a
//! `+N:` on the minute field and a `~N:` on the day field and ignores them;
//! so does this.
//!
//! **Times are evaluated in UTC**, where Java uses the server's local zone —
//! the same convention the rest of this port's wall-clock work follows.
//!
//! Java bugs fixed here:
//! - **J** The shifts (`+N` weeks, `+N:` hours/days) are applied twice: the
//!   search finds the first minute whose shifted-back time matches, which is
//!   already the shifted firing, and then shifts it forward again. "The first
//!   Monday of the month, plus a week" (`0 0 1-7 * mon +1`) fired on the third
//!   Monday. Each shift is applied once.
//! - **J** A `/0` step loops forever at parse time; it is refused.
//! - **J** `7` for Sunday (as Unix cron writes it, and as the event configs'
//!   own comments allow) never matched, Java's days of week being 0-6. It is
//!   Sunday.
//! - Values outside a field's range (minute `60`, hour `24`), which Java
//!   accepts and then never matches, and `L` outside the day-of-month field,
//!   are refused, so a typo is a logged error rather than a schedule that
//!   silently never fires.

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const WEEK: i64 = 7 * DAY;

/// `MONTH_ALIASES`.
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
/// `DAY_ALIASES` (Sunday = 0).
const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// One parsed field of an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Field {
    /// Allowed values, already expanded (small sets: ≤ 60 entries).
    values: Vec<u32>,
    /// `L` in the day-of-month field: the month's last day matches too.
    last_day: bool,
}

/// What a field may hold: its range, its name aliases, whether `L` is
/// allowed.
struct Spec {
    min: u32,
    max: u32,
    aliases: &'static [&'static str],
    /// Where alias index 0 lands (months start at 1, days at 0).
    alias_base: u32,
    last_day: bool,
}

impl Field {
    /// `parseField` + `parseFieldPart`.
    fn parse(spec_str: &str, spec: &Spec) -> Option<Self> {
        let mut values = Vec::new();
        let mut last_day = false;
        for part in spec_str.split(',') {
            let part = part.trim();
            if part.eq_ignore_ascii_case("L") {
                if !spec.last_day {
                    return None;
                }
                last_day = true;
                continue;
            }
            let (range, step) = match part.split_once('/') {
                Some((r, s)) => (r, s.parse::<u32>().ok().filter(|&s| s > 0)?),
                None => (part, 1),
            };
            let step = step as usize;
            if range == "*" {
                values.extend((spec.min..=spec.max).step_by(step));
            } else if let Some((a, b)) = range.split_once('-') {
                let (lo, hi) = (value(a, spec)?, value(b, spec)?);
                if lo <= hi {
                    values.extend((lo..=hi).step_by(step));
                } else {
                    // Java: from the start to the field's end, then from its
                    // beginning to the end value, each stepped on its own.
                    values.extend((lo..=spec.max).step_by(step));
                    values.extend((spec.min..=hi).step_by(step));
                }
            } else {
                // A single value ignores its step, as in Java.
                values.push(value(range, spec)?);
            }
        }
        if values.is_empty() && !last_day {
            return None;
        }
        values.sort_unstable();
        values.dedup();
        Some(Self { values, last_day })
    }

    fn matches(&self, value: u32, is_last_day: bool) -> bool {
        self.values.binary_search(&value).is_ok() || (self.last_day && is_last_day)
    }
}

/// `parseValue`: a number or a name alias, inside the field's range.
fn value(text: &str, spec: &Spec) -> Option<u32> {
    let text = text.trim();
    let v = match spec
        .aliases
        .iter()
        .position(|a| a.eq_ignore_ascii_case(text))
    {
        Some(i) => i as u32 + spec.alias_base,
        None => text.parse::<u32>().ok()?,
    };
    (spec.min..=spec.max).contains(&v).then_some(v)
}

/// `parseExtendedField`: `"<modifier>:<field>"`, the modifier `~N`, `+N` or
/// empty. Returns the field and the `(random, add)` amounts.
fn extended(field: &str) -> Option<(&str, u32, i64)> {
    let Some((modifier, pattern)) = field.split_once(':') else {
        return Some((field, 0, 0));
    };
    if pattern.contains(':') {
        return None;
    }
    if let Some(n) = modifier.strip_prefix('~') {
        Some((pattern, n.parse().ok()?, 0))
    } else if let Some(n) = modifier.strip_prefix('+') {
        Some((pattern, 0, n.parse().ok()?))
    } else if modifier.is_empty() {
        Some((pattern, 0, 0))
    } else {
        None
    }
}

/// One `|`-separated expression (Java `CronExpression`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Expression {
    minute: Field,
    hour: Field,
    day_of_month: Field,
    month: Field,
    day_of_week: Field,
    minute_random: u32,
    hour_random: u32,
    /// The expression's whole shift: weeks, `+N:` days and `+N:` hours.
    shift: i64,
}

impl Expression {
    fn parse(text: &str) -> Option<Self> {
        let fields: Vec<&str> = text.split_whitespace().collect();
        if !(5..=6).contains(&fields.len()) {
            return None;
        }
        let (minute, minute_random, _minute_add) = extended(fields[0])?;
        let (hour, hour_random, hour_add) = extended(fields[1])?;
        let (day, _day_random, day_add) = extended(fields[2])?;
        let weeks: i64 = match fields.get(5) {
            Some(w) => w.trim().strip_prefix('+')?.parse().ok()?,
            None => 0,
        };
        let plain = |min, max| Spec {
            min,
            max,
            aliases: &[],
            alias_base: 0,
            last_day: false,
        };
        let mut day_of_week = Field::parse(
            fields[4],
            &Spec {
                min: 0,
                max: 7,
                aliases: &DAYS,
                alias_base: 0,
                last_day: false,
            },
        )?;
        // 7 is Sunday (J, fixed — see the module notes).
        if day_of_week.values.contains(&7) {
            day_of_week.values.retain(|&d| d != 7);
            if !day_of_week.values.contains(&0) {
                day_of_week.values.insert(0, 0);
            }
        }
        Some(Self {
            minute: Field::parse(minute, &plain(0, 59))?,
            hour: Field::parse(hour, &plain(0, 23))?,
            day_of_month: Field::parse(
                day,
                &Spec {
                    min: 1,
                    max: 31,
                    aliases: &[],
                    alias_base: 0,
                    last_day: true,
                },
            )?,
            month: Field::parse(
                fields[3],
                &Spec {
                    min: 1,
                    max: 12,
                    aliases: &MONTHS,
                    alias_base: 1,
                    last_day: false,
                },
            )?,
            day_of_week,
            minute_random,
            hour_random,
            shift: weeks * WEEK + day_add * DAY + hour_add * HOUR,
        })
    }

    /// `CronExpression.matches`: the fields of `millis` taken back by the
    /// expression's shift.
    fn matches(&self, millis: i64) -> bool {
        let t = millis - self.shift;
        let (year, month, day, hour, minute, _) = crate::util::civil_from_millis(t);
        let is_last_day = day == days_in_month(year, month);
        self.minute.matches(minute as u32, false)
            && self.hour.matches(hour as u32, false)
            && self.day_of_month.matches(day as u32, is_last_day)
            && self.month.matches(month as u32, false)
            && self.day_of_week.matches(day_of_week(t), false)
    }

    /// `CronExpression.getNextMatch`: the first matching minute after
    /// `millis` (already the shifted firing: J, fixed), plus the random
    /// minutes and hours. `None` past four years.
    fn next_after(&self, millis: i64, rnd: &mut dyn FnMut(u32) -> u32) -> Option<i64> {
        let mut t = (millis.div_euclid(MINUTE) + 1) * MINUTE;
        let limit = millis + 4 * 366 * DAY;
        while t < limit {
            if self.matches(t) {
                let mut at = t;
                if self.hour_random > 0 {
                    at += i64::from(rnd(self.hour_random + 1)) * HOUR;
                }
                if self.minute_random > 0 {
                    at += i64::from(rnd(self.minute_random + 1)) * MINUTE;
                }
                return Some(at);
            }
            t += MINUTE;
        }
        None
    }
}

/// A parsed scheduling pattern (Java `SchedulingPattern`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulingPattern {
    expressions: Vec<Expression>,
}

impl SchedulingPattern {
    /// Parse a pattern; `None` when it is malformed (Java throws, which the
    /// loader logs and skips).
    pub fn parse(pattern: &str) -> Option<Self> {
        let expressions = pattern
            .split('|')
            .map(|e| Expression::parse(e.trim()))
            .collect::<Option<Vec<_>>>()?;
        Some(Self { expressions })
    }

    /// Java `match(millis)` — does this minute match any expression?
    pub fn matches(&self, millis: i64) -> bool {
        self.expressions.iter().any(|e| e.matches(millis))
    }

    /// Java `next(millis)` — the earliest firing strictly after `millis`, at
    /// minute granularity, random modifiers rolled with `rnd(n)` (0..n).
    /// `None` for a pattern no date satisfies within four years (e.g.
    /// `0 0 30 2 *`).
    pub fn next_after(&self, millis: i64, rnd: &mut dyn FnMut(u32) -> u32) -> Option<i64> {
        self.expressions
            .iter()
            .filter_map(|e| e.next_after(millis, rnd))
            .filter(|&t| t > millis)
            .min()
    }

    /// Java `getDelayToNextFromNow()` — milliseconds until the next firing,
    /// random modifiers rolled with Java's `Rnd`.
    pub fn delay_from(&self, now_millis: i64) -> Option<i64> {
        let mut rnd = |n: u32| crate::util::rnd::get(n as i32) as u32;
        self.next_after(now_millis, &mut rnd)
            .map(|t| t - now_millis)
    }
}

/// Day of week in UTC, `0` = Sunday (epoch day 0 was a Thursday).
fn day_of_week(millis: i64) -> u32 {
    let days = millis.div_euclid(DAY);
    ((days + 4).rem_euclid(7)) as u32
}

/// `Calendar.getActualMaximum(DAY_OF_MONTH)`.
fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_rnd(_: u32) -> u32 {
        0
    }

    fn next(p: &SchedulingPattern, millis: i64) -> Option<i64> {
        p.next_after(millis, &mut no_rnd)
    }

    #[test]
    fn parses_and_rejects() {
        assert!(SchedulingPattern::parse("0 20 * * *").is_some());
        assert!(SchedulingPattern::parse("*/15 * * * *").is_some());
        assert!(SchedulingPattern::parse("0,30 8-18 1-15 1,7 1-5").is_some());
        assert!(SchedulingPattern::parse("0 20 L * *").is_some());
        assert!(SchedulingPattern::parse("0 20 * jan-mar mon-fri").is_some());
        assert!(SchedulingPattern::parse("0 20 * * * | 30 8 * * sat").is_some());
        assert!(SchedulingPattern::parse("0 0 1-7 * mon +1").is_some());
        assert!(SchedulingPattern::parse("~30:0 +2:20 * * *").is_some());
        // Wrong field count, out-of-range values and junk are refused.
        assert!(SchedulingPattern::parse("0 20 * *").is_none());
        assert!(SchedulingPattern::parse("60 20 * * *").is_none());
        assert!(SchedulingPattern::parse("0 24 * * *").is_none());
        assert!(SchedulingPattern::parse("0 20 * * L").is_none());
        assert!(SchedulingPattern::parse("*/0 * * * *").is_none());
        assert!(SchedulingPattern::parse("0 0 * * * 1").is_none());
        assert!(SchedulingPattern::parse("0 x:20 * * *").is_none());
    }

    #[test]
    fn matches_the_named_minute() {
        // The dist's commented-out example: 20:00 every day.
        let p = SchedulingPattern::parse("0 20 * * *").unwrap();
        assert!(p.matches(20 * HOUR));
        assert!(!p.matches(20 * HOUR + MINUTE));
        assert!(!p.matches(19 * HOUR));
        assert!(p.matches(5 * DAY + 20 * HOUR), "any day");
    }

    #[test]
    fn next_after_finds_the_following_slot() {
        let p = SchedulingPattern::parse("0 20 * * *").unwrap();
        // From 19:30 on epoch day 0 → 20:00 the same day.
        assert_eq!(next(&p, 19 * HOUR + 30 * MINUTE), Some(20 * HOUR));
        // From 20:00 exactly → tomorrow (strictly after).
        assert_eq!(next(&p, 20 * HOUR), Some(DAY + 20 * HOUR));
        assert_eq!(p.delay_from(19 * HOUR), Some(HOUR));
    }

    #[test]
    fn day_of_week_and_sunday_aliasing() {
        // Epoch day 0 (1970-01-01) was a Thursday = 4; day 3 is Sunday.
        assert_eq!(day_of_week(0), 4);
        assert_eq!(day_of_week(3 * DAY), 0);
        let sunday_0 = SchedulingPattern::parse("0 0 * * 0").unwrap();
        let sunday_7 = SchedulingPattern::parse("0 0 * * 7").unwrap();
        let sunday_name = SchedulingPattern::parse("0 0 * * SUN").unwrap();
        assert!(sunday_0.matches(3 * DAY));
        assert!(sunday_7.matches(3 * DAY), "7 is Sunday too");
        assert!(sunday_name.matches(3 * DAY), "and so is sun");
        assert!(!sunday_0.matches(4 * DAY));
    }

    #[test]
    fn an_impossible_pattern_terminates() {
        // 30 February never happens — Java's search gives up after 4 years.
        let p = SchedulingPattern::parse("0 0 30 2 *").unwrap();
        assert_eq!(next(&p, 0), None);
    }

    #[test]
    fn a_range_past_the_end_wraps() {
        // 22-2: 22, 23, 0, 1, 2.
        let p = SchedulingPattern::parse("0 22-2 * * *").unwrap();
        assert!(p.matches(23 * HOUR));
        assert!(p.matches(HOUR));
        assert!(!p.matches(12 * HOUR));
        // fri-mon from a Thursday (day 0): Friday is day 1.
        let w = SchedulingPattern::parse("0 0 * * fri-mon").unwrap();
        assert!(!w.matches(0));
        assert!(w.matches(DAY) && w.matches(4 * DAY));
        assert!(!w.matches(5 * DAY), "Tuesday");
    }

    #[test]
    fn l_is_the_last_day_of_the_month() {
        let p = SchedulingPattern::parse("0 0 L * *").unwrap();
        // 1970-01-31 is day 30; 1970-02-28 is day 58.
        assert_eq!(next(&p, 0), Some(30 * DAY));
        assert_eq!(next(&p, 30 * DAY), Some(58 * DAY));
    }

    #[test]
    fn alternatives_fire_on_the_earliest() {
        let p = SchedulingPattern::parse("0 20 * * * | 0 8 * * *").unwrap();
        assert_eq!(next(&p, 0), Some(8 * HOUR));
        assert_eq!(next(&p, 9 * HOUR), Some(20 * HOUR));
    }

    /// The first Monday of the month plus one week is the second Monday —
    /// not the third, which is what Java's twice-applied shift gave.
    #[test]
    fn a_week_shift_is_applied_once() {
        let p = SchedulingPattern::parse("0 0 1-7 * mon +1").unwrap();
        // January 1970: the first Monday is the 5th (day 4), the second the
        // 12th (day 11).
        assert_eq!(next(&p, 0), Some(11 * DAY));
        // An hour shift: "20:00 plus two hours" is 22:00.
        let h = SchedulingPattern::parse("0 +2:20 * * *").unwrap();
        assert_eq!(next(&h, 0), Some(22 * HOUR));
    }

    #[test]
    fn random_modifiers_add_up_to_their_bound() {
        let p = SchedulingPattern::parse("~30:0 20 * * *").unwrap();
        let mut max = |n: u32| n - 1;
        assert_eq!(p.next_after(0, &mut max), Some(20 * HOUR + 30 * MINUTE));
        assert_eq!(next(&p, 0), Some(20 * HOUR));
    }
}

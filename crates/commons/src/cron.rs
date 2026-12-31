//! A pattern is expressions joined by `|`, each `minute hour day-of-month month
//! day-of-week [+N weeks]`, evaluated in UTC. `L` is the month's last day;
//! `~N:` adds random minutes or hours, `+N:` shifts by hours (hour field) or
//! days (day field), and is ignored elsewhere. 7 is Sunday too.

use crate::number::ToNumber;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const WEEK: i64 = 7 * DAY;

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Field {
    values: Vec<u32>,
    last_day: bool,
}

struct Spec {
    min: u32,
    max: u32,
    aliases: &'static [&'static str],
    alias_base: u32,
    last_day: bool,
}

impl Field {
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
                    values.extend((lo..=spec.max).step_by(step));
                    values.extend((spec.min..=hi).step_by(step));
                }
            } else {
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

fn value(text: &str, spec: &Spec) -> Option<u32> {
    let text = text.trim();
    let v = match spec
        .aliases
        .iter()
        .position(|a| a.eq_ignore_ascii_case(text))
    {
        Some(i) => i.to_u32() + spec.alias_base,
        None => text.parse::<u32>().ok()?,
    };
    (spec.min..=spec.max).contains(&v).then_some(v)
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
struct Expression {
    minute: Field,
    hour: Field,
    day_of_month: Field,
    month: Field,
    day_of_week: Field,
    minute_random: u32,
    hour_random: u32,
    /// Weeks, days and hours together; applied once.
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

    fn matches(&self, millis: i64) -> bool {
        let t = millis - self.shift;
        let (year, month, day, hour, minute, _) = crate::util::civil_from_millis(t);
        let is_last_day = day == days_in_month(year, month);
        self.minute.matches(minute.to_u32(), false)
            && self.hour.matches(hour.to_u32(), false)
            && self.day_of_month.matches(day.to_u32(), is_last_day)
            && self.month.matches(month.to_u32(), false)
            && self.day_of_week.matches(day_of_week(t), false)
    }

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulingPattern {
    expressions: Vec<Expression>,
}

impl SchedulingPattern {
    #[must_use]
    pub fn parse(pattern: &str) -> Option<Self> {
        let expressions = pattern
            .split('|')
            .map(|e| Expression::parse(e.trim()))
            .collect::<Option<Vec<_>>>()?;
        Some(Self { expressions })
    }

    #[must_use]
    pub fn matches(&self, millis: i64) -> bool {
        self.expressions.iter().any(|e| e.matches(millis))
    }

    /// The first firing strictly after `millis`, random modifiers rolled with
    /// `rnd(n)` in 0..n; `None` when nothing matches within four years.
    pub fn next_after(&self, millis: i64, rnd: &mut dyn FnMut(u32) -> u32) -> Option<i64> {
        self.expressions
            .iter()
            .filter_map(|e| e.next_after(millis, rnd))
            .filter(|&t| t > millis)
            .min()
    }

    #[must_use]
    pub fn delay_from(&self, now_millis: i64) -> Option<i64> {
        let mut rnd = |n: u32| crate::util::rnd::get(n.to_i32()).to_u32();
        self.next_after(now_millis, &mut rnd)
            .map(|t| t - now_millis)
    }
}

fn day_of_week(millis: i64) -> u32 {
    let days = millis.div_euclid(DAY);
    (days + 4).rem_euclid(7).to_u32()
}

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
        let p = SchedulingPattern::parse("0 20 * * *").unwrap();
        assert!(p.matches(20 * HOUR));
        assert!(!p.matches(20 * HOUR + MINUTE));
        assert!(!p.matches(19 * HOUR));
        assert!(p.matches(5 * DAY + 20 * HOUR), "any day");
    }

    #[test]
    fn next_after_finds_the_following_slot() {
        let p = SchedulingPattern::parse("0 20 * * *").unwrap();
        assert_eq!(next(&p, 19 * HOUR + 30 * MINUTE), Some(20 * HOUR));
        assert_eq!(next(&p, 20 * HOUR), Some(DAY + 20 * HOUR));
        assert_eq!(p.delay_from(19 * HOUR), Some(HOUR));
    }

    #[test]
    fn day_of_week_and_sunday_aliasing() {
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
    fn a_range_past_the_end_wraps() {
        let p = SchedulingPattern::parse("0 22-2 * * *").unwrap();
        assert!(p.matches(23 * HOUR));
        assert!(p.matches(HOUR));
        assert!(!p.matches(12 * HOUR));
        let w = SchedulingPattern::parse("0 0 * * fri-mon").unwrap();
        assert!(!w.matches(0));
        assert!(w.matches(DAY) && w.matches(4 * DAY));
        assert!(!w.matches(5 * DAY), "Tuesday");
    }

    #[test]
    fn the_next_time_follows_the_pattern() {
        for (pattern, after, expected, why) in [
            ("0 0 L * *", 0, Some(30 * DAY), "the last of January"),
            ("0 0 L * *", 30 * DAY, Some(58 * DAY), "of February"),
            (
                "0 20 * * * | 0 8 * * *",
                0,
                Some(8 * HOUR),
                "the earliest alternative",
            ),
            (
                "0 20 * * * | 0 8 * * *",
                9 * HOUR,
                Some(20 * HOUR),
                "the one left today",
            ),
            (
                "0 0 1-7 * mon +1",
                0,
                Some(11 * DAY),
                "a week shift, applied once",
            ),
            ("0 +2:20 * * *", 0, Some(22 * HOUR), "an hour shift"),
            ("0 0 30 2 *", 0, None, "30 February never happens"),
        ] {
            let p = SchedulingPattern::parse(pattern).unwrap();
            assert_eq!(next(&p, after), expected, "{pattern}: {why}");
        }
    }

    #[test]
    fn random_modifiers_add_up_to_their_bound() {
        let p = SchedulingPattern::parse("~30:0 20 * * *").unwrap();
        let mut max = |n: u32| n - 1;
        assert_eq!(p.next_after(0, &mut max), Some(20 * HOUR + 30 * MINUTE));
        assert_eq!(next(&p, 0), Some(20 * HOUR));
    }
}

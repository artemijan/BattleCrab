//! Birthday gifts — the mail half of Salvation's `events/CharacterBirthday`.
//!
//! A character's `create_date` is its birthday, and on each anniversary the
//! server mails it a present. Salvation runs this from the script's
//! `ON_DAILY_RESET` listener, so it rides the 06:30 beat in
//! [`crate::game_loop::upkeep::daily_tasks`]. Interlude ran it as a separate
//! `TaskBirthday` global task, caught up from the last activation stamp; that
//! task and its `global_tasks` table are gone.
//!
//! Four things about it are worth knowing before reading the code:
//!
//! * **It looks at today only.** F262: Java starts from `now - 24 h` and walks
//!   through today, so two resets in a row found the same birthday and the
//!   gift came twice.
//! * A day the server was down over is not caught up, as in Java.
//! * **The recipient does not have to be online** — the gift is a mail row, and
//!   the query is over the `characters` table rather than over the world.
//! * **The age is measured against the day being checked**, not against the
//!   creation date's own year, and a character created *this* year gets
//!   nothing (`age <= 0` → skip).
//!
//! Java's one calendar quirk is ported with it: a 29-February character is
//! given its gift on the 28th in non-leap years.

use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::mail::MailType;
use db::{BirthdayDay, BirthdayMatch, DbCommand};

/// `CharacterBirthday.onDailyReset` — ask the DB for the birthdays of
/// today.
///
/// The reply arrives as [`db::DbEvent::BirthdaysLoaded`].
pub(crate) fn check_birthdays(world: &mut World) {
    let days = days_to_check(world.now_millis());
    let _ = world.db.send(DbCommand::LoadBirthdays { days });
}

/// The `MM-DD` keys to look for, each tagged with the year whose anniversary
/// it is: today, and on a 28 February the 29th that a short year lacks.
fn days_to_check(now: i64) -> Vec<BirthdayDay> {
    const MILLIS_PER_DAY: i64 = 86_400_000;
    let today = now.div_euclid(MILLIS_PER_DAY);
    let (year, month, dom) = commons::util::civil_from_days(today);
    let day = |month_day: String| BirthdayDay {
        month_day,
        year: year.to_i32(),
    };
    let mut out = vec![day(format!("{month:02}-{dom:02}"))];
    if month == 2 && dom == 28 && !is_leap_year(year) {
        out.push(day("02-29".to_string()));
    }
    out
}

/// The Gregorian rule, as `GregorianCalendar.isLeapYear` applies it here.
fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// `CharacterBirthday.checkBirthday`'s loop body: one gift mail per matching
/// character, skipping the ones whose "anniversary" is their creation day.
pub(crate) fn apply_loaded(world: &mut World, rows: Vec<BirthdayMatch>) {
    let mut sent = 0;
    for row in rows {
        let Some(created_year) = row
            .create_date
            .split('-')
            .next()
            .and_then(|y| y.parse::<i32>().ok())
        else {
            continue;
        };
        let age = row.year - created_year;
        if age <= 0 {
            continue;
        }
        if send_gift(world, row.char_id, &row.name, age) {
            sent += 1;
        }
    }
    if sent > 0 {
        tracing::info!("BirthdayManager: {sent} gift(s) sent.");
    }
}

/// The message itself: subject and text from `General.ini`, `$c1`/`$s1`
/// substituted, and the gift as its single attachment.
fn send_gift(world: &mut World, char_id: i32, name: &str, age: i32) -> bool {
    let (subject, gift_id) = (
        world.cfg.general.alt_birthday_mail_subject.clone(),
        world.cfg.general.alt_birthday_gift,
    );
    let text = world
        .cfg
        .general
        .alt_birthday_mail_text
        .replace("$c1", name)
        .replace("$s1", &age.to_string());
    // Java always attaches: `createAttachments()` then `addItem`.
    crate::game_loop::mail::send_system_mail(
        world,
        char_id,
        subject,
        text,
        MailType::Birthday,
        (gift_id, 1),
    )
}

/// `EnterWorld`'s birthday notice: "Happy birthday! Alegria has sent you a
/// birthday gift." on the day itself, "There are $s1 days remaining until
/// your birthday…" in the five days before it.
pub(crate) fn on_enter_world(world: &World, object_id: i32) {
    use network::server_packets::{self, SmParam, sm_ids};

    let Some(create_date) = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .map(|p| p.create_date.clone())
    else {
        return;
    };
    let today = world.now_millis().div_euclid(86_400_000);
    match days_until_birthday(&create_date, today) {
        -1 => {}
        0 => crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            object_id,
            sm_ids::HAPPY_BIRTHDAY_ALEGRIA_HAS_SENT_YOU_A_BIRTHDAY_GIFT,
        ),
        days => crate::game_loop::helpers::send_to_player(
            world,
            object_id,
            server_packets::system_message_with(
                sm_ids::THERE_ARE_S1_DAYS_REMAINING_UNTIL_YOUR_BIRTHDAY_ON_YOUR_BIRTHDAY_YOU_WILL_RECEIVE_A_GIFT_THAT_ALEGRIA_HAS_CAREFULLY_PREPARED,
                &[SmParam::Text(days.to_string())],
            ),
        ),
    }
}

/// `Player.checkBirthDay`: how many days from `today` (days since the epoch)
/// until the next anniversary of `create_date` (`YYYY-MM-DD`), looking five
/// days ahead; -1 when it is further off, and never the creation day itself.
/// A 29 February character has its birthday on the 28th, every year.
fn days_until_birthday(create_date: &str, today: i64) -> i32 {
    let mut parts = create_date.splitn(3, '-').map(|v| v.trim().parse::<i64>());
    let (Some(Ok(year)), Some(Ok(month)), Some(Ok(day))) =
        (parts.next(), parts.next(), parts.next())
    else {
        return -1;
    };
    let day = if (month, day) == (2, 29) { 28 } else { day };
    (0..6)
        .find(|&i| {
            let (y, m, d) = commons::util::civil_from_days(today + i64::from(i));
            m == month && d == day && y != year
        })
        .unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;

    /// Epoch millis for a UTC date, so the calendar cases read as dates.
    fn at(year: i64, month: i64, day: i64) -> i64 {
        // days_from_civil, the inverse of `civil_from_days`.
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (month + 9) % 12;
        let doy = (153 * mp + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        (era * 146_097 + doe - 719_468) * DAY
    }

    fn keys(days: &[BirthdayDay]) -> Vec<String> {
        days.iter().map(|d| d.month_day.clone()).collect()
    }

    /// F262: Java looked at yesterday too, and paid each birthday twice.
    #[test]
    fn a_birthday_is_found_on_its_own_day_only() {
        let days = days_to_check(at(2026, 8, 19) + 6 * 3_600_000);
        assert_eq!(keys(&days), ["08-19"]);
        assert_eq!(days[0].year, 2026);
        assert_eq!(keys(&days_to_check(at(2027, 1, 1))), ["01-01"]);
    }

    /// "If character birthday is 29-Feb and year is not leap, send gift on
    /// 28-feb" — the 29th is checked alongside the 28th, and only then.
    #[test]
    fn a_leap_day_birthday_is_paid_on_the_28th_in_a_common_year() {
        assert_eq!(keys(&days_to_check(at(2027, 2, 28))), ["02-28", "02-29"]);
        // 2028 is a leap year: the 29th arrives on its own, so the 28th is
        // just the 28th.
        assert_eq!(keys(&days_to_check(at(2028, 2, 28))), ["02-28"]);
        assert_eq!(keys(&days_to_check(at(2028, 2, 29))), ["02-29"]);
        // 2100 is divisible by 100 but not 400 — not a leap year.
        assert_eq!(keys(&days_to_check(at(2100, 2, 28))), ["02-28", "02-29"]);
    }

    /// `Player.checkBirthDay`: 0 on the day, 1..=5 before it, -1 otherwise,
    /// and nothing in the creation year.
    #[test]
    fn login_birthday_countdown() {
        let today = |y, m, d| at(y, m, d) / DAY;
        assert_eq!(days_until_birthday("2024-08-19", today(2026, 8, 19)), 0);
        assert_eq!(days_until_birthday("2024-08-19", today(2026, 8, 14)), 5);
        assert_eq!(days_until_birthday("2024-08-19", today(2026, 8, 13)), -1);
        assert_eq!(days_until_birthday("2024-08-19", today(2026, 8, 20)), -1);
        // Created this very day: no birthday yet.
        assert_eq!(days_until_birthday("2026-08-19", today(2026, 8, 19)), -1);
        // Across the new year.
        assert_eq!(days_until_birthday("2024-01-02", today(2026, 12, 30)), 3);
        // A leap-day character's birthday is the 28th, leap year or not.
        assert_eq!(days_until_birthday("2024-02-29", today(2028, 2, 28)), 0);
        assert_eq!(days_until_birthday("2024-02-29", today(2027, 2, 26)), 2);
        assert_eq!(days_until_birthday("garbage", today(2026, 1, 1)), -1);
    }
}

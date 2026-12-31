//! Looks at today only: also looking back 24 h would send each gift twice. A
//! day the server was down is not caught up.

use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::mail::MailType;
use db::{BirthdayDay, BirthdayMatch, DbCommand};

pub(crate) fn check_birthdays(world: &mut World) {
    let days = days_to_check(world.now_millis());
    let _ = world.db.send(DbCommand::LoadBirthdays { days });
}

/// `MM-DD` keys with the anniversary year: today, plus 02-29 on 28 February of
/// a non-leap year.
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

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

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
    crate::game_loop::mail::send_system_mail(
        world,
        char_id,
        subject,
        text,
        MailType::Birthday,
        (gift_id, 1),
    )
}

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

/// Days until the next anniversary, -1 if more than five; never the creation
/// day. A 29 February birthday counts as the 28th every year.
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

    fn at(year: i64, month: i64, day: i64) -> i64 {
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

    #[test]
    fn a_birthday_is_found_on_its_own_day_only() {
        let days = days_to_check(at(2026, 8, 19) + 6 * 3_600_000);
        assert_eq!(keys(&days), ["08-19"]);
        assert_eq!(days[0].year, 2026);
        assert_eq!(keys(&days_to_check(at(2027, 1, 1))), ["01-01"]);
    }

    #[test]
    fn a_leap_day_birthday_is_paid_on_the_28th_in_a_common_year() {
        assert_eq!(keys(&days_to_check(at(2027, 2, 28))), ["02-28", "02-29"]);
        assert_eq!(keys(&days_to_check(at(2028, 2, 28))), ["02-28"]);
        assert_eq!(keys(&days_to_check(at(2028, 2, 29))), ["02-29"]);
        assert_eq!(keys(&days_to_check(at(2100, 2, 28))), ["02-28", "02-29"]);
    }

    #[test]
    fn login_birthday_countdown() {
        let today = |y, m, d| at(y, m, d) / DAY;
        assert_eq!(days_until_birthday("2024-08-19", today(2026, 8, 19)), 0);
        assert_eq!(days_until_birthday("2024-08-19", today(2026, 8, 14)), 5);
        assert_eq!(days_until_birthday("2024-08-19", today(2026, 8, 13)), -1);
        assert_eq!(days_until_birthday("2024-08-19", today(2026, 8, 20)), -1);
        assert_eq!(days_until_birthday("2026-08-19", today(2026, 8, 19)), -1);
        assert_eq!(days_until_birthday("2024-01-02", today(2026, 12, 30)), 3);
        assert_eq!(days_until_birthday("2024-02-29", today(2028, 2, 28)), 0);
        assert_eq!(days_until_birthday("2024-02-29", today(2027, 2, 26)), 2);
        assert_eq!(days_until_birthday("garbage", today(2026, 1, 1)), -1);
    }
}

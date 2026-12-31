use std::collections::HashMap;
use std::fmt::Write as _;
use std::str::FromStr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use num_bigint_dig::BigInt;
use rand::RngExt;

use crate::number::ToNumber;

pub fn lookup<K: PartialEq + Copy, V: Copy>(table: &[(K, V)], key: K) -> Option<V> {
    table.iter().find(|(k, _)| *k == key).map(|&(_, v)| v)
}

#[must_use]
pub const fn keys_of<V, const N: usize>(table: &[(i32, V); N]) -> [i32; N] {
    let mut keys = [0; N];
    let mut i = 0;
    while i < N {
        keys[i] = table[i].0;
        i += 1;
    }
    keys
}

pub fn parsed_or<T: FromStr, S: std::hash::BuildHasher>(
    texts: &HashMap<String, String, S>,
    key: &str,
    default: T,
) -> T {
    texts
        .get(key)
        .and_then(|text| text.parse().ok())
        .unwrap_or(default)
}

#[must_use]
pub fn parse_list<T: FromStr, C: FromIterator<T>>(text: &str, separator: char) -> C {
    text.split(separator)
        .filter_map(|value| value.trim().parse().ok())
        .collect()
}

pub fn parse_pairs_with<A, B, C: FromIterator<(A, B)>>(
    text: &str,
    separator: char,
    first: impl Fn(&str) -> Option<A>,
    second: impl Fn(&str) -> Option<B>,
) -> C {
    text.split(';')
        .filter_map(|pair| {
            let (a, b) = pair.split_once(separator)?;
            Some((first(a.trim())?, second(b.trim())?))
        })
        .collect()
}

pub fn push_unique<T: PartialEq>(list: &mut Vec<T>, value: T) {
    if !list.contains(&value) {
        list.push(value);
    }
}

/// Ignores poisoning: for bookkeeping, which must not take the server down.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A (possibly signed) hex string to two's-complement big-endian bytes.
#[must_use]
pub fn hexid_from_string(s: &str) -> Option<Vec<u8>> {
    let big = BigInt::parse_bytes(s.trim().as_bytes(), 16)?;
    Some(big.to_signed_bytes_be())
}

/// Two's-complement big-endian bytes to a signed hex string.
#[must_use]
pub fn hexid_to_string(bytes: &[u8]) -> String {
    BigInt::from_signed_bytes_be(bytes).to_str_radix(16)
}

pub mod rnd {
    use super::RngExt;
    use rand::random;
    use rand::seq::{IndexedRandom, SliceRandom};

    #[must_use]
    pub fn next_int() -> i32 {
        random()
    }

    #[must_use]
    pub fn get(n: i32) -> i32 {
        if n <= 0 {
            return 0;
        }
        rand::rng().random_range(0..n)
    }

    #[must_use]
    pub fn get_range(min: i32, max: i32) -> i32 {
        if min >= max {
            return min;
        }
        rand::rng().random_range(min..=max)
    }

    pub fn fill_bytes(buf: &mut [u8]) {
        rand::rng().fill(buf);
    }

    /// `chance` is in percent.
    #[must_use]
    pub fn chance(chance: f64) -> bool {
        rand::rng().random_range(0.0..100.0) < chance
    }

    pub fn get_random_element<T>(slice: &[T]) -> Option<&T> {
        slice.choose(&mut rand::rng())
    }

    pub fn shuffle<T>(slice: &mut [T]) {
        slice.shuffle(&mut rand::rng());
    }

    pub struct InternalRng;
    impl rsa::rand_core::RngCore for InternalRng {
        fn next_u32(&mut self) -> u32 {
            rand::Rng::next_u32(&mut rand::rng())
        }
        fn next_u64(&mut self) -> u64 {
            rand::Rng::next_u64(&mut rand::rng())
        }
        fn fill_bytes(&mut self, dest: &mut [u8]) {
            rand::Rng::fill_bytes(&mut rand::rng(), dest);
        }
        fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rsa::rand_core::Error> {
            self.fill_bytes(dest);
            Ok(())
        }
    }
    impl rsa::rand_core::CryptoRng for InternalRng {}

    #[must_use]
    pub fn get_f64() -> f64 {
        rand::rng().random_range(0.0..1.0)
    }

    #[must_use]
    pub fn next_gaussian() -> f64 {
        use rand_distr::{Distribution, StandardNormal};
        let mut rng = rand::rng();
        StandardNormal.sample(&mut rng)
    }
}

#[must_use]
pub fn hex_string(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// No byte is zero: the GS link relies on this for its RSA leading-zero strip
/// and hexid.
#[must_use]
pub fn generate_hex(size: usize) -> Vec<u8> {
    let mut array = vec![0u8; size];
    rnd::fill_bytes(&mut array);
    for b in &mut array {
        while *b == 0 {
            *b = rnd::get(i32::from(i8::MAX)).to_u8();
        }
    }
    array
}

/// Letters and decimal digits of the Basic Multilingual Plane only;
/// `char::is_alphanumeric` also takes Roman numerals and superscript digits.
pub fn is_alpha_numeric(text: &str) -> bool {
    static LETTER_OR_DIGIT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^[\p{L}\p{Nd}]+$").expect("a fixed pattern")
    });
    text.chars().all(|c| u32::from(c) <= 0xFFFF) && LETTER_OR_DIGIT.is_match(text)
}

/// A broken `template` allows every name.
#[must_use]
pub fn is_alpha_numeric_matching(text: &str, template: &str) -> bool {
    if !is_alpha_numeric(text) {
        return false;
    }
    match regex::Regex::new(&format!("^(?:{template})$")) {
        Ok(re) => re.is_match(text),
        Err(_) => true,
    }
}

#[must_use]
pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().to_i64())
}

#[must_use]
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[must_use]
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[must_use]
pub fn format_date(millis: i64) -> String {
    let (y, m, d) = civil_from_days(millis.div_euclid(86_400_000));
    format!("{y:04}-{m:02}-{d:02}")
}

#[must_use]
pub fn date_parts(millis: i64) -> (i64, i64, i64) {
    let (y, m, d) = civil_from_days(millis.div_euclid(86_400_000));
    (d, m, y)
}

#[must_use]
pub fn civil_from_millis(millis: i64) -> (i64, i64, i64, i64, i64, i64) {
    let secs = millis.div_euclid(1000);
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    let tod = secs.rem_euclid(86_400);
    (year, month, day, tod / 3600, (tod % 3600) / 60, tod % 60)
}

/// A month is 30 days, a year 365.
#[must_use]
pub fn parse_duration_ms(text: &str) -> Option<i64> {
    let split = text
        .find(|c: char| !c.is_ascii_digit())
        .filter(|&i| i > 0)?;
    let value = i64::from(text[..split].parse::<i32>().ok()?);
    let secs = match text[split..].to_ascii_lowercase().as_str() {
        "sec" | "secs" => 1,
        "min" | "mins" => 60,
        "hour" | "hours" => 3_600,
        "day" | "days" => 86_400,
        "week" | "weeks" => 7 * 86_400,
        "month" | "months" => 30 * 86_400,
        "year" | "years" => 365 * 86_400,
        _ => return None,
    };
    value.checked_mul(secs * 1000)
}

#[must_use]
pub fn format_duration(millis: i64) -> String {
    if millis < 1 {
        return "0 milliseconds".to_string();
    }
    let parts = [
        (millis / 86_400_000, "day"),
        ((millis % 86_400_000) / 3_600_000, "hour"),
        ((millis % 3_600_000) / 60_000, "minute"),
        ((millis % 60_000) / 1000, "second"),
        (millis % 1000, "millisecond"),
    ];
    parts
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, unit)| format!("{n} {unit}{}", if *n > 1 { "s" } else { "" }))
        .collect::<Vec<_>>()
        .join(", ")
}

#[must_use]
pub fn format_datetime(millis: i64) -> String {
    let (year, month, day, hour, minute, second) = civil_from_millis(millis);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

#[must_use]
pub fn parse_datetime(text: &str) -> Option<i64> {
    let (date, time) = text.trim().split_once([' ', 'T'])?;
    let mut parts = date.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    let time = time.split('.').next()?;
    let mut parts = time.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (parts.next()??, parts.next()??, parts.next()??);
    let days = days_from_civil(year, month, day);
    Some((days * 86_400 + hour * 3600 + minute * 60 + second) * 1000)
}

#[must_use]
pub fn format_day_month_time(millis: i64) -> String {
    let (_, month, day, h, mi, s) = civil_from_millis(millis);
    format!("{day:02}/{month:02} {h:02}:{mi:02}:{s:02}")
}

#[cfg(test)]
mod datetime_tests {
    #[test]
    fn a_datetime_round_trips() {
        let millis = 1_765_000_123_000;
        let text = super::format_datetime(millis);
        assert_eq!(text, "2025-12-06 05:48:43");
        assert_eq!(super::parse_datetime(&text), Some(millis));
        assert_eq!(super::parse_datetime("2025-12-06 05:48:43.0"), Some(millis));
        assert_eq!(super::parse_datetime("yesterday"), None);
    }
}

#[cfg(test)]
mod duration_tests {
    #[test]
    fn a_duration_reads_like_java_time_util() {
        assert_eq!(super::format_duration(0), "0 milliseconds");
        assert_eq!(super::format_duration(60_000), "1 minute");
        assert_eq!(
            super::format_duration(86_400_000 + 2 * 3_600_000 + 5_000),
            "1 day, 2 hours, 5 seconds"
        );
        assert_eq!(super::format_duration(1_001), "1 second, 1 millisecond");
    }
}

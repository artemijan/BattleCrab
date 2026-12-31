//! Port of `commons/util/Rnd.java` and small helpers.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::str::FromStr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use num_bigint_dig::BigInt;
use rand::RngExt;

use crate::number::ToNumber;

/// The value `table` pairs with `key`: the shape of the port's small constant
/// maps, which are read too rarely to be worth a hash.
pub fn lookup<K: PartialEq + Copy, V: Copy>(table: &[(K, V)], key: K) -> Option<V> {
    table.iter().find(|(k, _)| *k == key).map(|&(_, v)| v)
}

/// The keys of such a table, in its order.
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

/// The number (or other parsed value) `texts` holds under `key`; `default` when
/// it is absent or does not parse.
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

/// The values of a `separator`-separated list; what does not parse is left out.
#[must_use]
pub fn parse_list<T: FromStr, C: FromIterator<T>>(text: &str, separator: char) -> C {
    text.split(separator)
        .filter_map(|value| value.trim().parse().ok())
        .collect()
}

/// The pairs of a `;`-separated list, their halves parted by `separator`. A
/// pair with a half that `first` or `second` cannot read is left out.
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

/// Adds `value` to a list that holds each value once, in the order they came.
pub fn push_unique<T: PartialEq>(list: &mut Vec<T>, value: T) {
    if !list.contains(&value) {
        list.push(value);
    }
}

/// Locks `mutex`, a panic in an earlier holder notwithstanding: for bookkeeping,
/// which must not take the server down.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Parse a (possibly signed) base-16 hexid string into Java `BigInteger(s,16)
/// .toByteArray()` bytes (two's-complement, big-endian).
#[must_use]
pub fn hexid_from_string(s: &str) -> Option<Vec<u8>> {
    let big = BigInt::parse_bytes(s.trim().as_bytes(), 16)?;
    Some(big.to_signed_bytes_be())
}

/// `hexToString`: two's-complement bytes → signed `BigInteger` hex string.
#[must_use]
pub fn hexid_to_string(bytes: &[u8]) -> String {
    BigInt::from_signed_bytes_be(bytes).to_str_radix(16)
}

pub mod rnd {
    use super::RngExt;
    use rand::random;
    use rand::seq::{IndexedRandom, SliceRandom};

    /// `Rnd.nextInt()` — full-range random i32.
    #[must_use]
    pub fn next_int() -> i32 {
        random()
    }

    /// `Rnd.get(n)` — random value in `[0, n)`.
    #[must_use]
    pub fn get(n: i32) -> i32 {
        if n <= 0 {
            return 0;
        }
        rand::rng().random_range(0..n)
    }

    /// `Rnd.get(min, max)` — random value in `[min, max]` (inclusive, like Java).
    #[must_use]
    pub fn get_range(min: i32, max: i32) -> i32 {
        if min >= max {
            return min;
        }
        rand::rng().random_range(min..=max)
    }

    /// `Rnd.nextBytes(array)`.
    pub fn fill_bytes(buf: &mut [u8]) {
        rand::rng().fill(buf);
    }

    /// Returns true if random(0..100) < chance.
    #[must_use]
    pub fn chance(chance: f64) -> bool {
        rand::rng().random_range(0.0..100.0) < chance
    }

    /// Returns a random element from a slice.
    pub fn get_random_element<T>(slice: &[T]) -> Option<&T> {
        slice.choose(&mut rand::rng())
    }

    /// Shuffles a slice in place.
    pub fn shuffle<T>(slice: &mut [T]) {
        slice.shuffle(&mut rand::rng());
    }

    /// Internal wrapper to use our RNG where `rsa` wants `CryptoRng + RngCore`.
    /// Those are `rsa`'s own `rand_core` (0.6), not the one `rand` is built on,
    /// so the traits are implemented against its re-export.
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

    /// Returns a random f64 in `[0.0, 1.0)`.
    #[must_use]
    pub fn get_f64() -> f64 {
        rand::rng().random_range(0.0..1.0)
    }

    /// Returns a standard normal draw (mean 0, sd 1).
    #[must_use]
    pub fn next_gaussian() -> f64 {
        use rand_distr::{Distribution, StandardNormal};
        let mut rng = rand::rng();
        StandardNormal.sample(&mut rng)
    }
}

/// Hex-encode bytes (lowercase, no separator).
#[must_use]
pub fn hex_string(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// Port of `CommonUtil.generateHex(size)`: `size` random bytes, **none zero**
/// (the GS-link relies on this for its RSA leading-zero strip and hexid).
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

/// Java `StringUtil.isAlphaNumeric`: not empty, and every UTF-16 unit a
/// `Character.isLetterOrDigit` — the Unicode categories `L*` and `Nd`. Rust's
/// `char::is_alphanumeric` also takes `Nl`/`No` (Roman numerals, superscript
/// digits), so the categories are asked directly. A character outside the
/// Basic Multilingual Plane is two surrogate units in Java, and a surrogate is
/// neither, so it is refused too.
pub fn is_alpha_numeric(text: &str) -> bool {
    static LETTER_OR_DIGIT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^[\p{L}\p{Nd}]+$").expect("a fixed pattern")
    });
    text.chars().all(|c| u32::from(c) <= 0xFFFF) && LETTER_OR_DIGIT.is_match(text)
}

/// `isAlphaNumeric(name)` and then the whole name against a configured
/// `*NameTemplate` regex, the shape of Java's `CharacterCreate` and
/// `PetNameTable` name checks. A broken pattern allows every name (Java's
/// `PatternSyntaxException` fallbacks).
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

/// Howard Hinnant's `civil_from_days`: days-since-epoch → `(year, month, day)`.
/// The port pulls in no date crate, so this is the one place the calendar math
/// lives; every date/time formatter below is expressed on top of it.
#[must_use]
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097); // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let month = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Days since 1970-01-01 for a proleptic Gregorian date — the inverse of
/// [`civil_from_days`] (Howard Hinnant's `days_from_civil`).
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

/// Format epoch milliseconds as `YYYY-MM-DD` (Java `SimpleDateFormat
/// ("yyyy-MM-dd")`).
#[must_use]
pub fn format_date(millis: i64) -> String {
    let (y, m, d) = civil_from_days(millis.div_euclid(86_400_000));
    format!("{y:04}-{m:02}-{d:02}")
}

/// The `(day, month, year)` of an epoch-millis stamp (UTC) — for html
/// `<fstring>` date slots that want the parts separately.
#[must_use]
pub fn date_parts(millis: i64) -> (i64, i64, i64) {
    let (y, m, d) = civil_from_days(millis.div_euclid(86_400_000));
    (d, m, y)
}

/// The whole UTC calendar split of an epoch-millis stamp:
/// `(year, month, day, hour, minute, second)`.
///
/// [`civil_from_days`] only reaches the date, so every formatter that also
/// wanted a clock used to re-derive the time-of-day — and, in several cases,
/// the calendar math with it. This is that split, said once; the layout is all
/// a caller has left to choose.
#[must_use]
pub fn civil_from_millis(millis: i64) -> (i64, i64, i64, i64, i64, i64) {
    let secs = millis.div_euclid(1000);
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    let tod = secs.rem_euclid(86_400);
    (year, month, day, tod / 3600, (tod % 3600) / 60, tod % 60)
}

/// Java `TimeUtil.parseDuration`, in milliseconds: an integer then a unit,
/// case-insensitively `sec(s)`, `min(s)`, `hour(s)`, `day(s)`, `week(s)`,
/// `month(s)` (30 days) or `year(s)` (365 days) — `"20secs"`, `"9min"`,
/// `"2weeks"`. `None` where Java throws: no digits, no unit, an unknown unit,
/// a number past `int`.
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

/// Java `TimeUtil.formatDuration`: a span as "1 day, 2 hours, 3 minutes,
/// 4 seconds, 5 milliseconds", each part only when non-zero and plural past
/// one; "0 milliseconds" below one millisecond.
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

/// Format epoch milliseconds as `yyyy-MM-dd HH:mm:ss` (UTC) — the shape a SQL
/// `TIMESTAMP`/`DATETIME` column holds, read back by [`parse_datetime`].
#[must_use]
pub fn format_datetime(millis: i64) -> String {
    let (year, month, day, hour, minute, second) = civil_from_millis(millis);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

/// The inverse of [`format_datetime`]: `yyyy-MM-dd HH:mm:ss` (UTC, a trailing
/// fraction ignored) to epoch milliseconds. `None` when the text is not that
/// shape.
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

/// Format epoch milliseconds as `dd/MM HH:mm:ss` — Java
/// `CastleManorManager.getNextModeChange`'s `SimpleDateFormat("dd/MM HH:mm:ss")`.
/// No year, by Java's choice: the manor's next mode change is always within a
/// day. UTC here, like the port's other formatters.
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

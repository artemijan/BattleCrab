//! Port of `commons/util/PropertiesParser.java`.
//!
//! Reads Java-style `.properties`/`.ini` files and, like the Java version,
//! lets environment variables override file values. The env key is derived
//! from the file path: `config/Server.ini` → `CONFIG_SERVER_<KEY>`.

use std::collections::HashMap;
use std::num::IntErrorKind;
use std::path::Path;
use std::str::FromStr;

use tracing::warn;

pub struct PropertiesParser {
    file_name: String,
    env_path_prefix: String,
    properties: HashMap<String, String>,
}

/// A set of settings read from one ini file.
pub trait IniSection: Sized {
    /// The file, relative to the datapack root.
    const FILE: &'static str;

    fn from_parser(p: &PropertiesParser) -> Self;

    /// Reads [`Self::FILE`] under `root`, a prefix joined straight onto it: it
    /// ends in `/`, or is empty for the working directory.
    #[must_use]
    fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, Self::FILE))
    }

    /// The settings an in-memory ini body gives, for tests and for callers
    /// that assemble a config without a file on disk.
    #[must_use]
    fn from_content(content: &str) -> Self {
        Self::from_parser(&PropertiesParser::from_content(Self::FILE, content))
    }
}

/// The settings of one ini file as a table, a row for each field: how it is
/// read, its key, and the default for a file or key that is absent. Writes the
/// struct's [`IniSection`] and its `Default`, so that a default stands in one
/// place.
#[macro_export]
macro_rules! ini_settings {
    ($settings:ident, $file:expr, { $($field:ident: $get:ident($key:literal, $default:expr),)+ }) => {
        impl Default for $settings {
            fn default() -> Self {
                Self { $($field: $default,)+ }
            }
        }

        impl $crate::config::IniSection for $settings {
            const FILE: &'static str = $file;

            fn from_parser(p: &$crate::config::PropertiesParser) -> Self {
                Self { $($field: p.$get($key, $default).into(),)+ }
            }
        }
    };
}

impl PropertiesParser {
    /// Derives the environment-override prefix from a config path:
    /// `config/Server.ini` → `CONFIG_SERVER`.
    fn env_prefix(path: &Path) -> String {
        path.to_string_lossy()
            .replace("./", "")
            .trim_end_matches(".ini")
            .replace('.', "")
            .replace('/', "_")
            .trim()
            .to_uppercase()
    }

    /// Loads `{root}{relative}` while deriving the env-override prefix from
    /// `relative` **alone**.
    ///
    /// Without this the variable name follows the datapack location: started
    /// inside `dist/game` the key is `CONFIG_DATABASE_URL`, started from the repo
    /// root it becomes `DIST_GAME_CONFIG_DATABASE_URL`. An override that works in
    /// one deployment would then silently do nothing in the other.
    #[must_use]
    pub fn load_rel(root: &str, relative: &str) -> Self {
        let mut parser = Self::load(format!("{root}{relative}"));
        parser.env_path_prefix = Self::env_prefix(Path::new(relative));
        parser
    }

    /// Builds a parser over an in-memory ini body, for tests and for callers
    /// that assemble config without a file on disk. `name` only ever shows up
    /// in the missing-key / invalid-value warnings.
    #[must_use]
    pub fn from_content(name: &str, content: &str) -> Self {
        let mut properties = HashMap::new();
        parse_properties(content, &mut properties);
        Self {
            file_name: name.to_string(),
            env_path_prefix: Self::env_prefix(Path::new(name)),
            properties,
        }
    }

    pub fn load(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref();
        let file_name = path
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let env_path_prefix = Self::env_prefix(path);

        let mut properties = HashMap::new();
        match std::fs::read_to_string(path) {
            Ok(content) => parse_properties(&content, &mut properties),
            Err(e) => {
                let attempted = std::env::current_dir().map_or_else(
                    |_| path.display().to_string(),
                    |d| d.join(path).display().to_string(),
                );
                tracing::error!(
                    "[{file_name}] Could not load config file {attempted}: {e} — ALL keys will use defaults"
                );
            }
        }

        Self {
            file_name,
            env_path_prefix,
            properties,
        }
    }

    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.properties.contains_key(key)
    }

    /// The raw value as `java.util.Properties` holds it: leading whitespace
    /// stripped, **trailing whitespace kept**. Each getter then trims (or not)
    /// exactly as its `ConfigReader` counterpart's parse does, so a stray
    /// trailing space changes the result the way it does in Java. An env
    /// override is trimmed outright, since it never came from the file.
    fn value(&self, key: &str) -> Option<String> {
        let env_key = format!("{}_{}", self.env_path_prefix, key.to_uppercase());
        std::env::var(env_key)
            .ok()
            .map(|v| v.trim().to_string())
            .or_else(|| self.properties.get(key).cloned())
    }

    #[must_use]
    pub fn get_string(&self, key: &str, default: &str) -> String {
        if let Some(v) = self.value(key) {
            v
        } else {
            self.warn_missing(key, default);
            default.to_string()
        }
    }

    /// The values of a `separator`-separated list, each read with
    /// [`list_entry`]. `default` is the list's text for an absent key.
    ///
    /// # Panics
    /// On a number that does not fit `T`.
    #[must_use]
    pub fn get_list<T: FromStr, C: FromIterator<T>>(
        &self,
        key: &str,
        default: &str,
        separator: char,
    ) -> C {
        self.get_string(key, default)
            .split(separator)
            .filter_map(|entry| list_entry(key, entry))
            .collect()
    }

    /// The pairs of an `a,b;a,b` list, each half read with [`list_entry`].
    ///
    /// # Panics
    /// On a number that does not fit its half.
    #[must_use]
    pub fn get_pairs<A: FromStr, B: FromStr, C: FromIterator<(A, B)>>(
        &self,
        key: &str,
        default: &str,
    ) -> C {
        crate::util::parse_pairs_with(
            &self.get_string(key, default),
            ',',
            |a| list_entry(key, a),
            |b| list_entry(key, b),
        )
    }

    /// `Boolean.parseBoolean`: `true` only for `"true"` in any case, and
    /// **`false` for everything else**, `"True "` included — silently, since
    /// `parseBoolean` never throws and Java never falls back to the default
    /// for a present value.
    #[must_use]
    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        if let Some(v) = self.value(key) {
            v.eq_ignore_ascii_case("true")
        } else {
            self.warn_missing(key, default);
            default
        }
    }

    #[must_use]
    pub fn get_int(&self, key: &str, default: i32) -> i32 {
        self.get_number(key, default)
    }

    /// A whole number of whatever type the setting has, read with
    /// [`parse_number`]. Text that is not a number gives the default.
    ///
    /// # Panics
    /// On a number that does not fit `T`: the config has to be corrected before
    /// the server runs with it.
    #[must_use]
    pub fn get_number<T: ConfigNumber>(&self, key: &str, default: T) -> T {
        self.get_with(key, default, |v| parse_number(key, v))
    }

    #[must_use]
    pub fn get_long(&self, key: &str, default: i64) -> i64 {
        self.get_number(key, default)
    }

    /// [`get_int`](Self::get_int) times `factor`: a setting in seconds that is
    /// kept in milliseconds, say.
    ///
    /// # Panics
    /// On a number that does not fit, before or after the multiplication.
    #[must_use]
    pub fn get_int_times(&self, key: &str, default: i32, factor: i32) -> i32 {
        let value = self.get_int(key, default);
        value.checked_mul(factor).unwrap_or_else(|| {
            panic!(
                "{key} = {value} is out of range: it must be from {} to {}",
                i32::MIN / factor,
                i32::MAX / factor
            )
        })
    }

    /// `Float.parseFloat` trims surrounding whitespace, unlike the integer
    /// parsers (`"5 "` is a `NumberFormatException` for `getInt`).
    ///
    /// # Panics
    /// On a number too large for an `f32`, which would be read as infinity.
    #[must_use]
    pub fn get_float(&self, key: &str, default: f32) -> f32 {
        self.get_with(key, default, |v| {
            let number: f32 = v.trim().parse().ok()?;
            assert!(
                number.is_finite() || !v.contains(|c: char| c.is_ascii_digit()),
                "{key} = {v} is out of range: it must be from {} to {}",
                f32::MIN,
                f32::MAX
            );
            Some(number)
        })
    }

    /// Java `PropertiesParser.getDuration` + `TimeUtil.parseDuration`, in
    /// **seconds**: a `<integer><unit>` pattern such as `20secs`, falling back
    /// to `default_secs` when the key is absent or the pattern is malformed.
    ///
    /// Units are [`crate::util::parse_duration_ms`]'s: `sec(s)` up to
    /// `year(s)`. (An older Java built `week(s)`/`month(s)`/`year(s)` with
    /// `Duration.of`, which rejects them; the reference revision uses
    /// `Duration.ofDays`, so they are live.)
    pub fn get_duration_secs(&self, key: &str, default_secs: i64) -> i64 {
        let Some(raw) = self.value(key) else {
            self.warn_missing(key, default_secs);
            return default_secs;
        };
        // More than Java's `int` is refused, not replaced by the default.
        let digits = raw.trim().split(|c: char| !c.is_ascii_digit()).next();
        let _ = digits.and_then(|digits| parse_number::<i32>(key, digits));
        if let Some(ms) = crate::util::parse_duration_ms(raw.trim()) {
            ms / 1000
        } else {
            warn!(
                "[{}] Invalid value specified for key: {key} specified value: {raw} \
                 should be time pattern using default value: {default_secs}s",
                self.file_name
            );
            default_secs
        }
    }

    /// Like [`get_int`](Self::get_int), but an **absent** key yields `None`
    /// instead of a missing-property warning.
    ///
    /// For the handful of keys the reference server does not read either, so
    /// their absence from the shipped `.ini` is the expected state rather than
    /// config drift — `GrandBoss.ini`'s missing `RandomOfBaiumSpawn` is the
    /// motivating case. Reach for this only when the *reference* omits the key
    /// too; using it to quiet a key that genuinely should be present is how the
    /// missing-property warning stops being worth reading.
    ///
    /// A present-but-unparseable value still warns, since that is drift, and a
    /// number that does not fit panics as in [`get_number`](Self::get_number).
    pub fn get_int_opt(&self, key: &str) -> Option<i32> {
        let raw = self.value(key)?;
        let parsed = parse_number(key, &raw);
        if parsed.is_none() {
            warn!(
                "[{}] Invalid value specified for key: {key} specified value: {raw} — ignored",
                self.file_name
            );
        }
        parsed
    }

    /// The value under `key` as `parse` reads it; `default`, with a warning, when
    /// the key is absent or `parse` refuses its value.
    fn get_with<T: std::fmt::Display>(
        &self,
        key: &str,
        default: T,
        parse: impl Fn(&str) -> Option<T>,
    ) -> T {
        let Some(value) = self.value(key) else {
            self.warn_missing(key, &default);
            return default;
        };
        parse(&value).unwrap_or_else(|| {
            warn!(
                "[{}] Invalid value specified for key: {key} specified value: {value} using default value: {default}",
                self.file_name
            );
            default
        })
    }

    fn warn_missing(&self, key: &str, default: impl std::fmt::Display) {
        warn!(
            "[{}] missing property for key: {key} using default value: {default}",
            self.file_name
        );
    }
}

/// Minimal `java.util.Properties` line format: `#`/`!` comments, `key = value`
/// (also `:` separator), trailing-backslash line continuation.
fn parse_properties(content: &str, out: &mut HashMap<String, String>) {
    let mut logical = String::new();
    for line in content.lines() {
        let trimmed_start = line.trim_start();
        if logical.is_empty()
            && (trimmed_start.is_empty()
                || trimmed_start.starts_with('#')
                || trimmed_start.starts_with('!'))
        {
            continue;
        }
        if let Some(stripped) = trimmed_start.strip_suffix('\\') {
            logical.push_str(stripped);
            continue;
        }
        logical.push_str(trimmed_start);

        if let Some(sep) = logical.find(['=', ':']) {
            let key = logical[..sep].trim().to_string();
            // `Properties.load` strips the whitespace after the separator
            // but keeps a value's trailing whitespace.
            let value = logical[sep + 1..].trim_start().to_string();
            if !key.is_empty() {
                out.insert(key, value);
            }
        }
        logical.clear();
    }
}

/// The type of a whole-number setting.
pub trait ConfigNumber: TryFrom<i64> + std::fmt::Display {
    /// The smallest and the largest value, for the message.
    const LIMITS: (Self, Self);
}

macro_rules! config_numbers {
    ($($ty:ty),*) => { $(
        impl ConfigNumber for $ty {
            const LIMITS: (Self, Self) = (<$ty>::MIN, <$ty>::MAX);
        }
    )* };
}

config_numbers!(u8, u16, u32, u64, usize, i32, i64);

/// The number in the setting `name`; `None` when `value` is not a number.
///
/// # Panics
/// On a number that does not fit `T`: cut to size it would be another setting
/// than the one written.
#[must_use]
pub fn parse_number<T: ConfigNumber>(name: &str, value: &str) -> Option<T> {
    let number = match value.parse::<i64>() {
        Ok(number) => T::try_from(number).ok(),
        Err(e)
            if matches!(
                e.kind(),
                IntErrorKind::PosOverflow | IntErrorKind::NegOverflow
            ) =>
        {
            None
        }
        Err(_) => return None,
    };
    let (min, max) = T::LIMITS;
    assert!(
        number.is_some(),
        "{name} = {value} is out of range: it must be from {min} to {max}"
    );
    number
}

/// One value of the list setting `name`; `None`, which leaves it out, for text
/// that is not a number.
///
/// # Panics
/// On a number that does not fit `T`, as in [`parse_number`].
#[must_use]
pub fn list_entry<T: FromStr>(name: &str, entry: &str) -> Option<T> {
    let entry = entry.trim();
    let value = entry.parse().ok();
    let digits = entry.strip_prefix(['-', '+']).unwrap_or(entry);
    let is_number = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    assert!(
        value.is_some() || !is_number,
        "{name}: {entry} is out of range"
    );
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_that_does_not_fit_its_setting_is_refused() {
        let port = |value: &str| {
            PropertiesParser::from_content("test.ini", &format!("Port = {value}\n"))
                .get_number("Port", 7777u16)
        };
        assert_eq!(port("0"), 0);
        assert_eq!(port("65535"), 65535);
        assert_eq!(port("abc"), 7777, "not a number: the default");
        for value in ["65536", "73313", "-1", "99999999999999999999"] {
            assert!(
                std::panic::catch_unwind(|| port(value)).is_err(),
                "{value} is refused"
            );
        }
    }

    #[test]
    fn a_number_that_overflows_on_the_way_to_its_setting_is_refused() {
        let p = PropertiesParser::from_content(
            "test.ini",
            "Seconds = 60\nMany = 3000000\nFloat = 1e39\nTime = 3000000000secs\nInt = 3000000000\n",
        );
        assert_eq!(p.get_int_times("Seconds", 1, 1000), 60_000);
        assert_eq!(p.get_int_times("Absent", 2, 1000), 2000);
        let reads: [(&str, &dyn Fn()); 4] = [
            ("Many", &|| _ = p.get_int_times("Many", 1, 1000)),
            ("Float", &|| _ = p.get_float("Float", 1.0)),
            ("Time", &|| _ = p.get_duration_secs("Time", 1)),
            ("Int", &|| _ = p.get_int_opt("Int")),
        ];
        for (key, read) in reads {
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read));
            assert!(caught.is_err(), "{key} is refused");
        }
    }

    #[test]
    fn parses_basic_ini() {
        let mut map = HashMap::new();
        parse_properties(
            "# comment\nLoginserverPort = 2106\nEmpty=\nFlag = True\n",
            &mut map,
        );
        assert_eq!(map.get("LoginserverPort").unwrap(), "2106");
        assert_eq!(map.get("Empty").unwrap(), "");
        assert_eq!(map.get("Flag").unwrap(), "True");
    }

    /// `Properties.load` keeps a value's trailing whitespace, and each
    /// `ConfigReader` getter parses it as Java's own parser would. Salvation
    /// ships `FakeDeathUntarget = True ` (trailing space), which Java reads as
    /// **false**.
    #[test]
    fn trailing_whitespace_is_parsed_the_java_way() {
        let p = PropertiesParser::from_content(
            "t.ini",
            "B = True \nI = 5 \nF = 2.5 \nS = text \nOk = True\n",
        );
        assert!(!p.get_bool("B", true), "Boolean.parseBoolean(\"True \")");
        assert!(p.get_bool("Ok", false));
        assert_eq!(p.get_int("I", 7), 7, "Integer.parseInt(\"5 \") throws");
        assert_eq!(p.get_float("F", 0.0), 2.5, "Float.parseFloat trims");
        assert_eq!(p.get_string("S", ""), "text ");
    }

    #[test]
    fn a_list_skips_junk_and_refuses_a_number_that_does_not_fit() {
        let list = |value: &str| -> Vec<i32> {
            PropertiesParser::from_content("test.ini", &format!("Ids = {value}\n"))
                .get_list("Ids", "", ',')
        };
        assert_eq!(list("1, 2 ,oops,,3"), [1, 2, 3]);
        assert!(std::panic::catch_unwind(|| list("1,3000000000")).is_err());
    }
}

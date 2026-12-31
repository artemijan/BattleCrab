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

pub trait IniSection: Sized {
    const FILE: &'static str;

    fn from_parser(p: &PropertiesParser) -> Self;

    #[must_use]
    fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, Self::FILE))
    }

    #[must_use]
    fn from_content(content: &str) -> Self {
        Self::from_parser(&PropertiesParser::from_content(Self::FILE, content))
    }
}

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
    fn env_prefix(path: &Path) -> String {
        path.to_string_lossy()
            .replace("./", "")
            .trim_end_matches(".ini")
            .replace('.', "")
            .replace('/', "_")
            .trim()
            .to_uppercase()
    }

    /// Derives the env-override prefix from `relative` alone, so the variable
    /// name does not change with the datapack location.
    #[must_use]
    pub fn load_rel(root: &str, relative: &str) -> Self {
        let mut parser = Self::load(format!("{root}{relative}"));
        parser.env_path_prefix = Self::env_prefix(Path::new(relative));
        parser
    }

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

    /// The raw value: leading whitespace stripped, trailing kept, so each
    /// getter decides whether to trim. An env override is trimmed outright.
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

    /// `true` only for "true" in any case; anything else present, "True "
    /// included, is `false`, not the default.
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

    /// Trims surrounding whitespace, unlike the integer getters, which refuse
    /// "5 ".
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

    /// A `<integer><unit>` duration such as `20secs`, in seconds;
    /// `default_secs` when the key is absent or malformed.
    pub fn get_duration_secs(&self, key: &str, default_secs: i64) -> i64 {
        let Some(raw) = self.value(key) else {
            self.warn_missing(key, default_secs);
            return default_secs;
        };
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

    /// `None` for an absent key, without the missing-property warning. Only for
    /// keys that are expected to be absent from the shipped ini.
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
            let value = logical[sep + 1..].trim_start().to_string();
            if !key.is_empty() {
                out.insert(key, value);
            }
        }
        logical.clear();
    }
}

pub trait ConfigNumber: TryFrom<i64> + std::fmt::Display {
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

use rustc_hash::FxHashMap;

use crate::xml;
use crate::xml::attr_str;
use tracing::info;

pub const ACCESS_LEVELS_FILE: &str = "config/AccessLevels.xml";
pub const ADMIN_COMMANDS_FILE: &str = "config/AdminCommands.xml";

const DEFAULT_COLOR: i32 = 0xFF_FFFF;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the yes/no attributes of an access level in the XML"
)]
pub struct AccessLevel {
    pub level: i32,
    pub name: String,
    /// BGR-packed, the client's order.
    pub name_color: i32,
    pub title_color: i32,
    /// The next level down whose commands this one inherits; 0 is none.
    pub child: i32,
    pub is_gm: bool,
    pub allow_peace_attack: bool,
    pub allow_fixed_res: bool,
    pub allow_transaction: bool,
    pub allow_alt_g: bool,
    pub give_damage: bool,
    pub take_aggro: bool,
    pub gain_exp: bool,
}

impl Default for AccessLevel {
    fn default() -> Self {
        Self::user_default()
    }
}

impl AccessLevel {
    #[must_use]
    pub fn user_default() -> Self {
        Self {
            level: 0,
            name: "User".to_string(),
            name_color: DEFAULT_COLOR,
            title_color: DEFAULT_COLOR,
            child: 0,
            is_gm: false,
            allow_peace_attack: false,
            allow_fixed_res: false,
            allow_transaction: true,
            allow_alt_g: false,
            give_damage: true,
            take_aggro: true,
            gain_exp: true,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AdminCommandAccessRight {
    pub command: String,
    pub access_level: i32,
    pub require_confirm: bool,
    #[serde(default)]
    pub description: String,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct AdminData {
    access_levels: FxHashMap<i32, AccessLevel>,
    command_rights: FxHashMap<String, AdminCommandAccessRight>,
    /// The `command_rights` keys in file order, which `//commands` lists by.
    #[serde(default)]
    command_order: Vec<String>,
    highest_level: i32,
    user_default: AccessLevel,
}

impl AdminData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self {
            user_default: AccessLevel::user_default(),
            ..Default::default()
        };
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{ACCESS_LEVELS_FILE}")) {
            data.parse_access_levels(&content);
        }
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{ADMIN_COMMANDS_FILE}")) {
            data.parse_admin_commands(&content);
        }
        info!(
            "AdminData: Loaded {} access levels, {} access commands.",
            data.access_levels.len(),
            data.command_rights.len()
        );
        data
    }

    fn parse_access_levels(&mut self, content: &str) {
        for e in xml::elements(content, "access") {
            let attr = |key: &str| attr_str(&e, key);
            let get_i32 = |key: &str, default: i32| {
                attr(key)
                    .and_then(|v| v.parse::<i32>().ok())
                    .unwrap_or(default)
            };
            let get_bool = |key: &str, default: bool| {
                attr(key).map_or(default, |v| v.eq_ignore_ascii_case("true"))
            };
            let get_color = |key: &str| {
                attr(key)
                    .and_then(|v| i32::from_str_radix(v.trim_start_matches("0x"), 16).ok())
                    .unwrap_or(DEFAULT_COLOR)
            };
            let Some(level) = attr("level").and_then(|v| v.parse::<i32>().ok()) else {
                continue;
            };
            let access = AccessLevel {
                level,
                name: attr("name").unwrap_or_default(),
                name_color: get_color("nameColor"),
                title_color: get_color("titleColor"),
                child: get_i32("childAccess", 0),
                is_gm: get_bool("isGM", false),
                allow_peace_attack: get_bool("allowPeaceAttack", false),
                allow_fixed_res: get_bool("allowFixedRes", false),
                allow_transaction: get_bool("allowTransaction", true),
                allow_alt_g: get_bool("allowAltg", false),
                give_damage: get_bool("giveDamage", true),
                take_aggro: get_bool("takeAggro", true),
                gain_exp: get_bool("gainExp", true),
            };
            if level > self.highest_level {
                self.highest_level = level;
            }
            self.access_levels.insert(level, access);
        }
    }

    fn parse_admin_commands(&mut self, content: &str) {
        for e in xml::elements(content, "admin") {
            let attr = |key: &str| attr_str(&e, key);
            // The XML names commands without the `admin_` prefix.
            let Some(command) = attr("command").map(|c| format!("admin_{c}")) else {
                continue;
            };
            let access_level = attr("accessLevel")
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(100);
            let require_confirm =
                attr("confirmDlg").is_some_and(|v| v.eq_ignore_ascii_case("true"));
            // Keys are lowercased: some XML entries are camelCase, and lookups
            // get the lowercased command word.
            let description = attr("description").unwrap_or_default();
            let key = command.to_ascii_lowercase();
            // A repeated command keeps its first position.
            if !self.command_rights.contains_key(&key) {
                self.command_order.push(key.clone());
            }
            self.command_rights.insert(
                key,
                AdminCommandAccessRight {
                    command,
                    access_level,
                    require_confirm,
                    description,
                },
            );
        }
    }

    /// Negative levels collapse to Banned (-1); an unknown one gives the
    /// level-0 "User".
    #[must_use]
    pub fn access_level(&self, level: i32) -> &AccessLevel {
        let key = if level < 0 { -1 } else { level };
        self.access_levels.get(&key).unwrap_or(&self.user_default)
    }

    #[must_use]
    pub fn is_gm(&self, level: i32) -> bool {
        self.access_level(level).is_gm
    }

    /// A level-0 character is raised to `default_level` when that is above zero
    /// and defined.
    #[must_use]
    pub fn effective_access_level(&self, level: i32, default_level: i32) -> i32 {
        if self.access_level(level).level != 0 || default_level <= 0 {
            return level;
        }
        if self.access_levels.contains_key(&default_level) {
            default_level
        } else {
            0
        }
    }

    #[must_use]
    pub fn highest_level(&self) -> i32 {
        self.highest_level
    }

    pub fn command_rights_in_order(&self) -> impl Iterator<Item = &AdminCommandAccessRight> {
        self.command_order
            .iter()
            .filter_map(|k| self.command_rights.get(k))
    }

    #[must_use]
    pub fn has_command(&self, command: &str) -> bool {
        self.command_rights.contains_key(command)
    }

    #[must_use]
    pub fn require_confirm(&self, command: &str) -> bool {
        self.command_rights
            .get(command)
            .is_some_and(|r| r.require_confirm)
    }

    /// An unlisted command is granted to the master level only.
    #[must_use]
    pub fn has_access(&self, command: &str, char_level: i32) -> bool {
        match self.command_rights.get(command) {
            Some(right) => self.right_has_access(right, char_level),
            None => char_level > 0 && char_level == self.highest_level,
        }
    }

    fn right_has_access(&self, right: &AdminCommandAccessRight, char_level: i32) -> bool {
        // A right pointing at an undefined level denies everyone.
        let Some(required) = self.access_levels.get(&right.access_level) else {
            return false;
        };
        required.level == char_level || self.has_child_access(char_level, required.level)
    }

    /// The depth cap guards against a cyclic config.
    #[must_use]
    pub fn has_child_access(&self, char_level: i32, target_level: i32) -> bool {
        let mut current = self.access_levels.get(&char_level);
        for _ in 0..self.access_levels.len().max(1) {
            let Some(level) = current else { return false };
            if level.child <= 0 {
                return false;
            }
            match self.access_levels.get(&level.child) {
                Some(child) if child.level == target_level => return true,
                Some(child) => current = Some(child),
                None => return false,
            }
        }
        false
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_level_for_test(&mut self, access: AccessLevel) {
        self.access_levels.insert(access.level, access);
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self {
            user_default: AccessLevel::user_default(),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made_up() -> AdminData {
        let mut data = AdminData::empty();
        data.parse_access_levels(
            r#"<list>
            <access level="-1" name="Banned" />
            <access level="0" name="User" />
            <access level="50" name="Helper" isGM="true" />
            <access level="70" name="Game Master" isGM="true" childAccess="50" />
            <access level="100" name="Master" isGM="true" childAccess="70" />
            </list>"#,
        );
        data.parse_admin_commands(
            r#"<list>
            <admin command="heal" accessLevel="50" />
            <admin command="giveHero" accessLevel="70" confirmDlg="true" />
            <admin command="shutdown" />
            <admin command="orphan" accessLevel="60" />
            </list>"#,
        );
        data
    }

    #[test]
    fn access_level_lookup_and_negatives() {
        let data = made_up();
        assert_eq!(data.highest_level(), 100);
        assert_eq!(data.access_level(100).name, "Master");
        assert!(data.access_level(100).is_gm);
        assert!(!data.access_level(0).is_gm);
        assert_eq!(data.access_level(-5).name, "Banned");
        assert_eq!(data.access_level(999).level, 0);
        assert!(!data.is_gm(999));
    }

    #[test]
    fn master_passes_defined_and_undefined_commands() {
        let data = made_up();
        assert!(data.has_access("admin_heal", 100));
        assert!(data.has_access("admin_shutdown", 100));
        assert!(!data.has_access("admin_shutdown", 70));
        assert!(data.has_access("admin_unlisted", 100));
        assert!(!data.has_access("admin_unlisted", 70));
        assert!(!data.has_access("admin_unlisted", 0));
        assert!(!data.has_access("admin_orphan", 100));
    }

    #[test]
    fn non_gm_and_child_chain_gating() {
        let data = made_up();
        assert!(!data.has_access("admin_heal", 0));
        for level in [50, 70, 100] {
            assert!(data.has_access("admin_heal", level), "level {level}");
        }
        assert!(!data.has_access("admin_givehero", 50));
        assert!(data.has_child_access(100, 50));
        assert!(!data.has_child_access(50, 100));
    }

    #[test]
    fn require_confirm_reads_flag() {
        let data = made_up();
        assert!(data.require_confirm("admin_givehero"));
        assert!(!data.require_confirm("admin_heal"));
        assert!(!data.require_confirm("admin_unlisted"));
    }

    #[test]
    fn camelcase_commands_resolve_case_insensitively() {
        let data = made_up();
        assert!(data.has_command("admin_givehero"));
        assert!(data.has_access("admin_givehero", 70));
        let names: Vec<&str> = data
            .command_rights_in_order()
            .map(|r| r.command.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "admin_heal",
                "admin_giveHero",
                "admin_shutdown",
                "admin_orphan"
            ]
        );
    }
}

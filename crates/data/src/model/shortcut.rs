//! Macros are executed by the client; the server only stores them and echoes
//! them back.

use commons::number::ToNumber;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use enum_ordinalize::Ordinalize;

use super::components::player::{Macros, Shortcuts};

pub const MAX_SHORTCUTS_PER_BAR: i32 = 12;

pub const FIRST_MACRO_ID: i32 = 1000;

/// The number is both the wire value and the DB `type` column.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    Ordinalize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
#[repr(i32)]
#[ordinalize(ordinal(pub const fn ordinal, doc = "Java `ordinal()` — the client wire value and the stored `type` column."))]
#[ordinalize(from_ordinal(const fn checked_from_ordinal, doc = "`values()[ordinal]`, `None` for an ordinal no variant has."))]
pub enum ShortcutType {
    None = 0,
    Item = 1,
    Skill = 2,
    Action = 3,
    Macro = 4,
    Recipe = 5,
    Bookmark = 6,
}

impl ShortcutType {
    #[must_use]
    pub fn from_ordinal(v: i32) -> Self {
        Self::checked_from_ordinal(v).unwrap_or(Self::None)
    }
}

/// The number is both the wire value and the value stored in the `commands`
/// column.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    Ordinalize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
#[repr(i32)]
#[ordinalize(ordinal(pub const fn ordinal, doc = "Java `ordinal()` — the wire value and the `commands` encoding."))]
#[ordinalize(from_ordinal(const fn checked_from_ordinal, doc = "`values()[ordinal]`, `None` for an ordinal no variant has."))]
pub enum MacroType {
    None = 0,
    Skill = 1,
    Action = 2,
    Text = 3,
    Shortcut = 4,
    Item = 5,
    Delay = 6,
}

impl MacroType {
    #[must_use]
    pub fn from_ordinal(v: i32) -> Self {
        Self::checked_from_ordinal(v).unwrap_or(Self::None)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub slot: i32,
    /// 0-9 in the UI, but 0-19 is accepted.
    pub page: i32,
    pub kind: ShortcutType,
    pub id: i32,
    pub level: i32,
    pub sub_level: i32,
    /// 1 player, 2 summon.
    pub character_type: i32,
    /// -1 = ungrouped.
    pub shared_reuse_group: i32,
}

impl Shortcut {
    #[must_use]
    pub fn client_slot(&self) -> i32 {
        self.slot + self.page * MAX_SHORTCUTS_PER_BAR
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MacroCmd {
    pub entry: i32,
    pub kind: MacroType,
    /// Skill id, action id, page (SHORTCUT), item id or delay in seconds.
    pub d1: i32,
    /// Skill level, or slot (SHORTCUT).
    pub d2: i32,
    pub cmd: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Macro {
    pub id: i32,
    pub icon: i32,
    pub name: String,
    pub descr: String,
    pub acronym: String,
    pub commands: Vec<MacroCmd>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroUpdateType {
    Add,
    List,
    Modify,
    Delete,
}

impl Shortcuts {
    #[must_use]
    pub fn get(&self, slot: i32, page: i32) -> Option<&Shortcut> {
        self.0.get(&(slot + page * MAX_SHORTCUTS_PER_BAR))
    }

    pub fn put(&mut self, sc: Shortcut) -> Option<Shortcut> {
        self.0.insert(sc.client_slot(), sc)
    }

    pub fn remove(&mut self, slot: i32, page: i32) -> Option<Shortcut> {
        self.0.remove(&(slot + page * MAX_SHORTCUTS_PER_BAR))
    }

    pub fn iter(&self) -> impl Iterator<Item = &Shortcut> {
        self.0.values()
    }

    #[must_use]
    pub fn slots_of_macro(&self, macro_id: i32) -> Vec<(i32, i32)> {
        self.0
            .values()
            .filter(|sc| sc.kind == ShortcutType::Macro && sc.id == macro_id)
            .map(|sc| (sc.slot, sc.page))
            .collect()
    }

    #[must_use]
    pub fn from_list(list: Vec<Shortcut>) -> Self {
        Self(BTreeMap::from_iter(
            list.into_iter().map(|sc| (sc.client_slot(), sc)),
        ))
    }
}

impl Default for Macros {
    fn default() -> Self {
        Self {
            next_id: FIRST_MACRO_ID,
            entries: Vec::new(),
        }
    }
}

impl Macros {
    #[must_use]
    pub fn get(&self, id: i32) -> Option<&Macro> {
        self.entries.iter().find(|m| m.id == id)
    }

    /// Id 0 is a new macro (next free id, `Add`); any other id replaces in
    /// place (`Modify`).
    pub fn register(&mut self, mut macro_: Macro) -> (i32, MacroUpdateType) {
        if macro_.id == 0 {
            while self.entries.iter().any(|m| m.id == self.next_id) {
                self.next_id += 1;
            }
            macro_.id = self.next_id;
            self.next_id += 1;
            let id = macro_.id;
            self.entries.push(macro_);
            (id, MacroUpdateType::Add)
        } else {
            let id = macro_.id;
            match self.entries.iter_mut().find(|m| m.id == id) {
                Some(slot) => *slot = macro_,
                // An unknown id is inserted and still reported as `Modify`.
                None => self.entries.push(macro_),
            }
            (id, MacroUpdateType::Modify)
        }
    }

    pub fn delete(&mut self, id: i32) -> Option<Macro> {
        let idx = self.entries.iter().position(|m| m.id == id)?;
        Some(self.entries.remove(idx))
    }

    #[must_use]
    pub fn from_list(entries: Vec<Macro>) -> Self {
        Self {
            next_id: FIRST_MACRO_ID,
            entries,
        }
    }
}

/// `type,d1,d2[,cmd];` per command, the whole string cut at 255 characters
/// although the column holds 500.
#[must_use]
pub fn encode_commands(commands: &[MacroCmd]) -> String {
    let mut s = String::with_capacity(300);
    for cmd in commands {
        let _ = write!(s, "{},{},{}", cmd.kind.ordinal(), cmd.d1, cmd.d2);
        if !cmd.cmd.is_empty() {
            s.push(',');
            s.push_str(&cmd.cmd);
        }
        s.push(';');
    }
    // Cut by characters, not bytes: `String::truncate` panics inside a
    // multi-byte character.
    if let Some((cut, _)) = s.char_indices().nth(255) {
        s.truncate(cut);
    }
    s
}

/// Entries with fewer than 3 fields are skipped; only the 4th field is the
/// command text, so a comma inside it truncates it.
#[must_use]
pub fn decode_commands(s: &str) -> Vec<MacroCmd> {
    let mut out = Vec::new();
    for part in s.split(';') {
        let tokens: Vec<&str> = part.split(',').collect();
        if tokens.len() < 3 || tokens[..3].iter().any(|t| t.trim().is_empty()) {
            continue;
        }
        let (Ok(kind), Ok(d1), Ok(d2)) = (
            tokens[0].parse::<i32>(),
            tokens[1].parse::<i32>(),
            tokens[2].parse::<i32>(),
        ) else {
            continue;
        };
        let cmd = tokens.get(3).copied().unwrap_or("").to_string();
        out.push(MacroCmd {
            entry: out.len().to_i32(),
            kind: MacroType::from_ordinal(kind),
            d1,
            d2,
            cmd,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(kind: MacroType, d1: i32, d2: i32, cmd: &str) -> MacroCmd {
        MacroCmd {
            entry: 0,
            kind,
            d1,
            d2,
            cmd: cmd.to_string(),
        }
    }

    #[test]
    fn ordinals_match_java_and_round_trip() {
        let shortcuts = [
            (ShortcutType::None, 0),
            (ShortcutType::Item, 1),
            (ShortcutType::Skill, 2),
            (ShortcutType::Action, 3),
            (ShortcutType::Macro, 4),
            (ShortcutType::Recipe, 5),
            (ShortcutType::Bookmark, 6),
        ];
        for (kind, ordinal) in shortcuts {
            assert_eq!(kind.ordinal(), ordinal, "{kind:?}");
            assert_eq!(ShortcutType::from_ordinal(ordinal), kind);
        }
        let macros = [
            (MacroType::None, 0),
            (MacroType::Skill, 1),
            (MacroType::Action, 2),
            (MacroType::Text, 3),
            (MacroType::Shortcut, 4),
            (MacroType::Item, 5),
            (MacroType::Delay, 6),
        ];
        for (kind, ordinal) in macros {
            assert_eq!(kind.ordinal(), ordinal, "{kind:?}");
            assert_eq!(MacroType::from_ordinal(ordinal), kind);
        }
        for v in [i32::MIN, -1, 7, 100, i32::MAX] {
            assert_eq!(ShortcutType::from_ordinal(v), ShortcutType::None, "{v}");
            assert_eq!(MacroType::from_ordinal(v), MacroType::None, "{v}");
        }
    }

    #[test]
    fn commands_round_trip() {
        let cmds = vec![
            cmd(MacroType::Skill, 1177, 1, ""),
            cmd(MacroType::Delay, 5, 0, ""),
            cmd(MacroType::Text, 0, 0, "/loc"),
        ];
        let encoded = encode_commands(&cmds);
        assert_eq!(encoded, "1,1177,1;6,5,0;3,0,0,/loc;");
        let decoded = decode_commands(&encoded);
        assert_eq!(decoded.len(), 3);
        assert_eq!(decoded[0].kind, MacroType::Skill);
        assert_eq!(decoded[0].d1, 1177);
        assert_eq!(decoded[2].cmd, "/loc");
        assert_eq!(decoded[2].entry, 2);
    }

    #[test]
    fn decode_skips_malformed_entries() {
        let decoded = decode_commands("1,10;;garbage;2,20,0;");
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].kind, MacroType::Action);
        assert_eq!(decoded[0].d1, 20);
    }

    #[test]
    fn macro_ids_allocate_from_1000_skipping_taken() {
        let mut macros = Macros::from_list(vec![Macro {
            id: 1000,
            icon: 0,
            name: "taken".into(),
            descr: String::new(),
            acronym: String::new(),
            commands: vec![],
        }]);
        let m = Macro {
            id: 0,
            icon: 1,
            name: "new".into(),
            descr: String::new(),
            acronym: String::new(),
            commands: vec![],
        };
        let (id, update) = macros.register(m.clone());
        assert_eq!(id, 1001);
        assert_eq!(update, MacroUpdateType::Add);
        let (id2, update2) = macros.register(Macro {
            id: 1001,
            name: "edited".into(),
            ..m
        });
        assert_eq!(id2, 1001);
        assert_eq!(update2, MacroUpdateType::Modify);
        assert_eq!(macros.entries.len(), 2);
        assert_eq!(macros.get(1001).unwrap().name, "edited");
    }

    #[test]
    fn shortcut_slot_key_and_macro_cascade_scan() {
        let mut shortcuts = Shortcuts::default();
        let sc = Shortcut {
            slot: 3,
            page: 2,
            kind: ShortcutType::Macro,
            id: 1000,
            level: 0,
            sub_level: 0,
            character_type: 1,
            shared_reuse_group: -1,
        };
        shortcuts.put(sc);
        assert_eq!(sc.client_slot(), 27);
        assert!(shortcuts.get(3, 2).is_some());
        assert_eq!(shortcuts.slots_of_macro(1000), vec![(3, 2)]);
        assert_eq!(shortcuts.remove(3, 2), Some(sc));
        assert!(shortcuts.get(3, 2).is_none());
    }
}

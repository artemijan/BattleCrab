//! Port of `data/xml/InitialShortcutData` — the shortcut panel a freshly
//! created character starts with (`data/stats/players/initialShortcuts.xml`): global
//! pages, per-classId pages, and the macro presets MACRO slots reference.
//! Applied at character creation (`game_loop/client/lobby.rs`); persistence only —
//! there's no in-world session to echo packets to at that point.

use rustc_hash::FxHashMap;

use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

use crate::model::shortcut::{Macro, MacroCmd, MacroType, ShortcutType};
use crate::xml::{attr_i32, attr_str};

pub const INITIAL_SHORTCUTS_FILE: &str = "data/stats/players/initialShortcuts.xml";

/// One `<slot>` line — like Java's reuse of the `Shortcut` DTO but keeping
/// the item *id* semantics explicit (ITEM entries hold an item id until
/// creation resolves the created item's object id).
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct InitialShortcut {
    pub slot: i32,
    pub page: i32,
    pub kind: ShortcutType,
    pub id: i32,
    pub level: i32,
    pub character_type: i32,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct InitialShortcutData {
    global: Vec<InitialShortcut>,
    by_class: FxHashMap<i32, Vec<InitialShortcut>>,
    macro_presets: FxHashMap<i32, Macro>,
}

impl InitialShortcutData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::empty();
        let full_path = format!("{file_path}{INITIAL_SHORTCUTS_FILE}");
        if let Ok(content) = std::fs::read_to_string(&full_path) {
            data.parse(&content);
        }
        info!(
            "InitialShortcutData: Loaded {} global, {} class shortcut list(s), {} macro preset(s).",
            data.global.len(),
            data.by_class.len(),
            data.macro_presets.len()
        );
        data
    }

    fn parse(&mut self, content: &str) {
        let mut reader = Reader::from_str(content);
        // <shortcuts> scope: Some(None) = global, Some(Some(id)) = class list.
        let mut cur_class: Option<Option<i32>> = None;
        let mut cur_page = 0;
        // In-flight <macro>: (macro, enabled).
        let mut cur_macro: Option<(Macro, bool)> = None;
        // In-flight <command …> waiting for its text content.
        let mut cur_cmd: Option<MacroCmd> = None;
        loop {
            let event = reader.read_event();
            match event {
                Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                    // A self-closing element gets no End event — flush the
                    // in-flight command at the bottom of this arm.
                    let self_closing = matches!(event, Ok(Event::Empty(_)));
                    match e.name().as_ref() {
                        "shortcuts" => cur_class = Some(attr_i32(e, "classId")),
                        "page" => cur_page = attr_i32(e, "pageId").unwrap_or(0),
                        "slot" => {
                            let Some(scope) = &cur_class else { continue };
                            let Some(kind) =
                                attr_str(e, "shortcutType").map(|s| shortcut_type_of(&s))
                            else {
                                continue;
                            };
                            let sc = InitialShortcut {
                                slot: attr_i32(e, "slotId").unwrap_or(0),
                                page: cur_page,
                                kind,
                                id: attr_i32(e, "shortcutId").unwrap_or(0),
                                level: attr_i32(e, "shortcutLevel").unwrap_or(0),
                                character_type: attr_i32(e, "characterType").unwrap_or(0),
                            };
                            match scope {
                                Some(class_id) => {
                                    self.by_class.entry(*class_id).or_default().push(sc)
                                }
                                None => self.global.push(sc),
                            }
                        }
                        "macro" => {
                            let enabled = attr_str(e, "enabled").as_deref() != Some("false");
                            cur_macro = Some((
                                Macro {
                                    id: attr_i32(e, "macroId").unwrap_or(0),
                                    icon: attr_i32(e, "icon").unwrap_or(0),
                                    name: attr_str(e, "name").unwrap_or_default(),
                                    descr: attr_str(e, "description").unwrap_or_default(),
                                    acronym: attr_str(e, "acronym").unwrap_or_default(),
                                    commands: Vec::new(),
                                },
                                enabled,
                            ));
                        }
                        "command" => {
                            let Some((m, _)) = &mut cur_macro else {
                                continue;
                            };
                            let kind = attr_str(e, "type")
                                .map(|s| macro_type_of(&s))
                                .unwrap_or(MacroType::None);
                            // The Java `parseMacros` d1/d2 switch.
                            let (d1, d2) = match kind {
                                MacroType::Skill => (
                                    attr_i32(e, "skillId").unwrap_or(0),
                                    attr_i32(e, "skillLevel").unwrap_or(0),
                                ),
                                MacroType::Action => (attr_i32(e, "actionId").unwrap_or(0), 0),
                                MacroType::Shortcut => (
                                    attr_i32(e, "page").unwrap_or(0),
                                    attr_i32(e, "slot").unwrap_or(0),
                                ),
                                MacroType::Item => (attr_i32(e, "itemId").unwrap_or(0), 0),
                                MacroType::Delay => (attr_i32(e, "delay").unwrap_or(0), 0),
                                MacroType::Text | MacroType::None => (0, 0),
                            };
                            let cmd = MacroCmd {
                                entry: m.commands.len() as i32,
                                kind,
                                d1,
                                d2,
                                cmd: String::new(),
                            };
                            cur_cmd = Some(cmd);
                        }
                        _ => {}
                    }
                    if self_closing
                        && e.name().as_ref() == "command"
                        && let (Some(cmd), Some((m, _))) = (cur_cmd.take(), &mut cur_macro)
                    {
                        m.commands.push(cmd);
                    }
                }
                Ok(Event::Text(t)) => {
                    if let Some(cmd) = &mut cur_cmd {
                        cmd.cmd = t.into_inner().into_owned();
                    }
                }
                Ok(Event::End(e)) => match e.name().as_ref() {
                    "shortcuts" => cur_class = None,
                    "macro" => {
                        if let Some((m, enabled)) = cur_macro.take()
                            && enabled
                        {
                            self.macro_presets.insert(m.id, m);
                        }
                    }
                    "command" => {
                        if let (Some(cmd), Some((m, _))) = (cur_cmd.take(), &mut cur_macro) {
                            m.commands.push(cmd);
                        }
                    }
                    _ => {}
                },
                Ok(Event::Eof) => break,
                Err(_) => break,
                _ => {}
            }
        }
    }

    pub fn global(&self) -> &[InitialShortcut] {
        &self.global
    }

    pub fn for_class(&self, class_id: i32) -> &[InitialShortcut] {
        self.by_class
            .get(&class_id)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    pub fn macro_preset(&self, macro_id: i32) -> Option<&Macro> {
        self.macro_presets.get(&macro_id)
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self {
            global: Vec::new(),
            by_class: FxHashMap::default(),
            macro_presets: FxHashMap::default(),
        }
    }
}

fn shortcut_type_of(s: &str) -> ShortcutType {
    match s {
        "ITEM" => ShortcutType::Item,
        "SKILL" => ShortcutType::Skill,
        "ACTION" => ShortcutType::Action,
        "MACRO" => ShortcutType::Macro,
        "RECIPE" => ShortcutType::Recipe,
        "BOOKMARK" => ShortcutType::Bookmark,
        _ => ShortcutType::None,
    }
}

fn macro_type_of(s: &str) -> MacroType {
    match s {
        "SKILL" => MacroType::Skill,
        "ACTION" => MacroType::Action,
        "TEXT" => MacroType::Text,
        "SHORTCUT" => MacroType::Shortcut,
        "ITEM" => MacroType::Item,
        "DELAY" => MacroType::Delay,
        _ => MacroType::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(content: &str) -> InitialShortcutData {
        let mut data = InitialShortcutData::empty();
        data.parse(content);
        data
    }

    #[test]
    fn slots_go_to_the_open_page_of_everyone_or_of_one_class() {
        let data = parse(
            r#"<list>
            <shortcuts>
                <page pageId="0"><slot slotId="0" shortcutType="ACTION" shortcutId="2" /></page>
                <page pageId="3"><slot slotId="4" shortcutType="ITEM" shortcutId="57" /></page>
            </shortcuts>
            <shortcuts classId="10">
                <page pageId="1">
                    <slot slotId="1" shortcutType="SKILL" shortcutId="1177" shortcutLevel="5" />
                    <slot slotId="2" shortcutId="9" />
                </page>
            </shortcuts>
            </list>"#,
        );
        let places: Vec<_> = data
            .global()
            .iter()
            .map(|s| (s.page, s.slot, s.kind, s.id))
            .collect();
        assert_eq!(
            places,
            [
                (0, 0, ShortcutType::Action, 2),
                (3, 4, ShortcutType::Item, 57)
            ]
        );
        let mystic = data.for_class(10);
        assert_eq!(mystic.len(), 1, "a slot needs a type");
        assert_eq!((mystic[0].page, mystic[0].slot), (1, 1));
        assert_eq!(mystic[0].kind, ShortcutType::Skill);
        assert_eq!((mystic[0].id, mystic[0].level), (1177, 5));
        assert!(data.for_class(11).is_empty());
    }

    /// `parseMacros` skips a preset with `enabled="false"`, so the slot that
    /// names it resolves to nothing. Each command type reads its own numbers.
    #[test]
    fn disabled_macro_preset_is_skipped() {
        let data = parse(
            r#"<list><macros>
            <macro macroId="1" name="on" enabled="true">
                <command type="SKILL" skillId="7" skillLevel="2" />
                <command type="SHORTCUT" page="3" slot="4" />
                <command type="TEXT">/attack</command>
            </macro>
            <macro macroId="2" name="off" enabled="false"><command type="TEXT">/sit</command></macro>
            <macro macroId="3" name="default"></macro>
            </macros></list>"#,
        );
        assert!(data.macro_preset(2).is_none());
        assert!(data.macro_preset(3).is_some(), "enabled by default");
        let commands: Vec<_> = data
            .macro_preset(1)
            .unwrap()
            .commands
            .iter()
            .map(|c| (c.entry, c.kind, c.d1, c.d2, c.cmd.as_str()))
            .collect();
        assert_eq!(
            commands,
            [
                (0, MacroType::Skill, 7, 2, ""),
                (1, MacroType::Shortcut, 3, 4, ""),
                (2, MacroType::Text, 0, 0, "/attack"),
            ]
        );
    }
}

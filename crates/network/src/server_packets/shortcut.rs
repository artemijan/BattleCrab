//! Shortcut-panel and macro-list packets.

use super::opcodes;
use commons::network::{Opcode, PacketWriter};
use data::model::shortcut::{Shortcut, ShortcutType};

/// The ITEM-arm tail shared by `ShortCutInit` and `ShortCutRegister`:
/// augmentation option 1/2 + visual id of the item the shortcut names, as
/// `item_tail` reads them (zeros when the item is gone).
fn write_shortcut_item_tail(w: &mut PacketWriter, tail: [i32; 3]) {
    for v in tail {
        w.write_i32(v);
    }
}

/// One slot of the panel, as both packets write it. `character_type` says
/// whose the shortcut is: 1 the player's own.
fn write_shortcut(
    w: &mut PacketWriter,
    sc: &Shortcut,
    character_type: i32,
    item_tail: &impl Fn(i32) -> [i32; 3],
) {
    w.write_i32(sc.kind.ordinal());
    w.write_i32(sc.client_slot());
    match sc.kind {
        ShortcutType::Item => {
            w.write_i32(sc.id);
            w.write_i32(character_type);
            w.write_i32(sc.shared_reuse_group);
            w.write_i32(0); // reuse time left
            w.write_i32(0); // reuse total: 0 starts no cooldown
            write_shortcut_item_tail(w, item_tail(sc.id));
        }
        ShortcutType::Skill => {
            w.write_i32(sc.id);
            w.write_i16(sc.level as i16);
            w.write_i16(sc.sub_level as i16);
            w.write_i32(sc.shared_reuse_group);
            w.write_u8(0); // `ShowCount`
            w.write_i32(character_type);
        }
        ShortcutType::Action
        | ShortcutType::Macro
        | ShortcutType::Recipe
        | ShortcutType::Bookmark => {
            w.write_i32(sc.id);
            w.write_i32(character_type);
        }
        // Java's switch has no NONE arm — nothing more is written.
        ShortcutType::None => {}
    }
}

/// Port of `serverpackets/ShortCutInit` — the full panel, sent on enter
/// world and after every deletion (there's no per-slot delete packet; Java
/// re-sends the whole panel).
pub fn shortcut_init(
    shortcuts: &data::model::components::player::Shortcuts,
    item_tail: impl Fn(i32) -> [i32; 3],
) -> Vec<u8> {
    let mut w = opcodes::SHORT_CUT_INIT.writer();
    w.write_i32(shortcuts.0.len() as i32);
    for sc in shortcuts.0.values() {
        write_shortcut(&mut w, sc, 1, &item_tail);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ShortCutRegister` — the echo for one registered
/// slot.
pub fn shortcut_register(sc: &Shortcut, item_tail: impl Fn(i32) -> [i32; 3]) -> Vec<u8> {
    let mut w = opcodes::SHORT_CUT_REGISTER.writer();
    write_shortcut(&mut w, sc, sc.character_type, &item_tail);
    if sc.kind == ShortcutType::Skill {
        w.write_i32(0); // `SecurityLockable`
        w.write_i32(0); // `SecurityLock`
    }
    w.into_bytes()
}

/// Port of `serverpackets/SendMacroList`. `count` is the header's macro
/// count: the running total for `List` bursts, 1 for `Add`/`Modify`, 0 for
/// `Delete` (matching the Java call sites). The body is omitted for `Delete`
/// and for the has-no-macros `List` (macro `None`).
#[must_use]
pub fn send_macro_list(
    count: i32,
    macro_: Option<&data::model::shortcut::Macro>,
    update: data::model::shortcut::MacroUpdateType,
) -> Vec<u8> {
    use data::model::shortcut::MacroUpdateType;
    let mut w = opcodes::MACRO_LIST.writer();
    w.write_u8(match update {
        MacroUpdateType::Add | MacroUpdateType::List => 1,
        MacroUpdateType::Modify => 2,
        MacroUpdateType::Delete => 0,
    });
    // Modified, created or deleted macro's id; 0 for LIST entries.
    w.write_i32(if update == MacroUpdateType::List {
        0
    } else {
        macro_.map_or(0, |m| m.id)
    });
    w.write_u8(count.cast_unsigned() as u8);
    w.write_u8(u8::from(macro_.is_some()));
    if let Some(m) = macro_
        && update != MacroUpdateType::Delete
    {
        w.write_i32(m.id);
        w.write_string(&m.name);
        w.write_string(&m.descr);
        w.write_string(&m.acronym);
        w.write_i32(m.icon);
        w.write_u8(m.commands.len() as u8);
        for (i, cmd) in m.commands.iter().enumerate() {
            w.write_u8((i + 1) as u8);
            w.write_u8(cmd.kind.ordinal().cast_unsigned() as u8);
            w.write_i32(cmd.d1);
            w.write_u8(cmd.d2.cast_unsigned() as u8);
            w.write_string(&cmd.cmd);
        }
    }
    w.into_bytes()
}

/// `MacroList.sendAllMacros` — the enter-world macro burst: one packet per
/// macro carrying the total count, or a single empty LIST packet when the
/// player has none.
#[must_use]
pub fn send_all_macros(macros: &data::model::components::player::Macros) -> Vec<Vec<u8>> {
    use data::model::shortcut::MacroUpdateType;
    if macros.entries.is_empty() {
        vec![send_macro_list(0, None, MacroUpdateType::List)]
    } else {
        let count = macros.entries.len() as i32;
        macros
            .entries
            .iter()
            .map(|m| send_macro_list(count, Some(m), MacroUpdateType::List))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    // ---- G9.6 shortcut/macro packet layouts (hand-computed against the
    // Java writeImpls — no client capture available, same approach as the
    // NpcInfo test). ----

    use commons::network::PacketWriter;

    use data::model::components::player::{Macros, Shortcuts};
    use data::model::shortcut::{
        Macro, MacroCmd, MacroType, MacroUpdateType, Shortcut, ShortcutType,
    };

    fn skill_shortcut() -> Shortcut {
        Shortcut {
            slot: 1,
            page: 0,
            kind: ShortcutType::Skill,
            id: 1177,
            level: 2,
            sub_level: 0,
            character_type: 1,
            shared_reuse_group: -1,
        }
    }

    /// What the client reads for [`skill_shortcut`].
    fn write_skill_shortcut(w: &mut PacketWriter) {
        w.write_i32(2); // ShortcutType.SKILL ordinal
        w.write_i32(1); // slot + page*12
        w.write_i32(1177);
        w.write_i16(2); // level
        w.write_i16(0); // sub-level
        w.write_i32(-1); // shared reuse group
        w.write_u8(0); // C5
        w.write_i32(1); // C6: character type
    }

    #[test]
    fn shortcut_init_layout_per_type() {
        let shortcuts = Shortcuts(std::collections::BTreeMap::from_iter(
            [
                Shortcut {
                    slot: 0,
                    page: 0,
                    kind: ShortcutType::Action,
                    id: 2,
                    level: 0,
                    sub_level: 0,
                    character_type: 1,
                    shared_reuse_group: -1,
                },
                skill_shortcut(),
                Shortcut {
                    slot: 0,
                    page: 1,
                    kind: ShortcutType::Item,
                    id: 0x1000_0005,
                    level: 0,
                    sub_level: 0,
                    character_type: 1,
                    shared_reuse_group: 0,
                },
            ]
            .into_iter()
            .map(|sc| (sc.client_slot(), sc)),
        ));
        let mut w = PacketWriter::new();
        w.write_u8(0x45);
        w.write_i32(3);
        // Slot 0: ACTION (Attack).
        w.write_i32(3); // ShortcutType.ACTION ordinal
        w.write_i32(0);
        w.write_i32(2);
        w.write_i32(1); // C6
        // Slot 1: SKILL.
        write_skill_shortcut(&mut w);
        // Slot 12 (page 1 slot 0): ITEM.
        w.write_i32(1);
        w.write_i32(12);
        w.write_i32(0x1000_0005);
        w.write_i32(1); // enabled
        w.write_i32(0); // shared reuse group (template default)
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0); // augment 1
        w.write_i32(0); // augment 2
        w.write_i32(0); // visual id
        assert_eq!(super::shortcut_init(&shortcuts, |_| [0; 3]), w.into_bytes());
    }

    #[test]
    fn shortcut_register_skill_layout() {
        let mut w = PacketWriter::new();
        w.write_u8(0x44);
        write_skill_shortcut(&mut w);
        w.write_i32(0); // if 1 - can't use
        w.write_i32(0); // reuse delay ?
        assert_eq!(
            super::shortcut_register(&skill_shortcut(), |_| [0; 3]),
            w.into_bytes()
        );
    }

    fn test_macro() -> Macro {
        Macro {
            id: 1000,
            icon: 3,
            name: "aa".into(),
            descr: "bb".into(),
            acronym: "cc".into(),
            commands: vec![MacroCmd {
                entry: 0,
                kind: MacroType::Skill,
                d1: 1177,
                d2: 1,
                cmd: String::new(),
            }],
        }
    }

    /// The head of a macro list packet; the macro itself comes after it.
    fn macro_list_head(update: u8, macro_id: i32, count: u8, has_macro: u8) -> PacketWriter {
        let mut w = PacketWriter::new();
        w.write_u8(0xE8);
        w.write_u8(update);
        w.write_i32(macro_id);
        w.write_u8(count);
        w.write_u8(has_macro);
        w
    }

    #[test]
    fn send_macro_list_add_layout() {
        let m = test_macro();
        // ADD (1), with the created macro's id.
        let mut w = macro_list_head(1, 1000, 1, 1);
        w.write_i32(1000);
        w.write_string("aa");
        w.write_string("bb");
        w.write_string("cc");
        w.write_i32(3); // icon
        w.write_u8(1); // command count
        w.write_u8(1); // running index (1-based)
        w.write_u8(1); // MacroType.SKILL ordinal
        w.write_i32(1177);
        w.write_u8(1); // d2
        w.write_string("");
        assert_eq!(
            super::send_macro_list(1, Some(&m), MacroUpdateType::Add),
            w.into_bytes()
        );
    }

    #[test]
    fn send_macro_list_delete_has_no_body() {
        let m = test_macro();
        // DELETE (0), with the deleted macro's id. The macro is non-null, and its
        // body still omitted.
        let w = macro_list_head(0, 1000, 0, 1);
        assert_eq!(
            super::send_macro_list(0, Some(&m), MacroUpdateType::Delete),
            w.into_bytes()
        );
    }

    #[test]
    fn send_all_macros_empty_and_counted() {
        // No macros: a single empty LIST packet.
        let empty = super::send_all_macros(&Macros::default());
        // LIST (1), whose entries carry no macro id.
        let w = macro_list_head(1, 0, 0, 0);
        assert_eq!(empty, vec![w.into_bytes()]);

        // Two macros: one packet each, both carrying the total count.
        let m2 = Macro {
            id: 1001,
            ..test_macro()
        };
        let macros = Macros {
            next_id: 1002,
            entries: vec![test_macro(), m2],
        };
        let pkts = super::send_all_macros(&macros);
        assert_eq!(pkts.len(), 2);
        for pkt in &pkts {
            assert_eq!(pkt[0], 0xE8);
            assert_eq!(pkt[1], 1); // LIST
            assert_eq!(i32::from_le_bytes([pkt[2], pkt[3], pkt[4], pkt[5]]), 0);
            assert_eq!(pkt[6], 2); // total count
            assert_eq!(pkt[7], 1); // has macro
        }
    }
}

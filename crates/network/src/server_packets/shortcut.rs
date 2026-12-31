use super::opcodes;
use commons::network::{Opcode, PacketWriter};
use commons::number::ToNumber;
use data::model::shortcut::{Shortcut, ShortcutType};

/// `tail` is `[augment option 1, augment option 2, visual id]`, zeros when the
/// item is gone.
fn write_shortcut_item_tail(w: &mut PacketWriter, tail: [i32; 3]) {
    for v in tail {
        w.write_i32(v);
    }
}

/// `character_type` 1 is the player's own shortcut.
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
            w.write_i32(0);
            w.write_i32(0);
            write_shortcut_item_tail(w, item_tail(sc.id));
        }
        ShortcutType::Skill => {
            w.write_i32(sc.id);
            w.write_short(sc.level);
            w.write_short(sc.sub_level);
            w.write_i32(sc.shared_reuse_group);
            w.write_u8(0);
            w.write_i32(character_type);
        }
        ShortcutType::Action
        | ShortcutType::Macro
        | ShortcutType::Recipe
        | ShortcutType::Bookmark => {
            w.write_i32(sc.id);
            w.write_i32(character_type);
        }
        ShortcutType::None => {}
    }
}

/// There is no packet to delete one slot: the whole panel is sent again after
/// every deletion.
pub fn shortcut_init(
    shortcuts: &data::model::components::player::Shortcuts,
    item_tail: impl Fn(i32) -> [i32; 3],
) -> Vec<u8> {
    let mut w = opcodes::SHORT_CUT_INIT.writer();
    w.write_i32(shortcuts.0.len().to_i32());
    for sc in shortcuts.0.values() {
        write_shortcut(&mut w, sc, 1, &item_tail);
    }
    w.into_bytes()
}

pub fn shortcut_register(sc: &Shortcut, item_tail: impl Fn(i32) -> [i32; 3]) -> Vec<u8> {
    let mut w = opcodes::SHORT_CUT_REGISTER.writer();
    write_shortcut(&mut w, sc, sc.character_type, &item_tail);
    if sc.kind == ShortcutType::Skill {
        w.write_i32(0);
        w.write_i32(0);
    }
    w.into_bytes()
}

/// `count` is the total for a `List` burst, 1 for `Add`/`Modify`, 0 for
/// `Delete`. The body is left out for `Delete` and for a `List` with no macros.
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
    w.write_i32(if update == MacroUpdateType::List {
        0
    } else {
        macro_.map_or(0, |m| m.id)
    });
    w.write_byte(count);
    w.write_u8(u8::from(macro_.is_some()));
    if let Some(m) = macro_
        && update != MacroUpdateType::Delete
    {
        w.write_i32(m.id);
        w.write_string(&m.name);
        w.write_string(&m.descr);
        w.write_string(&m.acronym);
        w.write_i32(m.icon);
        w.write_u8(m.commands.len().to_u8());
        for (i, cmd) in m.commands.iter().enumerate() {
            w.write_u8((i + 1).to_u8());
            w.write_byte(cmd.kind.ordinal());
            w.write_i32(cmd.d1);
            w.write_byte(cmd.d2);
            w.write_string(&cmd.cmd);
        }
    }
    w.into_bytes()
}

#[must_use]
pub fn send_all_macros(macros: &data::model::components::player::Macros) -> Vec<Vec<u8>> {
    use data::model::shortcut::MacroUpdateType;
    if macros.entries.is_empty() {
        vec![send_macro_list(0, None, MacroUpdateType::List)]
    } else {
        let count = macros.entries.len().to_i32();
        macros
            .entries
            .iter()
            .map(|m| send_macro_list(count, Some(m), MacroUpdateType::List))
            .collect()
    }
}

#[cfg(test)]
mod tests {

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

    fn write_skill_shortcut(w: &mut PacketWriter) {
        w.write_i32(2);
        w.write_i32(1);
        w.write_i32(1177);
        w.write_i16(2);
        w.write_i16(0);
        w.write_i32(-1);
        w.write_u8(0);
        w.write_i32(1);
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
        w.write_i32(3);
        w.write_i32(0);
        w.write_i32(2);
        w.write_i32(1);
        write_skill_shortcut(&mut w);
        w.write_i32(1);
        w.write_i32(12);
        w.write_i32(0x1000_0005);
        w.write_i32(1);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        assert_eq!(super::shortcut_init(&shortcuts, |_| [0; 3]), w.into_bytes());
    }

    #[test]
    fn shortcut_register_skill_layout() {
        let mut w = PacketWriter::new();
        w.write_u8(0x44);
        write_skill_shortcut(&mut w);
        w.write_i32(0);
        w.write_i32(0);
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
        let mut w = macro_list_head(1, 1000, 1, 1);
        w.write_i32(1000);
        w.write_string("aa");
        w.write_string("bb");
        w.write_string("cc");
        w.write_i32(3);
        w.write_u8(1);
        w.write_u8(1);
        w.write_u8(1);
        w.write_i32(1177);
        w.write_u8(1);
        w.write_string("");
        assert_eq!(
            super::send_macro_list(1, Some(&m), MacroUpdateType::Add),
            w.into_bytes()
        );
    }

    #[test]
    fn send_macro_list_delete_has_no_body() {
        let m = test_macro();
        let w = macro_list_head(0, 1000, 0, 1);
        assert_eq!(
            super::send_macro_list(0, Some(&m), MacroUpdateType::Delete),
            w.into_bytes()
        );
    }

    #[test]
    fn send_all_macros_empty_and_counted() {
        let empty = super::send_all_macros(&Macros::default());
        let w = macro_list_head(1, 0, 0, 0);
        assert_eq!(empty, vec![w.into_bytes()]);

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
            assert_eq!(pkt[1], 1);
            assert_eq!(i32::from_le_bytes([pkt[2], pkt[3], pkt[4], pkt[5]]), 0);
            assert_eq!(pkt[6], 2);
            assert_eq!(pkt[7], 1);
        }
    }
}

//! What a new character of a class starts with: `initialEquipment.xml` replayed
//! through a scratch inventory.

use super::*;
use crate::game_loop::client::lobby::create::resolve_initial_items;
use data::initial_equipment::{INITIAL_EQUIPMENT_FILE, InitialEquipmentData};
use data::item_data::template::ItemTemplate;
use data::item_data::{SLOT_CHEST, SLOT_LR_EAR, SLOT_R_HAND};
use data::model::inventory::PaperdollSlot as Slot;

/// Run `load` on a throwaway datapack root (ending in `/`, as the loaders
/// expect) that holds just `files`, each a path below the root and its text.
/// For the loaders that read one fixed file; `effect_scope_tests::
/// with_datapack_file` serves those that scan a folder.
pub(super) fn with_datapack_files<T>(files: &[(&str, &str)], load: impl FnOnce(&str) -> T) -> T {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "l2r_datapack_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let out = load(&format!("{}/", root.display()));
    let _ = std::fs::remove_dir_all(root);
    out
}

/// A line marked `equipped` is worn in its own slot, the second of a pair in the
/// other one; every other line lies in the bag, and so does the adena. Each
/// class has its own list.
#[test]
fn equipped_lines_are_worn_and_the_rest_is_carried() {
    const TUNIC: i32 = 50001;
    const BLADE: i32 = 50002;
    const SPARE_BLADE: i32 = 50003;
    const EARRING: i32 = 50004;
    const SHOTS: i32 = 50005;
    let (mut world, ..) = test_world();
    for (item_id, body_part) in [
        (TUNIC, SLOT_CHEST),
        (BLADE, SLOT_R_HAND),
        (SPARE_BLADE, SLOT_R_HAND),
        (EARRING, SLOT_LR_EAR),
    ] {
        world.data.item_data.insert_for_test(ItemTemplate {
            item_id,
            kind: data::item_data::kinds::ItemKind::Weapon,
            body_part,
            ..ItemTemplate::for_test()
        });
    }
    for item_id in [SHOTS, data::item_data::ADENA_ID] {
        world.data.item_data.insert_for_test(ItemTemplate {
            item_id,
            is_stackable: true,
            ..ItemTemplate::for_test()
        });
    }
    const GEAR: &str = r#"<list>
            <equipment classId="7">
                <item id="50001" count="1" equipped="true" />
                <item id="50002" count="1" equipped="true" />
                <item id="50003" count="1" equipped="false" />
                <item id="50004" count="1" equipped="true" />
                <item id="50004" count="1" equipped="true" />
                <item id="50005" count="300" />
            </equipment>
            <equipment classId="8"><item id="50003" equipped="true" /></equipment>
        </list>"#;
    world.data.initial_equipment = with_datapack_files(
        &[(INITIAL_EQUIPMENT_FILE, GEAR)],
        InitialEquipmentData::load_from,
    )
    .into();
    world.starting_adena = 250;

    let items = |class_id: i32| -> Vec<(i32, i64, Option<usize>)> {
        let mut items: Vec<_> = resolve_initial_items(&world, class_id)
            .into_iter()
            .map(|i| (i.item_id, i.count, i.paperdoll_index))
            .collect();
        items.sort_unstable();
        items
    };
    let worn = |slot: Slot| Some(slot as usize);
    let mut earrings = [worn(Slot::REar), worn(Slot::LEar)];
    earrings.sort_unstable();
    assert_eq!(
        items(7),
        [
            (data::item_data::ADENA_ID, 250, None),
            (TUNIC, 1, worn(Slot::Chest)),
            (BLADE, 1, worn(Slot::RHand)),
            (SPARE_BLADE, 1, None),
            (EARRING, 1, earrings[0]),
            (EARRING, 1, earrings[1]),
            (SHOTS, 300, None),
        ]
    );
    assert_eq!(
        items(8),
        [
            (data::item_data::ADENA_ID, 250, None),
            (SPARE_BLADE, 1, worn(Slot::RHand)),
        ]
    );
}

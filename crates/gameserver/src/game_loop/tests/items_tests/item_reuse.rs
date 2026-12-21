//! Item reuse (R12f): `UseItem`'s stamp and group gates, the handlers that
//! decide whether a stamp is taken, the kept daily box, and the restore.

use super::*;
use crate::data::item_data::kinds::{ActionType, ItemHandler, ItemKind};
use crate::data::item_data::template::{CapsuledItem, ItemTemplate};
use crate::model::components::skills::ItemReuses;
use crate::model::inventory::Inventory;
use crate::network::server_packets::opcodes::EX_USE_SHARED_GROUP_ITEM;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 3001;
const POTION: i32 = 10166;
const POTION_MATE: i32 = 10167;
const BOX: i32 = 47387;
const MARK: i32 = 47385;

/// Two group-11 potions with a 5-minute reuse, healing through an item skill
/// as the dist's Hot Springs CP Potion does.
fn potions(world: &mut World) {
    for (item_id, skill_id) in [(POTION, 9201), (POTION_MATE, 9202)] {
        let mut t = ItemTemplate::default();
        t.item_id = item_id;
        t.name = format!("Potion {item_id}");
        t.kind = ItemKind::Etc;
        t.is_stackable = true;
        t.handler = ItemHandler::ItemSkills;
        t.item_skills = vec![(skill_id, 1)];
        t.default_action = ActionType::SkillReduce;
        t.immediate_effect = true;
        t.reuse_delay = 300_000;
        t.shared_reuse_group = 11;
        world.data.item_data.insert_for_test(t);
        world
            .data
            .skill_data
            .insert_for_test(crate::model::skill::Skill {
                id: skill_id,
                level: 1,
                name: format!("Restore {item_id}"),
                ..Default::default()
            });
    }
}

/// The Balthus Knights' supply box: three marks, once a day.
fn supply_box(world: &mut World) {
    let mut t = ItemTemplate::default();
    t.item_id = BOX;
    t.name = "Balthus Knights' Supply Box".into();
    t.kind = ItemKind::Etc;
    t.is_stackable = true;
    t.handler = ItemHandler::ExtractableItems;
    t.default_action = ActionType::Other;
    t.immediate_effect = true;
    t.reuse_delay = 86_400_000;
    t.capsuled_items = vec![CapsuledItem {
        item_id: MARK,
        min: 3,
        max: 3,
        chance: 100_000,
    }];
    world.data.item_data.insert_for_test(t);
    let mut mark = ItemTemplate::default();
    mark.item_id = MARK;
    mark.name = "Balthus Knights' Mark".into();
    mark.kind = ItemKind::Etc;
    mark.is_stackable = true;
    world.data.item_data.insert_for_test(mark);
}

fn count(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .map_or(0, |i| i.count_of(item_id))
}

fn use_item(world: &mut World, item_oid: i32) {
    items::handle_use_item(world, 1, &use_item_body(item_oid));
}

/// A used potion is stamped and its group announced; a second click within
/// the reuse is refused with the time left, and once it runs out the potion
/// works again.
#[test]
fn a_potion_cannot_be_drunk_again_until_its_reuse_runs_out() {
    let (mut world, ..) = test_world();
    potions(&mut world);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    give_item(&mut world, PLAYER, 60_001, POTION, 5);
    drain(&mut rx);

    use_item(&mut world, 60_001);
    assert_eq!(count(&world, POTION), 4, "one drunk");
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().any(|p| is_ex(p, EX_USE_SHARED_GROUP_ITEM)),
        "group announced"
    );

    world.tick += 10;
    use_item(&mut world, 60_001);
    assert_eq!(count(&world, POTION), 4, "refused while cooling");
    let pkts = drain(&mut rx);
    assert!(has_sm(
        &pkts,
        sm_ids::THERE_ARE_S2_MIN_S3_SEC_REMAINING_IN_S1_S_RE_USE_TIME
    ));
    assert!(pkts.iter().any(|p| is_ex(p, EX_USE_SHARED_GROUP_ITEM)));

    world.tick += crate::scheduler::ms_to_ticks(300_000);
    use_item(&mut world, 60_001);
    assert_eq!(count(&world, POTION), 3, "usable again");
}

/// Another item of the same shared group waits on the first one's stamp.
#[test]
fn a_group_mate_waits_on_the_shared_reuse() {
    let (mut world, ..) = test_world();
    potions(&mut world);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    give_item(&mut world, PLAYER, 60_001, POTION, 5);
    give_item(&mut world, PLAYER, 60_002, POTION_MATE, 5);
    use_item(&mut world, 60_001);
    drain(&mut rx);

    use_item(&mut world, 60_002);
    assert_eq!(count(&world, POTION_MATE), 5, "the mate is refused");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THERE_ARE_S2_MIN_S3_SEC_REMAINING_IN_S1_S_RE_USE_TIME
    ));
}

/// The daily box is opened but kept, its reuse is what limits it, and the
/// daily reset clears that reuse.
#[test]
fn the_daily_supply_box_is_kept_and_reset_daily() {
    let (mut world, ..) = test_world();
    world.id_pool = 0x4000_0000..0x4000_0100;
    supply_box(&mut world);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    give_item(&mut world, PLAYER, 60_003, BOX, 1);
    drain(&mut rx);

    use_item(&mut world, 60_003);
    assert_eq!(count(&world, BOX), 1, "the box stays");
    assert_eq!(count(&world, MARK), 3);

    world.tick += 10;
    use_item(&mut world, 60_003);
    assert_eq!(count(&world, MARK), 3, "once a day");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THERE_ARE_S2_HR_S3_MIN_AND_S4_SEC_REMAINING_IN_S1_S_RE_USE_TIME
    ));

    crate::game_loop::upkeep::daily_tasks::run_reset(&mut world, false);
    assert!(
        world
            .objects
            .get_component::<ItemReuses>(&PLAYER)
            .is_some_and(|r| r.0.is_empty()),
        "the reset clears the stamp"
    );
    use_item(&mut world, 60_003);
    assert_eq!(count(&world, MARK), 6);
}

/// A refused handler takes no stamp: a box opened with a full bag can be
/// tried again straight away.
#[test]
fn a_refused_use_takes_no_stamp() {
    let (mut world, ..) = test_world();
    supply_box(&mut world);
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    give_item(&mut world, PLAYER, 60_003, BOX, 1);
    // Over 80% of the slots: `isInventoryUnder80` refuses.
    for i in 0..200 {
        let mut t = ItemTemplate::default();
        t.item_id = MARK + 1000 + i;
        t.kind = ItemKind::Etc;
        world.data.item_data.insert_for_test(t);
        give_item(&mut world, PLAYER, 61_000 + i, MARK + 1000 + i, 1);
    }

    use_item(&mut world, 60_003);
    assert_eq!(count(&world, MARK), 0, "refused");
    assert_eq!(
        crate::game_loop::items::item_reuse::remaining_ms(&world, PLAYER, 60_003),
        0
    );
}

/// `restoreItemReuse`: a stored stamp re-arms on the inventory item of its
/// id, else on the warehouse one; one with 10 ms or less left is dropped.
#[test]
fn stored_stamps_re_arm_on_restore() {
    let (mut world, ..) = test_world();
    potions(&mut world);
    supply_box(&mut world);
    let now = 1_000_000_000;
    let mut c = dummy_char(PLAYER, "Restorer");
    let row = |object_id, item_id, loc: &str| crate::db::ItemRow {
        object_id,
        item_id,
        count: 1,
        enchant_level: 0,
        loc: loc.into(),
        loc_data: 0,
        custom_type1: 0,
        custom_type2: 0,
        mana_left: -1,
        time: -1,
        augment_mineral: 0,
        augment_option1: 0,
        augment_option2: 0,
        ensoul_options: [0; 2],
        ensoul_special_option: 0,
        appearance: Default::default(),
        attributes: Default::default(),
    };
    c.items = vec![
        row(60_001, POTION, "INVENTORY"),
        row(60_003, BOX, "WAREHOUSE"),
        row(60_002, POTION_MATE, "INVENTORY"),
    ];
    let stored = |item_id, item_object_id, left| crate::db::ItemReuseRow {
        item_id,
        item_object_id,
        reuse_delay: 300_000,
        systime_ms: now + left,
    };
    c.item_reuses = vec![
        stored(POTION, 1, 120_000),
        stored(BOX, 2, 60_000),
        stored(POTION_MATE, 3, 10),
    ];
    let mut bundle = crate::model::Player::from_char(&world.data, &c);
    bundle.restore_item_reuses(&world.data, &c, 500, now);

    let r = &bundle.item_reuses.0;
    assert_eq!(r.len(), 2, "the 10 ms stamp is dropped");
    assert_eq!(r[&60_001].until_tick, 500 + 1200);
    assert_eq!(r[&60_001].group, 11);
    assert_eq!(r[&60_003].until_tick, 500 + 600, "the warehouse box");
}

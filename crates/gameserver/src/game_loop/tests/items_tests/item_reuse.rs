//! Item reuse (`UseItem`'s gate and stamp, `ExUseSharedGroupItem`) and the
//! `character_item_reuse_save` store/restore.

use super::*;
use crate::game_loop::items::item_reuse;
use crate::model::components::skills::ItemReuses;
use crate::model::inventory::Inventory;
use crate::network::server_packets::sm_ids;

const OID: i32 = 3001;
/// Dice (Heart): `RollingDice`, `reuse_delay` 5000, no group.
const DICE: i32 = 4625;
const CALC_A: i32 = 4393;
const CALC_B: i32 = 4285;

fn reuse_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cast_test_world();
    world.data.item_data = dist::items_owned();
    let rx = ingame_caster(&mut world, 1, OID, 0, 0);
    (world, rx)
}

fn give(world: &mut World, item_id: i32, item_oid: i32) {
    let World { objects, data, .. } = world;
    let inv = objects.get_component_mut::<Inventory>(&OID).unwrap();
    inv.add_item(&data.item_data, item_oid, item_id, 1);
}

/// Two calculators sharing group 7 with a one-hour-plus reuse.
fn grouped_calculators(world: &mut World, reuse: i32) {
    for id in [CALC_A, CALC_B] {
        let mut t = world.data.item_data.get(id).unwrap().clone();
        t.reuse_delay = reuse;
        t.shared_reuse_group = 7;
        world.data.item_data.insert_for_test(t);
    }
}

fn shared_group_updates(pkts: &[Vec<u8>]) -> Vec<[i32; 4]> {
    pkts.iter()
        .filter(|p| {
            p[0] == 0xFE
                && i16::from_le_bytes([p[1], p[2]])
                    == server_packets::opcodes::EX_USE_SHARED_GROUP_ITEM
        })
        .map(|p| {
            let v: Vec<i32> = p[3..19]
                .chunks(4)
                .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
                .collect();
            [v[0], v[1], v[2], v[3]]
        })
        .collect()
}

/// A thrown die stamps its 5 s reuse; a second throw inside it gets the
/// seconds-only line (1914) and no die, and one after it throws again.
#[test]
fn a_used_item_waits_out_its_reuse() {
    let (mut world, mut rx) = reuse_world();
    give(&mut world, DICE, 9001);
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    let out = drain(&mut rx);
    assert!(has_opcode(&out, server_packets::opcodes::DICE));
    assert_eq!(item_reuse_left(&world, 9001), Some(50));

    advance_ticks(&mut world, 10);
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    let out = drain(&mut rx);
    assert!(!has_opcode(&out, server_packets::opcodes::DICE));
    let sm = out
        .iter()
        .find(|p| sysmsg_id(p) == Some(sm_ids::S1_WILL_BE_AVAILABLE_AGAIN_IN_S2_SEC))
        .expect("the reuse line");
    assert_eq!(sysmsg_int(sm), Some(4), "(4000 / 1000) % 60");
    assert!(shared_group_updates(&out).is_empty(), "no group, no gauge");

    advance_ticks(&mut world, 40);
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    assert!(has_opcode(&drain(&mut rx), server_packets::opcodes::DICE));
}

fn item_reuse_left(world: &World, item_oid: i32) -> Option<u64> {
    world
        .objects
        .get_component::<ItemReuses>(&OID)
        .and_then(|m| m.0.get(&item_oid))
        .map(|r| r.until_tick - world.tick)
}

/// A used calculator sends its gauge; its group-mate is then refused with
/// the hours line (2305) and a gauge naming itself.
#[test]
fn a_shared_group_blocks_its_other_items() {
    let (mut world, mut rx) = reuse_world();
    grouped_calculators(&mut world, 3_700_000);
    give(&mut world, CALC_A, 9101);
    give(&mut world, CALC_B, 9102);

    items::handle_use_item(&mut world, 1, &use_item_body(9101));
    let out = drain(&mut rx);
    assert_eq!(shared_group_updates(&out), vec![[CALC_A, 7, 3700, 3700]]);

    items::handle_use_item(&mut world, 1, &use_item_body(9102));
    let out = drain(&mut rx);
    assert!(
        !has_opcode(&out, server_packets::opcodes::SHOW_CALC),
        "refused"
    );
    let sm = out
        .iter()
        .find(|p| sysmsg_id(p) == Some(sm_ids::S1_WILL_BE_AVAILABLE_AGAIN_IN_S2_H_S3_MIN_S4_SEC))
        .expect("the hours line");
    assert_eq!(sysmsg_int(sm), Some(1));
    assert_eq!(shared_group_updates(&out), vec![[CALC_B, 7, 3700, 3700]]);
    assert_eq!(
        item_reuse_left(&world, 9102),
        None,
        "a refusal stamps nothing"
    );
}

/// The store keeps live stamps only; the restore finds the item by id (bag
/// first), drops a row with 10 ms or less left, and one whose template has
/// no reuse.
#[test]
fn stamps_store_and_restore_by_item_id() {
    let (mut world, _rx) = reuse_world();
    give(&mut world, DICE, 9001);
    item_reuse::add_stamp(&mut world, OID, 9001, DICE, 5000);
    item_reuse::add_stamp(&mut world, OID, 9002, DICE, 100);
    advance_ticks(&mut world, 1);
    let rows = item_reuse::rows_to_save(&world, world.objects.get_component::<ItemReuses>(&OID));
    assert_eq!(rows.len(), 1, "the 100 ms stamp has run out");
    assert_eq!(
        (rows[0].item_id, rows[0].item_obj_id, rows[0].reuse_delay),
        (DICE, 9001, 5000)
    );

    let mut bundle = crate::model::Player::from_char(&world.data, &dummy_char(OID, "Reuser"));
    bundle
        .inventory
        .add_item(&world.data.item_data, 7777, DICE, 1);
    let now = commons::util::now_millis();
    let rows = vec![
        db::ItemReuseRow {
            item_id: DICE,
            item_obj_id: 9001,
            reuse_delay: 5000,
            systime_ms: now + 3000,
        },
        db::ItemReuseRow {
            item_id: DICE,
            item_obj_id: 9003,
            reuse_delay: 5000,
            systime_ms: now + 10,
        },
        db::ItemReuseRow {
            item_id: CALC_A,
            item_obj_id: 9101,
            reuse_delay: 5000,
            systime_ms: now + 3000,
        },
    ];
    item_reuse::restore(&world.data, &mut bundle, &rows, 100, now);
    let restored: Vec<_> = bundle
        .item_reuses
        .0
        .iter()
        .map(|(k, r)| (*k, r.until_tick))
        .collect();
    assert_eq!(restored, vec![(7777, 130)], "stamped on the bag's own dice");
}

/// `useitem` counts an item in its list inside the level window; an empty
/// list never counts.
#[test]
fn the_useitem_mission_counts_listed_items() {
    use crate::data::daily_mission_data::{DailyMission, DailyMissionData, MissionHandler};
    let (mut world, _rx) = reuse_world();
    let base = DailyMission {
        id: 1,
        rewards: Vec::new(),
        class_restriction: Vec::new(),
        required_completions: 2,
        daily_reset: true,
        is_one_time: false,
        main_class_only: false,
        dual_class_only: false,
        displayed_when_not_available: true,
        level_param: -1,
        handler: Some(MissionHandler::UseItem {
            min_level: 1,
            max_level: 99,
            item_ids: vec![DICE],
        }),
    };
    let mut empty = base.clone();
    empty.id = 2;
    empty.handler = Some(MissionHandler::UseItem {
        min_level: 1,
        max_level: 99,
        item_ids: Vec::new(),
    });
    let mut high = base.clone();
    high.id = 3;
    high.handler = Some(MissionHandler::UseItem {
        min_level: 90,
        max_level: 99,
        item_ids: vec![DICE],
    });
    world.data.daily_missions = DailyMissionData::from_missions(vec![base, empty, high]);
    give(&mut world, DICE, 9001);
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    let progress = |w: &World, id: i32| {
        w.objects
            .get_component::<crate::model::components::player::DailyMissions>(&OID)
            .and_then(|d| d.0.get(&id))
            .map(|e| e.progress)
    };
    assert_eq!(progress(&world, 1), Some(1));
    assert_eq!(progress(&world, 2), None);
    assert_eq!(progress(&world, 3), None);
    // A refused throw (inside the reuse) is no use.
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    assert_eq!(progress(&world, 1), Some(1));
}

/// `resetDailySkills` / `resetDailyItems`: the stored rows go for everyone,
/// the online player loses the live skill reuse and the box's stamps (only
/// those), and gets the item list again.
#[test]
fn the_daily_reset_clears_the_reset_skill_and_item() {
    use crate::model::components::skills::Reuses;
    let (mut world, mut db_rx, _l) = cast_test_world();
    world.data.item_data = dist::items_owned();
    let mut rx = ingame_caster(&mut world, 1, OID, 0, 0);
    world
        .data
        .skill_data
        .insert_for_test(crate::model::skill::Skill {
            id: 39199,
            level: 1,
            ..Default::default()
        });
    let key = world.data.skill_data.get(39199, 1).unwrap().reuse_key();
    world
        .objects
        .get_component_mut::<Reuses>(&OID)
        .unwrap()
        .0
        .insert(
            key,
            crate::model::SkillReuse {
                skill_level: 1,
                until_tick: world.tick + 1000,
                total_ms: 100_000,
            },
        );
    give(&mut world, 49782, 9201);
    give(&mut world, DICE, 9001);
    item_reuse::add_stamp(&mut world, OID, 9201, 49782, 86_400_000);
    item_reuse::add_stamp(&mut world, OID, 9001, DICE, 5000);
    drain(&mut rx);
    drain_db(&mut db_rx);

    crate::game_loop::upkeep::daily_tasks::run_reset(&mut world, false, false);

    let db = drain_db(&mut db_rx);
    assert!(
        db.iter()
            .any(|c| matches!(c, db::DbCommand::DeleteSkillSaveForAll { skill_id: 39199 }))
    );
    assert!(
        db.iter()
            .any(|c| matches!(c, db::DbCommand::DeleteItemReuseForAll { item_id: 49782 }))
    );
    assert!(
        !world
            .objects
            .get_component::<Reuses>(&OID)
            .unwrap()
            .0
            .contains_key(&key)
    );
    assert_eq!(item_reuse_left(&world, 9201), None);
    assert_eq!(item_reuse_left(&world, 9001), Some(50), "other stamps stay");
    assert!(
        drain(&mut rx).iter().any(|p| p[0] == 0xFE
            && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_QUEST_ITEM_LIST),
        "the item list again"
    );
}

/// `ExtractableItems` opens a `RESET_ITEMS` box without spending it.
#[test]
fn a_reset_item_box_is_opened_without_being_spent() {
    let (mut world, _rx) = reuse_world();
    world.id_pool = 0x4D00_0000..0x4D00_0100;
    let mut t = world.data.item_data.get(49782).unwrap().clone();
    t.handler = crate::data::item_data::kinds::ItemHandler::ExtractableItems;
    t.pre_conditions = Vec::new();
    t.capsuled_items = vec![crate::data::item_data::template::CapsuledItem {
        item_id: DICE,
        min: 1,
        max: 1,
        chance: 100_000,
        ..Default::default()
    }];
    world.data.item_data.insert_for_test(t);
    give(&mut world, 49782, 9201);
    items::handle_use_item(&mut world, 1, &use_item_body(9201));
    let inv = world.objects.get_component::<Inventory>(&OID).unwrap();
    assert_eq!(inv.count_of(49782), 1, "kept");
    assert_eq!(inv.count_of(DICE), 1, "and opened");
    assert!(
        item_reuse_left(&world, 9201).is_some(),
        "its day-long reuse runs"
    );
}

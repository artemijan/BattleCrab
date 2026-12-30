//! Round 13 parity: skill trees, enchanting, item systems, talisman
//! sub-levels.
//!
//! Rules checked on made-up items and skills, plus the cursed-weapon and
//! ground-item paths the audit fixed.

use super::*;
use crate::game_loop::items::{cursed_weapon, ground_items};
use crate::game_loop::stats::passive_skills;
use data::model::Player;
use data::model::components::skills::{Buffs, OptionSkills, SkillBook};
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::model::stats::{Stat, StatModifierType};
use data::skill_tree::{Learner, SkillLearn, SkillTreeData};

/// A made-up talisman and the passive it grants.
const TALISMAN: i32 = 91_301;
const TALISMAN_SKILL: i32 = 91_302;

/// A passive adding `amount` to `stat`.
fn passive(id: i32, level: i32, stat: Stat, amount: f64) -> Skill {
    Skill {
        id,
        level,
        operate_type: OperateType::Passive,
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat,
            mode: StatModifierType::Diff,
            amount,
            ..Default::default()
        })],
        ..Default::default()
    }
}

/// The passive buff `skill_id` pumps on `oid`, as `(stat, amount)` pairs.
fn pumped_effects(world: &World, oid: i32, skill_id: i32) -> Option<Vec<(Stat, f64)>> {
    world
        .objects
        .get_component::<Buffs>(&oid)?
        .0
        .iter()
        .find(|b| b.passive && b.skill_id == skill_id)
        .map(|b| b.effects.iter().map(|e| (e.stat, e.amount)).collect())
}

// ---------------------------------------------------------------------------
// Item lines and looks
// ---------------------------------------------------------------------------

/// `DocumentItem` reads `<skill subLevel>`: the line stays in the item's plain
/// list and keeps its variant beside it; a line without one is plain only.
#[test]
fn a_talisman_line_keeps_its_sub_level() {
    let items = super::effect_scope_tests::with_datapack_file(
        "talisman_line",
        data::item_data::ITEMS_DIR,
        r#"<list><item id="91301" name="Talisman" type="Armor">
            <set name="bodypart" val="talisman" />
            <skills>
                <skill id="50" level="1" subLevel="2001" />
                <skill id="50" level="2" />
            </skills>
        </item></list>"#,
        data::ItemData::load_from,
    );
    let t = items.get(TALISMAN).unwrap();
    assert_eq!(t.item_skills, [(50, 1), (50, 2)]);
    assert_eq!(t.normal_sub_level(50, 1), 2001);
    assert_eq!(t.normal_sub_level(50, 2), 0, "the plain line");
    assert_eq!(t.typed_skills.len(), 1, "only the line with a sub-level");
}

/// J, fixed: a FIXED stone that lists a plain one-handed blunt look ahead of a
/// magical one gives the magical one to a magic weapon, the plain one
/// otherwise, whatever the order in the file.
#[test]
fn a_magic_blunt_gets_the_magic_look() {
    use data::appearance_data::{AppearanceHolder, AppearanceStone, HandType, MagicType};
    use data::item_data::kinds::{ItemKind, WeaponType};
    use data::item_data::template::ItemTemplate;
    const PLAIN_LOOK: i32 = 11;
    const MAGIC_LOOK: i32 = 12;
    let mut items = data::ItemData::empty();
    let mut one_handed_blunt = |item_id: i32, is_magic_weapon: bool| {
        items.set_weapon_type_for_test(item_id, WeaponType::Blunt);
        ItemTemplate {
            item_id,
            kind: ItemKind::Weapon,
            body_part: data::item_data::SLOT_R_HAND,
            is_magic_weapon,
            ..ItemTemplate::for_test()
        }
    };
    let club = one_handed_blunt(1, false);
    let staff = one_handed_blunt(2, true);
    let look = |visual_id, magic_type| AppearanceHolder {
        visual_id,
        weapon_type: WeaponType::Blunt,
        hand_type: HandType::OneHanded,
        magic_type,
        ..Default::default()
    };
    let plain = look(PLAIN_LOOK, MagicType::None);
    let magical = look(MAGIC_LOOK, MagicType::Magical);
    for visuals in [vec![plain, magical], vec![magical, plain]] {
        let stone = AppearanceStone {
            visuals,
            ..Default::default()
        };
        let given = |t| stone.find_visual_change(&items, t).unwrap().visual_id;
        assert_eq!(given(&staff), MAGIC_LOOK);
        assert_eq!(given(&club), PLAIN_LOOK);
    }
}

/// Java `CursedWeapon.getLevel()`: `nbKills / stageKills`, clamped to the
/// skill's max — the glow byte has no `1 +`.
#[test]
fn the_cursed_glow_level_has_no_offset() {
    let (world, _db_rx) = cursed_world();
    let mut cw = world.cursed_weapons[zariche(&world)].clone();
    cw.is_activated = true;
    cw.stage_kills = 10;
    cw.skill_max_level = 10;
    cw.nb_kills = 0;
    assert_eq!(cw.level(), 0);
    cw.nb_kills = 10;
    assert_eq!(cw.level(), 1);
    cw.nb_kills = 101;
    assert_eq!(cw.level(), 10);
}

// ---------------------------------------------------------------------------
// getAllAvailableSkills
// ---------------------------------------------------------------------------

fn learn(id: i32, level: i32) -> SkillLearn {
    SkillLearn {
        skill_id: id,
        skill_level: level,
        get_level: 1,
        ..Default::default()
    }
}

/// A learned entry's `<removeSkill>` takes the known skill away; a level
/// that needs a book stops the chain when books are not included.
#[test]
fn auto_learn_applies_remove_skills_and_stops_at_a_book() {
    let mut trees = SkillTreeData::empty();
    trees.insert_for_test(0, learn(100, 1));
    let mut replacing = learn(200, 1);
    replacing.remove_skills = vec![(100, true)];
    trees.insert_for_test(0, replacing);
    trees.insert_for_test(0, learn(300, 1));
    let mut book = learn(300, 2);
    book.required_items = vec![(57, 1)];
    trees.insert_for_test(0, book);
    trees.insert_for_test(0, learn(300, 3));

    let known: rustc_hash::FxHashMap<i32, i32> = [(100, 1)].into_iter().collect();
    let learner = Learner {
        class_id: 0,
        level: 80,
        known: &known,
        awakened: false,
    };
    let (mut grants, removed) =
        trees.auto_learn_skills(&learner, false, false, true, |_, _| true, |_| false, |_| 10);
    grants.sort_unstable();
    assert_eq!(grants, vec![(200, 1), (300, 1)]);
    assert_eq!(removed, vec![100]);

    let (mut grants, _) =
        trees.auto_learn_skills(&learner, false, true, true, |_, _| true, |_| false, |_| 10);
    grants.sort_unstable();
    assert_eq!(
        grants,
        vec![(200, 1), (300, 3)],
        "with books, the chain runs on"
    );
}

// ---------------------------------------------------------------------------
// Talisman sub-levels
// ---------------------------------------------------------------------------

/// A talisman whose line names a sub-level pumps that variant of its skill,
/// not the plain level it shares.
#[test]
fn a_talisman_pumps_its_own_variant() {
    use data::item_data::template::{ItemSkill, ItemSkillType, ItemTemplate};
    const PLAYER: i32 = 8913;
    const SUB_LEVEL: i32 = 2001;
    let (mut world, ..) = test_world();
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id: TALISMAN,
        kind: data::item_data::kinds::ItemKind::Armor,
        body_part: data::item_data::SLOT_DECO,
        item_skills: vec![(TALISMAN_SKILL, 1)],
        typed_skills: vec![ItemSkill {
            skill_id: TALISMAN_SKILL,
            level: 1,
            sub_level: SUB_LEVEL,
            kind: ItemSkillType::Normal,
            chance: 100,
            value: 0,
        }],
        ..ItemTemplate::for_test()
    });
    let skills = &mut world.data.skill_data;
    skills.insert_for_test(passive(TALISMAN_SKILL, 1, Stat::PhysicalAttack, 7.0));
    skills.insert_enchanted_for_test(Skill {
        sub_level: SUB_LEVEL,
        ..passive(TALISMAN_SKILL, 1, Stat::PhysicalDefence, 11.0)
    });
    world.id_pool = 0x4910_0000..0x4910_0100;
    // Not yet entered: `PlayerStat` reports every talisman slot open.
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let oid = inventory::add_inventory_item(&mut world, PLAYER, TALISMAN, 1).unwrap()[0];
    items::use_equipable_item(&mut world, 1, PLAYER, oid);
    passive_skills::refresh_conditioned_passives(&mut world, PLAYER);

    let options = world
        .objects
        .get_component::<OptionSkills>(&PLAYER)
        .unwrap();
    assert_eq!(options.0.get(&TALISMAN_SKILL), Some(&1));
    assert_eq!(options.sub_level(TALISMAN_SKILL), SUB_LEVEL);
    assert_eq!(
        pumped_effects(&world, PLAYER, TALISMAN_SKILL),
        Some(vec![(Stat::PhysicalDefence, 11.0)])
    );

    items::use_equipable_item(&mut world, 1, PLAYER, oid);
    let options = world
        .objects
        .get_component::<OptionSkills>(&PLAYER)
        .unwrap();
    assert_eq!(options.sub_level(TALISMAN_SKILL), 0, "taken off");
    assert!(pumped_effects(&world, PLAYER, TALISMAN_SKILL).is_none());
}

// ---------------------------------------------------------------------------
// Option passive skills
// ---------------------------------------------------------------------------

/// `Options.apply` grants an option's passive skill like its actives
/// (`addSkill(skill, false)`): it is held, it pumps, and it goes with the
/// option.
#[test]
fn an_option_passive_skill_is_granted_and_pumps() {
    const PLAYER: i32 = 8914;
    const OPTION: i32 = 91_303;
    const GRANTED: i32 = 91_304;
    let (mut world, ..) = test_world();
    world
        .data
        .options
        .insert_for_test(data::option_data::OptionEntry {
            id: OPTION,
            passive_skills: vec![(GRANTED, 2)],
            ..Default::default()
        });
    for (level, amount) in [(1, 3.0), (2, 8.0)] {
        let skill = passive(GRANTED, level, Stat::MagicalDefence, amount);
        world.data.skill_data.insert_for_test(skill);
    }
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let held = |world: &World| {
        let options = world.objects.get_component::<OptionSkills>(&PLAYER);
        options.unwrap().0.get(&GRANTED).copied()
    };

    crate::game_loop::stats::options::apply_option_id(&mut world, PLAYER, OPTION);
    assert_eq!(held(&world), Some(2));
    assert_eq!(
        pumped_effects(&world, PLAYER, GRANTED),
        Some(vec![(Stat::MagicalDefence, 8.0)]),
        "the passive pumps at the option's level"
    );

    crate::game_loop::stats::options::remove_option_ids(&mut world, PLAYER, &[OPTION]);
    assert_eq!(held(&world), None);
    assert!(
        pumped_effects(&world, PLAYER, GRANTED).is_none(),
        "and stops"
    );
}

// ---------------------------------------------------------------------------
// Cursed weapons
// ---------------------------------------------------------------------------

const ZARICHE: i32 = 8190;
const MONSTER_OID: i32 = 0x0400_0100;

fn cursed_world() -> (World, db::CmdRx) {
    let (mut world, _db, db_rx, _l) = test_world();
    const ROOT: &str = data::DIST_GAME;
    world.data.root = ROOT.to_string();
    world.data.cursed_weapons = data::CursedWeaponData::load_from(ROOT).into();
    world.cursed_weapons = cursed_weapon::from_config(&world.data);
    (world, db_rx)
}

fn zariche(world: &World) -> usize {
    world
        .cursed_weapons
        .iter()
        .position(|c| c.item_id == ZARICHE)
        .unwrap()
}

/// `CursedWeapon.saveData` deletes the row and writes it back only while
/// activated: a weapon on the ground leaves no row behind.
#[test]
fn a_dropped_cursed_weapon_is_not_saved_as_held() {
    let (mut world, mut db_rx) = cursed_world();
    let _k = ingame_player_access(&mut world, 1, 6101, 0);
    add_test_npc(&mut world, MONSTER_OID, 900001, "Monster", 20, 500, 600, 0);
    world.force_roll(0);
    cursed_weapon::on_monster_killed(&mut world, MONSTER_OID, 6101);
    while db_rx.try_recv().is_ok() {}

    cursed_weapon::save_all(&world);
    let mut removed = false;
    while let Ok(c) = db_rx.try_recv() {
        assert!(
            !matches!(c, db::DbCommand::StoreCursedWeapon { .. }),
            "nothing is held"
        );
        removed |= matches!(c, db::DbCommand::RemoveCursedWeapon { item_id: ZARICHE });
    }
    assert!(removed);
}

/// `activate` keeps `_nbKills`: the next wielder inherits the tally.
#[test]
fn the_next_wielder_inherits_the_kill_tally() {
    let (mut world, _db_rx) = cursed_world();
    world.data.skill_data = dist::skills_owned();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world.data.item_data = dist::items_owned();
    world.cursed_weapons = cursed_weapon::from_config(&world.data);
    world.id_pool = 0x3100_0000..0x3100_0100;
    let _p = ingame_player_access(&mut world, 1, 6102, 0);
    let idx = zariche(&world);
    world.cursed_weapons[idx].nb_kills = 25;
    crate::game_loop::admin::cursed_weapons::activate(&mut world, idx, 6102);
    assert_eq!(world.cursed_weapons[idx].nb_kills, 25);
}

/// A cursed player picking up a second weapon runs `endOfLife` on it: the row
/// goes and everyone hears it disappeared.
#[test]
fn a_second_cursed_weapon_picked_up_disappears_with_an_announce() {
    let (mut world, mut db_rx) = cursed_world();
    let _k = ingame_player_access(&mut world, 1, 6103, 0);
    let mut picker = ingame_player_access(&mut world, 2, 6104, 0);
    world
        .objects
        .get_component_mut::<Player>(&6104)
        .unwrap()
        .cursed_weapon_equipped_id = 8689;
    add_test_npc(&mut world, MONSTER_OID, 900001, "Monster", 20, 500, 600, 0);
    world.force_roll(0);
    cursed_weapon::on_monster_killed(&mut world, MONSTER_OID, 6103);
    advance_ticks(
        &mut world,
        crate::game_loop::items::ground_items::LOOT_PROTECTION_TICKS,
    );
    let idx = zariche(&world);
    let ground_oid = world.cursed_weapons[idx].dropped_item_oid;
    drain(&mut picker);
    while db_rx.try_recv().is_ok() {}

    ground_items::pickup_ground_item(&mut world, 2, 6104, ground_oid);
    assert!(!world.cursed_weapons[idx].is_active());
    assert!(
        ids_after_opcode(&drain(&mut picker), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::S1_HAS_DISAPPEARED)
    );
    let mut removed = false;
    while let Ok(c) = db_rx.try_recv() {
        removed |= matches!(c, db::DbCommand::RemoveCursedWeapon { item_id: ZARICHE });
    }
    assert!(removed);
}

// ---------------------------------------------------------------------------
// Saved ground items
// ---------------------------------------------------------------------------

fn ground_row(object_id: i32, drop_time_ms: i64, equipable: bool) -> db::GroundItemRow {
    db::GroundItemRow {
        object_id,
        item_id: 57,
        count: 1,
        enchant_level: 0,
        x: 100,
        y: 100,
        z: 0,
        drop_time_ms,
        equipable,
    }
}

/// A restored row takes a fresh id: under its stored one it would replace the
/// NPC that holds it now.
#[test]
fn a_restored_ground_item_does_not_take_an_npc_s_id() {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    let taken = world.next_npc_object_id;
    add_test_npc(&mut world, taken, 900001, "Monster", 20, 500, 600, 0);
    world.next_npc_object_id = taken + 1;

    assert_eq!(
        ground_items::restore_from_db(&mut world, &[ground_row(taken, -1, false)]),
        1
    );
    assert!(
        world.objects.has_component::<data::model::npc::Npc>(&taken),
        "the NPC stays"
    );
    assert!(
        world
            .objects
            .has_component::<data::model::components::commerce::GroundItem>(&(taken + 1)),
        "the item is under the next id"
    );
}

/// `load`'s recycle step: with `DestroyPlayerDroppedItem` on, a protected
/// row decays; an equipable one only with `DestroyEquipableItem`.
#[test]
fn a_protected_row_decays_once_player_drops_do() {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.cfg.general.autodestroy_item_after = 600;
    world.cfg.general.destroy_dropped_player_item = true;
    world.cfg.general.destroy_equipable_player_item = false;
    ground_items::restore_from_db(
        &mut world,
        &[ground_row(1, -1, false), ground_row(2, -1, true)],
    );
    // The rows come back under fresh object ids, which `stored_ground_items`
    // maps to the stored ones.
    let decaying: Vec<i32> = world
        .scheduler
        .pending_tasks_for_test()
        .into_iter()
        .map(|task| match task {
            crate::game_loop::scheduler::ScheduledTask::GroundItemDecay { item_object_id } => {
                world.stored_ground_items[&item_object_id]
            }
            other => panic!("unexpected task {other:?}"),
        })
        .collect();
    assert_eq!(
        decaying,
        [1],
        "the plain row decays, the equipable one stays protected"
    );
}

// ---------------------------------------------------------------------------
// Noblesse
// ---------------------------------------------------------------------------

/// `setNobleLevel(0)` removes the tree with `cancelEffect`: a running
/// Noblesse Blessing ends with the status.
#[test]
fn losing_nobless_ends_its_running_buffs() {
    const PLAYER: i32 = 8915;
    const NOBLESSE_BLESSING: i32 = 1323;
    let (mut world, ..) = test_world();
    world.data.skill_data = dist::skills_owned();
    world.data.skill_trees = dist::skill_trees_owned();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    crate::game_loop::admin::hero::set_noble(&mut world, PLAYER, true);
    assert!(
        world
            .objects
            .get_component::<SkillBook>(&PLAYER)
            .unwrap()
            .0
            .contains_key(&NOBLESSE_BLESSING)
    );
    let skill = world
        .data
        .skill_data
        .get(NOBLESSE_BLESSING, 1)
        .cloned()
        .unwrap();
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    let has_buff = |world: &World| {
        world
            .objects
            .get_component::<Buffs>(&PLAYER)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == NOBLESSE_BLESSING))
    };
    assert!(has_buff(&world));

    crate::game_loop::admin::hero::set_noble(&mut world, PLAYER, false);
    assert!(!has_buff(&world), "the blessing ends with the status");
}

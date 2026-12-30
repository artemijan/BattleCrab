//! Round 13 parity: skill trees, enchanting, item systems, talisman
//! sub-levels.
//!
//! The loader tests read the real dist files; the game-loop tests drive the
//! paths the audit fixed.

use super::*;
use crate::game_loop::items::{cursed_weapon, ground_items};
use crate::game_loop::stats::passive_skills;
use data::model::Player;
use data::model::components::skills::{Buffs, OptionSkills, SkillBook};
use data::model::stats::Stat;
use data::skill_tree::{Learner, SkillLearn, SkillTreeData};

const TALISMAN_ABUNDANCE_HIGH_1: i32 = 26455; // 21364 lv 1 sub 9001
const TALISMAN_ABUNDANCE_SKILL: i32 = 21364;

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
// Loaders against the dist
// ---------------------------------------------------------------------------

/// `DocumentItem` reads `<skill subLevel>`: the 26 talisman lines keep their
/// variant, and the skill data has the instance they name.
#[test]
fn a_talisman_line_keeps_its_sub_level() {
    let items = dist::items();
    let t = items.get(TALISMAN_ABUNDANCE_HIGH_1).unwrap();
    assert!(t.item_skills.contains(&(TALISMAN_ABUNDANCE_SKILL, 1)));
    assert_eq!(t.normal_sub_level(TALISMAN_ABUNDANCE_SKILL, 1), 9001);
    let lines = items
        .all()
        .flat_map(|t| t.typed_skills.iter())
        .filter(|s| s.kind == data::item_data::template::ItemSkillType::Normal)
        .count();
    assert_eq!(
        lines, 26,
        "every subLevel line on the dist, and nothing else"
    );
    let skill = dist::skills()
        .get_enchanted(TALISMAN_ABUNDANCE_SKILL, 1, 9001)
        .unwrap();
    assert_eq!(skill.sub_level, 9001);
}

/// `ProductList._products` is keyed by item id: a repeated line is one entry.
#[test]
fn a_buy_list_lists_a_repeated_item_once() {
    let list = dist::game_data().buy_lists.get(3006300).unwrap();
    assert_eq!(
        list.products.iter().filter(|p| p.item_id == 5589).count(),
        1
    );
}

/// `registerTeleportList` merges an npc's lists across files; the `<npcs>`
/// aliases get the lists (kept fixed).
#[test]
fn teleport_lists_of_one_npc_merge_across_files() {
    let tp = &dist::game_data().teleporters;
    let rift = tp.holder(34265, "return_to_aden").unwrap();
    assert_eq!(
        (
            rift.locations[0].x,
            rift.locations[0].y,
            rift.locations[0].z
        ),
        (146961, 26760, -2200)
    );
    assert!(tp.holder(34265, "OTHER").is_some(), "Lias.xml's list too");
    let alias = tp.holder(36657, "tel1").unwrap();
    assert_eq!(alias.locations[0].npc_string_id, 1010693);
}

/// Recipes: the last duplicate id wins; the recipe scroll taught by two ids
/// resolves as Java's `findAny` meets it (round 23: 138, not 436).
#[test]
fn recipe_lookups_match_the_dist() {
    let recipes = &dist::game_data().recipes;
    assert_eq!(recipes.get(1001).unwrap().name, "mk_R1_dagger");
    assert_eq!(recipes.by_recipe_item_id(5008).unwrap().id, 138);
}

/// A FIXED stone with a plain and a magical one-handed blunt look gives the
/// magical one to a magic weapon, the plain one otherwise.
#[test]
fn a_magic_blunt_gets_the_magic_look() {
    use data::item_data::kinds::{ItemKind, WeaponType};
    let data = dist::game_data();
    let items = &data.item_data;
    let one_handed_blunt = |magic: bool| {
        items
            .all()
            .find(|t| {
                t.kind == ItemKind::Weapon
                    && t.body_part == data::item_data::SLOT_R_HAND
                    && items.weapon_type(t.item_id) == WeaponType::Blunt
                    && t.is_magic_weapon == magic
            })
            .unwrap()
    };
    let stone = data.appearance.stone(46268).unwrap();
    assert_eq!(
        stone
            .find_visual_change(items, one_handed_blunt(true))
            .unwrap()
            .visual_id,
        46386
    );
    assert_eq!(
        stone
            .find_visual_change(items, one_handed_blunt(false))
            .unwrap()
            .visual_id,
        46384
    );
}

/// `EnchantSkillGroups.xml`: the route values the enchant window reads.
#[test]
fn enchant_skill_group_rows_match_the_dist() {
    let groups = &dist::game_data().enchant_skill_groups;
    let top = groups.cost_for(20).unwrap();
    assert_eq!(top.sp.get("NORMAL"), Some(&690_500_000));
    assert_eq!(top.chance.get("NORMAL"), Some(&59));
    assert_eq!(top.enchant_fail_level, 10);
    assert_eq!(groups.cost_for(10).unwrap().enchant_fail_level, 0);
    let first = groups.cost_for(1).unwrap();
    assert_eq!(first.items.get("IMMORTAL"), Some(&vec![(37044, 1)]));
    assert!(!first.sp.contains_key("IMMORTAL") && !first.chance.contains_key("IMMORTAL"));
}

/// `hennaList.xml`: dye 440 is declared twice; the last one is kept.
#[test]
fn henna_440_takes_its_last_declaration() {
    let h = dist::game_data().hennas.get(440).unwrap();
    assert_eq!((h.luc, h.cha), (5, 5));
    assert_eq!((h.wear_count, h.wear_fee), (10, 64_831_200));
    assert_eq!((h.cancel_count, h.cancel_fee), (5, 16_207_800));
}

/// `AgathionData`: the skills per enchant.
#[test]
fn agathion_skills_follow_the_enchant() {
    let a = dist::game_data().agathions.skills(48049).unwrap();
    assert_eq!(a.main_skills(10), &[(35058, 4)]);
    assert_eq!(a.sub_skills(10), &[(35046, 11)]);
    assert_eq!(a.main_skills(4), &[(35058, 2)]);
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

/// Talisman - Abundance Lv. 1 (High-grade) pumps its 9001 variant (P. Def.
/// +971), not the level-1 base (P. Atk. +154).
#[test]
fn a_talisman_pumps_its_own_variant() {
    const PLAYER: i32 = 8913;
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    world.id_pool = 0x4910_0000..0x4910_0100;
    // Not yet entered: `PlayerStat` reports every talisman slot open.
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    inventory::add_inventory_item(&mut world, PLAYER, TALISMAN_ABUNDANCE_HIGH_1, 1).unwrap();
    let oid = world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == TALISMAN_ABUNDANCE_HIGH_1)
        .unwrap()
        .object_id;
    items::use_equipable_item(&mut world, 1, PLAYER, oid);
    passive_skills::refresh_conditioned_passives(&mut world, PLAYER);

    let options = world
        .objects
        .get_component::<OptionSkills>(&PLAYER)
        .unwrap();
    assert_eq!(options.0.get(&TALISMAN_ABUNDANCE_SKILL), Some(&1));
    assert_eq!(options.sub_level(TALISMAN_ABUNDANCE_SKILL), 9001);
    let effects = pumped_effects(&world, PLAYER, TALISMAN_ABUNDANCE_SKILL).unwrap();
    assert!(
        effects.contains(&(Stat::PhysicalDefence, 971.0)),
        "{effects:?}"
    );
    assert!(
        !effects.contains(&(Stat::PhysicalAttack, 154.0)),
        "{effects:?}"
    );

    items::use_equipable_item(&mut world, 1, PLAYER, oid);
    let options = world
        .objects
        .get_component::<OptionSkills>(&PLAYER)
        .unwrap();
    assert_eq!(options.sub_level(TALISMAN_ABUNDANCE_SKILL), 0, "taken off");
    assert!(pumped_effects(&world, PLAYER, TALISMAN_ABUNDANCE_SKILL).is_none());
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
    const HELIOS_OPT: i32 = 32400; // passive 13740 lv 6, M. Def. +5%
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);

    crate::game_loop::stats::options::apply_option_id(&mut world, PLAYER, HELIOS_OPT);
    let held = world
        .objects
        .get_component::<OptionSkills>(&PLAYER)
        .unwrap()
        .0
        .get(&13740)
        .copied();
    assert_eq!(held, Some(6));
    assert!(
        pumped_effects(&world, PLAYER, 13740).is_some(),
        "the passive pumps"
    );

    crate::game_loop::stats::options::remove_option_ids(&mut world, PLAYER, &[HELIOS_OPT]);
    assert!(
        !world
            .objects
            .get_component::<OptionSkills>(&PLAYER)
            .unwrap()
            .0
            .contains_key(&13740)
    );
    assert!(pumped_effects(&world, PLAYER, 13740).is_none(), "and stops");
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

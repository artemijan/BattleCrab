//! Soulshots and spiritshots: charging from the owner, spending on a hit or
//! cast, retiring an exhausted stack, and the owner's weapon bonus.

use super::*;

/// A servitor with no upkeep item is never charged.
#[test]
fn a_servitor_without_upkeep_is_never_charged() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    assert_eq!(
        world
            .objects
            .get_component::<ServitorOf>(&oid)
            .unwrap()
            .next_consume_tick,
        u64::MAX,
        "no upkeep clock at all"
    );
    world.tick += 100_000;
    handle_life_tick(&mut world, oid);
    assert_eq!(servitor_of(&world, OWNER), Some(oid));
}

/// Whether `oid` holds a charged `shot`.
fn charged(world: &World, oid: i32, shot: model::ShotType) -> bool {
    crate::game_loop::combat::charged::is_charged(world, oid, shot)
}

/// `Summon.rechargeShots(physical, magic, false)`.
fn recharge(world: &mut World, pet_oid: i32, physical: bool, magic: bool) {
    crate::game_loop::servitor::recharge_shots(world, pet_oid, physical, magic);
}

/// A pet charges from its **owner's** Beast shots, spending the count its
/// level demands.
#[test]
fn a_pet_charges_shots_from_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let pet_oid = summoned_pet(&mut world);
    give_owner_shots(&mut world, 10);

    recharge(&mut world, pet_oid, true, false);
    assert_eq!(
        owner_shot_count(&world),
        8,
        "the level-1 row costs 2 shots per hit"
    );
    assert!(charged(&world, pet_oid, model::ShotType::Soulshots));
}

/// The cost follows the pet's level, so a levelled pet is more expensive to
/// keep shotted.
#[test]
fn the_shot_cost_follows_the_pets_level() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let pet_oid = summoned_pet(&mut world);
    give_owner_shots(&mut world, 20);

    add_pet_exp(&mut world, OWNER, 6_000.0, 0.0);
    assert_eq!(
        world
            .objects
            .get_component::<PetOf>(&pet_oid)
            .unwrap()
            .level,
        2
    );

    recharge(&mut world, pet_oid, true, false);
    assert_eq!(
        owner_shot_count(&world),
        17,
        "level 2 costs 3 per hit, not 2"
    );
}

/// Already charged, no second charge — and no second cost.
#[test]
fn a_charged_pet_does_not_recharge() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let pet_oid = summoned_pet(&mut world);
    give_owner_shots(&mut world, 10);

    recharge(&mut world, pet_oid, true, false);
    let after_first = owner_shot_count(&world);
    recharge(&mut world, pet_oid, true, false);
    assert_eq!(
        owner_shot_count(&world),
        after_first,
        "no double spend while charged"
    );
}

/// A physical-only recharge leaves the Beast Spiritshot alone, and the other
/// way round.
#[test]
fn a_recharge_runs_only_the_kinds_asked_for() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let pet_oid = summoned_pet(&mut world);
    give_owner_shots(&mut world, 10);
    register_beast_spiritshot(&mut world);

    recharge(&mut world, pet_oid, false, true);
    assert_eq!(owner_shot_count(&world), 10, "no soulshot spent");
    assert_eq!(owner_spiritshots(&world), 8);
    assert!(!charged(&world, pet_oid, model::ShotType::Soulshots));
    assert!(charged(&world, pet_oid, model::ShotType::Spiritshots));
}

/// Whether `item_id` is still armed for auto-use on the owner.
fn toggle_is_on(world: &World, item_id: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&OWNER)
        .is_some_and(|p| p.auto_shots.contains(&item_id))
}

/// The `(item_id, enable, shot_type)` of every `ExAutoSoulShot` in `packets`.
fn auto_shot_echoes(packets: &[Vec<u8>]) -> Vec<(i32, i32, i32)> {
    packets
        .iter()
        .filter(|p| {
            p.len() >= 15
                && p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes(p[1..3].try_into().unwrap())
                    == server_packets::opcodes::EX_AUTO_SOUL_SHOT
        })
        .map(|p| {
            (
                i32::from_le_bytes(p[3..7].try_into().unwrap()),
                i32::from_le_bytes(p[7..11].try_into().unwrap()),
                i32::from_le_bytes(p[11..15].try_into().unwrap()),
            )
        })
        .collect()
}

/// **A stack too thin for one swing retires the toggle**: Java's
/// `disableAutoShot`, which echoes the toggle off (always as type 0) with
/// the reason.
#[test]
fn a_partial_soulshot_stack_retires_the_toggle() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let pet_oid = summoned_pet(&mut world);
    give_owner_shots(&mut world, 1); // level 1 costs 2
    drain(&mut rx);

    recharge(&mut world, pet_oid, true, false);
    assert!(!charged(&world, pet_oid, model::ShotType::Soulshots));
    assert_eq!(owner_shot_count(&world), 1, "the odd shot is not consumed");
    assert!(
        !toggle_is_on(&world, BEAST_SOULSHOT),
        "auto-use is switched off"
    );

    let packets = drain(&mut rx);
    assert_eq!(
        auto_shot_echoes(&packets),
        vec![(BEAST_SOULSHOT, 0, 0)],
        "the client is told the toggle went dark"
    );
    assert!(
        has_sm(
            &packets,
            server_packets::sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED
        ),
        "and why"
    );
}

/// A short stack used by hand (not armed) only gets the servitor message.
#[test]
fn a_short_stack_used_by_hand_says_so() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let _pet_oid = summoned_pet(&mut world);
    {
        let World { data, objects, .. } = &mut world;
        objects
            .get_component_mut::<Inventory>(&OWNER)
            .unwrap()
            .add_item(&data.item_data, 7_500_002, BEAST_SOULSHOT, 1);
    }
    drain(&mut rx);

    assert!(!crate::game_loop::items::use_shot_item(
        &mut world,
        OWNER,
        BEAST_SOULSHOT,
        crate::data::item_data::kinds::ItemHandler::BeastSoulShot
    ));
    let packets = drain(&mut rx);
    assert!(auto_shot_echoes(&packets).is_empty());
    assert!(has_sm(
        &packets,
        server_packets::sm_ids::YOU_DON_T_HAVE_ENOUGH_SOULSHOTS_NEEDED_FOR_A_SERVITOR
    ));
}

/// An armed item that is gone from the bag is dropped from the list
/// silently: `Summon.rechargeShots` calls `removeAutoSoulShot`, which sends
/// nothing.
#[test]
fn an_exhausted_soulshot_stack_is_pruned_silently() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let pet_oid = summoned_pet(&mut world);
    // Toggled on, bag empty — the state a player lands in after the last swing.
    world
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .auto_shots
        .push(BEAST_SOULSHOT);
    drain(&mut rx);

    recharge(&mut world, pet_oid, true, false);
    assert!(!toggle_is_on(&world, BEAST_SOULSHOT));
    assert!(auto_shot_echoes(&drain(&mut rx)).is_empty());
}

/// A pet with no owner shots toggled on charges nothing — the auto-use switch
/// is what arms it.
#[test]
fn without_the_toggle_a_pet_charges_nothing() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let pet_oid = summoned_pet(&mut world);
    // Shots in the bag, but never toggled on.
    let World { data, objects, .. } = &mut world;
    objects
        .get_component_mut::<Inventory>(&OWNER)
        .unwrap()
        .add_item(&data.item_data, 7_500_002, BEAST_SOULSHOT, 10);

    recharge(&mut world, pet_oid, true, true);
    assert!(!charged(&world, pet_oid, model::ShotType::Soulshots));
    assert_eq!(owner_shot_count(&world), 10, "untouched");
}

/// A dead pet refuses the shot with Java's message and spends nothing.
#[test]
fn a_dead_pet_cannot_use_shots() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let pet_oid = summoned_pet(&mut world);
    give_owner_shots(&mut world, 10);
    world
        .objects
        .get_component_mut::<Vitals>(&pet_oid)
        .unwrap()
        .dead = true;
    drain(&mut rx);

    recharge(&mut world, pet_oid, true, false);
    assert_eq!(owner_shot_count(&world), 10);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::A_DEAD_SERVITOR_CANNOT_USE_SOULSHOTS_SPIRITSHOTS
    ));
}

/// Using a Beast shot with no summon out says the summon is missing.
#[test]
fn a_beast_shot_without_a_summon_is_refused() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    give_owner_shots(&mut world, 10);
    drain(&mut rx);

    assert!(!crate::game_loop::items::use_shot_item(
        &mut world,
        OWNER,
        BEAST_SOULSHOT,
        crate::data::item_data::kinds::ItemHandler::BeastSoulShot
    ));
    assert_eq!(owner_shot_count(&world), 10);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::SERVITORS_ARE_NOT_AVAILABLE_AT_THIS_TIME
    ));
}

// ---------------------------------------------------------------------------
// SUMMON target type (slice 19)
// ---------------------------------------------------------------------------

const BEAST_SPIRITSHOT: i32 = 6646;
const BLESSED_BEAST_SPIRITSHOT: i32 = 6647;

fn register_spiritshot_item(world: &mut World, item_id: i32, count: i64) {
    let mut t = crate::data::item_data::template::ItemTemplate::default();
    t.item_id = item_id;
    t.name = "Beast Spiritshot".into();
    t.is_stackable = true;
    t.handler = crate::data::item_data::kinds::ItemHandler::BeastSpiritShot;
    t.default_action = crate::data::item_data::kinds::ActionType::SummonSpiritshot;
    t.item_skills = vec![(2160, 1)];
    world.data.item_data.insert_for_test(t);
    let World { data, objects, .. } = world;
    objects
        .get_component_mut::<Inventory>(&OWNER)
        .unwrap()
        .add_item(&data.item_data, 7_700_000 + item_id, item_id, count);
    objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .auto_shots
        .push(item_id);
}

fn register_beast_spiritshot(world: &mut World) {
    register_spiritshot_item(world, BEAST_SPIRITSHOT, 10);
}

fn owner_spiritshots(world: &World) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&OWNER)
        .map(|inv| inv.count_of(BEAST_SPIRITSHOT))
        .unwrap_or(0)
}

/// A summon charges its Beast Spiritshot from the owner, at the pet level's
/// `spiritshot_count`.
#[test]
fn a_pet_charges_spiritshots_from_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    register_beast_spiritshot(&mut world);

    recharge(&mut world, pet_oid, false, true);
    assert_eq!(owner_spiritshots(&world), 8, "level 1 costs 2 per cast");
    assert!(charged(&world, pet_oid, model::ShotType::Spiritshots));
    assert!(!charged(
        &world,
        pet_oid,
        model::ShotType::BlessedSpiritshots
    ));
}

/// Item 6647 is the blessed one: Java's `BeastSpiritShot` picks the blessed
/// shot type by item id.
#[test]
fn the_blessed_beast_spiritshot_charges_the_blessed_shot() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    register_spiritshot_item(&mut world, BLESSED_BEAST_SPIRITSHOT, 10);

    recharge(&mut world, pet_oid, false, true);
    assert!(charged(
        &world,
        pet_oid,
        model::ShotType::BlessedSpiritshots
    ));
    assert!(!charged(&world, pet_oid, model::ShotType::Spiritshots));
}

/// The summon's magic damage with and without `shot` charged.
fn summon_magic_damage(shot: Option<model::ShotType>) -> f64 {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    // A summon has a magic crit chance now; keep the shot comparison exact.
    world
        .objects
        .get_component_mut::<crate::model::components::stats::CombatStats>(&pet_oid)
        .unwrap()
        .m_crit_hit = 0.0;
    add_test_npc(&mut world, FOE, PANTHER + 1, "Monster", 20, 60, 0, 0);
    {
        let v = world.objects.get_component_mut::<Vitals>(&FOE).unwrap();
        v.max_hp = 100_000;
        v.cur_hp = 100_000.0;
    }
    let skill = Skill {
        id: 4079,
        level: 1,
        magic_type: 1,
        effects: vec![SkillEffect::MagicalDamage {
            power: 50.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
            abnormals: Vec::new(),
            abnormal_modifier: 1.0,
            repeat_count: 1,
            chance_to_repeat: 0,
        }],
        ..Default::default()
    };
    if let Some(shot) = shot {
        crate::game_loop::combat::charged::charge(&mut world, pet_oid, shot);
    }
    let before = world.objects.get_component::<Vitals>(&FOE).unwrap().cur_hp;
    effects::apply_skill_effects(&mut world, pet_oid, FOE, &skill);
    before - world.objects.get_component::<Vitals>(&FOE).unwrap().cur_hp
}

/// A charged spiritshot doubles the summon's magic damage, and a blessed one
/// doubles it again.
#[test]
fn a_spiritshot_doubles_a_summons_magic_damage() {
    let plain = summon_magic_damage(None);
    let shotted = summon_magic_damage(Some(model::ShotType::Spiritshots));
    let blessed = summon_magic_damage(Some(model::ShotType::BlessedSpiritshots));
    assert!(plain > 0.0, "the summon's spell hit ({plain})");
    assert!(
        shotted > plain * 1.5,
        "a charged spiritshot roughly doubles it ({plain} → {shotted})"
    );
    assert!(
        blessed > shotted * 1.5,
        "a blessed one roughly doubles it again ({shotted} → {blessed})"
    );
}

/// One cast, one shot: `activateSkill` spends the charge once the skill has
/// landed, however many targets it had.
#[test]
fn a_summon_spiritshot_is_spent_by_one_cast() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    register_beast_spiritshot(&mut world);
    recharge(&mut world, pet_oid, false, true);
    let magic = Skill {
        id: 4079,
        level: 1,
        magic_type: 1,
        ..Default::default()
    };

    crate::game_loop::combat::charged::uncharge_skill_shots(&mut world, pet_oid, &magic);
    assert!(!charged(&world, pet_oid, model::ShotType::Spiritshots));
}

/// A physical skill does not burn a magic shot.
#[test]
fn a_physical_skill_does_not_spend_a_spiritshot() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    register_beast_spiritshot(&mut world);
    recharge(&mut world, pet_oid, false, true);

    let physical = Skill {
        id: 4080,
        effects: vec![SkillEffect::MagicalDamage {
            power: 10.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
            abnormals: Vec::new(),
            abnormal_modifier: 1.0,
            repeat_count: 1,
            chance_to_repeat: 0,
        }],
        ..Default::default()
    };
    crate::game_loop::combat::charged::uncharge_skill_shots(&mut world, pet_oid, &physical);

    assert!(
        charged(&world, pet_oid, model::ShotType::Spiritshots),
        "the magic shot is still charged"
    );
}

/// The spiritshot path retires the toggle exactly like the soulshot one.
#[test]
fn a_partial_spiritshot_stack_retires_the_toggle() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    register_beast_spiritshot(&mut world); // arms the toggle and gives 10
    // Down to one, and a level-1 cast costs two.
    world
        .objects
        .get_component_mut::<Inventory>(&OWNER)
        .unwrap()
        .remove_item(BEAST_SPIRITSHOT, 9);
    drain(&mut rx);

    recharge(&mut world, pet_oid, false, true);
    assert_eq!(owner_spiritshots(&world), 1, "the odd shot is not consumed");
    assert!(
        !toggle_is_on(&world, BEAST_SPIRITSHOT),
        "auto-use is switched off"
    );

    let packets = drain(&mut rx);
    assert_eq!(auto_shot_echoes(&packets), vec![(BEAST_SPIRITSHOT, 0, 0)]);
    assert!(has_sm(
        &packets,
        server_packets::sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED
    ));
}

/// Charging one kind leaves the other kind's toggle alone: a swing that finds
/// no soulshots must not switch off a perfectly stocked spiritshot entry.
#[test]
fn retiring_one_shot_kind_leaves_the_other_armed() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let pet_oid = summoned_pet(&mut world);
    register_beast_spiritshot(&mut world); // 10 spiritshots, armed
    give_owner_shots(&mut world, 1); // armed, and short of the 2 a hit costs
    drain(&mut rx);

    recharge(&mut world, pet_oid, true, false);
    assert!(
        !toggle_is_on(&world, BEAST_SOULSHOT),
        "the short kind retires"
    );
    assert!(
        toggle_is_on(&world, BEAST_SPIRITSHOT),
        "the stocked kind stays armed"
    );
    assert_eq!(
        auto_shot_echoes(&drain(&mut rx)),
        vec![(BEAST_SOULSHOT, 0, 0)],
        "only the short kind is echoed off"
    );
}

// ---------------------------------------------------------------------------
// Community-board "Pet" buffer (applies a scheme to the summon)
// ---------------------------------------------------------------------------

/// `ShotsBonusFinalizer` resolves through **`asPlayer()`**, which is null
/// for a summon:
///
/// ```java
/// final Player player = creature.asPlayer();
/// if (player != null) {
///     final Item weapon = player.getActiveWeaponInstance();
///     if ((weapon != null) && weapon.isEnchanted()) // B grade:
///         baseValue += (weapon.getEnchantLevel() * 0.7) / 100;
/// }
/// ```
///
/// So the master's weapon enchant moves only the master's own shots; the
/// servitor's stay at a flat 1.
#[test]
fn a_servitors_shot_bonus_ignores_its_owners_weapon() {
    use crate::data::item_data::SLOT_R_HAND;
    use crate::data::item_data::kinds::ItemKind;
    use crate::data::item_data::template::ItemStats;
    use crate::game_loop::combat::shots_bonus_of;
    use crate::model::inventory::Inventory;
    use crate::model::stats::Stat;

    const SWORD: i32 = 541;
    const SWORD_OID: i32 = 9411;

    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).expect("summoned");

    assert_eq!(
        shots_bonus_of(&world, servitor),
        1.0,
        "bare-handed master, flat 1"
    );

    world
        .data
        .item_data
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            crystal_type: crate::data::item_data::kinds::CrystalType::B,
            ..super::skill_shield_tests::gear(SWORD, ItemKind::Weapon, SLOT_R_HAND)
        });
    world.data.item_data.set_item_stats_for_test(
        SWORD,
        ItemStats {
            bonuses: vec![(Stat::PhysicalAttack, 100.0)],
            ..Default::default()
        },
    );
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&OWNER).expect("inv");
        inv.add_item(&data.item_data, SWORD_OID, SWORD, 1);
        inv.equip_item(
            &data.item_data,
            SWORD_OID,
            crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
        inv.set_item_enchant(SWORD_OID, 10);
    }
    crate::game_loop::helpers::recalculate_player_stats(&mut world, OWNER);

    assert!(
        (shots_bonus_of(&world, OWNER) - 1.07).abs() < 1e-12,
        "the master's +10 B-grade weapon is worth 7 %"
    );
    assert_eq!(
        shots_bonus_of(&world, servitor),
        1.0,
        "…but the servitor is not a player and stays at a flat 1"
    );
}

/// **A player soulshot feeds the summon once the owner is charged.** Java's
/// `SoulShots.onItemUse` turns into `summonUseItem` when the player's own
/// shot is already charged, so the second use of a plain soulshot charges
/// the pet, at the pet's per-hit cost, from the same stack.
#[test]
fn a_charged_owners_soulshot_feeds_the_pet() {
    use crate::data::item_data::kinds::{CrystalType, ItemHandler};
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    shot_weapon(&mut world, 9500, CrystalType::D, 1, 1);
    world.data.item_data.insert_for_test(shot_template(
        1463,
        CrystalType::D,
        ItemHandler::SoulShots,
        2150,
    ));
    grant_and_equip(&mut world, OWNER, CID, 9500);
    inventory::add_inventory_item(&mut world, OWNER, 1463, 10);
    let count = |world: &World| {
        world
            .objects
            .get_component::<Inventory>(&OWNER)
            .unwrap()
            .count_of(1463)
    };

    assert!(crate::game_loop::items::use_shot_item(
        &mut world,
        OWNER,
        1463,
        ItemHandler::SoulShots
    ));
    assert!(charged(&world, OWNER, model::ShotType::Soulshots));
    assert!(!charged(&world, pet_oid, model::ShotType::Soulshots));
    assert_eq!(count(&world), 9, "the weapon's one shot");

    assert!(crate::game_loop::items::use_shot_item(
        &mut world,
        OWNER,
        1463,
        ItemHandler::SoulShots
    ));
    assert!(charged(&world, pet_oid, model::ShotType::Soulshots));
    assert_eq!(count(&world), 7, "the level-1 pet's two");
}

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
        world.comp::<ServitorOf>(oid).next_consume_tick,
        u64::MAX,
        "no upkeep clock at all"
    );
    world.tick += 100_000;
    handle_life_tick(&mut world, oid);
    assert_eq!(first_servitor(&world, OWNER), Some(oid));
}

/// A pet charges from its **owner's** Beast shots, spending the count its
/// level demands: a levelled pet is dearer to keep shotted. Already charged,
/// there is no second charge and no second cost, and one swing spends it.
#[test]
fn a_pet_charges_shots_from_its_owner() {
    use crate::game_loop::servitor::{recharge_shots, uncharge_soulshot};
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_shot(&mut world, BEAST_SOULSHOT);
    let pet_oid = summoned_pet(&mut world);
    give_owner_shots(&mut world, BEAST_SOULSHOT, 20);
    let left = |world: &World| item_count(world, OWNER, BEAST_SOULSHOT);

    assert!(recharge_shots(&mut world, pet_oid, true), "charged");
    assert_eq!(left(&world), 18, "the level-1 row costs 2 shots per hit");
    assert!(soulshot_charged(&world, pet_oid));
    recharge_shots(&mut world, pet_oid, true);
    assert_eq!(left(&world), 18, "no double spend while charged");

    assert!(
        uncharge_soulshot(&mut world, pet_oid),
        "first swing is shotted"
    );
    assert!(!uncharge_soulshot(&mut world, pet_oid), "the second is not");

    add_pet_exp(&mut world, OWNER, 6_000.0, 0.0);
    assert_eq!(world.comp::<PetOf>(pet_oid).level, 2);
    recharge_shots(&mut world, pet_oid, true);
    assert_eq!(left(&world), 15, "level 2 costs 3 per hit, not 2");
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

/// **A stack too thin for one charge, or empty, retires the toggle**, for
/// either kind. Java's Beast handler fails `destroyItemWithoutTrace` and falls
/// into `disableAutoShot`, and `Summon.rechargeShots` prunes an entry whose
/// item is gone; without it the shot bar stays lit over a summon that silently
/// stopped using shots. It happens once: the next swing says nothing.
#[test]
fn a_stack_short_of_one_charge_retires_the_toggle_once() {
    // The level-1 pet's charge costs 2 of either kind.
    for (item_id, left) in [
        (BEAST_SOULSHOT, 1),
        (BEAST_SOULSHOT, 0),
        (BEAST_SPIRITSHOT, 1),
        (BEAST_SPIRITSHOT, 0),
    ] {
        let case = format!("{left} of {item_id}");
        let (mut world, _db, _l) = servitor_world();
        let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
        register_beast_shot(&mut world, item_id);
        let pet_oid = summoned_pet(&mut world);
        give_owner_shots(&mut world, item_id, 10);
        world.bag_mut(OWNER).remove_item(item_id, 10 - left);
        drain(&mut rx);
        let recharge = |world: &mut World| {
            if item_id == BEAST_SOULSHOT {
                crate::game_loop::servitor::recharge_shots(world, pet_oid, true)
            } else {
                crate::game_loop::servitor::recharge_spiritshots(world, pet_oid)
            }
        };

        assert!(!recharge(&mut world), "{case}");
        assert_eq!(
            item_count(&world, OWNER, item_id),
            left,
            "{case}: the odd shot is not consumed"
        );
        assert!(
            !toggle_is_on(&world, item_id),
            "{case}: auto-use is switched off"
        );
        let packets = drain(&mut rx);
        let echoes = auto_shot_echoes(&packets);
        assert_eq!(echoes.len(), 1, "{case}: told once");
        assert_eq!((echoes[0].0, echoes[0].1), (item_id, 0), "{case}");
        if left > 0 {
            // `disableAutoShot`: `new ExAutoSoulShot(itemId, false, 0)`. The
            // echo for an empty stack is the port's own.
            assert_eq!(echoes[0].2, 0, "{case}: the shot type");
        }
        assert!(
            has_sm(
                &packets,
                server_packets::sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED
            ),
            "{case}: and why"
        );

        assert!(!recharge(&mut world), "{case}");
        assert!(
            auto_shot_echoes(&drain(&mut rx)).is_empty(),
            "{case}: not again on the next swing"
        );
    }
}

/// Give a registered NPC template its `<shots soul= spirit=>` costs.
fn set_template_shots(world: &mut World, npc_id: i32, soul: i32, spirit: i32) {
    let mut t = world.data.npc_data.get(npc_id).unwrap().clone();
    t.soul_shot = soul;
    t.spirit_shot = spirit;
    world.data.npc_data.insert_for_test(t);
}

fn soulshot_charged(world: &World, summon_oid: i32) -> bool {
    world
        .objects
        .get_component::<model::components::combat::ChargedShots>(&summon_oid)
        .is_some_and(|c| c.soulshot)
}

/// `Summon.getSoulShotsPerHit()` / `getSpiritShotsPerHit()`: a servitor's
/// charge costs its template's `soul` / `spirit`, not a flat one.
#[test]
fn a_servitor_charges_its_templates_shots_per_hit() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_shot(&mut world, BEAST_SOULSHOT);
    set_template_shots(&mut world, PANTHER, 3, 4);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    give_owner_shots(&mut world, BEAST_SOULSHOT, 10);

    assert!(crate::game_loop::servitor::recharge_shots(
        &mut world, oid, true
    ));
    assert_eq!(
        item_count(&world, OWNER, BEAST_SOULSHOT),
        7,
        "soul=\"3\" per hit"
    );

    register_beast_shot(&mut world, BEAST_SPIRITSHOT);
    give_owner_shots(&mut world, BEAST_SPIRITSHOT, 10);
    assert!(crate::game_loop::servitor::recharge_spiritshots(
        &mut world, oid
    ));
    assert_eq!(
        item_count(&world, OWNER, BEAST_SPIRITSHOT),
        6,
        "spirit=\"4\" per cast"
    );
}

/// A template with no shot cost set charges one (`getSoulShot() > 0` else 1).
#[test]
fn a_servitor_without_a_template_cost_charges_one() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_shot(&mut world, BEAST_SOULSHOT);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    give_owner_shots(&mut world, BEAST_SOULSHOT, 10);

    assert!(crate::game_loop::servitor::recharge_shots(
        &mut world, oid, true
    ));
    assert_eq!(item_count(&world, OWNER, BEAST_SOULSHOT), 9);
}

/// The Beast handler charges every living summon not charged yet in one use,
/// for the sum of their per-hit costs.
#[test]
fn one_recharge_charges_every_servitor_for_the_sum() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_shot(&mut world, BEAST_SOULSHOT);
    set_template_shots(&mut world, PANTHER, 3, 1);
    set_template_shots(&mut world, PANTHER + 1, 2, 1);
    let first = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    let second =
        crate::game_loop::servitor::summon_multi(&mut world, OWNER, PANTHER + 1, 283, 0, (0, 0), 0)
            .unwrap();
    give_owner_shots(&mut world, BEAST_SOULSHOT, 10);

    assert!(crate::game_loop::servitor::recharge_shots(
        &mut world, first, true
    ));
    assert_eq!(
        item_count(&world, OWNER, BEAST_SOULSHOT),
        5,
        "3 + 2 in one spend"
    );
    assert!(soulshot_charged(&world, first));
    assert!(soulshot_charged(&world, second));
}

/// A stack short of that sum charges **nobody** and retires the toggle. On
/// this path the item is always armed, so `disableAutoShot` answers true and
/// the "not enough soulshots" line is not sent.
#[test]
fn a_stack_short_of_the_sum_charges_no_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_shot(&mut world, BEAST_SOULSHOT);
    set_template_shots(&mut world, PANTHER, 3, 1);
    set_template_shots(&mut world, PANTHER + 1, 2, 1);
    let first = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    let second =
        crate::game_loop::servitor::summon_multi(&mut world, OWNER, PANTHER + 1, 283, 0, (0, 0), 0)
            .unwrap();
    give_owner_shots(&mut world, BEAST_SOULSHOT, 4); // enough for either, not for both
    drain(&mut rx);

    assert!(!crate::game_loop::servitor::recharge_shots(
        &mut world, first, true
    ));
    assert_eq!(
        item_count(&world, OWNER, BEAST_SOULSHOT),
        4,
        "nothing is spent"
    );
    assert!(!soulshot_charged(&world, first));
    assert!(!soulshot_charged(&world, second));
    assert!(!toggle_is_on(&world, BEAST_SOULSHOT));

    let packets = drain(&mut rx);
    assert_eq!(auto_shot_echoes(&packets), vec![(BEAST_SOULSHOT, 0, 0)]);
    assert!(has_sm(
        &packets,
        server_packets::sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED
    ));
    assert!(!has_sm(
        &packets,
        server_packets::sm_ids::YOU_DON_T_HAVE_ENOUGH_SOULSHOTS_NEEDED_FOR_A_PET_SERVITOR
    ));
}

/// A pet with no owner shots toggled on charges nothing — the auto-use switch
/// is what arms it.
#[test]
fn without_the_toggle_a_pet_charges_nothing() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_shot(&mut world, BEAST_SOULSHOT);
    let pet_oid = summoned_pet(&mut world);
    // Shots in the bag, but never toggled on.
    give_item(&mut world, OWNER, 7_500_002, BEAST_SOULSHOT, 10);

    assert!(!crate::game_loop::servitor::recharge_shots(
        &mut world, pet_oid, true
    ));
    assert_eq!(item_count(&world, OWNER, BEAST_SOULSHOT), 10, "untouched");
}

// ---------------------------------------------------------------------------
// SUMMON target type (slice 19)
// ---------------------------------------------------------------------------

/// A summon charges its Beast Spiritshot from the owner, at the pet level's
/// `spiritshot_count`.
#[test]
fn a_pet_charges_spiritshots_from_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    register_beast_shot(&mut world, BEAST_SPIRITSHOT);
    give_owner_shots(&mut world, BEAST_SPIRITSHOT, 10);

    assert!(crate::game_loop::servitor::recharge_spiritshots(
        &mut world, pet_oid
    ));
    assert_eq!(
        item_count(&world, OWNER, BEAST_SPIRITSHOT),
        8,
        "level 1 costs 2 per cast"
    );
    assert!(
        world
            .comp::<model::components::combat::ChargedShots>(pet_oid)
            .spiritshot
    );
}

/// The charge is spent by the **cast**, not a swing — and it doubles the
/// summon's magic damage while it lasts.
#[test]
fn a_spiritshot_doubles_a_summons_magic_damage() {
    let damage_with = |charged: bool| {
        let (mut world, _db, _l) = servitor_world();
        let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
        let pet_oid = summoned_pet(&mut world);
        add_test_npc(&mut world, FOE, PANTHER + 1, "Monster", 20, 60, 0, 0);
        {
            let v = world.vitals_mut(FOE);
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
            }],
            ..Default::default()
        };
        if charged {
            world.objects.add_components(
                &pet_oid,
                model::components::combat::ChargedShots {
                    soulshot: false,
                    spiritshot: true,
                },
            );
        }
        let before = world.vitals(FOE).cur_hp;
        // The per-cast magic-crit d1000 comes first: since round 8 a summon
        // has its template's 50 per mille, so pin a miss on both casts.
        world.force_rolls([999]);
        effects::apply_skill_effects(&mut world, pet_oid, FOE, &skill);
        before - world.vitals(FOE).cur_hp
    };

    let plain = damage_with(false);
    let shotted = damage_with(true);
    assert!(plain > 0.0, "the summon's spell hit ({plain})");
    assert!(
        shotted > plain * 1.5,
        "a charged spiritshot roughly doubles it ({plain} → {shotted})"
    );
}

/// A pet with a charged Beast Spiritshot and [`FOE`] selected casts a skill of
/// `magic_type` to its end, with the auto-use switched off once the cast is
/// under way so nothing recharges it. Whether the charge is still there.
fn charge_left_after_a_cast(magic_type: i32) -> bool {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    register_beast_shot(&mut world, BEAST_SPIRITSHOT);
    give_owner_shots(&mut world, BEAST_SPIRITSHOT, 10);
    add_test_npc(&mut world, FOE, 99_410, "Monster", 1, 60, 0, 0);
    world.objects.add_components(&OWNER, TargetRef(Some(FOE)));
    let skill = Skill {
        id: 4080,
        level: 1,
        magic_type,
        target_type: TargetType::Enemy,
        cast_range: 600,
        hit_time: 500,
        effects: vec![SkillEffect::MagicalDamage {
            power: 10.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(skill.clone());
    assert!(crate::game_loop::servitor::recharge_spiritshots(
        &mut world, pet_oid
    ));

    assert!(crate::game_loop::servitor::summon_use_magic(
        &mut world, OWNER, pet_oid, &skill, false, false
    ));
    assert!(world.objects.has_component::<Casting>(&pet_oid));
    world.player_mut(OWNER).auto_shots.clear();
    advance_ticks(&mut world, 40);
    assert!(
        !world.objects.has_component::<Casting>(&pet_oid),
        "the cast is over"
    );
    assert_eq!(
        item_count(&world, OWNER, BEAST_SPIRITSHOT),
        8,
        "charged once, two shots"
    );
    world
        .comp::<model::components::combat::ChargedShots>(pet_oid)
        .spiritshot
}

/// One cast, one shot: the charge does not carry to the next spell.
#[test]
fn a_summon_spiritshot_is_spent_by_one_cast() {
    assert!(!charge_left_after_a_cast(1));
}

/// A physical skill does not burn a magic shot.
#[test]
fn a_physical_skill_does_not_spend_a_spiritshot() {
    assert!(charge_left_after_a_cast(0));
}

/// Charging one kind leaves the other kind's toggle alone: a swing that finds
/// no soulshots must not switch off a perfectly stocked spiritshot entry.
#[test]
fn retiring_one_shot_kind_leaves_the_other_armed() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_shot(&mut world, BEAST_SOULSHOT);
    let pet_oid = summoned_pet(&mut world);
    register_beast_shot(&mut world, BEAST_SPIRITSHOT);
    give_owner_shots(&mut world, BEAST_SPIRITSHOT, 10);
    // Soulshots armed but the bag is empty.
    world.player_mut(OWNER).auto_shots.push(BEAST_SOULSHOT);
    drain(&mut rx);

    assert!(!crate::game_loop::servitor::recharge_shots(
        &mut world, pet_oid, true
    ));
    assert!(
        !toggle_is_on(&world, BEAST_SOULSHOT),
        "the dry kind retires"
    );
    assert!(
        toggle_is_on(&world, BEAST_SPIRITSHOT),
        "the stocked kind stays armed"
    );
    assert_eq!(
        auto_shot_echoes(&drain(&mut rx)),
        vec![(BEAST_SOULSHOT, 0, model::ShotType::Soulshots as i32)],
        "only the dry kind is echoed off"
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
///     if ((weapon != null) && weapon.isEnchanted()) baseValue += (weapon.getEnchantLevel() * 0.7) / 100;
/// }
/// ```
///
/// So the master's weapon enchant moves only the master's own shots; the
/// servitor's stay at a flat 1.
#[test]
fn a_servitors_shot_bonus_ignores_its_owners_weapon() {
    use crate::game_loop::combat::shots_bonus_of;
    use data::item_data::SLOT_R_HAND;
    use data::item_data::kinds::ItemKind;
    use data::item_data::template::ItemStats;
    use data::model::inventory::Inventory;
    use data::model::stats::Stat;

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
        .insert_for_test(crate::game_loop::testutils::gear(
            SWORD,
            ItemKind::Weapon,
            SLOT_R_HAND,
        ));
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
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
        inv.set_item_enchant(SWORD_OID, 10);
    }
    crate::game_loop::helpers::recalculate_player_stats(&mut world, OWNER);

    assert!(
        (shots_bonus_of(&world, OWNER) - 1.07).abs() < 1e-12,
        "the master's +10 weapon is worth 7 %"
    );
    assert_eq!(
        shots_bonus_of(&world, servitor),
        1.0,
        "…but the servitor is not a player and stays at a flat 1"
    );
}

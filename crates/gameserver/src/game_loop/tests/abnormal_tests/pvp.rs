//! The PvP bonus and PvE penalty stat pairs, and where each is read.

use super::*;

/// **`calculatePvpPveBonus`** — a term in every damage formula that this port
/// hard-coded to 1.0, behind comments in three different files saying the
/// pvp/pve mods were 1.0. That was true only while nothing granted the stats;
/// the dist has ~1300 effects that do.
///
/// The shape to get right is that it is a **difference of multipliers**, not a
/// product: `1 + (attackMul − defenceMul)`, so a +50 % attacker facing a +50 %
/// defender comes out at exactly 1.0. A port that multiplied them would give
/// 2.25.
#[test]
fn pvp_damage_bonus_is_a_difference_of_multipliers_not_a_product() {
    use data::model::stats::Stat;

    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = CASTER + 1;
    let _v = ingame_player(&mut world, CID + 1, victim, 40, 0, 0);

    let bonus = |world: &World| effects::pvp_pve_bonus_for_test(world, CASTER, victim, None);
    assert_eq!(bonus(&world), 1.0, "no stats granted: no change");

    // Attacker +50 % PvP auto-attack damage.
    stack_mul_modifier(&mut world, CASTER, Stat::PvpPhysicalAttackDamage, 1.5);
    assert_eq!(bonus(&world), 1.5, "attacker alone: 1 + (1.5 - 1)");

    // Victim +50 % PvP auto-attack *defence* — the two cancel exactly.
    stack_mul_modifier(&mut world, victim, Stat::PvpPhysicalAttackDefence, 1.5);
    assert_eq!(
        bonus(&world),
        1.0,
        "+50 % against +50 % cancels — a *product* would read 2.25 here"
    );
}

/// Salvation's PvP arm multiplies the whole bonus by the target's
/// `DRAGON_WEAPON_DEFENCE` when the attacker's weapon `isDragonWeapon()` — and
/// only then.
#[test]
fn a_dragon_weapon_reads_the_targets_dragon_defence() {
    use data::item_data::{kinds::ItemKind, template::ItemTemplate};
    use data::model::inventory::PaperdollSlot;
    use data::model::stats::Stat;

    const PLAIN: i32 = 41_310;
    const DRAGON: i32 = 41_311;
    let (mut world, _db, _l) = cc2_world();
    for item_id in [PLAIN, DRAGON] {
        world.data.item_data.insert_for_test(ItemTemplate {
            item_id,
            kind: ItemKind::Weapon,
            is_dragon_weapon: item_id == DRAGON,
            ..ItemTemplate::for_test()
        });
    }
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = CASTER + 1;
    let _v = ingame_player(&mut world, CID + 1, victim, 40, 0, 0);

    stack_mul_modifier(&mut world, CASTER, Stat::PvpPhysicalAttackDamage, 1.5);
    stack_mul_modifier(&mut world, victim, Stat::DragonWeaponDefence, 0.5);
    let bonus_with = |world: &mut World, weapon: i32| {
        let row = item_row(90000, weapon, 1, PaperdollSlot::RHand);
        world
            .objects
            .add_components(&CASTER, Inventory::from_rows(&[row]));
        effects::pvp_pve_bonus_for_test(world, CASTER, victim, None)
    };
    assert_eq!(
        bonus_with(&mut world, PLAIN),
        1.5,
        "the defence is not read"
    );
    assert_eq!(
        bonus_with(&mut world, DRAGON),
        0.75,
        "dragon weapon: 0.5 · (1 + (1.5 − 1))"
    );
}

/// The branch is picked by *how* the damage is delivered, not just by who is
/// fighting: an auto-attack (Java's `skill == null`) reads the
/// `PHYSICAL_ATTACK` pair, a physical skill the `PHYSICAL_SKILL` pair and a
/// magic skill the `MAGICAL_SKILL` pair. Granting one must not move the others.
#[test]
fn the_pvp_bonus_reads_a_different_stat_pair_per_delivery() {
    use data::model::stats::Stat;

    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = CASTER + 1;
    let _v = ingame_player(&mut world, CID + 1, victim, 40, 0, 0);
    let mut physical = cc_skill(9410, SkillEffect::Root, "NONE");
    physical.magic_type = 0;
    let mut magical = cc_skill(9411, SkillEffect::Root, "NONE");
    magical.magic_type = 1;

    // Only the *magical skill* stat is granted.
    stack_mul_modifier(&mut world, CASTER, Stat::PvpMagicalSkillDamage, 1.5);

    let bonus = |world: &World, skill: Option<&Skill>| {
        effects::pvp_pve_bonus_for_test(world, CASTER, victim, skill)
    };
    assert_eq!(
        bonus(&world, Some(&magical)),
        1.5,
        "the magic skill reads it"
    );
    assert_eq!(
        bonus(&world, Some(&physical)),
        1.0,
        "a physical skill does not"
    );
    assert_eq!(bonus(&world, None), 1.0, "and neither does an auto-attack");
}

/// The **PvE** branch carries a level-difference penalty the port never had:
/// `SkillDmgPenaltyForLvLDifferences`. It only bites on a non-raid NPC at or
/// above `MinNPCLevelForDmgPenalty` that is 2+ levels above the attacker, is
/// read at `levelDiff - 1` and stays at the last entry past the table's end;
/// a raid boss is exempt, which is the clause a "just multiply by the table"
/// port would drop.
#[test]
fn the_pve_penalty_bites_on_high_level_mobs_and_spares_raids() {
    const MOB: i32 = NPC_OID;
    const BOSS: i32 = NPC_OID + 1;
    const LOW: i32 = NPC_OID + 2;
    let (mut world, _db, _l) = cc2_world();
    world.cfg.npc.skill_dmg_penalty_for_lvl_differences = vec![0.8, 0.6, 0.5];
    world.cfg.npc.min_npc_level_for_dmg_penalty = 78;
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    // Synthetic ids so the *level* is ours to set — `add_test_npc` honours its
    // level argument only for templates it has to invent.
    add_test_npc(&mut world, MOB, 90001, "Monster", 85, 100, 0, 0);
    add_test_npc(&mut world, BOSS, 90002, "RaidBoss", 85, 150, 0, 0);
    add_test_npc(&mut world, LOW, 90003, "Monster", 77, 200, 0, 0);

    let mut bonus = |attacker_level: i32, target: i32| {
        set_level(&mut world, CASTER, attacker_level);
        effects::pvp_pve_bonus_for_test(&world, CASTER, target, None)
    };
    for (level, expected) in [(85, 1.0), (84, 1.0), (83, 0.6), (82, 0.5), (78, 0.5)] {
        assert_eq!(
            bonus(level, MOB),
            expected,
            "level {level} against a level-85 mob"
        );
    }
    assert_eq!(
        bonus(78, BOSS),
        1.0,
        "a raid boss is exempt from the penalty entirely"
    );
    assert_eq!(bonus(70, LOW), 1.0, "a mob under level 78 has none");
}

/// End-to-end: the bonus has to *reach* the damage. A helper that computes the
/// right number and is never multiplied in is the exact failure mode this epic
/// keeps finding — the three formula comments claiming "pvp-pve mods 1.0" were
/// each a call site that had to be edited, not just a stat to register.
#[test]
fn the_pvp_bonus_actually_reaches_a_nukes_damage() {
    use data::model::stats::Stat;

    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world.cfg.character.magic_failures = false;
    let victim = CASTER + 1;
    let _v = ingame_player(&mut world, CID + 1, victim, 40, 0, 0);
    let mut nuke = cc_skill(
        9412,
        SkillEffect::MagicalDamage {
            power: 100.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        },
        "NONE",
    );
    nuke.magic_type = 1;
    world.data.skill_data.insert_for_test(nuke);

    let cast_once = |world: &mut World| -> f64 {
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&victim) {
            v.max_hp = 1_000_000;
            v.cur_hp = 1_000_000.0;
            v.dead = false;
        }
        world.clear_forced_rolls();
        world.force_rolls([50; 12]);
        land(world, 9412, victim);
        1_000_000.0 - hp_of(world, victim)
    };

    let plain = cast_once(&mut world);
    assert!(plain > 0.0, "the nuke lands for something: {plain}");

    // The *victim* takes a magical-skill PvP defence buff.
    stack_mul_modifier(&mut world, victim, Stat::PvpMagicalSkillDefence, 1.5);
    let defended = cast_once(&mut world);

    assert!(
        defended < plain,
        "a +50 % PvP magical-skill defence must reduce the nuke: {plain} -> {defended}"
    );
    // 1 + (1.0 - 1.5) = 0.5 exactly.
    assert!(
        (defended / plain - 0.5).abs() < 0.02,
        "and by exactly the 1 + (atk - def) factor: {plain} -> {defended}"
    );
}

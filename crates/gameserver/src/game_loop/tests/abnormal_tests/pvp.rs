use super::*;

#[test]
fn the_pvp_bonus_is_a_difference_of_the_deliverys_own_stat_pair() {
    let mut physical = cc_skill(9410, SkillEffect::Root, "NONE");
    physical.magic_type = 0;
    let magical = cc_skill(9411, SkillEffect::Root, "NONE");
    for (label, attack, defence, own) in [
        (
            "auto-attack",
            Stat::PvpPhysicalAttackDamage,
            Stat::PvpPhysicalAttackDefence,
            0,
        ),
        (
            "physical skill",
            Stat::PvpPhysicalSkillDamage,
            Stat::PvpPhysicalSkillDefence,
            1,
        ),
        (
            "magic skill",
            Stat::PvpMagicalSkillDamage,
            Stat::PvpMagicalSkillDefence,
            2,
        ),
    ] {
        let (mut world, _db, _l) = cc2_world();
        let _rx = caster_and_victim(&mut world);
        let bonuses = |world: &World| {
            [None, Some(&physical), Some(&magical)]
                .map(|skill| effects::pvp_pve_bonus(world, CASTER, VICTIM, skill))
        };
        assert_eq!(bonuses(&world), [1.0; 3], "{label}: no stats granted");

        set_mul_modifier(&mut world, CASTER, attack, 1.5);
        let mut raised = [1.0; 3];
        raised[own] = 1.5;
        assert_eq!(bonuses(&world), raised, "{label}: 1 + (1.5 - 1)");

        set_mul_modifier(&mut world, VICTIM, defence, 1.5);
        assert_eq!(
            bonuses(&world),
            [1.0; 3],
            "{label}: +50 % against +50 % cancels, a product reads 2.25"
        );
    }
}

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
        effects::pvp_pve_bonus(world, CASTER, victim, None)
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

#[test]
fn the_pve_penalty_bites_on_high_level_mobs_and_spares_raids() {
    const MOB: i32 = NPC_OID;
    const BOSS: i32 = NPC_OID + 1;
    const LOW: i32 = NPC_OID + 2;
    let (mut world, _db, _l) = cc2_world();
    world.cfg.npc.skill_dmg_penalty_for_lvl_differences = vec![0.8, 0.6, 0.5];
    world.cfg.npc.min_npc_level_for_dmg_penalty = 78;
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    // Synthetic ids so the level can be set: `add_test_npc` honours its level
    // argument only for templates it invents.
    add_test_npc(&mut world, MOB, 90001, "Monster", 85, 100, 0, 0);
    add_test_npc(&mut world, BOSS, 90002, "RaidBoss", 85, 150, 0, 0);
    add_test_npc(&mut world, LOW, 90003, "Monster", 77, 200, 0, 0);

    let mut bonus = |attacker_level: i32, target: i32| {
        set_level(&mut world, CASTER, attacker_level);
        effects::pvp_pve_bonus(&world, CASTER, target, None)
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
        set_hp_pool(world, victim, 1_000_000.0, 1_000_000);
        world.clear_forced_rolls();
        world.force_rolls([50; 12]);
        land(world, CASTER, victim, 9412);
        1_000_000.0 - hp_of(world, victim)
    };

    let plain = cast_once(&mut world);
    assert!(plain > 0.0, "the nuke lands for something: {plain}");

    stack_mul_modifier(&mut world, victim, Stat::PvpMagicalSkillDefence, 1.5);
    let defended = cast_once(&mut world);

    assert!(
        defended < plain,
        "a +50 % PvP magical-skill defence must reduce the nuke: {plain} -> {defended}"
    );
    assert!(
        (defended / plain - 0.5).abs() < 0.02,
        "and by exactly the 1 + (atk - def) factor: {plain} -> {defended}"
    );
}

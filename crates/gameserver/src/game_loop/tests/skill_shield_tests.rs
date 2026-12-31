use super::skills_tests::arm;
use super::*;

use data::item_data::SLOT_L_HAND;
use data::item_data::kinds::ItemKind;
use data::item_data::template::ItemStats;
use data::model::skill::effects::SkillEffect;

const CASTER: i32 = 3001;
const CID: u32 = 1;
const SHIELD_ID: i32 = 7700;

fn shield_world() -> (World, i32, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = combat_test_world();
    let _a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = 3002;
    let v_rx = ingame_caster(&mut world, 2, victim, 0, 0);
    // The victim faces the caster from 50 units out: a shared spot counts as a
    // back attack, which is shield-exempt.
    if let Some(p) = world.objects.get_component_mut::<Position>(&victim) {
        p.x = 50;
        p.heading = 32768;
    }
    world
        .data
        .item_data
        .insert_for_test(gear(SHIELD_ID, ItemKind::Armor, SLOT_L_HAND));
    world.data.item_data.set_item_stats_for_test(
        SHIELD_ID,
        ItemStats {
            shield_def: Some(128),
            shield_rate: Some(20),
            ..Default::default()
        },
    );
    // With `random_dmg == 0` the damage path consumes no roll for it, which
    // keeps the forced rolls below aligned.
    world.comp_mut::<CombatStats>(CASTER).random_dmg = 0;
    (world, victim, v_rx)
}

/// Every cast opens with a `roll(1000)` for the magic crit, so each `rolls`
/// list starts with a throwaway for it.
fn hit_for(world: &mut World, victim: i32, skill: &Skill, rolls: &[i32]) -> f64 {
    let full = f64::from(world.vitals(victim).max_hp);
    world.vitals_mut(victim).cur_hp = full;
    world.clear_forced_rolls();
    world.force_rolls(rolls.iter().copied());
    effects::apply_skill_effects(world, CASTER, victim, skill);
    full - world.vitals(victim).cur_hp
}

fn equip_shield(world: &mut World, oid: i32) {
    arm(world, oid, SHIELD_ID);
    let held = world
        .bag(oid)
        .paperdoll_item(model::inventory::PaperdollSlot::LHand);
    assert_eq!(held.map(|i| i.item_id), Some(SHIELD_ID), "it equipped");
}

fn always_landing(world: &World, id: i32, effect: SkillEffect) -> Skill {
    let mut s = world.data.skill_data.get(1160, 1).expect("fixture").clone();
    s.id = id;
    s.name = format!("PhysSkill{id}");
    s.magic_type = 0;
    s.activate_rate = -1;
    s.effects = vec![effect];
    s
}

fn physical_skill(world: &World, id: i32, power: f64, ignore_shield: bool) -> Skill {
    let effect = SkillEffect::PhysicalDamage {
        power,
        p_atk_mod: 1.0,
        p_def_mod: 40.0,
        critical_chance: 0.0,
        ignore_shield_defence: ignore_shield,
        abnormals: Vec::new(),
        abnormal_damage_mod: 1.0,
        abnormal_power_mod: 1.0,
        races: Vec::new(),
        race_modifier: 1.0,
    };
    always_landing(world, id, effect)
}

#[test]
fn a_bow_switches_the_skill_to_the_ranged_formula() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world.data.item_data = dist::items_owned();
    world.comp_mut::<CombatStats>(CASTER).random_dmg = 0;
    let victim = spawn_mob(&mut world, &mut a_rx);
    let skill = physical_skill(&world, 9700, 50.0, true);

    let melee = hit_for(&mut world, victim, &skill, &[0, 50]);
    assert!(melee > 0.0, "the melee hit lands for something");
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&CASTER).unwrap();
        let oid = inv.add_item(&data.item_data, 0x5100_0009, 13, 1);
        inv.equip_item(
            &data.item_data,
            oid,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }
    assert!(
        crate::game_loop::combat::ranged::is_ranged(
            crate::game_loop::combat::ranged::equipped_weapon_type(&world, CASTER)
                .unwrap_or_default()
        ),
        "the Short Bow reports as ranged"
    );
    let ranged = hit_for(&mut world, victim, &skill, &[0, 50]);

    assert!(
        ranged > melee,
        "the ranged bonus term outweighs the smaller weaponMod: {ranged} vs {melee}"
    );
}

fn spawn_mob(world: &mut World, a_rx: &mut UnboundedReceiver<bytes::Bytes>) -> i32 {
    world
        .data
        .item_data
        .insert_for_test(gear(SHIELD_ID, ItemKind::Armor, SLOT_L_HAND));
    edit_npc(world, 40001, |t| t.lhand = SHIELD_ID);
    let npc_oid = 0x4000_0111;
    spawn_monster(world, npc_oid, 50, 0, 1_000_000);
    world.position_mut(npc_oid).heading = 32768;
    drain(a_rx);
    npc_oid
}

#[test]
fn the_shield_switch_adds_defence_or_signals_a_perfect_block() {
    use crate::game_loop::skills::effects::defence_after_shield;

    let (mut world, victim, _v_rx) = shield_world();

    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, false),
        Some(100.0)
    );

    equip_shield(&mut world, victim);
    // A roll of 0 blocks; a block is promoted to perfect when `100 - 2 *
    // conBonus < perfectRoll`.
    world.force_rolls([0, 0]);
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, false),
        Some(228.0),
        "the shield's 128 sDef is added, unscaled"
    );
    world.force_rolls([0, 99]);
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, false),
        None,
        "a perfect block signals the flat-1 path"
    );
    world.force_rolls([99, 99]);
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, false),
        Some(100.0)
    );
}

/// A block rate of 20 loses a roll of 25; the bow's 30 % makes it 26, which
/// wins.
#[test]
fn a_bow_attacker_raises_the_shield_block_rate() {
    use crate::game_loop::skills::effects::defence_after_shield;
    use data::item_data::SLOT_LR_HAND;
    use data::item_data::kinds::WeaponType;

    const BOW_ID: i32 = 7701;
    let (mut world, victim, _v_rx) = shield_world();
    equip_shield(&mut world, victim);

    let block = |world: &mut World| {
        world.force_rolls([25, 0]);
        defence_after_shield(world, CASTER, victim, 100.0, false) == Some(228.0)
    };

    assert!(
        !block(&mut world),
        "bare-handed, rate 20 does not clear a roll of 25"
    );

    world
        .data
        .item_data
        .insert_for_test(gear(BOW_ID, ItemKind::Weapon, SLOT_LR_HAND));
    world
        .data
        .item_data
        .set_weapon_type_for_test(BOW_ID, WeaponType::Bow);
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects
            .get_component_mut::<Inventory>(&CASTER)
            .expect("the attacker is a player");
        let oid = inv.add_item(&data.item_data, 0x5100_0002, BOW_ID, 1);
        assert!(
            !inv.equip_item(
                &data.item_data,
                oid,
                data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD
            )
            .is_empty(),
            "bow on"
        );
    }

    assert!(
        block(&mut world),
        "with a bow the same rate becomes 26 and the same roll of 25 is blocked"
    );
}

#[test]
fn ignore_shield_defence_skips_the_block_and_its_rolls() {
    use crate::game_loop::skills::effects::defence_after_shield;

    let (mut world, victim, _v_rx) = shield_world();
    equip_shield(&mut world, victim);

    world.force_rolls([0, 99]);
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, true),
        Some(100.0),
        "the shield is ignored outright"
    );
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, false),
        None,
        "the two rolls were never consumed"
    );
}

#[track_caller]
fn assert_skips_the_shield_rolls(world: &mut World, victim: i32, skill: &Skill, ignoring: &Skill) {
    // [shield rate, crit, ...]: the mob's block rate is 0, so no perfect roll
    // follows; the crit roll is 99, which loses.
    let consulted = hit_for(world, victim, skill, &[0, 99, 99]);
    let ignored = hit_for(world, victim, ignoring, &[0, 99, 99]);
    assert!(
        (ignored - consulted * 2.0).abs() < 1e-6,
        "the ignoring cast crit because it skipped the shield rolls: {ignored} vs {consulted}"
    );
}

#[test]
fn the_physical_attack_path_consults_the_shield_switch() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = spawn_mob(&mut world, &mut a_rx);
    world.comp_mut::<CombatStats>(CASTER).random_dmg = 0;

    let mut skill = physical_skill(&world, 9705, 50.0, false);
    if let Some(SkillEffect::PhysicalDamage {
        critical_chance, ..
    }) = skill.effects.first_mut()
    {
        *critical_chance = 100.0;
    }
    let ignoring = {
        let mut s = skill.clone();
        s.id = 9706;
        if let Some(SkillEffect::PhysicalDamage {
            ignore_shield_defence,
            ..
        }) = s.effects.first_mut()
        {
            *ignore_shield_defence = true;
        }
        s
    };

    assert_skips_the_shield_rolls(&mut world, victim, &skill, &ignoring);
}

#[test]
fn the_blow_and_energy_paths_consult_the_shield_switch_too() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut template = world.data.npc_data.get(40001).unwrap().clone();
    template.base_hp_max = 10_000_000.0;
    world.data.npc_data.insert_for_test(template);
    let victim = spawn_mob(&mut world, &mut a_rx);
    {
        let cs = world.comp_mut::<CombatStats>(CASTER);
        cs.random_dmg = 0;
        cs.crit_hit = 500.0;
    }

    let plain_blow = blow_skill(&world, 9706, None, false);
    let plain = hit_for(&mut world, victim, &plain_blow, &[0, 0]);
    assert!(plain > 0.0, "the blow landed");
    let blow = blow_skill(&world, 9707, Some(100.0), false);
    let crit_missed = hit_for(&mut world, victim, &blow, &[0, 0, 999]);
    assert!(
        (crit_missed - plain).abs() < 1e-6,
        "the shield took the second roll: {crit_missed} vs {plain}"
    );
    let crit = hit_for(&mut world, victim, &blow, &[0, 99, 0]);
    assert!(
        (crit - plain * 2.0).abs() < 1e-6,
        "the third roll is the crit: {crit} vs {plain}"
    );

    let energy = always_landing(
        &world,
        9708,
        SkillEffect::EnergyDamage {
            power: 50.0,
            critical_chance: 100.0,
            p_def_mod: 40.0,
            charge_consume: 0,
            ignore_shield_defence: false,
        },
    );
    let energy_ignoring = {
        let mut s = energy.clone();
        s.id = 9709;
        if let Some(SkillEffect::EnergyDamage {
            ignore_shield_defence,
            ..
        }) = s.effects.first_mut()
        {
            *ignore_shield_defence = true;
        }
        s
    };
    assert_skips_the_shield_rolls(&mut world, victim, &energy, &energy_ignoring);
}

#[test]
fn magical_attack_range_consults_the_shield() {
    use data::model::skill::effects::SkillEffect;

    let (mut world, victim, _v_rx) = shield_world();
    equip_shield(&mut world, victim);

    let mut nuke = physical_skill(&world, 9410, 4.0, false);
    nuke.magic_type = 1;
    nuke.effects = vec![SkillEffect::MagicalDamageRange {
        power: 4.0,
        shield_def_percent: 100.0,
    }];

    let zero_cp = |world: &mut World| {
        if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&victim) {
            pv.cur_cp = 0.0;
        }
    };
    // Rolls: shield rate, shield perfect (only after a block), magic crit,
    // magic success (0 passes).
    zero_cp(&mut world);
    let unblocked = hit_for(&mut world, victim, &nuke, &[99, 999, 0]);
    zero_cp(&mut world);
    let blocked = hit_for(&mut world, victim, &nuke, &[0, 0, 999, 0]);
    zero_cp(&mut world);
    let perfect = hit_for(&mut world, victim, &nuke, &[0, 99, 999, 0]);

    assert!(unblocked > 0.0, "the nuke lands unblocked ({unblocked})");
    assert!(
        blocked < unblocked,
        "a successful block adds the shield term to mDef ({blocked} vs {unblocked})"
    );
    assert!(blocked > 1.0, "…but is not the perfect-block cap");
    assert!(
        (perfect - 1.0).abs() < 0.001,
        "a perfect block caps the hit at 1 ({perfect})"
    );
}

#[test]
fn a_shield_only_blocks_inside_its_front_arc() {
    use crate::game_loop::skills::effects::defence_after_shield;

    let (mut world, victim, _v_rx) = shield_world();
    equip_shield(&mut world, victim);
    let blocks_at = |world: &mut World, (x, y, heading): (i32, i32, i32)| {
        if let Some(p) = world.objects.get_component_mut::<Position>(&victim) {
            (p.x, p.y, p.heading) = (x, y, heading);
        }
        world.clear_forced_rolls();
        world.force_rolls([0, 0]);
        let blocked = defence_after_shield(world, CASTER, victim, 100.0, false) == Some(228.0);
        assert_eq!(
            world.forced_rolls_len(),
            if blocked { 0 } else { 2 },
            "rolls are spent only inside the arc"
        );
        blocked
    };

    assert!(blocks_at(&mut world, (50, 0, 32768)), "facing the caster");
    assert!(
        blocks_at(&mut world, (50, 0, 24576)),
        "45° off is still inside the 120° arc"
    );
    assert!(
        !blocks_at(&mut world, (50, 0, 16384)),
        "90° off: a flank is outside it"
    );
    assert!(
        !blocks_at(&mut world, (50, 0, 0)),
        "facing away: from behind"
    );
    // West of the caster and a little north: the caster bears ~350 degrees and
    // the victim faces 10 (heading 1820), so the arc crosses the 0/360 seam.
    assert!(
        blocks_at(&mut world, (-50, 9, 1820)),
        "20° off across the seam is in front"
    );
}

#[test]
fn a_skill_block_tells_the_blocker() {
    use crate::game_loop::skills::effects::defence_after_shield;

    let (mut world, victim, mut v_rx) = shield_world();
    equip_shield(&mut world, victim);
    drain(&mut v_rx);

    world.force_rolls([0, 0]);
    defence_after_shield(&mut world, CASTER, victim, 100.0, false);
    assert!(has_sm(
        &drain(&mut v_rx),
        server_packets::sm_ids::YOUR_SHIELD_DEFENSE_HAS_SUCCEEDED
    ));
    world.force_rolls([0, 99]);
    defence_after_shield(&mut world, CASTER, victim, 100.0, false);
    assert!(has_sm(
        &drain(&mut v_rx),
        server_packets::sm_ids::YOUR_EXCELLENT_SHIELD_DEFENSE_WAS_A_SUCCESS
    ));
}

fn npc_attacker(world: &mut World, oid: i32, npc_id: i32, attack_type: &str) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = "Monster".into();
    t.level = 5;
    t.base_hp_max = 100.0;
    t.base_p_atk = 50.0;
    t.base_attack_type = attack_type.into();
    world.data.npc_data.insert_for_test(t);
    add_test_npc(world, oid, npc_id, "Monster", 5, 0, 0, 0);
    if let Some(cs) = world.objects.get_component_mut::<CombatStats>(&oid) {
        cs.random_dmg = 0;
    }
}

#[test]
fn an_npc_archer_counts_as_ranged_for_a_skill() {
    use crate::game_loop::skills::effects::defence_after_shield;

    let (mut world, victim, _v_rx) = shield_world();
    let (swordsman, archer) = (NPC_OID, NPC_OID + 1);
    npc_attacker(&mut world, swordsman, 40060, "SWORD");
    npc_attacker(&mut world, archer, 40061, "BOW");

    equip_shield(&mut world, victim);
    let blocks = |world: &mut World, attacker: i32| {
        world.clear_forced_rolls();
        world.force_rolls([25, 0]);
        defence_after_shield(world, attacker, victim, 100.0, false) == Some(228.0)
    };
    assert!(!blocks(&mut world, swordsman), "rate 20 against a sword");
    assert!(blocks(&mut world, archer), "rate 26 against a bow");

    let skill = physical_skill(&world, 9711, 50.0, true);
    let hit_from = |world: &mut World, attacker: i32| {
        let max = f64::from(world.vitals(victim).max_hp);
        world.vitals_mut(victim).cur_hp = max;
        if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&victim) {
            pv.cur_cp = 0.0;
        }
        world.clear_forced_rolls();
        world.force_rolls([99]);
        effects::apply_skill_effects(world, attacker, victim, &skill);
        max - world.vitals(victim).cur_hp
    };
    let melee = hit_from(&mut world, swordsman);
    let ranged = hit_from(&mut world, archer);
    assert!(melee > 0.0, "the swordsman's strike lands ({melee})");
    assert!(
        ranged > melee,
        "the archer's strike takes the ranged bonus term: {ranged} vs {melee}"
    );
}

fn blow_skill(world: &World, id: i32, critical_chance: Option<f64>, backstab: bool) -> Skill {
    let effect = SkillEffect::Blow {
        power: 10.0,
        chance_boost: 1000.0,
        critical_chance,
        backstab,
        abnormals: Vec::new(),
        abnormal_power: 0.0,
    };
    always_landing(world, id, effect)
}

#[test]
fn a_perfect_block_still_doubles_a_fatal_blow() {
    let (mut world, victim, _v_rx) = shield_world();
    equip_shield(&mut world, victim);
    if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&victim) {
        pv.cur_cp = 0.0;
    }
    let blow = blow_skill(&world, 9712, Some(100.0), false);
    let lost = hit_for(&mut world, victim, &blow, &[0, 0, 99, 0]);
    assert!((lost - 2.0).abs() < 1e-9, "1 doubled: {lost}");
}

#[test]
fn a_backstab_skips_the_victims_cp() {
    let (mut world, victim, _v_rx) = shield_world();
    if let Some(p) = world.objects.get_component_mut::<Position>(&victim) {
        p.heading = 0;
    }
    let lost = |world: &mut World, skill: &Skill| {
        let max = f64::from(world.vitals(victim).max_hp);
        world.vitals_mut(victim).cur_hp = max;
        world.comp_mut::<PlayerVitals>(victim).cur_cp = 50.0;
        world.clear_forced_rolls();
        world.force_rolls([0, 99]);
        effects::apply_skill_effects(world, CASTER, victim, skill);
        let cp = world.comp::<PlayerVitals>(victim).cur_cp;
        let hp = world.vitals(victim).cur_hp;
        (50.0 - cp, max - hp)
    };

    let (backstab, blow) = (
        blow_skill(&world, 9713, None, true),
        blow_skill(&world, 9714, None, false),
    );
    let (cp, hp) = lost(&mut world, &backstab);
    assert_eq!(cp, 0.0, "the backstab left CP alone");
    assert!(hp > 0.0, "and took HP ({hp})");
    let (cp, _) = lost(&mut world, &blow);
    assert!(cp > 0.0, "an ordinary blow is soaked by CP first ({cp})");
}

#[test]
fn an_alike_dead_caster_lands_no_damage() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = spawn_mob(&mut world, &mut a_rx);
    world.comp_mut::<CombatStats>(CASTER).random_dmg = 0;
    world.vitals_mut(CASTER).dead = true;

    let strike = physical_skill(&world, 9715, 50.0, true);
    assert_eq!(hit_for(&mut world, victim, &strike, &[999, 99]), 0.0);
    world.clear_forced_rolls();

    let blow = blow_skill(&world, 9716, Some(100.0), false);
    assert_eq!(
        hit_for(&mut world, victim, &blow, &[999, 0, 99, 99, 0]),
        0.0
    );
}

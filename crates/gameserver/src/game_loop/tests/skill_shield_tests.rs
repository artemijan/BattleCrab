//! Shield blocking inside **skill** damage, and the ranged branch of the
//! physical-skill formula (G20).
//!
//! `calcShldUse` was already ported for auto-attacks and mana drains, but
//! `PhysicalAttack`, `EnergyAttack` and `calcBlowDamage` all open on the same
//! shield switch and none of them consulted it — a shield did nothing at all
//! against a skill. The ranged branch is the other half of the same formula:
//! an archer's skill uses `weaponMod` 70 *plus* a second `pAtk + power` term.

use super::*;

use data::item_data::SLOT_L_HAND;
use data::item_data::kinds::{ActionType, CrystalType, EtcItemType, ItemHandler, ItemKind};
use data::item_data::template::{ItemStats, ItemTemplate};
use data::model::components::stats::Vitals;
use data::model::skill::effects::SkillEffect;

const CASTER: i32 = 3001;
const CID: u32 = 1;
const SHIELD_ID: i32 = 7700;

pub(super) fn gear(item_id: i32, kind: ItemKind, body_part: i64) -> ItemTemplate {
    ItemTemplate {
        trade_flags: Default::default(),
        pre_conditions: Vec::new(),
        is_oly_restricted: false,
        is_event_restricted: false,
        for_npc: false,
        commission_item_type: data::item_data::kinds::COMMISSION_OTHER_ITEM,
        change_weapon_id: 0,
        ensoul_normal_slots: 0,
        ensoul_special_slots: 0,
        elementable: false,
        attributes: Default::default(),
        time: -1,
        duration: -1,
        immediate_effect: false,
        ex_immediate_effect: false,
        default_action: ActionType::Other,
        item_id,
        name: format!("gear{item_id}"),
        kind,
        body_part,
        weight: 0,
        is_stackable: false,
        is_infinite: false,
        type1: 0,
        type2: 0,
        is_quest_item: false,
        is_sellable: true,
        is_freightable: false,
        price: 0,
        handler: ItemHandler::None,
        crystal_type: CrystalType::None,
        blessed: false,
        is_dragon_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
        reduced_soulshot: 0,
        reduced_soulshot_chance: 0,
        capsuled_items: Vec::new(),
        extractable_count_min: 0,
        extractable_count_max: 0,
        item_skills: Vec::new(),
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        enchant_options: Default::default(),
        is_appearanceable: false,
        etc_item_type: EtcItemType::Other,
        enchant_enabled: false,
        enchant_limit: 0,
        is_magic_weapon: false,
        is_force_equip: false,
    }
}

/// A world with a caster and a **player** victim.
///
/// It has to be a player: `calcShldUse` reads the bearer's `BaseStats` (for the
/// CON bonus) *and* their `Inventory`, and an NPC carries neither — attaching a
/// bare `Inventory` to a mob is not enough, `shield_stats` early-returns on the
/// missing `BaseStats` and reports no shield at all.
fn shield_world() -> (World, i32, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = combat_test_world();
    let _a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = 3002;
    let v_rx = ingame_caster(&mut world, 2, victim, 0, 0);
    // Face the caster (heading 32768 = -x, caster at the origin) from 50
    // units out — sharing a spot computes as a back attack, which is
    // shield-exempt.
    if let Some(p) = world.objects.get_component_mut::<Position>(&victim) {
        p.x = 50;
        p.heading = 32768;
    }
    world
        .data
        .item_data
        .insert_for_test(gear(SHIELD_ID, ItemKind::Armor, SLOT_L_HAND));
    // Hoplon's real numbers: sDef 128, and a block rate we set per test.
    world.data.item_data.set_item_stats_for_test(
        SHIELD_ID,
        ItemStats {
            shield_def: Some(128),
            shield_rate: Some(20),
            ..Default::default()
        },
    );
    // Zero the caster's random-damage spread: with `random_dmg == 0` the
    // damage path consumes no roll for it, which keeps every forced sequence
    // below aligned and every hit exactly reproducible.
    world
        .objects
        .get_component_mut::<CombatStats>(&CASTER)
        .unwrap()
        .random_dmg = 0;
    (world, victim, v_rx)
}

/// Reset the victim's pool and read back what a cast took off it.
///
/// **Every cast opens with an unconditional `roll(1000)`** for the magic-crit
/// check (`apply_skill_effects` rolls it before looking at `magic_type`), so
/// each `rolls` list here starts with a throwaway for it.
fn hit_for(world: &mut World, victim: i32, skill: &Skill, rolls: &[i32]) -> f64 {
    // `Npc::for_test` seeds a 1 000 000 pool that the damage path's stat
    // recalculation clamps to the template max; start from that real max so a
    // before/after difference is the hit and nothing else.
    let full = world
        .objects
        .get_component::<Vitals>(&victim)
        .unwrap()
        .max_hp as f64;
    world
        .objects
        .get_component_mut::<Vitals>(&victim)
        .unwrap()
        .cur_hp = full;
    world.clear_forced_rolls();
    world.force_rolls(rolls.iter().copied());
    effects::apply_skill_effects(world, CASTER, victim, skill);
    full - world
        .objects
        .get_component::<Vitals>(&victim)
        .unwrap()
        .cur_hp
}

/// Put the shield in the victim's left hand.
fn equip_shield(world: &mut World, oid: i32) {
    let World { objects, data, .. } = world;
    let inv = objects
        .get_component_mut::<Inventory>(&oid)
        .expect("a player target");
    let oid = inv.add_item(&data.item_data, 0x5100_0001, SHIELD_ID, 1);
    let changed = inv.equip_item(
        &data.item_data,
        oid,
        data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
    assert!(!changed.is_empty(), "the shield equipped (oid {oid})");
    assert!(
        inv.paperdoll_item(model::inventory::PaperdollSlot::LHand)
            .is_some(),
        "…into the left hand"
    );
}

fn physical_skill(world: &World, id: i32, power: f64, ignore_shield: bool) -> Skill {
    let mut s = world.data.skill_data.get(1160, 1).expect("fixture").clone();
    s.id = id;
    s.name = format!("PhysSkill{id}");
    s.magic_type = 0;
    s.activate_rate = -1;
    s.effects = vec![SkillEffect::PhysicalDamage {
        power,
        p_atk_mod: 1.0,
        // A heavy `pDefMod` keeps every hit well inside the victim's pool, so
        // a death-clamp can never stand in for a block. It also exercises
        // Java's ordering: `pDefMod` scales the *base* pDef, and the shield's
        // own sDef is added afterwards, unscaled.
        p_def_mod: 40.0,
        critical_chance: 0.0,
        ignore_shield_defence: ignore_shield,
        abnormals: Vec::new(),
        abnormal_damage_mod: 1.0,
        abnormal_power_mod: 1.0,
        races: Vec::new(),
        race_modifier: 1.0,
    }];
    s
}

// ---------------------------------------------------------------------------
// The formula's ranged branch
// ---------------------------------------------------------------------------

/// A bow in the caster's hand switches the skill formula to Java's ranged one.
/// Equipping the bow *lowers* `weaponMod` to 70 but adds a whole `pAtk + power`
/// to the bracket, so the same skill hits **harder**, not 70/77 as hard.
///
/// A real dist item (Short Bow 13) because the branch keys off
/// `ItemData::weapon_type`, which a synthetic template cannot report.
#[test]
fn a_bow_switches_the_skill_to_the_ranged_formula() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world.data.item_data = dist::items_owned();
    world
        .objects
        .get_component_mut::<CombatStats>(&CASTER)
        .unwrap()
        .random_dmg = 0;
    let victim = spawn_mob(&mut world, &mut a_rx);
    // `ignore_shield_defence` so only the weapon branch varies (a mob has no
    // shield anyway, but the two rolls would still be consumed).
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

/// The mob helper the ranged test needs — a `combat_test_world` Monster with a
/// real HP pool. (`shield_world`'s victim must be a player; this one must not
/// be, because player-on-player skill damage is gated by the PvP rules.)
fn spawn_mob(world: &mut World, a_rx: &mut UnboundedReceiver<bytes::Bytes>) -> i32 {
    // `calcShldUse` rolls only for a target holding a shield (an NPC's is its
    // template's left hand), so the test mob carries one.
    world
        .data
        .item_data
        .insert_for_test(gear(SHIELD_ID, ItemKind::Armor, SLOT_L_HAND));
    let mut t = world.data.npc_data.get(40001).unwrap().clone();
    t.lhand = SHIELD_ID;
    world.data.npc_data.insert_for_test(t);
    let npc_oid = 0x4000_0111;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 40, 0, 0, 1_000_000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    // 50 units out, facing the caster: a shared spot is a back attack, which
    // the shield's front arc leaves out.
    if let Some(p) = world.objects.get_component_mut::<Position>(&npc_oid) {
        p.x = 50;
        p.heading = 32768;
    }
    drain(a_rx);
    npc_oid
}

// ---------------------------------------------------------------------------
// Shield blocking a skill
// ---------------------------------------------------------------------------

/// A **normal block** adds the shield's `sDef` to the divisor; a **perfect**
/// one returns `None`, which every caller turns into a flat 1 damage. Java
/// folds `pDefMod` in *before* the add, so the shield's own sDef is never
/// scaled by it — that is why the callers pass an already-scaled base.
#[test]
fn the_shield_switch_adds_defence_or_signals_a_perfect_block() {
    use crate::game_loop::skills::effects::defence_after_shield;

    let (mut world, victim, _v_rx) = shield_world();

    // No shield → the rolls are still consumed, the defence is untouched.
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, false),
        Some(100.0)
    );

    equip_shield(&mut world, victim);
    // rate roll 0 always blocks (rate 20); perfect roll 0 keeps it ordinary —
    // `100 - 2·conBonus < perfectRoll` is what promotes it.
    world.force_rolls([0, 0]);
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, false),
        Some(228.0),
        "the shield's 128 sDef is added, unscaled"
    );
    // rate 0 blocks, perfect roll 99 → 98 < 99 → promoted.
    world.force_rolls([0, 99]);
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, false),
        None,
        "a perfect block signals the flat-1 path"
    );
    // A losing rate roll leaves the defence alone.
    world.force_rolls([99, 99]);
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, false),
        Some(100.0)
    );
}

/// `calcShldUse`'s bow clause: **a ranged attacker raises the block rate by
/// 30 %**, and Java reads that flag off `attacker.getAttackType()` with no skill
/// involved — so it applies to a skill hit exactly as to a plain swing.
///
/// ```java
/// if (attacker.getAttackType().isRanged()) shldRate *= 1.3;
/// ```
///
/// The fixture sits in the 30 % band on purpose: rate 20 loses a roll of 25,
/// rate 26 wins it. Nothing but the attacker's weapon changes between the two
/// halves.
#[test]
fn a_bow_attacker_raises_the_shield_block_rate() {
    use crate::game_loop::skills::effects::defence_after_shield;
    use data::item_data::SLOT_LR_HAND;
    use data::item_data::kinds::WeaponType;

    const BOW_ID: i32 = 7701;
    let (mut world, victim, _v_rx) = shield_world();
    equip_shield(&mut world, victim);

    // Roll 25 is above the shield's own rate of 20 and below 20 × 1.3 = 26.
    // Perfect roll 99 is irrelevant while the rate roll loses.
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

/// `<ignoreShieldDefence>` (14 learnable carriers — Triple Slash, Armor Crush,
/// Hammer Crush, …) skips the switch entirely, **including its two rolls** —
/// which is what keeps the RNG stream aligned with Java's.
#[test]
fn ignore_shield_defence_skips_the_block_and_its_rolls() {
    use crate::game_loop::skills::effects::defence_after_shield;

    let (mut world, victim, _v_rx) = shield_world();
    equip_shield(&mut world, victim);

    // These two would be a perfect block if they were read.
    world.force_rolls([0, 99]);
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, true),
        Some(100.0),
        "the shield is ignored outright"
    );
    // Untouched, so they are still queued and now *do* produce that block.
    assert_eq!(
        defence_after_shield(&mut world, CASTER, victim, 100.0, false),
        None,
        "the two rolls were never consumed"
    );
}

/// **The damage paths are wired to the switch.** A player-vs-player skill hit
/// is gated by the PvP rules, and a mob can't hold a shield, so the block's
/// *effect* isn't observable end to end here — but its **roll consumption** is,
/// and that is what proves `PhysicalAttack` calls it at all: with
/// `ignoreShieldDefence` off the cast eats two extra rolls before the crit
/// roll, with it on it does not.
#[test]
fn the_physical_attack_path_consults_the_shield_switch() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = spawn_mob(&mut world, &mut a_rx);
    world
        .objects
        .get_component_mut::<CombatStats>(&CASTER)
        .unwrap()
        .random_dmg = 0;

    // A 100% crit chance, so the crit roll's *position* in the stream decides
    // whether the hit doubles — the observable we key on.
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

    // [shield rate, crit, …]: the mob's rate is 0, so the block roll loses
    // and no perfect roll follows; the crit roll is the 99, which loses
    // against the clamped-90 chance → no crit.
    let consulted = hit_for(&mut world, victim, &skill, &[0, 99, 99]);
    // Same queue, but the shield rolls are never taken — so the crit roll is
    // the *first* 0, which wins → the hit doubles.
    let ignored = hit_for(&mut world, victim, &ignoring, &[0, 99, 99]);

    assert!(
        (ignored - consulted * 2.0).abs() < 1e-6,
        "the ignoring cast crit because it skipped the two shield rolls: \
         {ignored} vs {consulted}"
    );
}

/// The dist really does declare the flag, and only on the skills that should
/// have it.
#[test]
fn ignore_shield_defence_is_read_from_the_dist() {
    let sd = dist::skills();
    // Armor Crush (362) ignores shields; Power Strike (3) does not.
    let crush = sd.get(362, 1).expect("Armor Crush");
    assert!(
        crush.effects.iter().any(|e| matches!(
            e,
            SkillEffect::PhysicalDamage {
                ignore_shield_defence: true,
                ..
            }
        )),
        "{:?}",
        crush.effects
    );
    let strike = sd.get(3, 1).expect("Power Strike");
    assert!(
        strike.effects.iter().any(|e| matches!(
            e,
            SkillEffect::PhysicalDamage {
                ignore_shield_defence: false,
                ..
            }
        )),
        "{:?}",
        strike.effects
    );
}

/// The same wiring check for the other two damage paths that open on the
/// shield switch: `calcBlowDamage` (daggers) and `EnergyAttack` (the Force
/// spenders). The mob's shield has a block rate of 0, so no block ever shows;
/// what shows is its rate roll, by which roll the crit after it reads.
#[test]
fn the_blow_and_energy_paths_consult_the_shield_switch_too() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    // A pool no hit below can empty: a hit clamped at death would hide a
    // doubled one.
    let mut template = world.data.npc_data.get(40001).unwrap().clone();
    template.base_hp_max = 10_000_000.0;
    world.data.npc_data.insert_for_test(template);
    let victim = spawn_mob(&mut world, &mut a_rx);
    {
        let cs = world
            .objects
            .get_component_mut::<CombatStats>(&CASTER)
            .unwrap();
        cs.random_dmg = 0;
        cs.crit_hit = 500.0; // `calcBlowSuccess` is seeded from the crit rate
    }

    // --- Blow: [land, shield rate, crit] ---
    // `SoulBlow` (no critical chance) rolls no crit: the undoubled hit.
    let plain_blow = blow_skill(&world, 9706, None, false);
    let plain = hit_for(&mut world, victim, &plain_blow, &[0, 0]);
    assert!(plain > 0.0, "the blow landed");
    let blow = blow_skill(&world, 9707, Some(100.0), false);
    // With the shield roll skipped, the crit would read the 0 and double.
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

    let fixture = world.data.skill_data.get(1160, 1).expect("fixture").clone();
    let base = |id: i32, effect: SkillEffect| {
        let mut s = fixture.clone();
        s.id = id;
        s.name = format!("Wired{id}");
        s.magic_type = 0;
        s.activate_rate = -1;
        s.effects = vec![effect];
        s
    };

    // --- EnergyAttack: [shield rate, crit] ---
    let energy = base(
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
    let consulted = hit_for(&mut world, victim, &energy, &[0, 99, 99]);
    let ignored = hit_for(&mut world, victim, &energy_ignoring, &[0, 99, 99]);
    assert!(
        (ignored - consulted * 2.0).abs() < 1e-6,
        "EnergyAttack's ignoring cast crit because it skipped the shield roll: \
         {ignored} vs {consulted}"
    );
}

/// `MagicalAttackRange`'s shield term (Prominence-family nukes): a successful
/// block adds `shldDef · shieldDefPercent / 100` to mDef and shrinks the hit;
/// a perfect block caps it at exactly 1.
#[test]
fn magical_attack_range_consults_the_shield() {
    use data::model::skill::effects::SkillEffect;

    let (mut world, victim, _v_rx) = shield_world();
    equip_shield(&mut world, victim);

    // Power sized so even the unblocked hit is well under the fixture's
    // 100-HP bar (the fixture template is tiny).
    let mut nuke = physical_skill(&world, 9410, 4.0, false);
    nuke.magic_type = 1;
    nuke.effects = vec![SkillEffect::MagicalDamageRange {
        power: 4.0,
        shield_def_percent: 100.0,
    }];

    // A magic hit on a player drains CP before HP; empty the pool so
    // `hit_for`'s HP delta measures the whole hit.
    let zero_cp = |world: &mut World| {
        if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&victim) {
            pv.cur_cp = 0.0;
        }
    };
    // Rolls: shield rate, shield perfect (only after a block), the handler's
    // magic crit, magic success (0 = the first `calc_magic_success` roll
    // passes → no failure path).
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

// ---------------------------------------------------------------------------
// Round 7: `calcShldUse` inside the skill paths
// ---------------------------------------------------------------------------

/// `calcShldUse`'s `degreeside`: a shield covers the 120° in front of its
/// bearer, so a skill from the side or from behind is never blocked, and the
/// two rolls are spent either way. The skill path used to block from every
/// angle. The last case is 20° in front across the 0°/360° seam, which Java's
/// unwrapped `abs(direction - heading)` calls 340° off and lets through; the
/// port measures around the circle.
#[test]
fn a_shield_only_blocks_inside_its_front_arc() {
    use crate::game_loop::skills::effects::defence_after_shield;

    let (mut world, victim, _v_rx) = shield_world();
    equip_shield(&mut world, victim);
    let blocks_at = |world: &mut World, (x, y, heading): (i32, i32, i32)| {
        if let Some(p) = world.objects.get_component_mut::<Position>(&victim) {
            (p.x, p.y, p.heading) = (x, y, heading);
        }
        // Rate roll 0 always blocks; perfect roll 0 keeps it ordinary.
        world.clear_forced_rolls();
        world.force_rolls([0, 0]);
        let blocked = defence_after_shield(world, CASTER, victim, 100.0, false) == Some(228.0);
        // Java's `calcShldUse` returns before `Rnd.get` outside the arc, and
        // spends both rolls on a block inside it.
        assert_eq!(
            world.forced_rolls_len(),
            if blocked { 0 } else { 2 },
            "rolls are spent only inside the arc"
        );
        blocked
    };

    // The caster stands at the origin; the victim 50 units east of it.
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
    // West of the caster and a little north: the caster bears ~350°, the
    // victim faces 10° (heading 1820).
    assert!(
        blocks_at(&mut world, (-50, 9, 1820)),
        "20° off across the seam is in front"
    );
}

/// `calcShldUse(attacker, target)` is the `sendSysMsg = true` overload: a
/// shielding player hears about a block of a skill as of a swing.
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

/// A level-5 Monster template whose `<attack type>` is `attack_type`, spawned
/// on the caster's spot with no random-damage spread.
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

/// `getAttackType()` is the template's `<attack type>` for an NPC, so an NPC
/// archer gets both bow terms a player archer does: the 30 % shield-rate
/// raise and the ranged skill formula. Both were read off the equipped weapon,
/// which an NPC never has.
#[test]
fn an_npc_archer_counts_as_ranged_for_a_skill() {
    use crate::game_loop::skills::effects::defence_after_shield;

    let (mut world, victim, _v_rx) = shield_world();
    let (swordsman, archer) = (NPC_OID, NPC_OID + 1);
    npc_attacker(&mut world, swordsman, 40060, "SWORD");
    npc_attacker(&mut world, archer, 40061, "BOW");

    // The shield: rate 20 loses a roll of 25, rate 26 wins it.
    equip_shield(&mut world, victim);
    let blocks = |world: &mut World, attacker: i32| {
        world.clear_forced_rolls();
        world.force_rolls([25, 0]);
        defence_after_shield(world, attacker, victim, 100.0, false) == Some(228.0)
    };
    assert!(!blocks(&mut world, swordsman), "rate 20 against a sword");
    assert!(blocks(&mut world, archer), "rate 26 against a bow");

    // The formula: `ignoreShieldDefence`, so the shield takes no rolls.
    let skill = physical_skill(&world, 9711, 50.0, true);
    let hit_from = |world: &mut World, attacker: i32| {
        let max = world
            .objects
            .get_component::<Vitals>(&victim)
            .unwrap()
            .max_hp as f64;
        world
            .objects
            .get_component_mut::<Vitals>(&victim)
            .unwrap()
            .cur_hp = max;
        if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&victim) {
            pv.cur_cp = 0.0;
        }
        // The physical crit roll: no crit (a physical skill rolls no magic crit).
        world.clear_forced_rolls();
        world.force_rolls([99]);
        effects::apply_skill_effects(world, attacker, victim, &skill);
        max - world
            .objects
            .get_component::<Vitals>(&victim)
            .unwrap()
            .cur_hp
    };
    let melee = hit_from(&mut world, swordsman);
    let ranged = hit_from(&mut world, archer);
    assert!(melee > 0.0, "the swordsman's strike lands ({melee})");
    assert!(
        ranged > melee,
        "the archer's strike takes the ranged bonus term: {ranged} vs {melee}"
    );
}

/// A blow skill on the 1160 fixture.
fn blow_skill(world: &World, id: i32, critical_chance: Option<f64>, backstab: bool) -> Skill {
    let mut s = world.data.skill_data.get(1160, 1).expect("fixture").clone();
    s.id = id;
    s.name = format!("Blow{id}");
    s.magic_type = 0;
    s.activate_rate = -1;
    s.effects = vec![SkillEffect::Blow {
        power: 10.0,
        chance_boost: 1000.0,
        critical_chance,
        backstab,
        abnormals: Vec::new(),
        abnormal_power: 0.0,
    }];
    s
}

/// `FatalBlow` doubles whatever `calcBlowDamage` returned on its crit roll,
/// the perfect block's 1 included: 2. The port skipped the doubling on a
/// perfect block.
#[test]
fn a_perfect_block_still_doubles_a_fatal_blow() {
    let (mut world, victim, _v_rx) = shield_world();
    equip_shield(&mut world, victim);
    if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&victim) {
        pv.cur_cp = 0.0;
    }
    let blow = blow_skill(&world, 9712, Some(100.0), false);
    // [land, shield rate, shield perfect, crit].
    let lost = hit_for(&mut world, victim, &blow, &[0, 0, 99, 0]);
    assert!((lost - 2.0).abs() < 1e-9, "1 doubled: {lost}");
}

/// `Backstab` hands `doAttack` `directlyToHp = true`: a player's CP does not
/// soak it, where any other blow drains CP first.
#[test]
fn a_backstab_skips_the_victims_cp() {
    let (mut world, victim, _v_rx) = shield_world();
    // Turn the victim away, so the caster at the origin is behind it — where a
    // Backstab has to come from.
    if let Some(p) = world.objects.get_component_mut::<Position>(&victim) {
        p.heading = 0;
    }
    let lost = |world: &mut World, skill: &Skill| {
        let max = world
            .objects
            .get_component::<Vitals>(&victim)
            .unwrap()
            .max_hp as f64;
        world
            .objects
            .get_component_mut::<Vitals>(&victim)
            .unwrap()
            .cur_hp = max;
        world
            .objects
            .get_component_mut::<PlayerVitals>(&victim)
            .unwrap()
            .cur_cp = 50.0;
        // [land, shield rate]: no block, so no perfect roll; no crit roll
        // without a `criticalChance`.
        world.clear_forced_rolls();
        world.force_rolls([0, 99]);
        effects::apply_skill_effects(world, CASTER, victim, skill);
        let cp = world
            .objects
            .get_component::<PlayerVitals>(&victim)
            .unwrap()
            .cur_cp;
        let hp = world
            .objects
            .get_component::<Vitals>(&victim)
            .unwrap()
            .cur_hp;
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

/// `effector.isAlikeDead()` opens `instant` in the damage handlers: a caster
/// that died (or plays dead) between launch and hit lands nothing. A blow
/// checks it after its land roll, as Java's `calcSuccess` comes first.
#[test]
fn an_alike_dead_caster_lands_no_damage() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = spawn_mob(&mut world, &mut a_rx);
    world
        .objects
        .get_component_mut::<CombatStats>(&CASTER)
        .unwrap()
        .random_dmg = 0;
    world
        .objects
        .get_component_mut::<Vitals>(&CASTER)
        .unwrap()
        .dead = true;

    let strike = physical_skill(&world, 9715, 50.0, true);
    assert_eq!(hit_for(&mut world, victim, &strike, &[999, 99]), 0.0);
    world.clear_forced_rolls();

    let blow = blow_skill(&world, 9716, Some(100.0), false);
    assert_eq!(
        hit_for(&mut world, victim, &blow, &[999, 0, 99, 99, 0]),
        0.0
    );
}
